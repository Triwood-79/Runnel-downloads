import SettingsSection from "./SettingsSection";
import HandoffDirectories from "./HandoffDirectories";
import {useEffect,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import {useAppStore} from "../lib/store";
import {templateName,templateBody,type RequestTemplate} from "../lib/api";
export default function BatchSettings(){
  const {t,i18n}=useTranslation();const {snapshot,save,busy,refresh}=useAppStore();const [standing,setStanding]=useState(snapshot?.settings.standingInstructions||"");const [templates,setTemplates]=useState<RequestTemplate[]>([]);const [id,setId]=useState("");const [name,setName]=useState("");const [body,setBody]=useState("");const [error,setError]=useState(false);const [working,setWorking]=useState(false);const [remove,setRemove]=useState(false);const [saved,setSaved]=useState(false);const zh=i18n.language.startsWith("zh");
  const reload=()=>invoke<RequestTemplate[]>("list_templates").then(setTemplates);
  useEffect(()=>{void reload().catch(()=>setError(true));},[]);
  if(!snapshot||snapshot.batchApiVersion!==1)return null;

  const pickDirectory = async (forLibrary: boolean) => {
    setWorking(true);
    setError(false);
    try {
      await invoke("choose_pack_export_directory", {forLibrary});
      await refresh();
    } catch {
      setError(true);
    } finally {
      setWorking(false);
    }
  };
  const choose=(id:string)=>{setId(id);setRemove(false);setSaved(false);const v=templates.find(v=>v.id===id);setName(v?templateName(v,zh):"");setBody(v?templateBody(v,zh):"");};
  const persist=async(deleting=false)=>{if(working)return;setWorking(true);setError(false);setSaved(false);try{if(deleting)await invoke("delete_batch_template",{id});else await invoke("save_batch_template",{id:id||null,name,body});await reload();choose("");setSaved(true);}catch{setError(true);}finally{setWorking(false);}};
  return <SettingsSection title={t("batch.settings")} className="batch-settings"><label className="setting-row">{t("batch.defaultMode")}<select value={snapshot.settings.handoffMode||"chat"} disabled={busy} onChange={e=>void save({handoffMode:e.target.value as "chat"|"local"})}><option value="chat">{t("batch.chatMode")}</option><option value="local">{t("batch.localMode")}</option></select></label><label className="setting-row">{t("batch.packLanguage")}<select value={snapshot.settings.packLanguage||"system"} disabled={busy} onChange={e=>void save({packLanguage:e.target.value as "system"|"en"|"zh-CN"})}><option value="system">{t("batch.followUi")}</option><option value="en">English</option><option value="zh-CN">简体中文</option></select></label>
    <div className="batch-standing-setting">
      <label className="batch-field">
        {t("batch.standing")}
        <textarea aria-label={t("batch.standing")} rows={4} value={standing} maxLength={1048576}
          disabled={busy} onChange={e=>setStanding(e.target.value)}/>
      </label>
      <p>{t("batch.standingHelp")}</p>
      <button disabled={busy||standing===(snapshot.settings.standingInstructions||"")}
        onClick={()=>void save({standingInstructions:standing})}>{t("common.save")}</button>
    </div>

    <HandoffDirectories snapshot={snapshot} disabled={busy||working} onPick={forLibrary=>void pickDirectory(forLibrary)}/>
    <hr/><h3>{t("batch.manageTemplates")}</h3><label className="batch-field">{t("batch.template")}<select aria-label={t("batch.template")} value={id} disabled={working} onChange={e=>choose(e.target.value)}><option value="">{t("batch.newTemplate")}</option>{templates.map(v=><option key={v.id} value={v.id}>{templateName(v,zh)}</option>)}</select></label><label className="batch-field">{t("batch.templateName")}<input aria-label={t("batch.templateName")} value={name} maxLength={120} disabled={working} onChange={e=>setName(e.target.value)}/></label><label className="batch-field">{t("batch.request")}<textarea aria-label={t("batch.request")} rows={4} value={body} maxLength={1048576} disabled={working} onChange={e=>setBody(e.target.value)}/></label><div className="handoff-actions"><button disabled={working||!name.trim()} onClick={()=>void persist()}>{t("common.save")}</button>{id&&(remove?<><button className="primary" disabled={working} onClick={()=>setRemove(false)}>{t("inbox.cancel")}</button><button className="danger-text" disabled={working} onClick={()=>void persist(true)}>{t("batch.confirmRemoveTemplate")}</button></>:<button disabled={working} onClick={()=>setRemove(true)}>{t("batch.removeTemplate")}</button>)}</div>{saved&&<p role="status">{t("common.saved")}</p>}{error&&<p role="alert" className="detail-error">{t("batch.templateFailed")}</p>}</SettingsSection>;
}
