import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {listen} from "@tauri-apps/api/event";
import {useTranslation} from "react-i18next";
import {getSnapshot} from "../lib/api";
import {dragRegion,resizeHandles,type DragMode,type Point,type Rect} from "../lib/screenshotGeometry";

type Frame={id:number;image:string;width:number;height:number;region?:Rect;reviewId?:number;adjusting?:boolean};
type Gesture={pointerId:number;mode:DragMode;start:Point;original?:Rect;frame:Frame;generation:number;prepared?:Promise<boolean>};
export default function Screenshot(){
 const {t,i18n}=useTranslation();
 const [frame,setFrame]=useState<Frame>(),[rect,setRect]=useState<Rect>();
 const [busy,setBusy]=useState(false),[error,setError]=useState(false),[selected,setSelected]=useState(false),[editing,setEditing]=useState(false);
 const current=useRef<Frame|undefined>(undefined),surface=useRef<HTMLDivElement>(null),generation=useRef(0),gesture=useRef<Gesture|undefined>(undefined);
 const releasePointer=(pointerId:number)=>{if(surface.current?.hasPointerCapture(pointerId))surface.current.releasePointerCapture(pointerId)};
 useEffect(()=>{
  let disposed=false;const offs:(()=>void)[]=[];
  const resetGesture=()=>{const old=gesture.current;gesture.current=undefined;if(old)releasePointer(old.pointerId);setEditing(false)};
  const load=async()=>{
   const token=++generation.current;
   try{
    const next=await invoke<Frame|null>("get_screenshot");if(disposed||token!==generation.current||!next)return;
    resetGesture();
    // Recover an interrupted pointer gesture after this WebView reloads.
    if(next.adjusting&&next.reviewId){next.region=await invoke<Rect>("finish_screenshot_adjustment",{id:next.id,reviewId:next.reviewId,region:null});next.adjusting=false}
    if(disposed||token!==generation.current)return;
    current.current=next;setFrame(next);setRect(next.region);setBusy(false);setSelected(!!next.reviewId);setError(false);
    const snapshot=await getSnapshot();if(!disposed&&token===generation.current)void i18n.changeLanguage(snapshot.settings.language==="system"?snapshot.systemLanguage:snapshot.settings.language);
   }catch{if(!disposed&&token===generation.current)setError(true)}
  };
  void listen("screenshot-opened",()=>void load()).then(off=>disposed?off():offs.push(off));
  void listen<number>("screenshot-closed",e=>{if(current.current?.id===e.payload){generation.current++;current.current=undefined;resetGesture();setFrame(undefined);setRect(undefined);setSelected(false);setBusy(false)}}).then(off=>disposed?off():offs.push(off));
  void load();return()=>{disposed=true;resetGesture();offs.forEach(off=>off())};
 },[i18n]);
 const cancel=()=>{
  const active=current.current;if(!active)return;
  const old=gesture.current;gesture.current=undefined;if(old)releasePointer(old.pointerId);setEditing(false);
  void invoke("cancel_screenshot",{id:active.id}).catch(()=>{if(current.current?.id===active.id)setError(true)});
 };
 useEffect(()=>{const key=(e:KeyboardEvent)=>{if(e.key==="Escape"&&!e.isComposing){e.preventDefault();cancel()}};window.addEventListener("keydown",key);return()=>window.removeEventListener("keydown",key)},[]);
 const point=(x:number,y:number,active:Frame):Point=>{
  const box=surface.current!.getBoundingClientRect();
  return{x:Math.max(0,Math.min(active.width,Math.round((x-box.left)*active.width/box.width))),y:Math.max(0,Math.min(active.height,Math.round((y-box.top)*active.height/box.height)))};
 };
 const alive=(g:Gesture)=>current.current?.id===g.frame.id&&generation.current===g.generation;
 const select=async(g:Gesture,next:Rect)=>{
  if(next.width<2||next.height<2){setRect(undefined);return}
  setBusy(true);setSelected(true);setError(false);
  try{
   const reviewId=await invoke<number>("select_screenshot",{id:g.frame.id,region:next});
   if(alive(g)){const updated={...g.frame,region:next,reviewId};current.current=updated;setFrame(updated)}
  }catch{if(alive(g)){setError(true);setSelected(false)}}finally{if(alive(g))setBusy(false)}
 };
 const adjust=async(g:Gesture,next:Rect|undefined)=>{
  setBusy(true);setError(false);
  try{
   if(!await g.prepared)throw Error("Adjustment unavailable");
   const committed=await invoke<Rect>("finish_screenshot_adjustment",{id:g.frame.id,reviewId:g.frame.reviewId,region:next??null});
   if(alive(g)){current.current={...g.frame,region:committed,adjusting:false};setRect(committed)}
  }catch{
   let restored=g.original;
   if(await g.prepared){try{restored=await invoke<Rect>("finish_screenshot_adjustment",{id:g.frame.id,reviewId:g.frame.reviewId,region:null})}catch{}}
   if(alive(g)){setRect(restored);setError(true)}
  }finally{if(alive(g))setBusy(false)}
 };
 const finishGesture=(pointerId:number,x?:number,y?:number)=>{
  const active=gesture.current;if(!active||active.pointerId!==pointerId)return;
  gesture.current=undefined;releasePointer(pointerId);setEditing(false);
  if(!alive(active))return;
  const next=x===undefined||y===undefined?undefined:dragRegion(active.mode,active.start,point(x,y,active.frame),active.original,active.frame.width,active.frame.height);
  if(active.mode==="draw"){if(next){setRect(next);void select(active,next)}else setRect(undefined)}
  else{
   const changed=next&&active.original&&(next.x!==active.original.x||next.y!==active.original.y||next.width!==active.original.width||next.height!==active.original.height);
   if(next)setRect(next);void adjust(active,changed?next:undefined);
  }
 };
 if(!frame)return null;
 const pctX=(value:number)=>`${value*100/frame.width}%`,pctY=(value:number)=>`${value*100/frame.height}%`;
 return <div className={"frozen-screen"+(selected?" selected":"")+(editing?" adjusting":"")+(busy?" is-busy":"")} ref={surface} aria-label={t("screenshot.surface")}
  onContextMenu={e=>{e.preventDefault();cancel()}}
  onPointerDown={e=>{
   if(e.button!==0||!e.isPrimary||busy||gesture.current||(e.target as HTMLElement).closest("button"))return;
   const active=current.current;if(!active)return;
   let mode:DragMode="draw";
   if(selected){
    if(!rect||!active.reviewId)return;
    const handle=(e.target as HTMLElement).closest<HTMLElement>("[data-screenshot-handle]")?.dataset.screenshotHandle;
    if(handle&&resizeHandles.includes(handle as typeof resizeHandles[number]))mode=handle as DragMode;
    else if((e.target as HTMLElement).closest(".frozen-region"))mode="move";
    else return;
   }
   e.preventDefault();e.currentTarget.setPointerCapture(e.pointerId);
   const next:Gesture={pointerId:e.pointerId,mode,start:point(e.clientX,e.clientY,active),original:rect,frame:active,generation:generation.current};
   if(mode!=="draw"){setEditing(true);next.prepared=invoke<void>("begin_screenshot_adjustment",{id:active.id,reviewId:active.reviewId}).then(()=>true,()=>false)}else setRect(undefined);
   gesture.current=next;setError(false);
  }}
  onPointerMove={e=>{const active=gesture.current;if(active?.pointerId===e.pointerId&&alive(active))setRect(dragRegion(active.mode,active.start,point(e.clientX,e.clientY,active.frame),active.original,active.frame.width,active.frame.height))}}
  onPointerUp={e=>finishGesture(e.pointerId,e.clientX,e.clientY)}
  onPointerCancel={e=>finishGesture(e.pointerId)} onLostPointerCapture={e=>finishGesture(e.pointerId)}>
  <img key={frame.id} className="frozen-desktop" src={frame.image} alt="" draggable={false} onLoad={()=>{void invoke("reveal_screenshot",{id:frame.id}).catch(()=>{})}}/>
  {rect?<>
   <div className="frozen-dim" style={{left:0,top:0,width:"100%",height:pctY(rect.y)}}/>
   <div className="frozen-dim" style={{left:0,top:pctY(rect.y+rect.height),width:"100%",bottom:0}}/>
   <div className="frozen-dim" style={{left:0,top:pctY(rect.y),width:pctX(rect.x),height:pctY(rect.height)}}/>
   <div className="frozen-dim" style={{left:pctX(rect.x+rect.width),top:pctY(rect.y),right:0,height:pctY(rect.height)}}/>
   <div className="frozen-region" aria-label={selected?t("screenshot.adjust"):undefined} style={{left:pctX(rect.x),top:pctY(rect.y),width:pctX(rect.width),height:pctY(rect.height)}}>
    {selected&&<>{["n","e","s","w"].map(edge=><span key={edge} className={`frozen-edge ${edge}`} data-screenshot-handle={edge} aria-hidden="true"/>)}{resizeHandles.map(handle=><span key={handle} className={`frozen-handle ${handle}`} data-screenshot-handle={handle} aria-hidden="true"/>)}</>}
   </div>
  </>:<div className="frozen-dim" style={{inset:0}}/>}
  {(!selected||error)&&<div className="frozen-help">{t(error?(selected?"screenshot.adjustFailed":"screenshot.failed"):"screenshot.hint")}<button onClick={e=>{e.stopPropagation();cancel()}}>{t("review.cancel")}</button></div>}
 </div>;
}
