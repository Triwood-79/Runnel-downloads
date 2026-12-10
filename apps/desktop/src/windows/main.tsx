import {useReceiptFiles} from "../lib/useReceiptFiles";
import SettingsSection from "../components/SettingsSection";
import BrandMark from "../components/BrandMark";
import Onboarding from "../components/Onboarding";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useAppStore } from "../lib/store";
import type { Settings } from "../lib/api";
import CaptureSettings from "../components/CaptureSettings";
import Inbox from "../components/Inbox";
import CurrentTopic from "../components/CurrentTopic";
import HotkeyList from "../components/HotkeyList";
import Batches from "../components/Batches";
import BatchSettings from "../components/BatchSettings";
import {invoke} from "@tauri-apps/api/core";
import {convertHtml,getImageSourceUrl} from "../lib/html";
const About=lazy(()=>import("../components/About"));
type Page = "inbox" | "batches" | "settings" | "recycle";
function Icon({ type = "inbox" }: { type?: string }) {
  const paths: Record<string, string> = {
    inbox: "M3 4h14v12H3z M3 10h4l2 3h2l2-3h4",
    recycle: "M4 5h12 M7 5V3h6v2 M5 5l1 13h8l1-13 M8 8v7 M12 8v7",
    batches: "M4 3h11v12H4z M7 6h11v12H7",
    settings: "M4 5h12 M4 10h12 M4 15h12 M7 3v4 M13 8v4 M9 13v4",
    hotkeys: "M2 5h16v10H2z M5 8h1 M8 8h1 M11 8h1 M14 8h1 M6 12h8",
  };
  return <svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d={paths[type] ?? paths.inbox}/></svg>;
}
export default function App() {
  const { t, i18n } = useTranslation();
  const { snapshot, refresh, save, error, busy } = useAppStore();
  const receiptFiles=useReceiptFiles(snapshot?.resultReturnEnabled===true&&(snapshot?.receiptMonitorVersion===1||snapshot?.receiptMonitorVersion===0));
  const receiptBatches=new Set(receiptFiles?.map(file=>file.batchId)).size;
  const [page, setPage] = useState<Page>("inbox");
  const [guideOpen,setGuideOpen]=useState(false);
  const [batchId,setBatchId]=useState<string>();
  const [topicRequested, setTopicRequested] = useState(false);
  const converting = useRef(new Set<string>());
  useEffect(()=>{for(const item of snapshot?.items||[]){if(!item.htmlPath||item.contentMd||item.contentEdited||converting.current.has(item.id))continue;converting.current.add(item.id);void invoke<string>("read_capture_html",{id:item.id}).then(html=>invoke("save_capture_markdown",{id:item.id,markdown:convertHtml(html,item.source.url),imageSourceUrl:getImageSourceUrl(html,item.source.url)})).catch(()=>converting.current.delete(item.id));}},[snapshot?.items]);
  useEffect(() => {
    void refresh();
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const add = async <T,>(event: string, callback: (payload: T) => void) => {
      const off = await listen<T>(event, ({ payload }) => callback(payload));
      if (disposed) off(); else unlisteners.push(off);
    };
    void add("preferences-changed", () => void refresh());
    void add("items-changed", () => void refresh());
    void getCurrentWebview().onDragDropEvent(event=>{if(event.payload.type==="drop"&&event.payload.paths.length)void invoke("attach_dropped_files",{paths:event.payload.paths}).catch(()=>useAppStore.setState({error:true}));}).then(off=>{if(disposed)off();else unlisteners.push(off);});
    void add("operation-failed", () => useAppStore.setState({ error: true }));
    void add<string>("focus-item",id=>{setPage("inbox");setTimeout(()=>document.getElementById("item-"+id)?.scrollIntoView({block:"center"}),50);});
    void add<string>("navigate", (next) => {
      if (next === "topic") { setPage("inbox"); setTopicRequested(true); }
      else if (["inbox", "batches", "settings", "recycle"].includes(next)) {if(next==="batches")setBatchId(undefined);setPage(next as Page);}
    });
    return () => { disposed = true; unlisteners.forEach(off => off()); };
  }, [refresh]);
  useEffect(() => {
    if (!snapshot) return;
    const language = snapshot.settings.language === "system" ? snapshot.systemLanguage : snapshot.settings.language;
    void i18n.changeLanguage(language);
  }, [snapshot?.settings.language, snapshot?.systemLanguage, i18n]);
  useEffect(() => { document.title = t("app.name"); document.documentElement.lang = i18n.language; }, [i18n.language, t]);
  useEffect(() => {
    const media = matchMedia("(prefers-color-scheme: dark)");
    const update = () => document.documentElement.dataset.theme = snapshot?.settings.theme === "system" ? (media.matches ? "dark" : "light") : snapshot?.settings.theme ?? "light";
    update(); media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [snapshot?.settings.theme]);
  if (!snapshot) return <div className="loading"><BrandMark/><p>{t("common.loading")}</p>{error && <button onClick={() => void refresh()}>{t("common.retry")}</button>}</div>;
  const settings = snapshot.settings;
  const change = (patch: Partial<Settings>) => save(patch);
  const navButton = (p: Page) => <button key={p} aria-current={page === p ? "page" : undefined} className={page === p ? "active" : ""} onClick={() => {if(p==="batches")setBatchId(undefined);setPage(p);}}><Icon type={p}/><span>{t("nav."+p)}</span>{p==="batches"&&receiptBatches>0&&<span className="nav-receipt-badge" aria-label={t("receipt.backgroundCount",{count:receiptBatches})}>{receiptBatches}</span>}{p !== "settings" && <span className="count">{p === "inbox" ? snapshot.inbox : p === "batches" ? snapshot.batches : snapshot.recycle}</span>}</button>;
  return <div className="app-shell">
    {(snapshot.onboardingVersion===0||guideOpen)&&<Onboarding onClose={()=>setGuideOpen(false)}/>}
    <aside className="sidebar">
      <div className="brand"><span className="brand-mark"><BrandMark/></span><strong>{t("app.name")}</strong></div>
      <div className={settings.paused ? "capture-pill paused" : "capture-pill"}><span><span className={settings.paused ? "status-dot paused" : "status-dot"}/><span role="status" aria-live="polite">{t(settings.paused ? "status.paused" : "status.ready")}</span></span><button disabled={busy} onClick={() => void change({paused: !settings.paused})}>{t(settings.paused ? "status.resume" : "status.pause")}</button></div>
      <nav aria-label={t("app.name")}>{(["inbox","batches","recycle"] as Page[]).map(navButton)}</nav>
      <div className="sidebar-bottom"><Shortcuts hotkeys={settings.hotkeys}/><nav aria-label={t("nav.settings")}>{navButton("settings")}</nav><p className="local-note"><span className="local-dot"/>{t("guide.local")}<span className="preview">{t("common.preview")}</span></p></div>
    </aside>
    <div className="workspace" onPaste={event=>{if(page!=="inbox")return;if((event.target as HTMLElement).closest("input,textarea,[contenteditable=true]"))return;event.preventDefault();void invoke("paste_capture").catch(()=>useAppStore.setState({error:true}));}}>
      {error && <div className="error" role="alert">{t("common.error")}</div>}
      <Inbox key={page === "recycle" ? "recycle" : "inbox"} snapshot={snapshot} active={page === "inbox" || page === "recycle"} recycle={page === "recycle"} captureActions={<><button onClick={()=>void invoke("begin_quick_note")}>{t("capture.thought")}</button>{" "}<button onClick={()=>void invoke("attach_capture_files")}>{t("capture.attach")}</button></>} onSealed={id=>{setBatchId(id);setPage("batches");void refresh();}} topicControl={<CurrentTopic value={settings.currentTopic} busy={busy} editRequested={topicRequested} onEditStarted={() => setTopicRequested(false)} onChanged={refresh}/>}/>

      {page === "batches" && <Batches snapshot={snapshot} initialId={batchId} onChanged={refresh} receiptFiles={receiptFiles}/>}
      {page === "settings" && <main className="page settings-page">
        <div className="page-heading"><h1>{t("nav.settings")}</h1></div>

        {page === "settings" && <div className="settings-panels">
          <SettingsSection title={t("settings.appearance")}><label className="setting-row"><span id="language-label">{t("settings.language")}</span><select id="language" aria-labelledby="language-label" value={settings.language} disabled={busy} onChange={e => void change({language:e.target.value as Settings["language"]})}><option value="system">{t("common.system")}</option><option value="zh-CN">简体中文</option><option value="en">English</option></select></label><label className="setting-row"><span id="theme-label">{t("settings.theme")}</span><select id="theme" aria-labelledby="theme-label" value={settings.theme} disabled={busy} onChange={e => void change({theme:e.target.value as Settings["theme"]})}><option value="system">{t("common.system")}</option><option value="light">{t("settings.light")}</option><option value="dark">{t("settings.dark")}</option></select></label></SettingsSection>
          <BatchSettings/><CaptureSettings/><SettingsSection title={t("settings.behavior")}><label className="setting-row"><span>{t("settings.autostart")}<small>{t("settings.autostartHelp")}</small></span><input type="checkbox" role="switch" checked={settings.autostart} disabled={busy} onChange={e => void change({autostart:e.target.checked})}/></label></SettingsSection>
          <Suspense fallback={<p>{t("common.loading")}</p>}><About onGuide={()=>setGuideOpen(true)}/></Suspense><SettingsSection title={t("settings.storage")}><p>{t("settings.storageHelp")}</p><dl><dt>{t("settings.dataDir")}</dt><dd>{snapshot.dataDir}</dd><dt>{t("settings.version")}</dt><dd>{snapshot.version}</dd></dl></SettingsSection>
        </div>}
      </main>}
    </div>
  </div>;
}
function Shortcuts({ hotkeys }: { hotkeys: Settings["hotkeys"] }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const pointer = (event: MouseEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", pointer); document.addEventListener("keydown", key);
    return () => { document.removeEventListener("mousedown", pointer); document.removeEventListener("keydown", key); };
  }, [open]);
  return <div className="shortcuts" ref={root}>
    <button type="button" className={open ? "active" : ""} aria-expanded={open} aria-controls="shortcut-popover" onClick={() => setOpen(value => !value)}><Icon type="hotkeys"/><span>{t("guide.hotkeys")}</span></button>
    {open && <div className="shortcut-popover" id="shortcut-popover" role="region" aria-label={t("guide.hotkeys")}><h3>{t("guide.hotkeysHint")}</h3><HotkeyList hotkeys={hotkeys}/></div>}
  </div>;
}
