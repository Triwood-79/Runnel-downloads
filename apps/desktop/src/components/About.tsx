import {lazy, Suspense, useState} from "react";
import {useTranslation} from "react-i18next";
import {useAppStore} from "../lib/store";
import SettingsSection from "./SettingsSection";
import BrandMark from "./BrandMark";

const LicenseNotices=lazy(()=>import("./LicenseNotices"));

export default function About({onGuide}:{onGuide:()=>void}){
  const {t}=useTranslation(),{snapshot}=useAppStore();
  const [expanded,setExpanded]=useState(false);
  return <SettingsSection title={t("about.title")}>
    <div className="about-brand"><BrandMark/><p>{t("about.description")}</p></div>
    <dl><dt>{t("settings.version")}</dt><dd>{snapshot?.version}</dd></dl>
    <button onClick={onGuide}>{t("about.guide")}</button>
    <details className="about-licenses" onToggle={e=>setExpanded(e.currentTarget.open)}>
      <summary>{t("about.licenses")}</summary>
      {expanded&&<Suspense fallback={<p role="status">{t("about.licensesLoading")}</p>}><LicenseNotices/></Suspense>}
    </details>
  </SettingsSection>;
}
