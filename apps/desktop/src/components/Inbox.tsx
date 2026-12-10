import BrandMark from "./BrandMark";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppSnapshot, CaptureItem, InboxPage } from "../lib/api";
import CaptureList from "./CaptureList";
import DeleteConfirm from "./DeleteConfirm";
import ItemDetail from "./ItemDetail";
import HotkeyList from "./HotkeyList";
import SealDialog from "./SealDialog";
export default function Inbox({snapshot,active,recycle=false,topicControl,captureActions,onSealed}:{snapshot:AppSnapshot;active:boolean;recycle?:boolean;topicControl?:ReactNode;captureActions?:ReactNode;onSealed?:(id:string)=>void}) {
  const {t,i18n}=useTranslation();const [keyword,setKeyword]=useState("");const [topic,setTopic]=useState<string|null>(null);const [offset,setOffset]=useState(0);const [data,setData]=useState<InboxPage>();const [selected,setSelected]=useState<Set<string>>(new Set());const [editor,setEditor]=useState<CaptureItem>();const [error,setError]=useState("");const [busy,setBusy]=useState(false);const [revision,setRevision]=useState(0);const request=useRef(0);const mutation=useRef(false);
  const [sealing,setSealing]=useState(false);
  const refresh=()=>setRevision(n=>n+1);
  useEffect(()=>{const serial=++request.current;setBusy(true);void invoke<InboxPage>(recycle?"query_recycle_bin":"query_inbox",recycle?{keyword,offset}:{keyword,topic,offset}).then(result=>{if(serial!==request.current)return;if(result.total>0&&offset>=result.total){setOffset(Math.floor((result.total-1)/50)*50);return;}setData(result);}).catch(()=>{if(serial===request.current)setError(t("inbox.loadFailed"));}).finally(()=>{if(serial===request.current)setBusy(false);});},[snapshot,keyword,topic,offset,revision,t,recycle]);
  const remove=async(ids:string[])=>{if(!ids.length||mutation.current)throw new Error("busy");mutation.current=true;setError("");try{await invoke("move_to_recycle_bin",{ids});setSelected(value=>new Set([...value].filter(id=>!ids.includes(id))));if(editor&&ids.includes(editor.id))setEditor(undefined);refresh();}catch(e){setError(t("inbox.deleteFailed"));throw e;}finally{mutation.current=false;}};
  const restore=async(id:string)=>{setError("");try{await invoke("restore_from_recycle_bin",{ids:[id]});refresh();}catch(e){setError(t("inbox.restoreFailed"));throw e;}};
  const toggle=(id:string)=>setSelected(value=>{const next=new Set(value);if(next.has(id))next.delete(id);else next.add(id);return next;});
  const all=async()=>{if(busy)return;try{const ids=await invoke<string[]>("matching_inbox_ids",{keyword,topic});setSelected(value=>{const next=new Set(value);const remove=ids.every(id=>next.has(id));ids.forEach(id=>remove?next.delete(id):next.add(id));return next;});}catch{setError(t("inbox.loadFailed"));}};
  const open=async(item:CaptureItem)=>{try{setEditor(await invoke<CaptureItem>("get_inbox_item",{id:item.id}));}catch{setError(t("inbox.loadFailed"));refresh();}};
  useEffect(() => {
    if (topic === null || recycle) return;
    let active = true;
    let off: (() => void) | undefined;
    void listen<{ previous: string; next: string | null }>("capture-topic-replaced", ({ payload }) => {
      if (active && topic === payload.previous) {
        setTopic(payload.next);
        setOffset(0);
      }
    }).then(unlisten => { if (active) off = unlisten; else unlisten(); });
    return () => { active = false; off?.(); };
  }, [topic, recycle]);
  const emptyInbox=!!data&&data.total===0&&!recycle&&!keyword&&topic===null;
  const topics=data?.topics||[];const topicOptions=topic!==null&&!topics.includes(topic)?[topic,...topics]:topics;
  const groups=new Map<string,CaptureItem[]>();for(const item of data?.items||[]){const date=new Date(item.capturedAt);const key=Number.isNaN(date.getTime())?"unknown":date.toLocaleDateString("en-CA");const group=groups.get(key)||[];group.push(item);groups.set(key,group);}
  const dateLabel=(key:string,items:CaptureItem[])=>{if(key==="unknown")return t("inbox.unknownDate");const today=new Date();if(key===today.toLocaleDateString("en-CA"))return t("inbox.today");today.setDate(today.getDate()-1);if(key===today.toLocaleDateString("en-CA"))return t("inbox.yesterday");return new Intl.DateTimeFormat(i18n.language,{dateStyle:"medium"}).format(new Date(items[0].capturedAt));};
  return <>
    {active&&<section className={"inbox-browser"+(emptyInbox?" inbox-browser-empty":"")} aria-busy={busy}>
      <div className="inbox-toolbar">
        <label className="toolbar-search"><svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden><circle cx="9" cy="9" r="5.5"/><path d="M13 13l4 4"/></svg><input type="search" aria-label={t("inbox.search")} placeholder={t("inbox.searchPlaceholder")} value={keyword} onChange={e=>{setKeyword(e.target.value);setOffset(0);}}/></label>
        {!recycle&&<select aria-label={t("inbox.filterTopic")} value={topic===null?"__all__":JSON.stringify(topic)} onChange={e=>{setTopic(e.target.value==="__all__"?null:JSON.parse(e.target.value));setOffset(0);}}><option value="__all__">{t("inbox.allTopics")}</option>{topicOptions.map(value=><option key={value} value={JSON.stringify(value)}>{value||t("common.none")}</option>)}</select>}
        {!recycle&&topicControl}
        {!recycle&&<button className="primary seal" disabled={snapshot.batchApiVersion!==1||selected.size===0||busy} onClick={()=>setSealing(true)} aria-label={t("inbox.batchCount",{count:selected.size})}>{t("inbox.batch")}<span className="seal-count" aria-hidden="true">{selected.size}</span></button>}
      </div>
      <div className="inbox-body">

      {(recycle||!!data?.total)&&<div className="selection-bar">{!recycle&&<button onClick={()=>void all()} disabled={busy||!data?.total}>{t("inbox.selectAll")}</button>}<span><strong>{t("inbox.count",{count:data?.total||0})}</strong>{!recycle&&<> · {t("inbox.selectedCount",{count:selected.size})}</>}</span>{!recycle&&selected.size>0&&<><button onClick={()=>setSelected(new Set())}>{t("inbox.clearSelection")}</button><DeleteConfirm key={[...selected].join(",")} onConfirm={()=>remove([...selected])} disabled={busy} label={t("inbox.deleteSelected")}/></>}</div>}
      {error&&<p className="detail-error" role="alert">{error}<button onClick={()=>{setError("");refresh();}}>{t("common.retry")}</button></p>}
      {!data?<p>{t("common.loading")}</p>:emptyInbox?<div className="empty-state inbox-empty"><div className="inbox-empty-content"><span className="big-icon"><BrandMark/></span><h2>{t("inbox.title")}</h2><div className="empty-hotkeys"><HotkeyList hotkeys={snapshot.settings.hotkeys}/></div><div className="inbox-empty-actions">{captureActions}</div></div></div>:data.total===0?<div className={recycle?"empty-state recycle-empty":"empty-state"}><h2>{t(keyword||(!recycle&&topic!==null)?"inbox.noMatches":recycle?"inbox.recycleEmpty":"inbox.empty")}</h2>{!recycle&&<p>{t(keyword||topic!==null?"inbox.noMatchesHelp":"inbox.emptyDescription")}</p>}</div>:<div className="inbox-day-groups">{[...groups].map(([day,items])=><section key={day}><h2 className="inbox-day">{dateLabel(day,items)}</h2><CaptureList items={items} selected={selected} onToggle={recycle?undefined:toggle} onOpen={recycle?undefined:item=>void open(item)} onDelete={recycle?undefined:id=>remove([id])} onRestore={recycle?restore:undefined}/></section>)}</div>}
      {data&&data.total>50&&<nav className="inbox-pagination" aria-label={t("inbox.pagination")}><button onClick={()=>setOffset(n=>Math.max(0,n-50))} disabled={busy||offset===0}>{t("inbox.previous")}</button><span>{t("inbox.pageRange",{start:offset+1,end:Math.min(offset+50,data.total),total:data.total})}</span><button onClick={()=>setOffset(n=>n+50)} disabled={busy||offset+50>=data.total}>{t("inbox.next")}</button></nav>}
      </div>
      {!recycle&&!emptyInbox&&<div className="inbox-capture-actions" role="group" aria-label={t("inbox.captureActions")}>{captureActions}</div>}
    </section>}
    {sealing&&active&&<SealDialog ids={[...selected]} snapshot={snapshot} onClose={()=>setSealing(false)} onSealed={id=>{setSealing(false);setSelected(new Set());refresh();onSealed?.(id);}}/>}
    {editor&&active&&<ItemDetail key={editor.id} item={editor} choices={snapshot.items} onClose={()=>setEditor(undefined)} onSaved={()=>{setEditor(undefined);refresh();}} onDelete={id=>remove([id])}/>}
  </>;
}
