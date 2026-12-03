#if Pos("-", Version) > 0
  #define NumericVersion Copy(Version, 1, Pos("-", Version) - 1)
#else
  #define NumericVersion Version
#endif

#if Arch == "arm64"
  #define Architectures "arm64"
#else
  #define Architectures "x64os"
#endif

[Setup]
AppId={{E13419E2-ED22-473D-9C25-0103682E5ABB}
AppName=Nirvana
AppVersion={#Version}
AppPublisher=Blaž Erzar
AppPublisherURL=https://github.com/blazerzar/nirvana
VersionInfoVersion={#NumericVersion}
DefaultDirName={autopf}\Nirvana
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed={#Architectures}
ArchitecturesInstallIn64BitMode={#Architectures}
OutputBaseFilename=Nirvana-{#Version}-windows-{#Arch}-setup
SetupIconFile=..\icons\nirvana.ico
UninstallDisplayName=Nirvana
UninstallDisplayIcon={app}\nirvana.exe
CloseApplications=yes
ChangesEnvironment=yes
WizardStyle=modern dynamic

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Bin}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Nirvana"; Filename: "{app}\nirvana.exe"
Name: "{autodesktop}\Nirvana"; Filename: "{app}\nirvana.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\nirvana.exe"; Description: "{cm:LaunchProgram,Nirvana}"; Flags: nowait postinstall skipifsilent

[Code]
const
  EnvironmentKey = 'Environment';

function PathPosition(Paths, Dir: string): Integer;
begin
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Paths: string;
begin
  if CurStep <> ssPostInstall then
    exit;
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', Paths) then
    Paths := '';
  if PathPosition(Paths, ExpandConstant('{app}')) > 0 then
    exit;
  if (Paths <> '') and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', Paths + ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Paths, Dir: string;
  Position: Integer;
begin
  if CurUninstallStep <> usPostUninstall then
    exit;
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', Paths) then
    exit;
  Dir := ExpandConstant('{app}');
  Position := PathPosition(Paths, Dir);
  if Position = 0 then
    exit;
  Paths := ';' + Paths + ';';
  Delete(Paths, Position, Length(Dir) + 1);
  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', Copy(Paths, 2, Length(Paths) - 2));
end;
