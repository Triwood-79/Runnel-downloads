import {useEffect,useLayoutEffect,useRef,useState} from "react";
import {listen} from "@tauri-apps/api/event";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import {getSnapshot} from "../lib/api";
type Notice={generation?:number;key:string;itemId?:string;topic:string};
export default function Toast(){
  const {t,i18n}=useTranslation();const [notice,setNotice]=useState<Notice>();const [sequence,setSequence]=useState(0);const panel=useRef<HTMLDivElement>(null);
  useLayoutEffect(()=>{const node=panel.current;if(!node)return;
    const fit=()=>{void invoke("fit_capture_notice",{height:Math.ceil(node.getBoundingClientRect().height)}).catch(()=>{});};
    const observer=new ResizeObserver(fit);observer.observe(node);fit();return()=>observer.disconnect();
  },[]);
  useEffect(()=>{let disposed=false;let off:(()=>void)|undefined;
    const accept=(payload:Notice)=>{if(disposed)return;setNotice(previous=>previous&&previous.generation!==undefined&&payload.generation!==undefined&&previous.generation>payload.generation?previous:payload);setSequence(n=>n+1);void getSnapshot().then(s=>{if(disposed)return;void i18n.changeLanguage(s.settings.language==="system"?s.systemLanguage:s.settings.language);document.documentElement.dataset.theme=s.settings.theme==="system"?(matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"):s.settings.theme;}).catch(()=>{});};
    void listen<Notice>("capture-notice",({payload})=>accept(payload)).then(value=>{if(disposed)value();else{off=value;void invoke<Notice|null>("get_capture_notice").then(payload=>{if(payload)accept(payload)}).catch(()=>{});}});
    return()=>{disposed=true;off?.();};
  },[i18n]);
  const success=(notice?.key||"saved")==="saved";
  return <div ref={panel} className={success?"capture-notice-frame capture-notice-success-frame":"capture-notice-frame"}>
    <div key={sequence} className={"capture-toast"+(success?" capture-toast-success":"")+(notice?.itemId?" capture-toast-clickable":"")+(notice?.key==="no_selection"?" capture-toast-persistent":"")} role="status" onClick={()=>{if(notice?.itemId)void invoke("show_capture",{id:notice.itemId})}}>
      {notice?.key==="no_selection"&&<button className="capture-toast-close" aria-label={t("capture.notice.close")} onClick={e=>{e.stopPropagation();void invoke("dismiss_capture_notice",{generation:notice.generation}).catch(()=>{})}}>×</button>}
      {success?<><span className="capture-toast-check" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><path d="m6 12 4 4 8-8"/></svg></span><span className="capture-toast-copy"><strong>{t("capture.notice.saved")}</strong><small>{notice?.topic?t("capture.notice.savedTopic",{topic:notice.topic}):t("capture.notice.savedDetail")}</small></span></>:<><strong>{t("capture.notice."+(notice?.key||"saved"))}</strong>{notice?.topic&&<small>{notice.topic}</small>}{notice?.key==="no_selection"&&<button onClick={e=>{e.stopPropagation();void invoke("begin_quick_note")}}>{t("capture.thought")}</button>}</>}
    </div>
  </div>;
}
