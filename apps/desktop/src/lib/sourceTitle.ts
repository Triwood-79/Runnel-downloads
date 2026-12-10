import type { Source } from "./api";

// Only remove the confirmed website emoticon token; ordinary parentheses stay literal.
function withoutTitleEmoticons(title: string): string {
  return title.replace(/\(大笑\)|（大笑）/g, "").trim();
}

const browserNames: Record<string, string> = {
  "chrome.exe": "Google Chrome", "msedge.exe": "Microsoft Edge",
  "firefox.exe": "Mozilla Firefox", "brave.exe": "Brave", "vivaldi.exe": "Vivaldi",
  "opera.exe": "Opera", "arc.exe": "Arc",
};
function withoutTabCount(title: string): string {
  return title
    .replace(/(?:以及另外|以及其他|與另外|與其他|和另外|和其他|及另外|及其他)\s*[0-9０-９]+\s*(?:个页面|個頁面|个标签页|個分頁|個索引標籤|个分页)\s*$/, "")
    .replace(/ and\s+[0-9０-９]+\s+more\s+(?:pages?|tabs?)\s*$/i, "").trim();
}
function cleanBrowserTitle(title: string, app: string): string {
  const process = app.trim().split(/[\\/]/).pop()?.toLowerCase() || "";
  const browser = browserNames[process];
  if (!browser) return title;
  let value = title.replace(/\u200b/g, "").trim();
  let removedBrowser = false;
  for (let step = 0; step < 8; step++) {
    const previous = value;
    for (const separator of [" - ", " — ", " – "]) {
      const ending = separator + browser;
      if (value.endsWith(ending)) {
        value = value.slice(0, -ending.length).trimEnd();
        removedBrowser = true;
        break;
      }
    }
    if (browser === "Microsoft Edge") {
      for (const profile of [" - Personal", " - Work", " - 个人", " - 工作"]) {
        if (value.endsWith(profile)) {
          const prefix = value.slice(0, -profile.length);
          if (removedBrowser || [" - ", " — ", " – "].some(sep => prefix.endsWith(sep + browser))) {
            value = prefix.trimEnd();
            break;
          }
        }
      }
    }
    value = withoutTabCount(value);
    if (value === previous) break;
  }
  return value;
}
// Batch names can inherit the browser's old page-count decoration.
export function batchTitle(title: string): string {
  let value = withoutTabCount(title);
  // Recognize only exact browser suffixes inherited by an automatically named batch.
  for (const browser of Object.values(browserNames)) {
    for (const separator of [" - ", " — ", " – "]) {
      const ending = separator + browser;
      if (!value.endsWith(ending)) continue;
      const prefix = value.slice(0, -ending.length).trim();
      const withoutCount = withoutTabCount(prefix);
      // A manually chosen name ending in a browser brand is not automatically decoration.
      if (withoutCount !== prefix) value = withoutCount;
    }
  }
  return withoutTitleEmoticons(value);
}
// Rendering existing source metadata never modifies frozen items or their original text.
export function sourceTitle(source: Source): string {
  const process = source.app.trim().split(/[\\/]/).pop()?.toLowerCase() || "";
  if (!browserNames[process]) return source.title;
  return withoutTitleEmoticons(cleanBrowserTitle(source.title, source.app));
}
