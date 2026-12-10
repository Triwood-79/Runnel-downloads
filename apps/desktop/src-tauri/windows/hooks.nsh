; Reuse Tauri's existing unchecked Delete app data checkbox. Silent/update uninstalls preserve data.
!include "LogicLib.nsh"
LangString ReservoirRecyclePrepareError 1033 "Local data was kept. The recycle helper could not be prepared."
LangString ReservoirRecyclePrepareError 2052 "本地数据已保留。无法准备回收助手，卸载已停止。"
LangString ReservoirRecycleFailed 1033 "Local data could not be fully moved to the Windows Recycle Bin. Uninstall was stopped. Close Runnel and try again. Any already recycled folder can be restored from the Recycle Bin."
LangString ReservoirRecycleFailed 2052 "未能将全部本地数据移入 Windows 回收站，卸载已停止。请先退出 Runnel 后重试。已经移入回收站的文件夹可以从回收站恢复。"
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState == 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    InitPluginsDir
    ClearErrors
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$PLUGINSDIR\reservoir-uninstall-helper.exe"
    ${If} ${Errors}
      MessageBox MB_OK|MB_ICONSTOP "$(ReservoirRecyclePrepareError)"
      Abort
    ${EndIf}
    nsExec::ExecToStack '"$PLUGINSDIR\reservoir-uninstall-helper.exe" --recycle-app-data'
    Pop $0
    Pop $1
    ${If} $0 != 0
      MessageBox MB_OK|MB_ICONSTOP "$(ReservoirRecycleFailed)"
      Abort
    ${EndIf}
    ; Prevent Tauri's permanent app-data RmDir branch after successful recycling.
    StrCpy $DeleteAppDataCheckboxState 0
  ${EndIf}
!macroend
