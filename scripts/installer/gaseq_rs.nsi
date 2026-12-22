Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

Name "Gaseq-RS"
OutFile "${SetupPath}"
InstallDir "$LOCALAPPDATA\Programs\Gaseq RS"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "${IconFile}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Gaseq-RS.exe"
VIProductVersion "${ReleaseVersion}.0"
VIAddVersionKey "ProductName" "Gaseq-RS"
VIAddVersionKey "FileDescription" "Gaseq-RS Setup"
VIAddVersionKey "FileVersion" "${ReleaseVersion}"
VIAddVersionKey "LegalCopyright" "Gaseq-RS contributors"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

!define UninstallKey "Software\Microsoft\Windows\CurrentVersion\Uninstall\Gaseq-RS"
!define WebView2Key "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WebView2Url "https://go.microsoft.com/fwlink/p/?LinkId=2124703"

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
  ReadEnvStr $0 "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER"
  ${If} $0 != ""
    Return
  ${EndIf}
  ReadRegStr $0 HKCU "${WebView2Key}" "pv"
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  SetRegView 32
  ReadRegStr $0 HKLM "${WebView2Key}" "pv"
  SetRegView 64
  ReadRegStr $1 HKLM "${WebView2Key}" "pv"
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  ${If} $1 != ""
  ${AndIf} $1 != "0.0.0.0"
    Return
  ${EndIf}
  IfSilent done
  MessageBox MB_YESNO|MB_ICONINFORMATION|MB_DEFBUTTON2 "未找到 WebView2 运行时。是否打开微软下载页面？$\r$\nWebView2 Runtime is missing. Open the Microsoft download page?$\r$\n${WebView2Url}" IDNO done
  ExecShell "open" "${WebView2Url}"
done:
FunctionEnd

Section "Gaseq-RS"
  SetRegView 64
  SetOutPath "$INSTDIR"
  File /r "${PayloadDir}\*"
  CreateDirectory "$SMPROGRAMS\Gaseq RS"
  CreateShortcut "$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk" "$INSTDIR\Gaseq-RS.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UninstallKey}" "DisplayName" "Gaseq-RS"
  WriteRegStr HKCU "${UninstallKey}" "DisplayVersion" "${ReleaseVersion}"
  WriteRegStr HKCU "${UninstallKey}" "DisplayIcon" "$INSTDIR\Gaseq-RS.exe"
  WriteRegStr HKCU "${UninstallKey}" "UninstallString" '$"$INSTDIR\uninstall.exe$"'
  WriteRegStr HKCU "${UninstallKey}" "InstallLocation" "$INSTDIR"
SectionEnd

Section "Uninstall"
  SetRegView 64
  Delete "$SMPROGRAMS\Gaseq RS\Gaseq-RS.lnk"
  RMDir "$SMPROGRAMS\Gaseq RS"
  DeleteRegKey HKCU "${UninstallKey}"
  !include "${UninstallFiles}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
