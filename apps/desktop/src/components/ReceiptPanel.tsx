import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import type {BatchDetail,ReceiptPreview,ReceiptFile} from "../lib/api";
import ManualResultEditor from "./ManualResultEditor";
import VerificationPanel from "./VerificationPanel";
import ResultOutputs from "./ResultOutputs";
import {useReceiptFile} from "../lib/useReceiptFile";
import {sourceTitle} from "../lib/sourceTitle";
export default function ReceiptPanel({detail,disabled,onApplied,onFileAvailable,files}:{files?:ReceiptFile[];detail:BatchDetail;disabled:boolean;onApplied:()=>Promise<void>;onFileAvailable?:(available:boolean)=>void}) {
  const {t}=useTranslation();const [input,setInput]=useState("");const [preview,setPreview]=useState<ReceiptPreview>();const [confirmed,setConfirmed]=useState(false);const [busy,setBusy]=useState(false);const [error,setError]=useState("");const [notice,setNotice]=useState("");const [pasteOpen,setPasteOpen]=useState(false);const working=useRef(false);const success=useRef<HTMLDivElement>(null);const inputElement=useRef<HTMLTextAreaElement>(null);const origin=useRef<"file"|"paste">("paste");
  useEffect(()=>{if(notice&&success.current){success.current.focus({preventScroll:true});success.current.scrollIntoView({block:"nearest"});}},[notice]);
  useEffect(()=>{if(pasteOpen)inputElement.current?.focus();},[pasteOpen]);
  const eligible=["copied","handed_off","receipt_applied"].includes(detail.batch.state);
  const receiptFile=useReceiptFile(detail.batch.id,detail.batch.packDir+"|"+(detail.batch.exportDir||""),eligible&&files===undefined,disabled||busy);
  const [selectedFile,setSelectedFile]=useState("");const source=files?.find(file=>file.id===selectedFile)||files?.[0];
  const fileAvailable=eligible&&(files!==undefined?files.length>0:!!receiptFile.available);
  async function acknowledge(file:ReceiptFile){await invoke("acknowledge_receipt_file",{id:file.id,fingerprint:file.fingerprint});}
  useEffect(()=>{onFileAvailable?.(fileAvailable);return()=>onFileAvailable?.(false);},[fileAvailable,onFileAvailable]);
  const draft=!!input.trim()||!!preview&&!notice;
  function failure(e:unknown){const code=String(e);return t("receipt.errors."+(["batch_mismatch","invalid_receipt","stale_preview","batch_unavailable","file_missing"].includes(code)?code:"unavailable"));}
  async function inspect(file=false){
    if(working.current)return;working.current=true;setBusy(true);setError("");setNotice("");setPreview(undefined);setConfirmed(false);
    try{const text=file?await invoke<string>("read_batch_receipt",{id:detail.batch.id,...(source?{locationId:source.id}:{})}):input;const next=await invoke<ReceiptPreview>("preview_batch_receipt",{id:detail.batch.id,input:text});origin.current=file?"file":"paste";if(file){setInput(text);setPasteOpen(false);}setPreview(next);if(file){if(source)void acknowledge(source).catch(()=>{});else receiptFile.acknowledge(text);}}
    catch(e){setError(failure(e));}finally{working.current=false;setBusy(false);}
  }
  function togglePaste(){if(!pasteOpen&&origin.current==="file"){setInput("");setPreview(undefined);setConfirmed(false);setNotice("");setError("");origin.current="paste";}setPasteOpen(v=>!v);}
  function cancelPreview(){setPreview(undefined);setConfirmed(false);if(origin.current==="file")setInput("");}
  async function apply(){
    if(!preview||working.current)return;working.current=true;setBusy(true);setError("");
    try{await invoke("apply_batch_receipt",{id:detail.batch.id,input,token:preview.token,confirmBatch:confirmed});setInput("");setPasteOpen(false);setNotice(t("receipt.applied"));await onApplied();}
    catch(e){setError(failure(e));setPreview(undefined);}finally{working.current=false;setBusy(false);}
  }
  const rows=preview?.rows||detail.items.map(e=>({ref:e.ref,previous:e.result,status:e.result,note:e.resultNote||"",outputs:e.outputs,included:true}));
  const hasSaved=detail.items.some(e=>e.result!=="pending");const showRows=!!preview||hasSaved&&!input.trim();
  const savedConfirmation=<div className="receipt-success" role="status" aria-live="polite" tabIndex={-1} ref={success}><svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="currentColor"/><path d="m7 12 3 3 7-7" fill="none" stroke="var(--panel)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"/></svg><div><strong>{t("receipt.appliedTitle")}</strong><p>{t("receipt.appliedDetail")}</p></div></div>;
  return <section className="settings-panel receipt-panel" aria-label={t("receipt.title")}>
    {fileAvailable&&<div className="receipt-file-notice" role="status"><strong>{t("receipt.fileFound")}</strong>{files&&files.length>1&&<label className="batch-field">{t("receipt.source")}<select disabled={disabled||busy||draft} value={source?.id||""} onChange={e=>setSelectedFile(e.target.value)}>{files.map(file=><option key={file.id} value={file.id}>{t(file.kind==="pack"?"receipt.packSource":"receipt.exportSource")}</option>)}</select></label>}<p>{t(draft?"receipt.fileDraftHelp":"receipt.fileFoundHelp")}</p><div className="handoff-actions"><button className="primary receipt-preview-action" disabled={disabled||busy||draft} onClick={()=>void inspect(true)}>{t("receipt.previewFile")}</button><button disabled={disabled||busy} onClick={()=>{if(source)void acknowledge(source).catch(()=>{});else receiptFile.dismiss();}}>{t("receipt.fileDismiss")}</button></div></div>}
    {!eligible?<p>{t(detail.batch.state==="closed"?"cleanup.closedHelp":"receipt.handoffFirst")}</p>:<><div className="receipt-import-actions"><button className="receipt-import-toggle" disabled={disabled||busy} aria-expanded={pasteOpen} onClick={togglePaste}>{t(pasteOpen?"receipt.hideReply":"receipt.importReply")}</button>{!fileAvailable&&<button disabled={disabled||busy||draft} onClick={()=>void inspect(true)}>{t("receipt.checkFile")}</button>}</div><div className="receipt-import" hidden={!pasteOpen}><label className="batch-field">{t("receipt.input")}<textarea ref={inputElement} rows={5} maxLength={2097152} value={input} disabled={disabled||busy} onChange={e=>{origin.current="paste";setInput(e.target.value);setPreview(undefined);setError("");setNotice("");setConfirmed(false);}}/></label><div className="handoff-actions"><button className="primary receipt-preview-action" disabled={disabled||busy||!input.trim()} onClick={()=>void inspect()}>{t("receipt.preview")}</button><button disabled={disabled||busy} onClick={()=>{setInput("");setPreview(undefined);setConfirmed(false);setError("");setPasteOpen(false);}}>{t("receipt.discardReply")}</button></div></div></>}
    {error&&<p className="detail-error" role="alert">{error}</p>}
    {showRows?<div className={preview?(notice?"receipt-preview receipt-saved":"receipt-preview"):"receipt-saved"}>{preview&&!notice&&<h3>{t("receipt.previewTitle")}</h3>}<div className="receipt-progress-summary" role="status">{["done","failed","needs_user","pending"].map(status=>{const count=rows.filter(row=>row.status===status).length;return count>0?<span key={status}><strong>{count}</strong>{t("receipt.summary."+status,{count})}</span>:null;})}</div><p>{t(preview&&!notice?"receipt.previewHelp":"receipt.savedHelp")}</p>
      {!!preview?.unknownRefs.length&&<p className="batch-warning" role="status">{t("receipt.unknownCount",{count:preview.unknownRefs.length})}</p>}
      <ul className="receipt-results">{rows.map((row,index)=>{const entry=detail.items.find(e=>e.ref===row.ref);return <li key={row.ref}><strong>{entry?sourceTitle(entry.item.source)||entry.item.contentText.slice(0,65)||t("receipt.materialIndex",{count:index+1}):t("receipt.materialIndex",{count:index+1})}</strong><span className="receipt-result-state">{t("receipt.status."+row.status)}{!row.included&&" · "+t("receipt.unchanged")}</span>{row.note&&<p className="preserve-lines">{row.note}</p>}<ResultOutputs id={detail.batch.id} reference={row.ref} outputs={row.outputs} context={preview&&!notice?{input,token:preview.token}:undefined} disabled={disabled||busy}/></li>;})}</ul>
      {preview&&!notice&&preview.requiresBatchConfirmation&&<label className="receipt-batch-confirm"><input type="checkbox" checked={confirmed} disabled={busy} onChange={e=>setConfirmed(e.target.checked)}/>{t("receipt.confirmBatch",{batch:detail.batch.title||detail.batch.id})}</label>}
      {preview&&(notice?savedConfirmation:<div className="handoff-actions"><button disabled={busy} onClick={cancelPreview}>{t("inbox.cancel")}</button><button className="primary receipt-apply-action" disabled={disabled||busy||(preview.requiresBatchConfirmation&&!confirmed)} onClick={()=>void apply()}>{t("receipt.apply")}</button></div>)}
    </div>:!fileAvailable&&!input.trim()&&<p className="receipt-empty">{t("receipt.noResults")}</p>}
    {!preview&&!input.trim()&&!busy&&(notice||detail.batch.state==="receipt_applied")&&savedConfirmation}
    {(input.trim()||hasSaved||preview||source)&&<details className="receipt-technical"><summary>{t("receipt.technical")}</summary><p>{t("receipt.technicalHelp")}</p><p className="batch-pack-path">{detail.batch.id}</p>{source&&<p className="batch-pack-path">{source.directory}</p>}{input.trim()&&<pre>{input}</pre>}{showRows&&<ul>{rows.map(row=><li key={row.ref}><strong>{row.ref}</strong>{row.outputs.map((location,index)=><p className="batch-pack-path" key={index}>{location}</p>)}</li>)}</ul>}{!!preview?.unknownRefs.length&&<p>{preview.unknownRefs.join(", ")}</p>}</details>}
    {eligible&&detail.items.some(e=>!e.disposition)&&<ManualResultEditor detail={{...detail,items:detail.items.filter(e=>!e.disposition)}} disabled={disabled||busy} onApplied={onApplied}/>}
    {eligible&&detail.items.some(e=>e.result!=="pending")&&<VerificationPanel detail={detail} disabled={disabled||busy}/>}
  </section>;
}
