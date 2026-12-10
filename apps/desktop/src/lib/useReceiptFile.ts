import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";

// Inspect only the current batch's registered receipt while its window is active.
// Two equal reads avoid announcing a file that is still being written.
export function useReceiptFile(id:string,location:string,eligible:boolean,busy:boolean) {
  const [available,setAvailable]=useState<string>();
  const acknowledged=useRef<string|undefined>(undefined);const activeBusy=useRef(busy);activeBusy.current=busy;
  useEffect(()=>{
    let live=true,reading=false,candidate:string|undefined,timer:ReturnType<typeof setTimeout>;
    acknowledged.current=undefined;setAvailable(undefined);
    if(!eligible)return;
    const check=async()=>{
      if(!live||reading||activeBusy.current||document.visibilityState!=="visible"||!document.hasFocus())return;
      reading=true;
      try {
        const text=await invoke<string>("read_batch_receipt",{id});
        if(!live)return;
        if(!text.trim()){candidate=undefined;setAvailable(undefined);}
        else {if(candidate===text)setAvailable(acknowledged.current===text?undefined:text);candidate=text;}
      }catch{if(live){candidate=undefined;setAvailable(undefined);}}
      finally{reading=false;}
    };
    const loop=async()=>{await check();if(live)timer=setTimeout(()=>void loop(),5000);};
    const resume=()=>{void check();};
    void loop();window.addEventListener("focus",resume);document.addEventListener("visibilitychange",resume);
    return()=>{live=false;clearTimeout(timer);window.removeEventListener("focus",resume);document.removeEventListener("visibilitychange",resume);};
  },[id,location,eligible]);
  const acknowledge=(text:string)=>{acknowledged.current=text;setAvailable(current=>current===text?undefined:current);};
  return {available,acknowledge,dismiss:()=>{if(available)acknowledge(available);}};
}
