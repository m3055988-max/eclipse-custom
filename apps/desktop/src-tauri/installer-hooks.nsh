; Eclipse Custom installer hooks (ADR-0072).
;
; Install over a running copy: ask it to quit cleanly first, so it gives the
; taskbar, window glass and Discord status back instead of being killed.
; Uninstall: run `--uninstall`, which undoes every change the state journal
; knows about (cursors, taskbar auto-hide, autostart) before files go away.

; Waits up to 15 s until the app binary is no longer running (a running
; executable cannot be opened for writing).
!macro EC_WAIT_FOR_EXIT
  StrCpy $R1 0
  ${Do}
    ClearErrors
    FileOpen $R0 "$INSTDIR\${MAINBINARYNAME}.exe" a
    ${IfNot} ${Errors}
      FileClose $R0
      ${Break}
    ${EndIf}
    Sleep 250
    IntOp $R1 $R1 + 1
  ${LoopUntil} $R1 >= 60
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    !insertmacro EC_WAIT_FOR_EXIT
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ${If} $UpdateMode = 1
      ; Updating: the new version keeps the user's changes.
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    ${Else}
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
    ${EndIf}
    !insertmacro EC_WAIT_FOR_EXIT
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; "Delete app data" ticked: also remove settings, journal, imported cursors
  ; and logs (they live under EclipseCustom, not the bundle id).
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RmDir /r "$APPDATA\EclipseCustom"
    RmDir /r "$LOCALAPPDATA\EclipseCustom"
  ${EndIf}
!macroend
