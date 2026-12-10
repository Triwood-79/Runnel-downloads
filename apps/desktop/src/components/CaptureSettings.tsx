import SettingsSection from "./SettingsSection";
import HotkeyRecorder from "./HotkeyRecorder";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "../lib/store";
import type { Hotkeys } from "../lib/api";
export default function CaptureSettings() {
  const { t } = useTranslation();
  const { snapshot, save, busy } = useAppStore();
  const [keys, setKeys] = useState<Hotkeys>();
  const [apps, setApps] = useState("");
  const previousKeys = useRef<Hotkeys | undefined>(undefined);
  const savedKeys = JSON.stringify(snapshot?.settings.hotkeys);
  const savedApps = snapshot?.settings.excludedApps.join("\n") || "";
  useEffect(() => {
    const incoming = savedKeys ? JSON.parse(savedKeys) as Hotkeys : undefined;
    const previous = previousKeys.current;
    setKeys(current => {
      if (!incoming || !current || !previous) return incoming;
      // A row save must not discard edits in another shortcut field.
      return Object.fromEntries((Object.keys(incoming) as (keyof Hotkeys)[]).map(key =>
        [key, current[key] === previous[key] ? incoming[key] : current[key]])) as Hotkeys;
    });
    previousKeys.current = incoming;
  }, [savedKeys]);
  useEffect(() => { setApps(savedApps); }, [savedApps]);
  if (!snapshot || !keys) return null;
  return <SettingsSection title={t("capture.settingsTitle")}>
    <p>{t("capture.textHelp")}</p>
    <p>{t("capture.hotkeyHelp")}</p>
    <p>{t("capture.recordHint")}</p>
    {(Object.keys(keys) as (keyof Hotkeys)[]).map(key => <HotkeyRecorder key={key}
      label={t("capture.action." + key)} value={keys[key]} savedValue={snapshot.settings.hotkeys[key]} disabled={busy}
      onSave={() => save({ hotkeys: { ...snapshot.settings.hotkeys, [key]: keys[key] } })}
      onChange={value => setKeys(current => current ? { ...current, [key]: value } : current)}/>)}
    {snapshot.hotkeyConflicts.length > 0 && <p className="capture-conflict" role="alert">{t("capture.conflicts", { keys: snapshot.hotkeyConflicts.join(", ") })}</p>}
    {(["selectionToolbar","dimBackground","browserContextMenu"] as const).map(key=><label className="setting-row" key={key}><span>{t("capture."+key)}</span><input type="checkbox" role="switch" aria-label={t("capture."+key)} checked={snapshot.settings[key]} disabled={busy} onChange={e=>void save({[key]:e.target.checked})}/></label>)}
    <p>{t("capture.contextHelp")}</p>
    <label className="setting-row"><span>{t("capture.restore")}</span><input type="checkbox" checked={snapshot.settings.restoreClipboard} disabled={busy} onChange={e => void save({restoreClipboard:e.target.checked})}/></label>
    <label className="capture-block"><span>{t("capture.exclusions")}</span><textarea aria-label={t("capture.exclusions")} rows={4} value={apps} onChange={e => setApps(e.target.value)}/></label>
    <button disabled={busy} onClick={() => void save({excludedApps: apps.split(/\r?\n/).map(s=>s.trim()).filter(Boolean)})}>{t("capture.saveExclusions")}</button>
  </SettingsSection>;
}
