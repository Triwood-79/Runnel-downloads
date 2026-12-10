import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import type {AppSnapshot,Batch,BatchDetail,ReceiptFile} from "../lib/api";
import CleanupPanel from "./CleanupPanel";
import ReceiptPanel from "./ReceiptPanel";
import CaptureImage from "./CaptureImage";
import {handoffBrief} from "../lib/handoffBrief";
import HandoffCopyButton, {type CopyPhase} from "./HandoffCopyButton";
import {batchTitle,sourceTitle} from "../lib/sourceTitle";
function canConfirmHandoff(batch: Batch) {
  return batch.state === "sealed" || batch.state === "copied";
}

export default function Batches({snapshot,initialId,onChanged,receiptFiles}:{snapshot:AppSnapshot;initialId?:string;onChanged:()=>Promise<void>;receiptFiles?:ReceiptFile[]}) {
  const resultReturnEnabled=snapshot.resultReturnEnabled===true;
  const {t,i18n}=useTranslation();const [id,setId]=useState(initialId);const [list,setList]=useState<Batch[]>();const [detail,setDetail]=useState<BatchDetail>();const [info,setInfo]=useState<{path:string;tokens:number;attachments:number;purpose?:string;requestNeedsResend?:boolean}>();const [error,setError]=useState("");const [notice,setNotice]=useState("");const [busy,setBusy]=useState(false);const [revision,setRevision]=useState(0);const [mode,setMode]=useState(snapshot.settings.handoffMode||"chat");const [editRequest,setEditRequest]=useState(false);const [requestText,setRequestText]=useState("");const [unsealing,setUnsealing]=useState(false);const cancel=useRef<HTMLButtonElement>(null);const mutation=useRef(false);const heading=useRef<HTMLHeadingElement>(null);const listRegion=useRef<HTMLDivElement>(null);const returnId=useRef<string|undefined>(undefined);const focusRequest=useRef<"detail"|"list"|null>(initialId?"detail":null);
  useEffect(()=>{if(initialId){focusRequest.current="detail";setId(initialId);}},[initialId]);
  useEffect(()=>{
    if(focusRequest.current==="detail"&&id&&detail?.batch.id===id){focusRequest.current=null;heading.current?.focus({preventScroll:true});}
    else if(focusRequest.current==="list"&&!id&&list){
      focusRequest.current=null;
      const previous=[...listRegion.current?.querySelectorAll<HTMLButtonElement>("button[data-batch-id]")||[]].find(button=>button.dataset.batchId===returnId.current);
      (previous||heading.current)?.focus();
    }
  },[id,detail,list]);
  const openBatch=(next:string)=>{returnId.current=next;focusRequest.current="detail";setId(next);};
  const backToList=()=>{returnId.current=id;focusRequest.current="list";setId(undefined);};
  useEffect(()=>{let live=true;if(snapshot.batchApiVersion!==1)return;void invoke<Batch[]>("list_batches").then(v=>{if(live)setList(v);}).catch(()=>{if(live)setError(t("batch.loadFailed"));});return()=>{live=false;};},[snapshot,revision,t]);
  const [selecting, setSelecting] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const selectedBatches = list?.filter(batch => selectedIds.has(batch.id)) ?? [];
  const confirmableBatches = selectedBatches.filter(canConfirmHandoff);
  const [deleteTarget, setDeleteTarget] = useState<{ batches: Batch[]; bulk: boolean }>();
  const [deleteError,setDeleteError]=useState(false);
  const deleteDialog=useRef<HTMLDialogElement>(null);
  const deleteCancel=useRef<HTMLButtonElement>(null);
  useEffect(()=>{
    if(!deleteTarget)return;
    deleteDialog.current?.showModal();
    deleteCancel.current?.focus();
  },[deleteTarget]);

  function toggleBatchSelection(batchId: string) {
    setSelectedIds(current => {
      const next = new Set(current);
      if (next.has(batchId)) next.delete(batchId);
      else next.add(batchId);
      return next;
    });
  }

  function requestBatchDeletion(batches: Batch[], bulk: boolean) {
    setDeleteError(false);
    setDeleteTarget({ batches, bulk });
  }

  const [receiptFileAvailable,setReceiptFileAvailable]=useState(false);
  const receiptSection=useRef<HTMLDetailsElement>(null);
  const [copyFeedback,setCopyFeedback]=useState<{slot:string;phase:CopyPhase}|null>(null);
  const viewedId=useRef<string|undefined>(undefined);
  useEffect(()=>{
    let live=true;
    if(viewedId.current!==id){setDetail(undefined);setInfo(undefined);setUnsealing(false);setEditRequest(false);setCopyFeedback(null);viewedId.current=id;}
    setError("");
    if(id)void Promise.all([
      invoke<BatchDetail>("get_batch",{id}),
      invoke<{path:string;tokens:number;attachments:number;purpose?:string;requestNeedsResend?:boolean}>("get_batch_pack_info",{id}),
    ]).then(([nextDetail,nextInfo])=>{if(live){setDetail(nextDetail);setInfo(nextInfo);}}).catch(()=>{if(live)setError(t("batch.loadFailed"));});
    return()=>{live=false;};
  },[id,revision,t]);
  useEffect(()=>{if(unsealing)cancel.current?.focus();},[unsealing]);
  const run=async(action:string,copySlot?:string)=>{
    if((!id&&action!=="library")||mutation.current)return;
    mutation.current=true;setBusy(true);setError("");setNotice("");
    setCopyFeedback(copySlot?{slot:copySlot,phase:"copying"}:null);
    let completed=false;
    try{
      if(action==="library"){
        await invoke("copy_library_entry",{zh:i18n.language.startsWith("zh")});
        setCopyFeedback({slot:"library",phase:"copied"});
        return;
      }else if(action==="request"){
        await invoke("edit_batch_request",{id,expectedInstruction:detail?.batch.instruction,instruction:requestText,unified:true});
        setEditRequest(false);
      }else if(action==="export"){
        const path=await invoke<string|null>("export_batch",{id});if(path===null)return;
      }else if(action==="unseal"){
        await invoke("unseal_batch",{id,confirmHandedOff:detail?.batch.state==="handed_off"});backToList();
      }else{
        await invoke("handoff_batch",{id,action});
      }
      completed=true;
      if(copySlot)setCopyFeedback({slot:copySlot,phase:"copied"});
      else setNotice(t(action==="request"?(detail?.batch.state==="handed_off"?"batch.requestSavedResend":"common.saved"):action==="unseal"?"batch.unsealed":action==="folder"?"batch.folderOpened":action==="export"?"batch.exported":action==="manual"?"batch.marked":"batch.copied"));
      setRevision(n=>n+1);await onChanged();
    }catch(cause){
      if(copySlot&&!completed)setCopyFeedback({slot:copySlot,phase:"error"});
      if(cause==="library_unavailable")setError(t(action==="library"?"batch.libraryEntryUnavailable":"batch.libraryArchiveFailed"));
      else if(!copySlot||completed)setError(t(copySlot?"batch.copyRefreshFailed":action==="export"?"batch.exportFailed":action==="unseal"?"batch.unsealFailed":"batch.handoffFailed"));
    }finally{mutation.current=false;setBusy(false);}
  };
  const copyButton=(action:"markdown"|"instruction",slot:string,disabled:boolean,primary=false)=>
    <HandoffCopyButton label={t(action==="markdown"?"batch.copyForAi":"batch.copyInstruction")}
      copiedMessage={action==="markdown"&&!!info?.attachments?t("batch.chatCopiedWithFiles",{count:info.attachments}):primary&&detail&&(detail.batch.state==="sealed"||detail.batch.state==="copied")?t("batch.copyNext"):undefined}
      phase={copyFeedback?.slot===slot?copyFeedback.phase:undefined} disabled={disabled} primary={primary}
      onCopy={()=>void run(action,slot)}/>;
  async function delivery(batch:Batch,revert=false) {
    if(mutation.current)return;mutation.current=true;setBusy(true);setError("");setNotice("");
    try {
      const next=await invoke<Batch>(revert?"undo_batch_handoff":"confirm_batch_handoff",revert?{id:batch.id,token:batch.handoffToken}:{id:batch.id});
      setList(current=>current?.map(b=>b.id===next.id?next:b));
      if(detail?.batch.id===next.id)setDetail({...detail,batch:next});
      setNotice(t(revert?"batch.confirmationUndone":"batch.marked"));setRevision(n=>n+1);await onChanged();
    }catch{setError(t("batch.confirmFailed"));}finally{mutation.current=false;setBusy(false);}
  }
  async function confirmSelectedBatches() {
    if (mutation.current || !confirmableBatches.length) return;
    mutation.current = true;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const ids = confirmableBatches.map(batch => batch.id);
      const confirmed = await invoke<Batch[]>("confirm_batch_handoffs", { ids });
      const byId = new Map(confirmed.map(batch => [batch.id, batch]));
      setList(current => current?.map(batch => byId.get(batch.id) ?? batch));
      setSelectedIds(new Set());
      setNotice(t("batch.confirmedSelected", { count: confirmed.length }));
      setRevision(n => n + 1);
    } catch {
      setError(t("batch.confirmSelectedFailed"));
      return;
    } finally {
      mutation.current = false;
      setBusy(false);
    }
    await onChanged().catch(() => setError(t("batch.loadFailed")));
  }

  async function deleteBatches() {
    if(!deleteTarget||mutation.current)return;
    const { batches, bulk } = deleteTarget;
    const targets = batches.map(({ id, state }) => ({ id, expectedState: state }));
    const removedIds = new Set(targets.map(target => target.id));
    mutation.current=true;
    setBusy(true);
    setDeleteError(false);
    setError("");
    setNotice("");
    try {
      if (bulk) await invoke("delete_batches", { targets });
      else await invoke("delete_batch", targets[0]);

      const rows = list ?? [];
      const firstRemoved = rows.findIndex(batch => removedIds.has(batch.id));
      const remains = (batch: Batch) => !removedIds.has(batch.id);
      returnId.current = (rows.slice(firstRemoved + 1).find(remains)
        ?? rows.slice(0, Math.max(0, firstRemoved)).reverse().find(remains))?.id;
      focusRequest.current = "list";
      deleteDialog.current?.close();
      setDeleteTarget(undefined);
      setList(current => current?.filter(remains));
      setSelectedIds(current => new Set([...current].filter(batchId => !removedIds.has(batchId))));
      setNotice(t(bulk ? "batch.deletedSelected" : "batch.deleted", { count: targets.length }));
      setRevision(n=>n+1);
    }catch{
      setDeleteError(true);
      setRevision(n=>n+1);
      return;
    }finally{
      mutation.current=false;
      setBusy(false);
    }
    await onChanged().catch(()=>setError(t("batch.loadFailed")));
  }

  const stage=(b:Batch)=>b.state==="receipt_applied"||b.state==="closed"?"handed_off":b.state;
  const confirmation=(b:Batch)=>canConfirmHandoff(b)?<button className="batch-confirm-handoff" disabled={busy||editRequest||unsealing} aria-label={t("batch.confirmNamed",{title:batchTitle(b.title)||b.id})} onClick={()=>void delivery(b)}>{t("batch.confirmHandoff")}</button>:b.state==="handed_off"&&b.handoffToken?<button className="batch-undo-handoff" disabled={busy||editRequest||unsealing} aria-label={t("batch.undoNamed",{title:batchTitle(b.title)||b.id})} onClick={()=>void delivery(b,true)}>{t("batch.undoConfirmation")}</button>:null;
  const brief=detail?handoffBrief(detail.batch.instruction,info?.purpose||"",detail.batch.language==="zh-CN"):"";
  const state=detail?.batch.state;const available=state==="sealed"||state==="copied"||state==="handed_off";const deliverable=available||state==="receipt_applied";
  const shortDate=(value:string)=>{
    const date=new Date(value);
    if(Number.isNaN(date.getTime()))return t("inbox.unknownDate");
    const today=new Date(),yesterday=new Date();yesterday.setDate(today.getDate()-1);
    const day=date.toDateString()===today.toDateString()?t("inbox.today"):date.toDateString()===yesterday.toDateString()?t("inbox.yesterday"):new Intl.DateTimeFormat(i18n.language,{month:"short",day:"numeric"}).format(date);
    return day+" · "+new Intl.DateTimeFormat(i18n.language,{hour:"2-digit",minute:"2-digit"}).format(date);
  };
  useEffect(()=>{if(!notice)return;const timer=window.setTimeout(()=>setNotice(""),3000);return()=>window.clearTimeout(timer);},[notice]);
  const status=(b:Batch)=>t("batch.currentStates."+(!resultReturnEnabled&&b.state==="receipt_applied"?"handed_off":b.state));
  return <main className="page batch-page batch-page-simple">
    <div className="batch-detail-navigation" aria-hidden={!id}>{id&&<button type="button" className="batch-back-button" disabled={busy} onClick={backToList}><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="m12 19-7-7 7-7M5 12h14"/></svg><span>{t("batch.back")}</span></button>}</div>
    <header className="page-heading"><div className="batch-heading-line"><h1 ref={heading} tabIndex={-1}>{id&&detail?(batchTitle(detail.batch.title)||detail.batch.id):t("nav.batches")}</h1>{id&&detail&&<span className="batch-current-state" role="status">{status(detail.batch)}</span>}</div>{id&&detail&&<p className="batch-heading-meta"><span className="batch-item-count">{t("inbox.count",{count:detail.batch.count})}</span>{" · "}<time dateTime={detail.batch.createdAt} title={new Date(detail.batch.createdAt).toLocaleString()}>{shortDate(detail.batch.createdAt)}</time></p>}</header>
    {!id&&snapshot.batchApiVersion===1&&<div className="handoff-actions">
      <HandoffCopyButton label={t("batch.copyLibraryEntry")} disabled={busy}
        phase={copyFeedback?.slot==="library"?copyFeedback.phase:undefined}
        copiedMessage={t("batch.libraryEntryCopied")} onCopy={()=>void run("library","library")}/>
      {(selecting || !!list?.length) &&
        <button type="button" className="batch-mode-toggle" aria-expanded={selecting} disabled={busy}
          onClick={() => {
            setSelecting(!selecting);
            setSelectedIds(new Set());
          }}>
          {t(selecting ? "batch.exitSelectionMode" : "batch.enterSelectionMode")}
        </button>}
    </div>}
    {error&&<p className="detail-error" role="alert">{error}<button disabled={busy} onClick={()=>setRevision(n=>n+1)}>{t("common.retry")}</button></p>}
    {(notice||(resultReturnEnabled&&id&&receiptFileAvailable))&&<div className={"batch-feedback"+(!id?" batch-list-feedback":"")}>{notice&&<p role="status" className="batch-notice">{notice}</p>}{resultReturnEnabled&&id&&receiptFileAvailable&&<button type="button" className="batch-receipt-open" onClick={()=>{const section=receiptSection.current;if(section){section.open=true;section.scrollIntoView({block:"nearest"});section.querySelector("summary")?.focus();}}}>{t("receipt.openSection")}</button>}</div>}
    {!id && selecting && snapshot.batchApiVersion === 1 && !!list?.length &&
      <div className="selection-bar batch-selection-bar">
        <button type="button" disabled={busy || selectedBatches.length === list.length}
          onClick={() => setSelectedIds(new Set(list.map(batch => batch.id)))}>
          {t("batch.selectAll")}
        </button>
        <span aria-live="polite">{t("batch.selectedCount", { count: selectedBatches.length })}</span>
        <button type="button" disabled={busy || !selectedBatches.length}
          onClick={() => setSelectedIds(new Set())}>{t("inbox.clearSelection")}</button>
        <button type="button" className="batch-confirm-handoff"
          disabled={busy || !confirmableBatches.length}
          onClick={() => void confirmSelectedBatches()}>
          {confirmableBatches.length
            ? t("batch.confirmSelected", { count: confirmableBatches.length })
            : t("batch.confirmHandoff")}
        </button>
        <button type="button" className="batch-delete-selected danger-action"
          disabled={busy || !selectedBatches.length}
          onClick={() => requestBatchDeletion(selectedBatches, true)}>{t("inbox.deleteSelected")}</button>
      </div>}
    {snapshot.batchApiVersion!==1?<p>{t("batch.updateRequired")}</p>:id&&!detail?<p>{t("common.loading")}</p>:!id?!list?<p>{t("common.loading")}</p>:!list.length?<div className="empty-state"><h2>{t("batch.empty")}</h2><p>{t("batch.emptyDescription")}</p></div>:<div className="batch-list" ref={listRegion} data-selecting={selecting}>{list.map(b=><article className="batch-row" key={b.id} data-selected={selecting && selectedIds.has(b.id)}>
      {selecting && <label className="batch-row-selection">
        <input type="checkbox" aria-label={t("batch.selectNamed", { title: batchTitle(b.title) || b.id })}
          checked={selectedIds.has(b.id)} disabled={busy} onChange={() => toggleBatchSelection(b.id)} />
      </label>}
      <button className="batch-row-open" data-batch-id={b.id} onClick={()=>openBatch(b.id)}><span className="batch-row-text"><strong>{batchTitle(b.title)||b.id}</strong><small><span className="batch-item-count">{t("inbox.count",{count:b.count})}</span>{" · "}<time dateTime={b.createdAt} title={new Date(b.createdAt).toLocaleString()}>{shortDate(b.createdAt)}</time></small></span><span className="batch-row-summary"><span className="batch-current-state">{status(b)}</span>{resultReturnEnabled&&receiptFiles?.some(file=>file.batchId===b.id)&&<small className="batch-receipt-badge">{t("receipt.newResults")}</small>}</span></button>
      <details className="batch-row-menu" name="batch-actions" onToggle={event=>{
        const menu=event.currentTarget;
        const actions=menu.querySelector<HTMLElement>(".batch-row-actions");
        if(menu.open&&actions){
          const {top,bottom}=menu.getBoundingClientRect();
          actions.classList.toggle("opens-up",bottom+actions.offsetHeight>window.innerHeight&&top>=actions.offsetHeight);
        }
      }} onKeyDown={event=>{
        if(event.key==="Escape"&&event.currentTarget.open){
          event.preventDefault();
          event.currentTarget.open=false;
          event.currentTarget.querySelector("summary")?.focus();
        }
      }}>
        <summary aria-label={t("batch.moreActions",{title:batchTitle(b.title)||b.id})}>⋯</summary>
        <div className="batch-row-actions">
          {confirmation(b)}
          <button type="button" className="batch-delete-action danger-action" disabled={busy} onClick={event=>{
            const menu=event.currentTarget.closest("details");
            if(menu){menu.open=false;menu.querySelector("summary")?.focus();}
            requestBatchDeletion([b], false);
          }}>{t("batch.delete")}</button>
        </div>
      </details>
    </article>)}</div>:detail&&<>
      {state!=="closed"?<section className="settings-panel batch-handoff" aria-label={t("batch.handoff")}>
        <div className="handoff-request"><div className="handoff-request-heading"><h2>{t("batch.requestHeading")}</h2>{!editRequest&&<button type="button" className="request-modify" aria-label={t("batch.editRequest")} disabled={busy||!available} onClick={()=>{setCopyFeedback(null);setRequestText(brief);setEditRequest(true);}}>{t("batch.modifyRequest")}</button>}</div>
          {available&&editRequest?<form onSubmit={e=>{e.preventDefault();void run("request");}}><label className="batch-field"><textarea aria-label={t("batch.briefLabel")} autoFocus rows={4} value={requestText} maxLength={1048576} disabled={busy} onChange={e=>setRequestText(e.target.value)}/></label><button type="button" disabled={busy} onClick={()=>setEditRequest(false)}>{t("inbox.cancel")}</button>{" "}<button className="primary" disabled={busy} type="submit">{t("common.save")}</button></form>:<p className={"preserve-lines request-preview"+(!brief.trim()?" request-preview-empty":"")}>{brief.trim()?brief:t("batch.noRequest")}</p>}
          {detail.batch.standingInstructions&&<details><summary>{t("batch.standing")}</summary><p className="preserve-lines">{detail.batch.standingInstructions}</p></details>}
        </div>
        <div className="handoff-delivery"><label className="setting-row">{t("batch.mode")}<select aria-label={t("batch.mode")} value={mode} disabled={busy} onChange={e=>{setMode(e.target.value as "chat"|"local");setCopyFeedback(null);}}><option value="chat">{t("batch.chatMode")}</option><option value="local">{t("batch.localMode")}</option></select></label>
          {(mode==="local"||!!info?.attachments)&&<p className="handoff-context-help">{t(mode==="local"?"batch.localHelp":"batch.chatHelp")}</p>}
          {info?.requestNeedsResend&&<p className="handoff-resend" role="status">{t("batch.requestResend")}</p>}
          <div className="handoff-actions">{mode==="chat"?<>{copyButton("markdown","primary-markdown",busy||editRequest||!deliverable||!info,true)}</>:copyButton("instruction","primary-instruction",busy||editRequest||!deliverable||!info,true)}{(state==="copied"||state==="handed_off")&&<div className="batch-delivery-confirm">{confirmation(detail.batch)}</div>}</div>
          {resultReturnEnabled&&state==="handed_off"&&!receiptFileAvailable&&<p className="batch-waiting-results" role="status">{t("batch.waitingResults")}</p>}
          <details className="batch-more-handoff"><summary>{t("batch.more")}</summary><div className="handoff-actions">{mode==="chat"?copyButton("instruction","more-instruction",busy||editRequest||!deliverable):<>{copyButton("markdown","more-markdown",busy||editRequest||!deliverable||!info)}</>}<button disabled={busy||editRequest||!deliverable} onClick={()=>void run("export")}>{t("batch.export")}</button><button disabled={busy||editRequest||!deliverable} onClick={()=>void run("folder")}>{t("batch.openFolder")}</button>{state==="sealed"&&confirmation(detail.batch)}</div>{info&&<><p>{t("batch.tokenEstimate",{count:info.tokens})}</p><details className="batch-pack-location" key={id}><summary>{t("batch.packLocation")}</summary><p className="batch-pack-path">{info.path}</p></details></>}</details>
          {info&&info.tokens>30000&&<p className="batch-warning">{t("batch.largePack")}</p>}
        </div>
      </section>:brief.trim()&&<section className="settings-panel batch-closed-brief"><h2>{t("batch.closedBrief")}</h2><p className="preserve-lines">{brief}</p></section>}
      {resultReturnEnabled&&<details className="batch-optional-receipt settings-section" ref={receiptSection} key={"receipt-"+detail.batch.id}><summary><span>{t("batch.optionalReceipt")}</span>{receiptFileAvailable&&<span className="receipt-file-badge">{t("receipt.newResults")}</span>}<svg className="settings-chevron" width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true"><path d="m7 4 6 6-6 6"/></svg></summary><ReceiptPanel key={detail.batch.id} files={receiptFiles?.filter(file=>file.batchId===detail.batch.id)} detail={detail} disabled={busy||editRequest||unsealing} onFileAvailable={setReceiptFileAvailable} onApplied={async()=>{setRevision(n=>n+1);await onChanged();}}/></details>}
      {resultReturnEnabled&&(state==="receipt_applied"||state==="closed")&&<CleanupPanel key={"cleanup-"+detail.batch.id} detail={detail} disabled={busy||editRequest||unsealing} onChanged={async()=>{setRevision(n=>n+1);await onChanged();}}/>}
      <details className="batch-frozen-items settings-section" key={"materials-"+detail.batch.id}><summary><span>{t("batch.items")}</span><span className="batch-section-count">{t("inbox.count",{count:detail.items.length})}</span><svg className="settings-chevron" width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true"><path d="m7 4 6 6-6 6"/></svg></summary>
        {state==="closed"&&<p className="batch-material-help">{t("batch.closedMaterialsHelp")}</p>}
        {detail.items.map(e=><details key={e.ref} className="batch-frozen-item"><summary>{sourceTitle(e.item.source)||e.item.contentText.slice(0,65)||t("capture.noSource")}</summary><div>{e.disposition?<p>{t("cleanup.dispositions."+e.disposition)}</p>:e.item.kind==="image"?<CaptureImage id={e.item.id}/>:e.item.kind==="file"?<p className="batch-pack-path">{e.item.filePath}</p>:<><h3>{t(e.item.kind==="note"?"capture.thought":"capture.collectedContent")}</h3><pre>{e.item.contentText}</pre></>}{e.item.note&&<blockquote className="batch-note"><strong>{t("capture.myNote")}</strong><p>{e.item.note}</p></blockquote>}<p>{sourceTitle(e.item.source)||t("capture.noSource")}</p>{e.item.source.url&&<a href={e.item.source.url} onClick={event=>{event.preventDefault();void invoke("open_capture_link",{id:e.item.id,originalImage:false}).catch(()=>setError(t("batch.handoffFailed")));}}>{e.item.source.url}</a>}</div></details>)}
      </details>
      <details className="batch-records" key={"records-"+detail.batch.id}><summary>{t("batch.records")}</summary><p className="batch-pack-path">{detail.batch.id}</p><p>{t("batch.createdAt")}{": "}{new Date(detail.batch.createdAt).toLocaleString()}</p>{detail.batch.copiedAt&&<p>{t("batch.lastCopied",{time:new Date(detail.batch.copiedAt).toLocaleString()})}</p>}
        <ol className="batch-progress" aria-label={t("batch.progress")}>{(["sealed","copied","handed_off"] as const).map((v,n)=><li key={v} className={n<=["sealed","copied","handed_off"].indexOf(stage(detail.batch))?"complete":""} aria-current={v===stage(detail.batch)?"step":undefined}>{t("batch.states."+v)}</li>)}</ol>
        {available&&<section className="batch-unseal"><h2>{t("batch.unseal")}</h2><p>{t("batch.unsealHelp")}</p>{unsealing?<div className="unseal-confirm" role="group" aria-label={t("batch.confirmUnseal")} onKeyDown={event=>{if(event.key==="Escape"){event.preventDefault();setUnsealing(false);}}}><p>{t(state==="handed_off"?"batch.unsealHandedOff":"batch.confirmUnseal")}</p><button ref={cancel} className="primary" disabled={busy} onClick={()=>setUnsealing(false)}>{t("inbox.cancel")}</button>{" "}<button className="danger-text" disabled={busy} onClick={()=>void run("unseal")}>{t("batch.confirmUnseal")}</button></div>:<button disabled={busy} onClick={()=>void run("unseal")}>{t("batch.unseal")}</button>}</section>}
      </details>
    </>}
    <dialog ref={deleteDialog} className="batch-delete-dialog" aria-labelledby="batch-delete-title" aria-describedby="batch-delete-help"
      onCancel={event=>{if(busy)event.preventDefault();}}
      onClose={()=>setDeleteTarget(undefined)}>
      {deleteTarget&&<>
        <h2 id="batch-delete-title">{deleteTarget.bulk
          ? t("batch.deleteSelectedTitle", { count: deleteTarget.batches.length })
          : t("batch.delete")}</h2>
        {!deleteTarget.bulk && <p className="batch-delete-name">
          {batchTitle(deleteTarget.batches[0].title) || deleteTarget.batches[0].id}
        </p>}
        <p id="batch-delete-help">{t(deleteTarget.bulk ? "batch.deleteSelectedHelp" : "batch.deleteHelp")}</p>
        {deleteError&&<p role="alert" className="danger-action">
          {t(deleteTarget.bulk ? "batch.deleteSelectedFailed" : "batch.deleteFailed")}
        </p>}
        <footer>
          <button type="button" ref={deleteCancel} disabled={busy} onClick={()=>deleteDialog.current?.close()}>{t("inbox.cancel")}</button>
          <button type="button" className="danger-action" disabled={busy || deleteError} onClick={()=>void deleteBatches()}>
            {t(deleteTarget.bulk ? "inbox.deleteSelected" : "batch.delete")}
          </button>
        </footer>
      </>}
    </dialog>
  </main>;
}
