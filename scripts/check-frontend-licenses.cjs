const fs = require("node:fs");
const path = require("node:path");
const base = path.resolve(__dirname, "../apps/desktop");
const checker = require(path.join(base, "node_modules/license-checker"));
const parse = require(path.join(base, "node_modules/spdx-expression-parse"));
const crypto = require("node:crypto");
const { execFileSync } = require("node:child_process");
const allowed = new Set(["MIT","Apache-2.0","BSD-2-Clause","BSD-3-Clause","ISC","Zlib","BSL-1.0","MPL-2.0","Unicode-3.0","Unicode-DFS-2016"]);
function accepted(node) {
  if (node.conjunction === "or") return accepted(node.left) || accepted(node.right);
  if (node.conjunction === "and") return accepted(node.left) && accepted(node.right);
  return allowed.has(node.license) && !node.exception && !node.plus;
}
const dataLicenses = {
  "caniuse-lite@1.0.30001816": "CC-BY-4.0",
  "spdx-exceptions@2.5.0": "CC-BY-3.0",
  "spdx-license-ids@3.0.24": "CC0-1.0",
  "spdx-ranges@2.1.1": "(MIT AND CC-BY-3.0)",
};
async function main() {
  // license-checker's legacy walker only sees direct pnpm links. Use pnpm's
  // reachable graph, excluding obsolete packages left in the virtual store.
  if (!process.env.npm_execpath) throw new Error("Run through pnpm run licenses");
  const checkout = path.resolve(__dirname, "..");
  const graph = JSON.parse(execFileSync(process.execPath, [process.env.npm_execpath, "list", "--recursive", "--depth", "Infinity", "--json"], { cwd: checkout, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 }));
  const roots = new Map();
  const seen = new Set();
  const notInstalledOptionals = [];
  function visit(node, optional = false, name = "") {
      let optionalNames = new Set();
      if (node.path) {
        if (!fs.existsSync(node.path) && optional) { notInstalledOptionals.push(name + "@" + node.version); return; }
        const candidate = fs.realpathSync(node.path);
        if (!candidate.startsWith(checkout + path.sep)) throw new Error("Dependency outside checkout");
        if (seen.has(candidate)) return;
        seen.add(candidate);
        const metadata = path.join(candidate, "package.json");
        const pkg = JSON.parse(fs.readFileSync(metadata, "utf8"));
        optionalNames = new Set(Object.keys(pkg.optionalDependencies ?? {}));
        if (!pkg.private) roots.set(pkg.name + "@" + pkg.version, fs.realpathSync(candidate));
      }
      for (const section of ["dependencies", "devDependencies", "optionalDependencies"]) {
        for (const [childName, child] of Object.entries(node[section] ?? {})) visit(child, section === "optionalDependencies" || optionalNames.has(childName), childName);
      }
  }
  for (const project of graph) for (const section of ["dependencies", "devDependencies", "optionalDependencies"]) for (const [name, child] of Object.entries(project[section] ?? {})) visit(child, section === "optionalDependencies", name);
  if (roots.size < 17) throw new Error("Incomplete dependency inventory");
  const packages = {};
  for (const [name, start] of roots) {
    const report = await new Promise((resolve, reject) => checker.init({ start, direct: 0 }, (err, data) => err ? reject(err) : resolve(data)));
    if (!report[name]) throw new Error("Missing license entry: " + name);
    packages[name] = report[name];
  }
  const results = Object.entries(packages).sort(([a],[b]) => a.localeCompare(b)).map(([name, info]) => {
    const licenses = Array.isArray(info.licenses) ? info.licenses : [info.licenses];
    let reviewedLicense;
    if (name === "semver@2.0.1") {
      const text = fs.readFileSync(path.join(roots.get(name), "LICENSE"));
      if (crypto.createHash("sha256").update(text).digest("hex") === "6dca3e98ceb51bd8ee4205b354718da7952905e73f1ef30fb38bf81c12bfa40c") reviewedLicense = "BSD-2-Clause";
    }
    const dataAllowance = dataLicenses[name] && licenses.length === 1 && licenses[0] === dataLicenses[name];
    const ok = !!dataAllowance || !!reviewedLicense || licenses.every(expression => {
      try { return accepted(parse(String(expression).replace(/\*$/, ""))); } catch { return false; }
    });
    return { name, licenses, accepted: ok, reviewedLicense, dataLicenseAllowance: !!dataAllowance };
  });
  const failures = results.filter(r => !r.accepted);
  fs.mkdirSync(path.resolve(__dirname, "../docs/evidence"), { recursive: true });
  fs.writeFileSync(path.resolve(__dirname, "../docs/evidence/frontend-licenses-current.json"), JSON.stringify({ checkedAt: new Date().toISOString(), scope: "installed reachable pnpm graph for this Windows build, including production/development/optional transitives", notInstalledOptionals: [...new Set(notInstalledOptionals)].sort(), packages: results.length, failures, results }, null, 2)+"\n");
  console.log(JSON.stringify({ packages: results.length, failures }, null, 2));
  if (failures.length) process.exitCode = 1;
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
