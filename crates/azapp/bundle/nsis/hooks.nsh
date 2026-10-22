; Astra Zip installer hooks: Explorer menu and "Open with" entries live in
; HKCU and are added/removed by the app itself, so they always match the
; installed version.
;
; azshell.dll (the Explorer menu) stays loaded inside explorer.exe. Windows
; lets a loaded DLL be renamed, not overwritten: move the old copy aside so the
; new one can be written (or the folder removed), and delete it at the next
; restart.

!macro AstraZipMoveMenuDll
  IfFileExists "$INSTDIR\azshell.dll" 0 +5
    GetTempFileName $R9 "$INSTDIR"
    Delete "$R9"
    Rename "$INSTDIR\azshell.dll" "$R9"
    Delete /REBOOTOK "$R9"
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro AstraZipMoveMenuDll
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\astra-zip.exe" --register'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\astra-zip.exe" --unregister'
  !insertmacro AstraZipMoveMenuDll
!macroend
