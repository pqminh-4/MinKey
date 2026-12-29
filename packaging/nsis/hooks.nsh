; MinKey NSIS Installer / Uninstaller Hooks
; Cleans up auto-start Scheduled Tasks (per-user SID & legacy), HKCU Run / StartupApproved entries,
; and optionally Windows Credential Manager Vault entries on genuine uninstallation.

!macro NSIS_RESOLVE_PWSH64 OUT_VAR
  ; NSIS runs as a 32-bit process on 64-bit Windows, so $SYSDIR redirects to SysWOW64.
  ; Prefer $WINDIR\SysNative\WindowsPowerShell\v1.0\powershell.exe to invoke native 64-bit PowerShell.
  IfFileExists "$WINDIR\SysNative\WindowsPowerShell\v1.0\powershell.exe" 0 +3
    StrCpy ${OUT_VAR} "$WINDIR\SysNative\WindowsPowerShell\v1.0\powershell.exe"
    Goto +2
    StrCpy ${OUT_VAR} "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    SetRegView 64
    ; Remove HKCU Run auto-start value and StartupApproved toggle state
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MinKey"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "MinKey"

    ; Remove all MinKeyAutoStart* Windows Scheduled Tasks (legacy + per-user SID) via 64-bit PowerShell
    !insertmacro NSIS_RESOLVE_PWSH64 $R8
    nsExec::ExecToLog `"$R8" -NoProfile -NonInteractive -WindowStyle Hidden -Command "Get-ScheduledTask -TaskName 'MinKeyAutoStart*' -ErrorAction SilentlyContinue | Unregister-ScheduledTask -Confirm:$$false"`
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PURGE_VAULT_KEYS
  ; Locale-independent fallback Vault cleanup (never matches English-only `Target:` text from `cmdkey /list` — `P1-05`).
  !insertmacro NSIS_RESOLVE_PWSH64 $R8
  nsExec::ExecToLog `"$R8" -NoProfile -NonInteractive -WindowStyle Hidden -Command "foreach ($$p in @('gemini','openai','ollama')) { cmdkey /delete:('api_key_' + $$p + '.vn.minkey.ai') | Out-Null; cmdkey /delete:('LegacyGeneric:target=api_key_' + $$p + '.vn.minkey.ai') | Out-Null }"`
  Pop $0
!macroend
