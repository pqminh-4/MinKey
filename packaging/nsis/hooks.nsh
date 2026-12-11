; MinKey NSIS Installer / Uninstaller Hooks
; Cleans up auto-start Scheduled Tasks (per-user SID & legacy) and HKCU Run entry
; on genuine uninstallation (never during an in-place updater upgrade).

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    SetRegView 64
    ; Remove legacy / standard-user HKCU Run auto-start value
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MinKey"

    ; Remove all MinKeyAutoStart* Windows Scheduled Tasks (legacy + per-user SID)
    nsExec::ExecToLog `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -WindowStyle Hidden -Command "Get-ScheduledTask -TaskName 'MinKeyAutoStart*' -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$$false"`
    Pop $0
  ${EndIf}
!macroend
