import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
export default function CaptureImage({id}:{id:string}) {
  const {t}=useTranslation();
  const [preview,setPreview]=useState<string>();const [large,setLarge]=useState<string>();
  const [failed,setFailed]=useState(false);const [largeFailed,setLargeFailed]=useState(false);
  const [attempt,setAttempt]=useState(0);const dialog=useRef<HTMLDialogElement>(null);
  useEffect(()=>{let active=true;setPreview(undefined);setLarge(undefined);setFailed(false);
    void invoke<string>("read_capture_image",{id,expanded:false}).then(src=>{if(active)setPreview(src)}).catch(()=>{if(active)setFailed(true)});
    return()=>{active=false};
  },[id,attempt]);
  const expand=()=>{dialog.current?.showModal();setLargeFailed(false);if(!large)void invoke<string>("read_capture_image",{id,expanded:true}).then(setLarge).catch(()=>setLargeFailed(true));};
  return <div className="capture-image">
    {preview?<button className="capture-image-open" aria-label={t("capture.openImage")} onClick={expand}><img src={preview} alt={t("capture.imagePreview")} onError={()=>{setPreview(undefined);setFailed(true)}}/><span>{t("capture.openImage")}</span></button>:<p className="capture-image-state">{t(failed?"capture.imageUnavailable":"capture.imageLoading")}{failed&&<button onClick={()=>setAttempt(a=>a+1)}>{t("common.retry")}</button>}</p>}
    <dialog ref={dialog} className="capture-image-dialog" aria-label={t("capture.imagePreview")} onClick={event=>{if(event.target===event.currentTarget)dialog.current?.close()}}>
      <header><strong>{t("capture.imagePreview")}</strong><button autoFocus aria-label={t("capture.closeImage")} onClick={()=>dialog.current?.close()}>×</button></header>
      {largeFailed?<p role="alert">{t("capture.imageUnavailable")}</p>:<>{!large&&<p role="status">{t("capture.imageLoading")}</p>}<img src={large||preview} alt={t("capture.imagePreview")}/></>}
    </dialog>
  </div>;
}
