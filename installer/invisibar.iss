; Installs for the current user only, so no admin rights are needed. Built by build.ps1.
#define Exe "..\target\release\invisibar.exe"
#define Version GetStringFileInfo(Exe, "ProductVersion")

[Setup]
AppId={{0C0B2C0E-6B0A-4C0B-9C5E-5B8B7B1F3D52}
AppName=Invisibar
AppVersion={#Version}
AppVerName=Invisibar {#Version}
AppPublisher=Invisibar
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Invisibar
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
DisableDirPage=yes
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.22000
WizardStyle=modern dynamic windows11
WizardSmallImageFile=..\assets\logo.png
WizardSmallImageFileDynamicDark=..\assets\logo.png
SetupIconFile=..\assets\invisibar.ico
UninstallDisplayIcon={app}\invisibar.exe
OutputDir=..\dist
OutputBaseFilename=Invisibar-{#Version}-setup
Compression=lzma2/max
SolidCompression=yes
; Explorer holds the DLL. Never ask to close it: PrepareToInstall moves the file out of the way instead.
CloseApplications=no
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
en.Autostart=Start with Windows
de.Autostart=Mit Windows starten

[Tasks]
; Only offered once. Later the switch in the settings decides.
Name: "autostart"; Description: "{cm:Autostart}"; Check: IsFirstInstall

[Files]
Source: "{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\invisibar_hook.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Invisibar"; Filename: "{app}\invisibar.exe"

[Run]
Filename: "{app}\invisibar.exe"; Parameters: "--autostart on"; Tasks: autostart; Flags: runhidden
Filename: "{app}\invisibar.exe"; Description: "{cm:LaunchProgram,Invisibar}"; Flags: postinstall nowait skipifsilent
Filename: "{app}\invisibar.exe"; Parameters: "--background"; Flags: nowait skipifnotsilent

[Code]
var
  FirstInstall: Boolean;

function InitializeSetup: Boolean;
begin
  FirstInstall := not RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{0C0B2C0E-6B0A-4C0B-9C5E-5B8B7B1F3D52}_is1');
  Result := True;
end;

function IsFirstInstall: Boolean;
begin
  Result := FirstInstall;
end;

procedure RunApp(Parameters: String);
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\invisibar.exe')) then
    Exec(ExpandConstant('{app}\invisibar.exe'), Parameters, '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ Deletes DLLs left over from earlier updates. Those still in use stay until next time. }
procedure DeleteOldDlls;
var
  Found: TFindRec;
begin
  if FindFirst(ExpandConstant('{app}\*.old'), Found) then
  try
    repeat
      DeleteFile(ExpandConstant('{app}\') + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

{ A loaded DLL cannot be deleted or overwritten, but it can be renamed. }
procedure ReleaseDll(TargetFolder: String);
var
  Dll: String;
begin
  Dll := ExpandConstant('{app}\invisibar_hook.dll');
  if FileExists(Dll) and not DeleteFile(Dll) then
    RenameFile(Dll, TargetFolder + '\invisibar_hook.' + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '.old');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RunApp('--quit');
  DeleteOldDlls;
  ReleaseDll(ExpandConstant('{app}'));
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
  begin
    RunApp('--autostart off');
    RunApp('--quit');
    DeleteOldDlls;
    { Into the temp folder, so that the program folder can go away. }
    ReleaseDll(GetEnv('TEMP'));
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Invisibar');
  end;
end;
