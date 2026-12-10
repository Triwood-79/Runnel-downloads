import { useTranslation } from "react-i18next";
import type { Hotkeys } from "../lib/api";
const HOTKEYS = [["select","selected"],["annotate","annotated"],["screenshot","screenshot"],["thought","thought"]] as const;
export default function HotkeyList({hotkeys}:{hotkeys:Hotkeys}) {
  const {t}=useTranslation();
  return <>{HOTKEYS.map(([key,action])=><div className="shortcut" key={key}><span>{t("guide."+key)}</span><kbd className={hotkeys[action]?undefined:"off"}>{hotkeys[action]||t("guide.noShortcut")}</kbd></div>)}</>;
}
