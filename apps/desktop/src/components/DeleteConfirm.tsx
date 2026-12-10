import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
export default function DeleteConfirm({onConfirm,disabled=false,label}:{onConfirm:()=>Promise<void>;disabled?:boolean;label?:string}) {
  const {t}=useTranslation();const [armed,setArmed]=useState(false);const [busy,setBusy]=useState(false);const [failed,setFailed]=useState(false);const cancelButton=useRef<HTMLButtonElement>(null);const initial=useRef<HTMLButtonElement>(null);
  useEffect(()=>{if(armed)cancelButton.current?.focus();},[armed]);
  const cancel=()=>{if(!busy){setArmed(false);setFailed(false);requestAnimationFrame(()=>initial.current?.focus());}};
  const confirm=async()=>{if(busy)return;setBusy(true);setFailed(false);try{await onConfirm();setArmed(false);}catch{setFailed(true);}finally{setBusy(false);}};
  return <span className="delete-confirm" onClick={e=>e.stopPropagation()} onKeyDown={e=>{if(e.key==="Escape"&&armed){e.preventDefault();e.stopPropagation();cancel();}}}>
    {armed?<><span className="delete-question">{t("inbox.confirmTrash")}</span><button type="button" className="confirm-trash" aria-label={t("inbox.confirmTrashAction")} title={t("inbox.confirmTrashAction")} disabled={busy||disabled} onClick={()=>void confirm()}>✓</button><button ref={cancelButton} className="cancel-trash" type="button" aria-label={t("inbox.cancelTrash")} title={t("inbox.cancelTrash")} disabled={busy} onClick={cancel}>×</button></>:<button ref={initial} type="button" className="danger-action" disabled={disabled} onClick={()=>setArmed(true)}>{label||t("inbox.delete")}</button>}
    {failed&&<span role="alert">{t("inbox.deleteFailed")}</span>}
  </span>;
}
