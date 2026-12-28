; Taken into Tauri's installer. Before Aru goes for good (not for an update),
; it takes its hooks out of Claude Code and the other agents: src/goodbye.rs.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --aru-goodbye'
  ${EndIf}
!macroend
