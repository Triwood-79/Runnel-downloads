import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
export function outputName(value:string){return value.replace(/\\/g,"/").split("/").filter(Boolean).pop()||value;}
export default function ResultOutputs({id,reference,outputs,context,disabled}:{id:string;reference:string;outputs:string[];context?:{input:string;token:string};disabled:boolean}){
  const {t}=useTranslation();const [busy,setBusy]=useState<number>();const [failed,setFailed]=useState<number>();
  async function reveal(index:number){setBusy(index);setFailed(undefined);try{await invoke("open_result_folder",{id,reference,index,...(context||{})});}catch{setFailed(index);}finally{setBusy(undefined);}}
  if(!outputs.length)return null;
  return <div className="result-outputs"><p>{t("receipt.outputsHint")}</p><ul>{outputs.map((location,index)=>{const name=outputName(location)||t("receipt.outputName");const local=/^(?:[a-z]:[\\/]|\\\\\?\\[a-z]:)/i.test(location);return <li key={index}><span className="result-output-name">{name}</span>{local?<button disabled={disabled||busy!==undefined} onClick={()=>void reveal(index)}>{t(busy===index?"receipt.openingOutput":"receipt.openOutputFolder")}</button>:<span className="result-output-unavailable">{t("receipt.outputNotLocal")}</span>}{failed===index&&<p role="alert">{t("receipt.outputOpenFailed")}</p>}</li>;})}</ul></div>;
}
