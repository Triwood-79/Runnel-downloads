import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {useTranslation} from "react-i18next";
import type {BatchDetail,Verification} from "../lib/api";
import {sourceTitle} from "../lib/sourceTitle";
import {outputName} from "./ResultOutputs";
export default function VerificationPanel({detail,disabled}:{detail:BatchDetail;disabled:boolean}){
 const {t}=useTranslation();const [report,setReport]=useState<Verification>();const [busy,setBusy]=useState(false);const [error,setError]=useState(false);const generation=useRef(0);
 const signature=JSON.stringify(detail.items.map(e=>[e.ref,e.result,e.outputs]));
 async function verify(){const current=++generation.current;setBusy(true);setError(false);setReport(undefined);try{const next=await invoke<Verification>("verify_batch_outputs",{id:detail.batch.id});if(current===generation.current)setReport(next);}catch{if(current===generation.current){setReport(undefined);setError(true);}}finally{if(current===generation.current)setBusy(false);}}
 useEffect(()=>{void verify();return()=>{generation.current++;};},[detail.batch.id,signature]);
 return <section className="verification-panel"><div className="verification-heading"><h3>{t("verify.title")}</h3><button disabled={disabled||busy} onClick={()=>void verify()}>{t(busy?"verify.checking":"verify.recheck")}</button></div><p>{t("verify.help")}</p>{error&&<p role="alert">{t("verify.failed")}</p>}{report&&<ul className="verification-rows">{report.rows.filter(row=>!detail.items.find(e=>e.ref===row.ref)?.disposition).map(row=>{const entry=detail.items.find(e=>e.ref===row.ref);return <li key={row.ref} data-verify-state={row.state}><strong>{entry?sourceTitle(entry.item.source)||entry.ref:row.ref}</strong><span className={"verification-state "+row.state}>{t("verify.states."+row.state)}</span><p>{t("verify.reasons."+row.reason)}</p>{row.outputs.length>0&&<ul>{row.outputs.map((output,n)=><li key={n}><span className="batch-pack-path">{outputName(output.location)}</span><p>{t("verify.reasons."+output.reason)}</p></li>)}</ul>}</li>;})}</ul>}</section>;
}
