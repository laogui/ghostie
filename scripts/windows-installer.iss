; Build with scripts/package-windows.ps1 and Inno Setup 6.
[Setup]
AppId={{D3E1236E-4291-4B30-B1E4-BA4F0B58ED43}
AppName=Ghostie
AppVersion={#AppVersion}
AppPublisher=Ghostie contributors
AppPublisherURL=https://github.com/laogui/ghostie
DefaultDirName={localappdata}\Programs\Ghostie
DefaultGroupName=Ghostie
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
LicenseFile={#SourceDir}\LICENSE.txt
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\Ghostie.exe
OutputDir={#OutputDir}
OutputBaseFilename=Ghostie-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#SourceDir}\Ghostie.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Ghostie"; Filename: "{app}\Ghostie.exe"
Name: "{autodesktop}\Ghostie"; Filename: "{app}\Ghostie.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Ghostie.exe"; Description: "Launch Ghostie"; Flags: nowait postinstall skipifsilent
