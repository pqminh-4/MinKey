; MinKey NSIS Installer Script (100% Native Rust Desktop — 64-bit perMachine into Program Files)
; Usage: makensis /DAPP_VERSION=0.6.0 /DBIN_PATH=..\target\release\minkey-app.exe packaging\installer.nsi

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "nsis\hooks.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.6.0"
!endif
!ifndef BIN_PATH
  !define BIN_PATH "..\target\release\minkey-app.exe"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\target\release\bundle\nsis\MinKey_${APP_VERSION}_x64-setup.exe"
!endif

!define APP_NAME "MinKey"
!define APP_PUBLISHER "Quoc Minh"
!define APP_EXE "minkey-app.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinKey"

Unicode True
Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\MinKey"
InstallDirRegKey HKLM "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

; Branded Installer UI (uses generated BMPs & multi-size icon.ico)
!define MUI_ICON "icons\icon.ico"
!define MUI_UNICON "icons\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "icons\installer-header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "icons\installer-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "icons\installer-sidebar.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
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
LangString LANG_REMOVE_USER_DATA ${LANG_ENGLISH} "Do you also want to remove your MinKey profiles, snippets, and diagnostic logs?"
LangString LANG_REMOVE_USER_DATA ${LANG_VIETNAMESE} "Bạn có muốn xoá luôn cấu hình hồ sơ, gõ tắt và nhật ký chẩn đoán của MinKey không?"

Var UpdateMode

Function .onInit
  ; Force native 64-bit registry & All Users shell folders (`BUG-10`)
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

  ; Stop any running MinKey instance ONLY once installation actually starts (never in `.onInit` — `BUG-10`)
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM ${APP_EXE}'
  Pop $0
  Sleep 250

  SetOutPath "$INSTDIR"
  File "/oname=${APP_EXE}" "${BIN_PATH}"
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

  ; Add/Remove Programs registration (native 64-bit HKLM)
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME} — Next-Gen Vietnamese IME"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; Relaunch MinKey ONLY when invoked silently by OTA auto-updater (`/S /UPDATE` or `/S /P`),
  ; NOT during headless IT / CI silent deployments (`/S` alone — `BUG-10`).
  ${If} ${Silent}
  ${AndIf} $UpdateMode == 1
    Exec '"$INSTDIR\${APP_EXE}" --relaunch'
  ${EndIf}
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all

  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM ${APP_EXE}'
  Pop $0
  Sleep 250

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

  ; Optional interactive user data cleanup (profiles & logs)
  ${IfNot} ${Silent}
  ${AndIf} $UpdateMode <> 1
    MessageBox MB_YESNO|MB_ICONQUESTION "$(LANG_REMOVE_USER_DATA)" IDNO skip_user_data
      SetShellVarContext current
      RMDir /r "$APPDATA\MinKey"
      RMDir /r "$LOCALAPPDATA\MinKey"
      SetShellVarContext all
    skip_user_data:
  ${EndIf}

  ; Run shared post-uninstall cleanup (Task Scheduler + HKCU Run)
  !insertmacro NSIS_HOOK_POSTUNINSTALL
SectionEnd
