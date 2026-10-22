; Astra Zip installer hooks: Explorer menu and "Open with" entries live in
; HKCU and are added/removed by the app itself, so they always match the
; installed version.

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\astra-zip.exe" --register'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\astra-zip.exe" --unregister'
!macroend
