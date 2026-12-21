; Reusable NSIS installer template for Gaseq-RS v1.0.0
!include "MUI2.nsh"
Name "Gaseq-RS v1.0.0"
OutFile "Gaseq-RS-v1.0.0-windows-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Gaseq RS"
RequestExecutionLevel user
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Section "Install"
  SetOutPath "$INSTDIR"
  File /r "Gaseq-RS-v1.0.0-windows-x64\*.*"
  CreateDirectory "$SMPROGRAMS\Gaseq RS"
  CreateShortcut "$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk" "$INSTDIR\gaseq-desktop.exe"
  CreateShortcut "$SMPROGRAMS\Gaseq RS\Uninstall Gaseq-RS.lnk" "$INSTDIR\uninstall.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk"
  Delete "$SMPROGRAMS\Gaseq RS\Uninstall Gaseq-RS.lnk"
  RMDir "$SMPROGRAMS\Gaseq RS"
  RMDir /r "$INSTDIR"
SectionEnd
