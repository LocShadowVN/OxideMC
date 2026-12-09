[Setup]
AppId={{8F9E7D6C-4B3A-4E2F-9C1A-5B6D7E8F9012}
AppName=OxideMC Launcher
AppVersion={#MyAppVersion}
AppPublisher=OxideMC Contributors
AppPublisherURL=https://github.com/LocShadowVN/OxideMC
AppSupportURL=https://github.com/LocShadowVN/OxideMC/issues
DefaultDirName={autopf}\OxideMC
DefaultGroupName=OxideMC
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=oxidemc-{#MyAppVersion}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
UsePreviousAppDir=yes
UsePreviousPrivileges=yes
CloseApplications=yes
CloseApplicationsFilter=*.exe,*.dll
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\oxidemc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\x86_64-pc-windows-msvc\release\oxidemc_native.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\oxide-companion-mod\build\oxide-companion.jar"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\OxideMC Launcher"; Filename: "{app}\oxidemc.exe"
Name: "{autodesktop}\OxideMC Launcher"; Filename: "{app}\oxidemc.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\oxidemc.exe"; Description: "{cm:LaunchProgram,OxideMC Launcher}"; Flags: nowait postinstall skipifsilent
