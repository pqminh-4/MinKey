; MinKey NSIS Installer Script (100% Native Rust Desktop — 64-bit perMachine into Program Files)
; Usage: makensis /DAPP_VERSION=0.7.2 /DAPP_VI_VERSION=0.7.2.0 /DBIN_PATH=..\target\release\minkey-app.exe packaging\installer.nsi

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "nsis\hooks.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "1.0.0"
!endif
!ifndef APP_VI_VERSION
  !define APP_VI_VERSION "1.0.0.0"
!endif
!ifndef BIN_PATH
  !define BIN_PATH "..\target\release\minkey-app.exe"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist-release\MinKey_${APP_VERSION}_x64-setup.exe"
!endif

!define APP_NAME "MinKey"
!define APP_PUBLISHER "Quoc Minh"
!define APP_EXE "minkey-app.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinKey"

Unicode True
Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\MinKey"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

; Native Windows PE Version Metadata for SmartScreen & Properties dialog
VIProductVersion "${APP_VI_VERSION}"
VIAddVersionKey "ProductName" "${APP_NAME} — Native Rust Vietnamese IME"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "LegalCopyright" "Copyright (c) Quoc Minh (MIT License)"
VIAddVersionKey "FileDescription" "${APP_NAME} 64-bit Installer"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"

; Branded Installer UI (uses generated BMPs & multi-size icon.ico)
!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "icons\installer-header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "icons\installer-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "icons\installer-sidebar.bmp"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION "LaunchAppUnelevated"
!define MUI_FINISHPAGE_RUN_TEXT "$(LANG_LAUNCH_APP)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

LangString LANG_LAUNCH_APP ${LANG_ENGLISH} "Launch MinKey immediately after installation"
LangString LANG_LAUNCH_APP ${LANG_VIETNAMESE} "Khởi chạy MinKey ngay sau khi cài đặt"
LangString LANG_REMOVE_USER_DATA ${LANG_ENGLISH} "Do you also want to remove your MinKey profiles, snippets, diagnostic logs, and saved AI Vault keys?"
LangString LANG_REMOVE_USER_DATA ${LANG_VIETNAMESE} "Bạn có muốn xoá luôn cấu hình hồ sơ, gõ tắt, nhật ký chẩn đoán và API Key đã lưu trong Windows Vault không?"
LangString LANG_ERR_64BIT ${LANG_ENGLISH} "MinKey requires 64-bit Windows 10 or Windows 11."
LangString LANG_ERR_64BIT ${LANG_VIETNAMESE} "MinKey yêu cầu Windows 10 hoặc Windows 11 phiên bản 64-bit."
LangString LANG_ERR_WRITE_EXE ${LANG_ENGLISH} "Could not replace minkey-app.exe because it is locked by another process. Please close MinKey and try again."
LangString LANG_ERR_WRITE_EXE ${LANG_VIETNAMESE} "Không thể ghi đè minkey-app.exe vì tệp đang bị khoá. Vui lòng đóng MinKey rồi thử lại."

Var UpdateMode
Var PrevInstallDir
Var WriteRetries
Var RemoveUserData

Function .onInit
  ; Require 64-bit Windows before touching registry/files
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(LANG_ERR_64BIT)"
    Abort
  ${EndIf}

  ; Force native 64-bit registry & All Users shell folders BEFORE reading previous InstallLocation!
  SetRegView 64
  SetShellVarContext all

  ReadRegStr $PrevInstallDir HKLM "${UNINST_KEY}" "InstallLocation"
  ${If} $PrevInstallDir != ""
    StrCpy $INSTDIR $PrevInstallDir
  ${EndIf}

  StrCpy $UpdateMode 0
  ${GetParameters} $R0
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors +2 0
    StrCpy $UpdateMode 1
  ${GetOptions} $R0 "/P" $R1
  IfErrors +2 0
    StrCpy $UpdateMode 1
FunctionEnd

Function LaunchAppUnelevated
  ; Launch via explorer.exe so MinKey starts under the user's Standard (Medium-IL) desktop token
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\${APP_EXE}"'
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all

  StrCpy $UpdateMode 0
  ${GetParameters} $R0
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors +2 0
    StrCpy $UpdateMode 1
  ${GetOptions} $R0 "/P" $R1
  IfErrors +2 0
    StrCpy $UpdateMode 1
FunctionEnd

Section "MinKey Core" SecCore
  SetRegView 64
  SetShellVarContext all

  ; 1. Gracefully ask running MinKey to close first (cleanly unhooks WH_KEYBOARD_LL & flushes config)
  FindWindow $0 "MinKeyTrayHiddenWndClass" ""
  ${If} $0 != 0
    SendMessage $0 0x0010 0 0 /TIMEOUT=1000
  ${EndIf}
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /IM ${APP_EXE}'
  Pop $0
  Sleep 800
  ; Fallback force kill only if still running
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM ${APP_EXE}'
  Pop $0
  Sleep 300

  SetOutPath "$INSTDIR"

  ; 2. Overwrite main executable with retry loop and explicit error verification
  StrCpy $WriteRetries 0
  retry_write_exe:
    ClearErrors
    File "/oname=${APP_EXE}" "${BIN_PATH}"
    IfErrors 0 write_exe_ok
      IntOp $WriteRetries $WriteRetries + 1
      ${If} $WriteRetries < 4
        nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM ${APP_EXE}'
        Pop $0
        Sleep 500
        Goto retry_write_exe
      ${EndIf}
      MessageBox MB_OK|MB_ICONSTOP "$(LANG_ERR_WRITE_EXE)"
      Abort
  write_exe_ok:

  File "icons\icon.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu & Desktop shortcuts (All Users)
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0

  ; Clean up legacy 32-bit WOW6432Node Uninstall entry from pre-v0.6.0 upgrades
  SetRegView 32
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 64

  ; Compute installed directory size (KB) for Windows Apps & Features
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0

  ; Add/Remove Programs registration (native 64-bit HKLM)
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME} — Next-Gen Vietnamese IME"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" "$0"
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; Relaunch MinKey ONLY when invoked silently by OTA auto-updater (`/S /UPDATE` or `/S /P`),
  ; NOT during headless IT / CI silent deployments (`/S` alone).
  ${If} ${Silent}
  ${AndIf} $UpdateMode == 1
    Exec '"$INSTDIR\${APP_EXE}" --relaunch'
  ${EndIf}
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all

  FindWindow $0 "MinKeyTrayHiddenWndClass" ""
  ${If} $0 != 0
    SendMessage $0 0x0010 0 0 /TIMEOUT=1000
  ${EndIf}
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /IM ${APP_EXE}'
  Pop $0
  Sleep 800
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM ${APP_EXE}'
  Pop $0
  Sleep 250

  ; Optional interactive user data & Credential Manager Vault cleanup prompt BEFORE deleting `${APP_EXE}`
  ; so we can invoke `minkey-app.exe --purge-user-data` (OS-language-independent Win32 CredDeleteW + Over-the-Shoulder UAC support — `P1-05`/`P1-06`).
  StrCpy $RemoveUserData 0
  ${IfNot} ${Silent}
  ${AndIf} $UpdateMode <> 1
    MessageBox MB_YESNO|MB_ICONQUESTION "$(LANG_REMOVE_USER_DATA)" IDNO skip_prompt_user_data
      StrCpy $RemoveUserData 1
      IfFileExists "$INSTDIR\${APP_EXE}" 0 skip_exe_purge
        nsExec::ExecToLog '"$INSTDIR\${APP_EXE}" --purge-user-data'
        Pop $0
      skip_exe_purge:
    skip_prompt_user_data:
  ${EndIf}

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  ; Clean both native 64-bit and legacy 32-bit Uninstall keys
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 32
  DeleteRegKey HKLM "${UNINST_KEY}"
  SetRegView 64

  ; Always clean staged OTA update binaries even when user keeps profiles
  ${If} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$LOCALAPPDATA\MinKey\updates"
    SetShellVarContext all
  ${EndIf}

  ; Clean current-context directories and run locale-independent Vault fallback if user chose Yes
  ${If} $RemoveUserData == 1
    SetShellVarContext current
    RMDir /r "$APPDATA\MinKey"
    RMDir /r "$LOCALAPPDATA\MinKey"
    SetShellVarContext all
    !insertmacro NSIS_HOOK_PURGE_VAULT_KEYS
  ${EndIf}

  ; Run shared post-uninstall cleanup (Task Scheduler + HKCU Run + StartupApproved)
  !insertmacro NSIS_HOOK_POSTUNINSTALL
SectionEnd
