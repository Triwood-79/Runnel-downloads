import {useTranslation} from "react-i18next";
import type {AppSnapshot} from "../lib/api";

export default function HandoffDirectories({snapshot, disabled, onPick}: {
  snapshot: AppSnapshot;
  disabled: boolean;
  onPick: (forLibrary: boolean) => void;
}) {
  const {t}=useTranslation();
  const libraryParent = snapshot.libraryDirectory || snapshot.dataDir;
  const librarySeparator = libraryParent.includes("\\") ? "\\" : "/";
  const libraryPath = libraryParent.replace(/[\\/]$/, "") + librarySeparator + "Runnel Library";
  return (
    <div className="batch-location-settings">
      <div className="batch-location-setting">
        <div className="batch-location-details">
          <h3>{t("batch.defaultExport")}</h3>
          <p className="batch-pack-path">{snapshot.settings.exportDirectory||snapshot.dataDir}</p>
        </div>
        <button type="button" disabled={disabled} onClick={()=>onPick(false)}>{t("batch.chooseDirectory")}</button>
      </div>

      <div className="batch-location-setting">
        <div className="batch-location-details">
          <h3>{t("batch.libraryDirectory")}</h3>
          <p className="batch-pack-path">{libraryPath}</p>
          <p className="batch-location-help">{t("batch.libraryHelp")}</p>
        </div>
        <button type="button" disabled={disabled} onClick={()=>onPick(true)}>{t("batch.chooseLibraryWorkspace")}</button>
      </div>
    </div>
  );
}
