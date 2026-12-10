import {useEffect,useRef,useState} from "react";
import {useTranslation} from "react-i18next";
import {invoke} from "@tauri-apps/api/core";
import {useAppStore} from "../lib/store";
import type {AppSnapshot,Hotkeys} from "../lib/api";
import HotkeyRecorder from "./HotkeyRecorder";
import BrandMark from "./BrandMark";
import HandoffDirectories from "./HandoffDirectories";
export default function Onboarding({onClose}:{onClose:()=>void}) {
  const {t}=useTranslation(); const {snapshot,save,busy,refresh}=useAppStore();
  const dialog=useRef<HTMLDialogElement>(null); const heading=useRef<HTMLHeadingElement>(null);
  const [step,setStep]=useState(0),[working,setWorking]=useState(false);
  const [error,setError]=useState<"guide"|"directory"|null>(null);
  const [keys,setKeys]=useState<Hotkeys>(snapshot!.settings.hotkeys);
  const [mode,setMode]=useState(snapshot!.settings.handoffMode);
  useEffect(()=>{dialog.current?.showModal();return()=>dialog.current?.close();},[]);
  useEffect(()=>{heading.current?.focus();},[step]);
  if(!snapshot)return null;
  const pendingKeys=JSON.stringify(keys)!==JSON.stringify(snapshot.settings.hotkeys);
  async function pickDirectory(forLibrary: boolean) {
    if(working||busy)return;
    setWorking(true);
    setError(null);
    try {
      const chosen=await invoke<string|null>("choose_pack_export_directory",{forLibrary});
      if(chosen!==null)await refresh();
    } catch {
      setError("directory");
    } finally {
      setWorking(false);
    }
  }
  async function next(){
    if(working||busy||pendingKeys)return;setWorking(true);setError(null);
    try{
      if(step===1&&!await save({handoffMode:mode})){setError("guide");return;}
      if(step<2){setStep(step+1);return;}
      const result=await invoke<AppSnapshot>("complete_onboarding");
      useAppStore.setState({snapshot:result,error:false});onClose();
    }catch{setError("guide");}finally{setWorking(false);}
  }
  return <dialog ref={dialog} className={step===1?"onboarding onboarding-handoff settings-page":"onboarding settings-page"} aria-labelledby="guide-title" onCancel={e=>{e.preventDefault();if(snapshot.onboardingVersion!==0&&!working&&!busy&&!pendingKeys)onClose();}}>
    <header><BrandMark/><span className="eyebrow">{t("onboarding.welcome")}</span><ol className="onboarding-steps">{["keys","handoff","privacy"].map((key,n)=><li key={key} aria-current={step===n?"step":undefined}>{n+1}. {t("onboarding."+key)}</li>)}</ol><h1 id="guide-title" ref={heading} tabIndex={-1}>{t("onboarding.title"+step)}</h1><p>{t("onboarding.intro"+step)}</p></header>
    <div className="onboarding-body">
      {step===0&&<><p>{t("capture.recordHint")}</p>{(Object.keys(keys) as (keyof Hotkeys)[]).map(key=><HotkeyRecorder key={key} label={t("capture.action."+key)} value={keys[key]} savedValue={snapshot.settings.hotkeys[key]} disabled={busy||working} onChange={value=>setKeys(v=>({...v,[key]:value}))} onSave={()=>save({hotkeys:{...snapshot.settings.hotkeys,[key]:keys[key]}})}/>)}{pendingKeys&&<p role="status">{t("onboarding.saveKeys")}</p>}{snapshot.hotkeyConflicts.length>0&&<p role="alert">{t("capture.conflicts",{keys:snapshot.hotkeyConflicts.join(", ")})}</p>}</>}
      {step===1&&<>
        <fieldset className="onboarding-modes">
          <legend>{t("batch.defaultMode")}</legend>
          {(["chat","local"] as const).map(value=><label key={value} className={mode===value?"selected":""}>
            <input type="radio" name="guide-mode" value={value} checked={mode===value}
              disabled={busy||working} onChange={()=>{setMode(value);setError(null);}}/>
            <span><strong>{t(value==="chat"?"batch.chatMode":"batch.localMode")}</strong>
              <small>{t("onboarding.mode"+value)}</small></span>
          </label>)}
        </fieldset>
        {mode==="local"&&snapshot.batchApiVersion===1&&<section className="onboarding-folders" aria-labelledby="guide-folders-title">
          <h2 id="guide-folders-title">{t("onboarding.folders")}</h2>
          <p>{t("onboarding.folderHint")}</p>
          <HandoffDirectories snapshot={snapshot} disabled={busy||working} onPick={forLibrary=>void pickDirectory(forLibrary)}/>
          {error==="directory"&&<p role="alert" className="detail-error">{t("onboarding.folderError")}</p>}
        </section>}
      </>}
      {step===2&&<div className="onboarding-privacy"><p>{t("onboarding.noSend")}</p><small>{t("onboarding.protectedClipboard")}</small></div>}
      {error==="guide"&&<p role="alert" className="detail-error">{t("common.error")}</p>}
    </div><footer><button disabled={step===0||busy||working||pendingKeys} onClick={()=>setStep(step-1)}>{t("onboarding.back")}</button><span>{t("onboarding.progress",{current:step+1,total:3})}</span><button className="primary" disabled={busy||working||pendingKeys} onClick={()=>void next()}>{t(step===2?"onboarding.finish":"onboarding.next")}</button></footer>
  </dialog>;
}
