import {createElement, memo, useMemo, type ReactNode} from "react";
import {Lexer, type MarkedToken, type Token} from "marked";
import {useTranslation} from "react-i18next";

// Render a bounded token tree as React elements, never as HTML. In particular,
// image URLs, raw HTML and captured links cannot load or execute anything.
const MAX_CHARACTERS = 8192;
const MAX_NODES = 400;
const MAX_DEPTH = 24;
let entityDecoder: HTMLTextAreaElement | undefined;
function decodeEntities(text: string): string {
  // Decode character references only; a tag can never reach the HTML parser.
  return text.replace(/&(?:#[0-9]{1,8}|#x[0-9a-f]{1,8}|[a-z][a-z0-9]{1,31});/gi, entity => {
    entityDecoder ??= document.createElement("textarea");
    entityDecoder.innerHTML = entity;
    return entityDecoder.value;
  });
}
function preview(source: string, imageLabel: string, report: boolean): {content:ReactNode[];truncated:boolean} {
  const maxCharacters=report?2_000_000:MAX_CHARACTERS,maxNodes=report?100_000:MAX_NODES;
  const maxRows=report?5_000:8,maxItems=report?5_000:30,maxColumns=report?50:12;
  let remaining=maxNodes,truncated=source.length>maxCharacters;
  const render = (tokens: Token[], depth = 0): ReactNode[] => {
    if (depth >= MAX_DEPTH || remaining <= 0){if(tokens.length)truncated=true;return [];}
    if(tokens.length>maxNodes)truncated=true;
    return tokens.slice(0,maxNodes).map((value,index)=>{
      if(--remaining<0){truncated=true;return null;}
      const token = value as MarkedToken;
      const child = (values: Token[]) => render(values, depth + 1);
      switch (token.type) {
        case "space": case "def": return null;
        case "heading": return createElement(`h${Math.min(6, Math.max(1, token.depth))}`, {key:index}, child(token.tokens));
        case "paragraph": return <p key={index}>{child(token.tokens)}</p>;
        case "strong": return <strong key={index}>{child(token.tokens)}</strong>;
        case "em": return <em key={index}>{child(token.tokens)}</em>;
        case "del": return <del key={index}>{child(token.tokens)}</del>;
        case "br": return <br key={index}/>;
        case "hr": return <hr key={index}/>;
        case "code": return <pre key={index}><code>{token.text}</code></pre>;
        case "codespan": return <code key={index}>{token.text}</code>;
        case "blockquote": return <blockquote key={index}>{child(token.tokens)}</blockquote>;
        case "list": {
          if(token.items.length>maxItems)truncated=true;
          const children = token.items.slice(0,maxItems).map((item, n) => <li key={n}>{item.task && <span className="markdown-task" aria-hidden="true">{item.checked ? "☑" : "☐"} </span>}{child(item.tokens)}</li>);
          return token.ordered ? <ol key={index} start={Number(token.start) || 1}>{children}</ol> : <ul key={index}>{children}</ul>;
        }
        case "list_item": return <li key={index}>{child(token.tokens)}</li>;
        case "table": {if(token.rows.length>maxRows||token.header.length>maxColumns||token.rows.some(row=>row.length>maxColumns))truncated=true;return <div className="markdown-table" key={index}><table><thead><tr>{token.header.slice(0,maxColumns).map((cell, n) => <th key={n} style={{textAlign:cell.align ?? undefined}}>{child(cell.tokens)}</th>)}</tr></thead><tbody>{token.rows.slice(0,maxRows).map((row, n) => <tr key={n}>{row.slice(0,maxColumns).map((cell, j) => <td key={j} style={{textAlign:cell.align ?? undefined}}>{child(cell.tokens)}</td>)}</tr>)}</tbody></table></div>;}
        // Cards are a reading preview. Source links keep their existing explicit
        // native click handler below the card; captured arbitrary links stay text.
        case "link": return <span key={index}>{child(token.tokens)}</span>;
        case "image": return <span className="markdown-image-label" key={index}>{imageLabel}{token.text ? ` · ${decodeEntities(token.text)}` : ""}</span>;
        case "html": return <span key={index}>{token.text}</span>;
        case "escape": return <span key={index}>{token.text}</span>;
        case "text": return token.tokens ? <span key={index}>{child(token.tokens)}</span> : <span key={index}>{decodeEntities(token.text)}</span>;
        case "checkbox": return <span key={index} aria-hidden="true">{token.checked ? "☑" : "☐"}</span>;
        default: return null;
      }
    });
  };
  const content=render(Lexer.lex(source.slice(0,maxCharacters),{gfm:true,breaks:true}));
  return {content,truncated};
}
function MarkdownPreview({source,report=false,expanded=false}: {source:string;report?:boolean;expanded?:boolean}) {
  const {t} = useTranslation();
  const imageLabel = t("capture.kind.image");
  const rendered = useMemo(() => {
    try {return preview(source,imageLabel,report||expanded);}
    catch {return {content:report||expanded?null:<span className="markdown-fallback">{source.slice(0,MAX_CHARACTERS)}</span>,truncated:true};}
  },[source,imageLabel,report,expanded]);
  if(report&&(rendered.content===null||rendered.truncated))return <div className="report-markdown-fallback"><p>{t("cleanup.reportFormattingFallback")}</p><details><summary>{t("cleanup.reportSource")}</summary><pre>{source}</pre></details></div>;
  if(expanded&&(rendered.content===null||rendered.truncated))return <div className="capture-markdown"><pre>{source}</pre></div>;
  return <div className={"capture-markdown"+(report?" report-markdown":"")} data-preview-truncated={rendered.truncated?"true":undefined}>{rendered.content}</div>;
}
export default memo(MarkdownPreview);
