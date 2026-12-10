import {useState} from "react";
import {useTranslation} from "react-i18next";
import notices from "../assets/THIRD_PARTY_NOTICES.txt?raw";

// Preserve every byte of the bundled text while laying out one component at a time.
const sections=notices.split(/(?=\n={78}\n)/).map((text,index)=>({
  text,
  title:index===0?"":text.match(/^\n={78}\n([^\n]+)/)?.[1]??String(index),
}));

export default function LicenseNotices(){
  const {t}=useTranslation();
  const [selected,setSelected]=useState(0);
  const section=sections[selected];
  return <>
    <label className="about-license-choice">
      {t("about.licenseComponent")}
      <select value={selected} onChange={e=>setSelected(Number(e.currentTarget.value))}>
        {sections.map((entry,index)=><option key={index} value={index}>{index===0?t("about.noticesOverview"):entry.title}</option>)}
      </select>
    </label>
    <pre key={selected} tabIndex={0} aria-label={selected===0?t("about.noticesOverview"):section.title}>{section.text}</pre>
  </>;
}
