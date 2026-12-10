const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const files = process.argv.slice(2);
if (!files.length) {
  console.error('Usage: node scripts/verify-release-privacy.cjs <file> [file ...]');
  process.exitCode = 2;
}

const root = path.resolve(__dirname, '..');
const roots = [root, os.homedir(), process.env.CARGO_HOME].filter(
  value => value && path.isAbsolute(value) && value !== path.parse(value).root,
);
const localRoots = roots.map(value => path.normalize(value).replaceAll('/', '\\').toLowerCase());
const machinePath = /[a-z]:\\(?:Users|Documents and Settings)\\[^\\\0\r\n]+\\/i;
const secret = /(?:gh[pousr]_[a-z0-9]{28,}|github_pat_[a-z0-9_]{40,}|sk-(?:proj-)?[a-z0-9_-]{25,}|AKIA[A-Z0-9]{16}|-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----)/i;

for (const file of files) {
  const bytes = fs.readFileSync(file);
  const strings = [bytes.toString('utf8'), bytes.toString('utf16le'), bytes.subarray(1).toString('utf16le')];
  const hasLocalPath = strings.some(text => {
    const normalized = text.replaceAll('/', '\\');
    return machinePath.test(normalized) ||
      localRoots.some(prefix => normalized.toLowerCase().includes(prefix + '\\'));
  });
  const hasSecret = strings.some(text => secret.test(text));
  if (hasLocalPath || hasSecret) {
    console.error(path.basename(file) + ': ' + [
      hasLocalPath && 'machine-specific path',
      hasSecret && 'credential-shaped value',
    ].filter(Boolean).join(', '));
    process.exitCode = 1;
  } else {
    console.log(path.basename(file) + ': privacy scan passed');
  }
}
