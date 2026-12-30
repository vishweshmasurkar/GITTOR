Name "GITTOR"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\GITTOR"
RequestExecutionLevel admin
Page instfiles
Section
  SetOutPath $INSTDIR
  File "${EXE}"
  DetailPrint "Installing Git, 7-Zip and aria2..."
  ExecWait 'cmd /c winget install -e --id Git.Git --accept-package-agreements --accept-source-agreements'
  ExecWait 'cmd /c winget install -e --id 7zip.7zip --accept-package-agreements --accept-source-agreements'
  ExecWait 'cmd /c winget install -e --id aria2.aria2 --accept-package-agreements --accept-source-agreements'
  ExecWait `powershell -NoProfile -Command "$$k=Get-Item 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'; $$p=$$k.GetValue('Path','','DoNotExpandEnvironmentNames'); if($$p -notlike '*GITTOR*'){Set-ItemProperty $$k.PSPath Path ($$p+';$INSTDIR') -Type ExpandString}"`
SectionEnd
