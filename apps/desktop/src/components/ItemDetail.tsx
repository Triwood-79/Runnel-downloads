import {sourceTitle} from "../lib/sourceTitle";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import DeleteConfirm from "./DeleteConfirm";
import type { CaptureItem, ItemEdit } from "../lib/api";
export default function ItemDetail({item,choices,onClose,onSaved,onDelete}:{item:CaptureItem;choices:CaptureItem[];onClose:()=>void;onSaved:()=>void;onDelete:(id:string)=>Promise<void>}) {
  const {t}=useTranslation();const dialog=useRef<HTMLDialogElement>(null);const previousFocus=useRef(document.activeElement as HTMLElement|null);const [busy,setBusy]=useState(false);const [error,setError]=useState(false);const [dirty,setDirty]=useState(false);
  const [draft,setDraft]=useState<ItemEdit>({id:item.id,expectedUpdatedAt:item.updatedAt,editContent:false,contentText:item.contentText,contentMd:item.contentMd,note:item.note,topic:item.topic,source:{...item.source,title:sourceTitle(item.source)},relatedItemId:item.relatedItemId||null});
  const [relatedChoices,setRelatedChoices]=useState(()=>choices.map(c=>({id:c.id,label:sourceTitle(c.source)||c.contentText.slice(0,45)||t("capture.kind."+c.kind)})));
  useEffect(()=>{let live=true;void invoke<{id:string;label:string}[]>("related_inbox_choices").then(items=>{if(live)setRelatedChoices(items);}).catch(()=>{});return()=>{live=false;};},[]);
  useEffect(()=>{const previous=previousFocus.current;dialog.current?.showModal();dialog.current?.querySelector<HTMLTextAreaElement>("textarea")?.focus();return()=>queueMicrotask(()=>{if(previous?.isConnected)previous.focus({preventScroll:true});});},[]);
  const close=()=>{if(!busy&&(!dirty||window.confirm(t("inbox.discardEdits"))))onClose();};
  const set=(patch:Partial<ItemEdit>)=>{setDirty(true);setDraft(value=>({...value,...patch}));};
  const source=(key:keyof ItemEdit["source"],value:string)=>set({source:{...draft.source,[key]:value}});
  const save=async()=>{if(busy)return;setBusy(true);setError(false);try{await invoke("edit_inbox_item",{edit:draft});onSaved();}catch{setError(true);}finally{setBusy(false);}};
  const isText=item.kind==="text"||item.kind==="note";
  return <dialog className="item-detail" ref={dialog} aria-labelledby="item-detail-title" onClose={onClose} onCancel={event=>{event.preventDefault();close();}}>
    <header><h2 id="item-detail-title">{t("inbox.editItem")}</h2><button type="button" aria-label={t("inbox.closeDetail")} onClick={close} disabled={busy}>×</button></header>
    {item.returnContext&&<aside className="returned-context"><strong>{t("cleanup.returnHint",{status:t("receipt.status."+item.returnContext.status)})}</strong>{item.returnContext.note&&<p>{item.returnContext.note}</p>}</aside>}
    <form onSubmit={event=>{event.preventDefault();void save();}}>
      {isText?<><label>{t("inbox.originalText")}<textarea autoFocus aria-label={t("inbox.originalText")} value={draft.contentText} onChange={e=>set({contentText:e.target.value,contentMd:"",editContent:true})} rows={7} disabled={busy}/></label>{item.kind==="text"&&<details><summary>{t("inbox.markdown")}</summary><textarea aria-label={t("inbox.markdown")} value={draft.contentMd} onChange={e=>set({contentMd:e.target.value,editContent:true})} rows={5} disabled={busy}/></details>}</>:<p className="detail-reference">{item.kind==="file"?item.filePath:t("capture.imageSaved")}</p>}
      <label>{t("capture.myNote")}<textarea aria-label={t("capture.myNote")} value={draft.note} onChange={e=>set({note:e.target.value})} rows={4} disabled={busy}/></label>
      <label>{t("inbox.itemTopic")}<input aria-label={t("inbox.itemTopic")} value={draft.topic} maxLength={120} onChange={e=>set({topic:e.target.value})} disabled={busy}/></label>
      <fieldset disabled={busy}><legend>{t("inbox.sourceFields")}</legend>{(["title","url","file","page","section"] as const).map(key=><label key={key}>{t(key==="page"||key==="section"?"capture."+key:"capture.source."+key)}<input type={key==="url"?"url":"text"} value={draft.source[key]} maxLength={key==="title"?2000:key==="url"?8192:key==="file"?32768:key==="page"?80:1000} onChange={e=>source(key,e.target.value)}/></label>)}</fieldset>
      <label>{t("inbox.relatedItem")}<select aria-label={t("inbox.relatedItem")} value={draft.relatedItemId||""} onChange={e=>set({relatedItemId:e.target.value||null})} disabled={busy}><option value="">{t("inbox.noRelation")}</option>{draft.relatedItemId&&!relatedChoices.some(c=>c.id===draft.relatedItemId)&&<option value={draft.relatedItemId}>{t("inbox.existingRelation")}</option>}{relatedChoices.filter(c=>c.id!==item.id).map(c=><option value={c.id} key={c.id}>{c.label}</option>)}</select></label>
      {error&&<p className="detail-error" role="alert">{t("inbox.saveFailed")}</p>}
      <footer><DeleteConfirm onConfirm={()=>onDelete(item.id)} disabled={busy}/><span/><button type="button" onClick={close} disabled={busy}>{t("inbox.cancel")}</button><button className="primary" disabled={busy||!dirty} type="submit">{t("common.save")}</button></footer>
    </form>
  </dialog>;
}
