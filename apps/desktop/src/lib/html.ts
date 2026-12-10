import TurndownService from "turndown";
import { gfm } from "turndown-plugin-gfm";
export function convertHtml(html: string, sourceUrl: string): string {
  // Template contents remain inert and are never attached to the live document.
  const template = document.createElement("template");
  template.innerHTML = html;
  template.content.querySelectorAll("script,style,iframe,object,embed,link,meta,source,video,audio").forEach(node => node.remove());
  template.content.querySelectorAll("*").forEach(node => {
    for (const attribute of Array.from(node.attributes)) {
      if (attribute.name.startsWith("on") || ["srcset","style"].includes(attribute.name)) node.removeAttribute(attribute.name);
    }
  });
  template.content.querySelectorAll("a[href],img[src]").forEach(node => {
    const image = node.tagName === "IMG";
    const attribute = image ? "src" : "href";
    const value = node.getAttribute(attribute) || "";
    node.removeAttribute(attribute);
    try {
      const url = new URL(value, sourceUrl || undefined);
      if (["http:", "https:"].includes(url.protocol)) node.setAttribute(image ? "data-capture-src" : "href", url.href);
    } catch { /* Missing or unsafe destinations remain plain text. */ }
  });
  const service = new TurndownService({ headingStyle: "atx", codeBlockStyle: "fenced" });
  service.use(gfm);
  service.addRule("capture-image", {
    filter: "img",
    replacement: (_content, node) => {
      const element = node as HTMLElement;
      const src = element.getAttribute("data-capture-src");
      const alt = (element.getAttribute("alt") || "").replace(/[[\]\\]/g,"\\$&");
      return src ? "![" + alt + "](<" + src + ">)" : alt;
    }
  });
  return service.turndown(template.innerHTML);
}

export function getImageSourceUrl(html:string,base:string):string|null{const template=document.createElement("template");template.innerHTML=html;const src=template.content.querySelector("img[src]")?.getAttribute("src");if(!src)return null;try{const url=new URL(src,base||undefined);return ["http:","https:"].includes(url.protocol)?url.href:null;}catch{return null;}}
