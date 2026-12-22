[Setup]
AppId=Gaseq-RS
AppName=Gaseq-RS
AppVersion={#ReleaseVersion}
DefaultDirName={code:DefaultInstallDir}
DefaultGroupName=Gaseq RS
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\Gaseq-RS.exe
OutputDir={#OutputDir}
OutputBaseFilename=Gaseq-RS-v{#ReleaseVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: en; MessagesFile: "compiler:Default.isl"
#ifdef ChineseIsl
Name: zh; MessagesFile: "{#ChineseIsl}"
#endif

[Messages]
#ifndef ChineseIsl
en.WelcomeLabel1=Welcome to Gaseq-RS Setup / 欢迎安装 Gaseq-RS
#endif

[CustomMessages]
en.DesktopTask=Create a desktop shortcut / 创建桌面快捷方式
en.LaunchApp=Launch Gaseq-RS / 启动 Gaseq-RS
#ifdef ChineseIsl
zh.DesktopTask=创建桌面快捷方式
zh.LaunchApp=启动 Gaseq-RS
#endif

[Tasks]
Name: desktopicon; Description: "{cm:DesktopTask}"; Flags: unchecked

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Gaseq-RS"; Filename: "{app}\Gaseq-RS.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Gaseq-RS"; Filename: "{app}\Gaseq-RS.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Gaseq-RS.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent; Check: HasWebView2

[Code]
const
  WebView2Key = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebView2Url = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';

function DefaultInstallDir(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{autopf}\Gaseq RS')
  else
    Result := ExpandConstant('{localappdata}\Programs\Gaseq RS');
end;

function HasRuntimeVersion(RootKey: Integer): Boolean;
var
  Version: String;
  PackedVersion: Int64;
begin
  Result := RegQueryStringValue(RootKey, WebView2Key, 'pv', Version) and
    StrToVersion(Version, PackedVersion) and (PackedVersion > 0);
end;

function HasWebView2: Boolean;
begin
  Result := (GetEnv('WEBVIEW2_BROWSER_EXECUTABLE_FOLDER') <> '') or
    HasRuntimeVersion(HKLM32) or HasRuntimeVersion(HKLM64) or HasRuntimeVersion(HKCU);
end;

procedure InitializeWizard;
var
  ErrorCode: Integer;
begin
  if HasWebView2 then
    exit;
  Log('Microsoft Edge WebView2 Runtime missing. Download: ' + WebView2Url);
  if not WizardSilent then
    if SuppressibleMsgBox(
      '未找到 Microsoft Edge WebView2 运行时。首次启动前请安装 Evergreen 运行时。是否打开微软下载页面？' + #13#10#13#10 +
      'Microsoft Edge WebView2 Runtime is missing. Install the Evergreen Runtime before first launch. Open the Microsoft download page?' + #13#10#13#10 +
      WebView2Url, mbInformation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      ShellExecAsOriginalUser('open', WebView2Url, '', '', SW_SHOWNORMAL, ewNoWait, ErrorCode);
end;
