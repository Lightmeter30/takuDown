[Setup]
AppId=Lightmeter30.takuDown
AppName=takuDown
AppVersion={#AppVersion}
AppPublisher=Lightmeter30
AppPublisherURL=https://github.com/Lightmeter30/takuDown
DefaultDirName={localappdata}\Programs\takuDown
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\.local\taku.ico
UninstallDisplayIcon={app}\takuDown.exe
OutputDir=..\dist
OutputBaseFilename=takuDown-Windows-x64-Setup
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\.local\installer\takuDown-v{#AppVersion}-Windows-x64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\takuDown"; Filename: "{app}\takuDown.exe"
