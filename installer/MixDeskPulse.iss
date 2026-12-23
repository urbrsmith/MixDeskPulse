#define Product "MixDesk Pulse"
#define Exe "MixDeskPulse.exe"
#define Version GetStringFileInfo(SourcePath + "..\target\release\MixDeskPulse.exe", "ProductVersion")

[Setup]
AppId=urbrsmith.MixDeskPulse
AppName={#Product}
AppVersion={#Version}
AppPublisher=urbrsmith
VersionInfoVersion={#Version}
VersionInfoCopyright=Copyright (c) 2026 urbrsmith
DefaultDirName={localappdata}\Programs\{#Product}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
DisableDirPage=yes
WizardStyle=modern
ShowLanguageDialog=yes
LicenseFile=..\LICENSE
SetupIconFile=MixDeskPulse.ico
UninstallDisplayIcon={app}\{#Exe}
OutputDir=..\dist
OutputBaseFilename=MixDeskPulse-{#Version}-Setup
Compression=lzma2
SolidCompression=yes
CloseApplications=no
UsePreviousTasks=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[CustomMessages]
en.StartTray=Start MixDesk Pulse in the tray when I sign in
ja.StartTray=Windows サインイン時にトレイで自動起動する
en.Quit=Exit MixDesk Pulse from the tray before continuing.
ja.Quit=トレイの右クリックメニューから MixDesk Pulse を終了してください。
en.Clear=Delete settings shared with the standalone version, including volume defaults and exclusions? Choose No to keep them.
ja.Clear=単体版と共有している基準音量や除外設定などを削除しますか？「いいえ」で保持します。

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: "startup"; Description: "{cm:StartTray}"; Flags: unchecked; Check: CanRegister

[Files]
Source: "..\target\release\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README*.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\screenshots\*.png"; DestDir: "{app}\docs\screenshots"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#Product}"; Filename: "{app}\{#Exe}"
Name: "{userdesktop}\{#Product}"; Filename: "{app}\{#Exe}"; Tasks: desktop; Check: DesktopAvailable
Name: "{userstartup}\{#Product}"; Filename: "{app}\{#Exe}"; Parameters: "--tray"; Comment: "MixDesk Pulse - tray at sign-in"; Tasks: startup; Check: CanRegister; Flags: uninsneveruninstall

[Code]
// --------------------
// 旧版や単体版で設定済みの自動起動はアプリ側で管理する。
function CanRegister: Boolean;
begin
  Result := not FileExists(ExpandConstant('{userstartup}\MixDesk Pulse.lnk')) and
            not FileExists(ExpandConstant('{userstartup}\MixDesk.lnk'));
end;

// --------------------
// 同名のデスクトップ項目を上書きしない。
function DesktopAvailable: Boolean;
begin
  Result := not FileExists(ExpandConstant('{userdesktop}\MixDesk Pulse.lnk'));
end;

// --------------------
// 常駐中のプロセスを強制終了せず、更新前に終了を案内する。
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if FindWindowByClassName('MixDesk Pulse') <> 0 then
    Result := CustomMessage('Quit');
end;

// --------------------
// 終了時の設定再作成と実行中のファイル削除を避ける。
function InitializeUninstall: Boolean;
begin
  Result := FindWindowByClassName('MixDesk Pulse') = 0;
  if not Result then
    SuppressibleMsgBox(CustomMessage('Quit'), mbError, MB_OK, IDOK);
end;

// --------------------
// アプリ側で追加された登録も、削除対象の実行ファイルを参照する場合だけ解除する。
procedure RemoveStartup(Name: String);
var
  Shell, Link: Variant;
  Path: String;
begin
  Path := ExpandConstant('{userstartup}\') + Name;
  if not FileExists(Path) then Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(Path);
    if (CompareText(Link.TargetPath, ExpandConstant('{app}\{#Exe}')) = 0) and
       (Link.Arguments = '--tray') and
       ((Link.Description = 'MixDesk Pulse - tray at sign-in') or
        (Link.Description = 'MixDesk - tray at sign-in')) then
      DeleteFile(Path);
  except
    Log(GetExceptionMessage);
  end;
end;

// --------------------
// 削除に同意した場合だけ既知の設定ファイルを消し、他のファイルは残す。
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Dir: String;
begin
  if Step <> usPostUninstall then Exit;
  RemoveStartup('MixDesk Pulse.lnk');
  RemoveStartup('MixDesk.lnk');
  Dir := ExpandConstant('{localappdata}\MixDesk\');
  if UninstallSilent or not DirExists(Dir) then Exit;
  if MsgBox(CustomMessage('Clear'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  DeleteFile(Dir + 'levels.txt');
  DeleteFile(Dir + 'language.txt');
  DeleteFile(Dir + 'position.txt');
  DeleteFile(Dir + 'compact-position.txt');
  DeleteFile(Dir + 'view.txt');
  DeleteFile(Dir + 'taskbar.txt');
  RemoveDir(Dir);
end;
