; Astra Zip installer hooks: Explorer menu and "Open with" entries live in
; HKCU and are added/removed by the app itself, so they always match the
; installed version (and the user's own choices, kept in the app's settings).
;
; azshell.dll (the Explorer menu) stays loaded inside explorer.exe. Windows
; lets a loaded DLL be renamed, not overwritten: move the old copy aside so the
; new one can be written (or the folder removed). Copies moved aside earlier
; are deleted first, now that Explorer has let them go.

!macro AstraZipMoveMenuDll
  Delete "$INSTDIR\azshell-old-*.dll"
  IfFileExists "$INSTDIR\azshell.dll" 0 +5
    System::Call 'kernel32::GetTickCount() i .r9'
    Rename "$INSTDIR\azshell.dll" "$INSTDIR\azshell-old-$9.dll"
    Delete "$INSTDIR\azshell-old-$9.dll"
    Nop
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro AstraZipMoveMenuDll
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\astra-zip.exe" --register'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; An update uninstalls the old version first: keep the menu and the
  ; associations then, the new version refreshes them.
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\astra-zip.exe" --unregister'
  ${EndIf}
  !insertmacro AstraZipMoveMenuDll
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Delete the app's data" also takes Astra Zip's own settings folder.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RmDir /r "$APPDATA\AstraZip"
  ${EndIf}
!macroend
