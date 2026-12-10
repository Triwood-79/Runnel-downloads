import {useEffect,useId,useLayoutEffect,useRef,useState} from "react";
import {useTranslation} from "react-i18next";
import MarkdownPreview from "./MarkdownPreview";

export default function CaptureText({source,markdown}:{source:string;markdown:boolean}) {
  const {t}=useTranslation();const body=useRef<HTMLDivElement>(null);const contentId=useId();
  const [expanded,setExpanded]=useState(false),[clipped,setClipped]=useState(false);
  useEffect(()=>{setExpanded(false);},[source,markdown]);
  useLayoutEffect(()=>{
    const content=body.current;if(!content||expanded)return;
    const measure=()=>setClipped([...content.children].some(child=>{
      const element=child as HTMLElement;
      return element.scrollHeight>element.clientHeight+1||element.dataset.previewTruncated==="true";
    }));
    measure();const observer=new ResizeObserver(measure);observer.observe(content);
    for(const child of content.children)observer.observe(child);
    let active=true;void document.fonts.ready.then(()=>{if(active)measure();});
    return()=>{active=false;observer.disconnect();};
  },[source,markdown,expanded]);
  return <section className={"capture-content"+(expanded?" is-expanded":"")} aria-label={t("capture.collectedContent")}>
    <div className="capture-text-body" id={contentId} ref={body}>
      {markdown?<MarkdownPreview source={source} expanded={expanded}/>:<pre>{source}</pre>}
    </div>
    {(clipped||expanded)&&<button className="capture-expand" aria-expanded={expanded} aria-controls={contentId} onClick={()=>setExpanded(value=>!value)}>{t(expanded?"capture.collapseText":"capture.expandText")}</button>}
  </section>;
}
