import {useEffect,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {listen} from "@tauri-apps/api/event";
import type {ReceiptFile} from "./api";
export function useReceiptFiles(enabled:boolean){
 const [files,setFiles]=useState<ReceiptFile[]>([]);
 useEffect(()=>{
  if(!enabled){setFiles([]);return;}
  let live=true,reading=false;let off:(()=>void)|undefined;
  const refresh=async()=>{if(!live||reading)return;reading=true;try{const next=await invoke<ReceiptFile[]>("list_receipt_files");if(live)setFiles(next);}catch{}finally{reading=false;}};
  void listen("receipt-files-changed",()=>void refresh()).then(fn=>{if(live)off=fn;else fn();});
  const timer=setInterval(()=>void refresh(),5000);void refresh();window.addEventListener("focus",refresh);
  return()=>{live=false;clearInterval(timer);off?.();window.removeEventListener("focus",refresh);};
 },[enabled]);
 return enabled?files:undefined;
}
