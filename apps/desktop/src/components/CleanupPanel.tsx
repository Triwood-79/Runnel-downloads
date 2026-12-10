import {useEffect,useId,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import type {BatchDetail,CleanupState,CleanupSelection,CleanupPreview} from "../lib/api";
import MarkdownPreview from "./MarkdownPreview";
import {sourceTitle} from "../lib/sourceTitle";

type Action="clean"|"return";
type Confirmation={value:CleanupPreview;selection:CleanupSelection;action:Action};
export default function CleanupPanel({detail,disabled,onChanged}:{detail:BatchDetail;disabled:boolean;onChanged:()=>Promise<void>}){
 const {t}=useTranslation();
 const [state,setState]=useState<CleanupState>();
 const [confirmation,setConfirmation]=useState<Confirmation>();
 const [busy,setBusy]=useState(false),[error,setError]=useState(""),[notice,setNotice]=useState("");
 const [revision,setRevision]=useState(0);
 const working=useRef(false),generation=useRef(0),cancel=useRef<HTMLButtonElement>(null),dialog=useRef<HTMLDialogElement>(null),trigger=useRef<HTMLButtonElement|null>(null);
 const titleId=useId(),helpId=useId();
 const signature=JSON.stringify([detail.batch.state,detail.items.map(e=>[e.ref,e.result,e.outputs,e.disposition])]);
 useEffect(()=>{
  let live=true;const n=++generation.current;
  setBusy(true);setState(undefined);setError("");setConfirmation(undefined);
  void (revision&&detail.batch.state!=="closed"?invoke("verify_batch_outputs",{id:detail.batch.id}).then(()=>invoke<CleanupState>("get_batch_cleanup",{id:detail.batch.id})):invoke<CleanupState>("get_batch_cleanup",{id:detail.batch.id}))
   .then(value=>{if(live&&n===generation.current)setState(value);})
   .catch(()=>{if(live)setError("unavailable");})
   .finally(()=>{if(live)setBusy(false);});
  return()=>{live=false;generation.current++;};
 },[detail.batch.id,signature,revision]);
 useEffect(()=>{
  if(!confirmation)return;
  const modal=dialog.current;if(!modal)return;
  if(!modal.open)modal.showModal();cancel.current?.focus();
  return()=>{if(modal.open)modal.close();trigger.current?.focus();};
 },[confirmation]);
 const remaining=detail.items.filter(e=>!e.disposition);
 const cleanable=remaining.filter(e=>e.result==="done"&&state?.verification?.rows.some(r=>r.ref===e.ref&&(r.state==="ready"||r.state==="manual")));
 const returnable=remaining.filter(e=>e.result!=="done");
 const blocked=remaining.filter(e=>e.result==="done"&&!cleanable.includes(e));
 const selected=confirmation?remaining.filter(e=>[...confirmation.selection.cleanRefs,...confirmation.selection.returnRefs].includes(e.ref)):[];
 function failure(e:unknown){const code=String(e);return ["results_required","pending","selection","temporary_dependency","blocked_output","manual_required","unsafe_files","unknown_files","changed","too_large","original_reference","stale_preview","recycle_failed","confirmation_required"].includes(code)?code:"unavailable";}
 async function prepare(action:Action,button:HTMLButtonElement){
  if(working.current||disabled||busy)return;
  working.current=true;trigger.current=button;setBusy(true);setError("");setNotice("");
  const current=generation.current;
  try{
   const selection:CleanupSelection=action==="clean"?{cleanRefs:cleanable.map(e=>e.ref),manualRefs:cleanable.filter(e=>state?.verification?.rows.find(r=>r.ref===e.ref)?.state==="manual").map(e=>e.ref),returnRefs:[]}:{cleanRefs:[],manualRefs:[],returnRefs:returnable.map(e=>e.ref)};
   const value=await invoke<CleanupPreview>("preview_batch_cleanup",{id:detail.batch.id,selection});
   if(current===generation.current)setConfirmation({value,selection,action});
  }catch(e){if(current===generation.current)setError(failure(e));}
  finally{working.current=false;if(current===generation.current)setBusy(false);}
 }
 async function apply(){
  if(!confirmation||working.current||disabled)return;
  working.current=true;setBusy(true);setError("");
  try{
   const out=await invoke<{pendingJobs:number}>("apply_batch_cleanup",{id:detail.batch.id,selection:confirmation.selection,token:confirmation.value.token,confirm:true});
   setConfirmation(undefined);setNotice(t(out.pendingJobs?"cleanup.pending":"cleanup.saved"));await onChanged();
  }catch(e){setError(failure(e));setConfirmation(undefined);}
  finally{working.current=false;setBusy(false);}
 }
 async function retry(){if(working.current)return;working.current=true;setBusy(true);setError("");try{const next=await invoke<CleanupState>("retry_batch_cleanup",{id:detail.batch.id});setState(next);setNotice(t(next.pendingJobs?"cleanup.pending":"cleanup.saved"));await onChanged();}catch(e){setError(failure(e));}finally{working.current=false;setBusy(false);}}
 async function copy(reportId:string){if(working.current)return;working.current=true;setBusy(true);setError("");try{await invoke("copy_cleanup_report",{id:detail.batch.id,reportId});setNotice(t("cleanup.copied"));}catch{setError("unavailable");}finally{working.current=false;setBusy(false);}}
 return <section className="settings-panel cleanup-panel">
  <h2>{t(detail.batch.state==="closed"?"cleanup.closed":"cleanup.title")}</h2>
  <p>{t(detail.batch.state==="closed"?"cleanup.closedHelp":"cleanup.help")}</p>
  {detail.batch.state!=="closed"&&<button disabled={disabled||busy||!!state?.pendingJobs} onClick={()=>setRevision(n=>n+1)}>{t("cleanup.recheck")}</button>}
  {notice&&<p className="cleanup-notice" role="status">{notice}</p>}
  {error&&<p className="detail-error" role="alert">{t("cleanup.errors."+error)}</p>}
  {!state&&<p>{t("common.loading")}</p>}
  {state&&state.pendingJobs>0?<div className="cleanup-pending"><p>{t("cleanup.pending")}</p><button disabled={disabled||busy} onClick={()=>void retry()}>{t("cleanup.retry")}</button></div>:state&&detail.batch.state!=="closed"&&<>
   <ul className="cleanup-rows">{detail.items.map(e=>{const row=state.verification?.rows.find(r=>r.ref===e.ref);return <li key={e.ref} data-cleanup-ref={e.ref}>
    <strong>{sourceTitle(e.item.source)||e.ref}</strong>
    {e.disposition?<p>{t("cleanup.dispositions."+e.disposition)}</p>:e.result==="done"?<><p className={"verification-state "+(row?.state||"pending")}>{t("verify.states."+(row?.state||"pending"))}</p>{row&&<p>{t("verify.reasons."+row.reason)}</p>}</>:<p>{t("receipt.status."+e.result)}</p>}
   </li>;})}</ul>
   {blocked.length>0&&<p className="cleanup-blocked-help">{t("cleanup.blockedCount",{count:blocked.length})}</p>}
   <div className="handoff-actions cleanup-actions">
    <button className="primary" disabled={disabled||busy||!cleanable.length} onClick={e=>void prepare("clean",e.currentTarget)}>{t("cleanup.cleanCompleted",{count:cleanable.length})}</button>
    {returnable.length>0&&<button disabled={disabled||busy} onClick={e=>void prepare("return",e.currentTarget)}>{t("cleanup.returnMaterials",{count:returnable.length})}</button>}
   </div>
  </>}
  {confirmation&&<dialog ref={dialog} className="cleanup-dialog" aria-labelledby={titleId} aria-describedby={helpId} onKeyDown={e=>{if(e.key!=="Tab")return;const controls=Array.from(e.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled),summary,[href],input:not(:disabled),select:not(:disabled),textarea:not(:disabled),[tabindex="0"]')).filter(node=>node.getClientRects().length>0);const first=controls[0],last=controls.at(-1);if((e.shiftKey&&document.activeElement===first)||(!e.shiftKey&&document.activeElement===last)){e.preventDefault();(e.shiftKey?last:first)?.focus();}}} onCancel={e=>{e.preventDefault();if(!busy)setConfirmation(undefined);}}>
   <h3 id={titleId}>{t(confirmation.action==="clean"?"cleanup.confirmCleanTitle":"cleanup.confirmReturnTitle",{count:selected.length})}</h3>
   <p id={helpId}>{t(confirmation.action==="clean"?"cleanup.confirmHelp":"cleanup.returnHelp")}</p>
   <ul className="cleanup-confirm-items">{selected.map(e=><li key={e.ref}>
    <strong>{sourceTitle(e.item.source)||e.ref}</strong>
    <p>{t("receipt.status."+e.result)}{e.resultNote&&" · "+e.resultNote}</p>
    {e.outputs.length>0&&<ul>{e.outputs.map((o,n)=><li className="batch-pack-path" key={n}>{o}</li>)}</ul>}
    {confirmation.selection.manualRefs.includes(e.ref)&&<p className="cleanup-manual-warning">{t("cleanup.manualWarning")}</p>}
   </li>)}</ul>
   <details><summary>{t(confirmation.action==="clean"?"cleanup.cleanDetails":"cleanup.returnDetails")}</summary><MarkdownPreview source={confirmation.value.report} report/></details>
   <div className="handoff-actions"><button className="primary" ref={cancel} disabled={busy} onClick={()=>setConfirmation(undefined)}>{t("inbox.cancel")}</button><button className={confirmation.action==="clean"?"danger-text":""} disabled={disabled||busy} onClick={()=>void apply()}>{t(confirmation.action==="clean"?"cleanup.confirmClean":"cleanup.confirmReturn")}</button></div>
  </dialog>}
  {state&&state.reports.length>0&&<div className="cleanup-reports"><h3>{t("cleanup.reports")}</h3>{state.reports.map(report=><details key={report.id}><summary>{new Date(report.updatedAt).toLocaleString()}</summary><MarkdownPreview source={report.content} report/><button disabled={disabled||busy} onClick={()=>void copy(report.id)}>{t("cleanup.copyReport")}</button></details>)}</div>}
 </section>;
}
