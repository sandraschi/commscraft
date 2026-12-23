; CommsCraft Current-User NSIS Installer (no admin UAC required)
; Includes Pitfalls item I running-app guard (never force-kills) and HKCU uninstall registration.
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.11.0"
!endif

!define PRODUCT_NAME "CommsCraft"
!define APP_EXE "commscraft.exe"
!define DIR_REGKEY "Software\Microsoft\Windows\CurrentVersion\App Paths\${APP_EXE}"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

Name "${PRODUCT_NAME} ${VERSION}"
OutFile "..\dist\commscraft-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${PRODUCT_NAME}"
InstallDirRegKey HKCU "${DIR_REGKEY}" ""

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; A running app keeps its exe locked: SetOverwrite fails or the installer stalls.
; Ask the user to close it (never kill it: unsaved work would be lost).
!macro ENSURE_APP_CLOSED UN
Function ${UN}EnsureAppClosed
  check:
    nsExec::ExecToStack 'cmd /c tasklist /NH /FI "IMAGENAME eq ${APP_EXE}" | find /I "${APP_EXE}"'
    Pop $0
    Pop $1
    StrCmp $0 "0" 0 done
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${PRODUCT_NAME} is running. Close every ${PRODUCT_NAME} window, then press Retry." IDRETRY check
    Abort
  done:
FunctionEnd
!macroend
!insertmacro ENSURE_APP_CLOSED ""
!insertmacro ENSURE_APP_CLOSED "un."

Section "Install"
  Call EnsureAppClosed
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "..\target\release\commscraft.exe"
  File "..\target\release\commscraft-mcp.exe"
  File /nonfatal "..\.env.example"
  File /nonfatal "..\README.md"
  File /nonfatal "..\HELP.md"
  File /nonfatal "..\CHANGELOG.md"

  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\${APP_EXE}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk" "$INSTDIR\Uninstall.exe"

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${DIR_REGKEY}" "" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${PRODUCT_NAME} ${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/sandraschi/commscraft"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "sandraschi"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Call un.EnsureAppClosed
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk"
  RMDir "$SMPROGRAMS\${PRODUCT_NAME}"
  Delete "$INSTDIR\commscraft.exe"
  Delete "$INSTDIR\commscraft-mcp.exe"
  Delete "$INSTDIR\.env.example"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\HELP.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${DIR_REGKEY}"
SectionEnd
