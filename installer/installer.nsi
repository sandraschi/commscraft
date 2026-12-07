; CommsCraft Current-User NSIS Installer (no admin UAC required)
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.3.0"
!endif

Name "CommsCraft ${VERSION}"
OutFile "..\dist\commscraft-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\CommsCraft"
RequestExecutionLevel user

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File "..\target\release\commscraft.exe"
  File "..\target\release\commscraft-mcp.exe"
  File "..\.env.example"

  CreateDirectory "$SMPROGRAMS\CommsCraft"
  CreateShortcut "$SMPROGRAMS\CommsCraft\CommsCraft.lnk" "$INSTDIR\commscraft.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\commscraft.exe"
  Delete "$INSTDIR\commscraft-mcp.exe"
  Delete "$INSTDIR\.env.example"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$SMPROGRAMS\CommsCraft\CommsCraft.lnk"
  RMDir "$SMPROGRAMS\CommsCraft"
  RMDir "$INSTDIR"
SectionEnd
