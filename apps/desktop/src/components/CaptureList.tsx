import { useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import DeleteConfirm from "./DeleteConfirm";
import CaptureImage from "./CaptureImage";
import CaptureText from "./CaptureText";
import { sourceTitle } from "../lib/sourceTitle";
import type { CaptureItem } from "../lib/api";
export default function CaptureList({items,selected,onToggle,onOpen,onDelete,onRestore}:{items:CaptureItem[];selected?:Set<string>;onToggle?:(id:string)=>void;onOpen?:(item:CaptureItem)=>void;onDelete?:(id:string)=>Promise<void>;onRestore?:(id:string)=>Promise<void>}) {
  const {t,i18n}=useTranslation();
  return <div className="capture-list">{items.map(item=>{
    const isSelected=!!onToggle&&!!selected?.has(item.id);
    const identity=(sourceTitle(item.source)||item.contentText||item.filePath||t("capture.kind."+item.kind)).replace(/\s+/g," ").slice(0,96);
    return <article className={"capture-card"+(isSelected?" is-selected":"")} id={"item-"+item.id} key={item.id}>
    <header><span className="capture-kind">{onToggle&&<input type="checkbox" aria-label={t("inbox.selectNamedItem",{label:identity})} checked={isSelected} onChange={()=>onToggle(item.id)}/>}{item.kind!=="text"&&<span className="kind-label">{t("capture.kind."+item.kind)}</span>}{item.topic&&<span className="topic-tag">{item.topic}</span>}{isSelected&&<span className="capture-selected-label">{t("inbox.itemSelected")}</span>}</span><time dateTime={item.capturedAt} title={new Date(item.capturedAt).toLocaleString(i18n.language)}>{new Date(item.capturedAt).toLocaleTimeString(i18n.language,{hour:"2-digit",minute:"2-digit"})}</time></header>
    {item.kind==="image"?<CaptureImage id={item.id}/>:<CaptureText source={item.kind==="text"?(item.contentMd||item.contentText):(item.contentText||item.filePath||"")} markdown={item.kind==="text"}/>}
    {item.returnContext&&<aside className="returned-context"><strong>{t("cleanup.returnHint",{status:t("receipt.status."+item.returnContext.status)})}</strong>{item.returnContext.note&&<p>{item.returnContext.note}</p>}</aside>}
    {item.note && <blockquote className="capture-note-block"><strong className="capture-note-label">{t("capture.myNote")}</strong><p className="capture-note">{item.note}</p></blockquote>}
    <div className="capture-metadata">
      <p className="capture-source">{item.source.url?<CaptureLink id={item.id} url={item.source.url} label={sourceTitle(item.source)||item.source.file||item.source.app||item.source.url}/>:sourceTitle(item.source)||item.source.file||item.source.app||t("capture.noSource")}</p>
      {item.imageSourceUrl&&<p className="capture-url"><CaptureLink id={item.id} url={item.imageSourceUrl} originalImage label={t("capture.originalImage")}/></p>}

      {(item.source.page || item.source.section)&&<p className="capture-location">{item.source.page && t("capture.page")+": "+item.source.page} {item.source.section}</p>}
    </div>
    <footer><span className="capture-enrich">{item.enrichState==="pending"?t("capture.enriching"):item.enrichState==="failed"?t("capture.enrichFailed"):""}</span><span className="capture-actions">{onRestore?<RestoreButton restore={()=>onRestore(item.id)}/>:<button onClick={()=>onOpen?onOpen(item):void invoke("open_capture_note",{id:item.id}).catch(()=>reportCaptureError())}>{t(onOpen?"inbox.openItem":"capture.addNote")}</button>}{onDelete&&<DeleteConfirm onConfirm={()=>onDelete(item.id)}/>}</span></footer>
  </article>;})}</div>;
}
function reportCaptureError(){ window.dispatchEvent(new Event("capture-ui-error")); }

function CaptureLink({id,url,originalImage=false,label}:{id:string;url:string;originalImage?:boolean;label?:string}) {
  const {t}=useTranslation();
  let web=false;
  try { const parsed=new URL(url); web=["http:","https:"].includes(parsed.protocol) && !parsed.username && !parsed.password && !/[\u0000-\u001f\u007f]/.test(url) && url.length<=16384; } catch { /* Keep unsupported addresses as plain text. */ }
  if(!web)return <span title={url}>{label||url}</span>;
  const open=()=>void invoke("open_capture_link",{id,originalImage}).catch(()=>reportCaptureError());
  return <a className="capture-link" href={url} target="_blank" rel="noopener noreferrer" title={url} aria-label={t("capture.openSource")+": "+(label||url)} onClick={event=>{event.preventDefault();open();}} onAuxClick={event=>{if(event.button===1){event.preventDefault();open();}}}>{label||url}</a>;
}

function RestoreButton({restore}:{restore:()=>Promise<void>}){const {t}=useTranslation();const [busy,setBusy]=useState(false);return <button disabled={busy} onClick={()=>{setBusy(true);void restore().catch(()=>{}).finally(()=>setBusy(false));}}>{t("inbox.restore")}</button>;}
