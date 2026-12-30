[Setup]
AppName=GITTOR
AppVersion=0.1.1
DefaultDirName={autopf}\GITTOR
OutputDir=..
OutputBaseFilename=gittor-windows-setup
PrivilegesRequired=admin
ChangesEnvironment=yes
[Files]
Source: "..\target\release\gittor.exe"; DestDir: "{app}"
[Registry]
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: not InPath
[Run]
Filename: "{cmd}"; Parameters: "/c winget install -e --id Git.Git --accept-package-agreements --accept-source-agreements & winget install -e --id 7zip.7zip & winget install -e --id aria2.aria2"; StatusMsg: "Installing Git, 7-Zip and aria2..."
[Code]
function InPath: Boolean;
var P: string;
begin
  Result := RegQueryStringValue(HKLM, 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'Path', P) and (Pos(ExpandConstant('{app}'), P) > 0);
end;
