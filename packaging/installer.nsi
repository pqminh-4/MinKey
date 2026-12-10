; MinKey NSIS Installer Script (100% Native Rust Desktop — perMachine into Program Files)
; Usage: makensis /DAPP_VERSION=0.5.0 /DBIN_PATH=..\target\release\minkey-app.exe packaging\installer.nsi

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "nsis\hooks.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.5.0"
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
!define MUI_FINISHPAGE_RUN_TEXT "Khởi chạy MinKey ngay sau khi cài đặt"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

Var UpdateMode

Function .onInit
  StrCpy $UpdateMode 0
  ${GetParameters} $R0
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors +2 0
    StrCpy $UpdateMode 1
  ; Gracefully stop any running MinKey instance before replacing binary
  nsExec::ExecToLog 'taskkill /F /IM ${APP_EXE}'
  Pop $0
  Sleep 250
FunctionEnd

Section "MinKey Core" SecCore
  SetOutPath "$INSTDIR"
  File "/oname=${APP_EXE}" "${BIN_PATH}"
  File "icons\icon.ico"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu & Desktop shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0

  ; Add/Remove Programs registration
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME} — Next-Gen Vietnamese IME"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1

  ; When invoked silently by OTA auto-updater (/S /UPDATE), relaunch MinKey immediately!
  IfSilent 0 +2
    Exec '"$INSTDIR\${APP_EXE}" --relaunch'
SectionEnd

Section "Uninstall"
  StrCpy $UpdateMode 0
  nsExec::ExecToLog 'taskkill /F /IM ${APP_EXE}'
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

  DeleteRegKey HKLM "${UNINST_KEY}"

  ; Run shared post-uninstall cleanup (Task Scheduler + HKCU Run)
  !insertmacro NSIS_HOOK_POSTUNINSTALL
SectionEnd
