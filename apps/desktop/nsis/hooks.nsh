; Tauri v2 NSIS installer hooks for `anclav`: invokes native Win32 PATH registration
; inside `anclav.exe` (zero PowerShell, preserves REG_EXPAND_SZ & arbitrary PATH length,
; broadcasts WM_SETTINGCHANGE, and cleans up autostart on full uninstall).

!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$INSTDIR\anclav.exe"
    nsExec::ExecToLog '"$INSTDIR\anclav.exe" --register-path'
    Pop $0
    ${If} $0 != 0
      DetailPrint "Warning: anclav PATH hook exited with code $0"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\anclav.exe"
    ${If} $UpdateMode == 1
      nsExec::ExecToLog '"$INSTDIR\anclav.exe" --unregister-path --keep-autostart'
      Pop $0
    ${Else}
      nsExec::ExecToLog '"$INSTDIR\anclav.exe" --unregister-path'
      Pop $0
    ${EndIf}
    ${If} $0 != 0
      DetailPrint "Warning: anclav PATH hook exited with code $0"
    ${EndIf}
  ${EndIf}
!macroend
