import {sourceTitle} from "../lib/sourceTitle";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import CaptureTopic, { type CaptureTopicChoice } from "../components/CaptureTopic";
import { getSnapshot, type Source } from "../lib/api";
type Review = {id:number;kind:string;preview:string;image?:string;source:Source;topic:string;mode:"choice"|"confirm"|"note";count:number;adjusting?:boolean};
export default function ReviewWindow(){
  const {t,i18n}=useTranslation();
  const [review,setReview]=useState<Review>();const [text,setText]=useState("");
  const [topic,setTopic]=useState<CaptureTopicChoice>();
  const [busy,setBusy]=useState(false);const [error,setError]=useState("");
  const current=useRef<number|undefined>(undefined);const closed=useRef(0);const input=useRef<HTMLTextAreaElement>(null);const panel=useRef<HTMLElement>(null);
  useEffect(()=>{
    document.documentElement.classList.add("review-document");
    let disposed=false;const offs:(()=>void)[]=[];
    const accept=(next:Review|null)=>{if(disposed||!next||next.id<=closed.current)return;
      if(current.current!==next.id){current.current=next.id;setText("");setTopic(undefined);setError("");}
      setReview(next);
    };
    const preferences=async()=>{try{const s=await getSnapshot();if(disposed)return;
      await i18n.changeLanguage(s.settings.language==="system"?s.systemLanguage:s.settings.language);
      document.documentElement.dataset.theme=s.settings.theme==="system"?(matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"):s.settings.theme;
    }catch{}};
    void listen<Review>("review-opened",event=>accept(event.payload)).then(off=>disposed?off():offs.push(off));
    void listen<number>("review-closed",event=>{closed.current=Math.max(closed.current,event.payload);if(current.current===event.payload){current.current=undefined;setReview(undefined);setError("");}}).then(off=>disposed?off():offs.push(off));
    void listen<number>("review-adjusting",event=>{if(current.current===event.payload)setReview(previous=>previous?.id===event.payload?{...previous,adjusting:true}:previous)}).then(off=>disposed?off():offs.push(off));
    void listen("preferences-changed",()=>void preferences()).then(off=>disposed?off():offs.push(off));
    void invoke<Review|null>("get_review").then(accept).catch(()=>setError("review.failed"));void preferences();
    return()=>{disposed=true;offs.forEach(off=>off());};
  },[i18n]);
  useEffect(()=>{if(review?.mode==="note"&&!review.adjusting)setTimeout(()=>input.current?.focus(),0)},[review?.id,review?.mode,review?.adjusting]);
  useEffect(()=>{
    if(!review||!panel.current)return;
    let frame=0;const id=review.id;
    const fit=()=>{cancelAnimationFrame(frame);frame=requestAnimationFrame(()=>{
      if(panel.current)void invoke("fit_review",{id,height:Math.ceil(panel.current.getBoundingClientRect().height)}).catch(()=>{});
    });};
    const observer=new ResizeObserver(fit);observer.observe(panel.current);fit();
    return()=>{observer.disconnect();cancelAnimationFrame(frame);};
  },[review?.id]);
  const choose=async(mode:Review["mode"])=>{if(!review||busy||review.adjusting)return;setBusy(true);setError("");try{await invoke("choose_review",{id:review.id,mode})}catch{setError("review.failed")}finally{setBusy(false)}};
  const cancel=async()=>{if(!review||busy||review.adjusting)return;try{await invoke("cancel_review",{id:review.id})}catch{setError("review.failed")}};
  const topicIncomplete = topic?.creating && !topic.name.trim();
  const confirm=async()=>{
    if(!review||busy||review.adjusting||review.mode==="choice"||topicIncomplete)return;
    setBusy(true);setError("");
    try{await invoke("confirm_review",{id:review.id,note:text,captureTopic:topic?.name.trim(),createCaptureTopic:topic?.creating})}
    catch(cause){setError(cause==="topic_unavailable"?"topics.unavailable":"review.failed")}finally{setBusy(false)}
  };
  if(!review)return null;
  return <main ref={panel} className={"capture-review "+review.mode} aria-label={t("review.title")} onKeyDown={e=>{
    if((e.nativeEvent as KeyboardEvent).isComposing||busy||review.adjusting)return;
    if(e.key==="Escape"){e.preventDefault();void(review.mode==="note"?choose("choice"):cancel());}
    if(e.key==="Enter"&&!e.shiftKey&&review.mode!=="choice"&&
      !(e.target as HTMLElement).closest("button,input,select,summary")){
      e.preventDefault();void confirm();
    }
  }}>
    {review.mode==="choice"?<>
      <div className="review-choices"><button disabled={busy||review.adjusting} onClick={()=>void choose("confirm")}>{t("review.collect")}</button><button disabled={busy||review.adjusting} onClick={()=>void choose("note")}>{t("review.annotate")}</button><button className="review-close" disabled={busy||review.adjusting} aria-label={t("review.cancel")} onClick={()=>void cancel()}>×</button></div>
      <small>{text?t("review.noteRetained"):t("review.chooseHelp")}</small>
    </>:<>
      <header><strong>{t(review.mode==="note"?"review.annotate":"review.confirmTitle")}</strong><button className="review-close" disabled={busy||review.adjusting} aria-label={t("review.cancel")} onClick={()=>void cancel()}>×</button></header>
      <p className="review-source">{t("review.source",{title:sourceTitle(review.source)||review.source.app||t("capture.noSource")})}</p>
      {review.image?<img className="review-image" src={review.image} alt={t("review.imagePreview")}/>:<blockquote className="review-excerpt">{review.preview||t("review.filePreview",{count:review.count})}</blockquote>}
      {review.mode==="note"&&<textarea ref={input} rows={4} maxLength={200000} disabled={busy||review.adjusting} aria-label={t("capture.noteInput")} placeholder={t("capture.notePlaceholder")} value={text} onChange={e=>setText(e.target.value)}/>}
      <CaptureTopic key={review.id} suggested={review.topic} choice={topic} onChange={setTopic} disabled={busy||!!review.adjusting} />
      <footer><button disabled={busy||review.adjusting} onClick={()=>void choose(review.mode==="note"?"choice":"note")}>{t(review.mode==="note"?"review.back":"review.addNote")}</button><button className="confirm-capture" disabled={busy||review.adjusting||topicIncomplete} onClick={()=>void confirm()}><span aria-hidden>✓</span> {t("review.confirm")}</button></footer>
      <small>{t(review.mode==="note"?"review.noteKeys":"review.confirmHelp")}</small>
    </>}
    {error&&<p className="review-error" role="alert">{t(error)}</p>}
  </main>;
}
