; Inno Setup script for the Irys Player installer. Needs Inno Setup 6.3 or newer.
;
; Assemble the portable folder first, as .github/workflows/release.yml does, then:
;   ISCC.exe /DAppVersion=0.1.0 /DPortableDir=<folder with Irys.exe> irys.iss
;
; Setup installs for the current user unless the user picks all users. It only
; registers file types when the user ticks the task for it, and then Irys is
; only added to "Open with" and to Default apps: Setup never makes it the
; default player. The extensions follow src/player/media.rs, and a test in
; src/data_files.rs keeps them in step.

#ifndef AppVersion
  #error Pass /DAppVersion=x.y.z to ISCC.
#endif
#ifndef PortableDir
  #error Pass /DPortableDir=<folder with Irys.exe and libmpv-2.dll> to ISCC.
#endif
; Windows wants up to four numbers here, without a pre-release suffix.
#ifndef FileVersion
  #define FileVersion AppVersion
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
; Never change the AppId: Windows uses it to find earlier installations.
AppId={{2417500F-F72B-49CA-BD14-3130DF9CCABE}
AppName=Irys Player
AppVersion={#AppVersion}
AppVerName=Irys Player {#AppVersion}
AppPublisher=The Irys Player contributors
AppPublisherURL=https://github.com/Danindu05/irys-media-player
AppSupportURL=https://github.com/Danindu05/irys-media-player/issues
AppUpdatesURL=https://github.com/Danindu05/irys-media-player/releases
VersionInfoVersion={#FileVersion}
DefaultDirName={autopf}\Irys Player
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
LicenseFile=..\..\LICENSE
SetupIconFile=..\..\assets\logo\irys.ico
UninstallDisplayIcon={app}\Irys.exe
UninstallDisplayName=Irys Player
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=Irys-Player-{#AppVersion}-windows-x86_64-setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associate"; Description: "Add Irys Player to ""Open with"" for video, audio and playlist files"; GroupDescription: "File types:"; Flags: unchecked

[Files]
Source: "{#PortableDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Irys Player"; Filename: "{app}\Irys.exe"
Name: "{autodesktop}\Irys Player"; Filename: "{app}\Irys.exe"; Tasks: desktopicon

[Registry]
; A program ID for each kind of file, which opens the file in Irys.
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Video"; ValueType: string; ValueName: ""; ValueData: "Video file"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Video\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Irys.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Video\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Irys.exe"" -- ""%1"""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Audio"; ValueType: string; ValueName: ""; ValueData: "Audio file"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Audio\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Irys.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Audio\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Irys.exe"" -- ""%1"""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Playlist"; ValueType: string; ValueName: ""; ValueData: "Playlist"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Playlist\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Irys.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\IrysPlayer.Playlist\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Irys.exe"" -- ""%1"""; Tasks: associate

; Irys in Default apps, where the user can choose it for some file types.
Root: HKA; Subkey: "Software\Irys Player"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Irys Player"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Plays videos and music"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\Irys.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Irys Player"; ValueData: "Software\Irys Player\Capabilities"; Flags: uninsdeletevalue; Tasks: associate

; Video files: Open with, then Default apps.
Root: HKA; Subkey: "Software\Classes\.3g2\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.3gp\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.asf\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.divx\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.dv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.f4v\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.flv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.h264\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.h265\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.hevc\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ivf\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m2t\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m2v\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mk3d\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mpe\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mxf\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.nut\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ogm\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ogv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.qt\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rm\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.rmvb\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ts\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.vob\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.y4m\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Video"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3g2"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".asf"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".divx"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dv"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".f4v"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".h264"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".h265"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hevc"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ivf"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2t"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2v"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mk3d"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpe"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mts"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mxf"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".nut"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogm"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogv"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".qt"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rm"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rmvb"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".vob"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "IrysPlayer.Video"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".y4m"; ValueData: "IrysPlayer.Video"; Tasks: associate

; Audio files: Open with, then Default apps.
Root: HKA; Subkey: "Software\Classes\.aac\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ac3\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.aif\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.aifc\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.aiff\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.alac\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.amr\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ape\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.au\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.caf\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.dff\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.dsf\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.dts\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.eac3\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.flac\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m4a\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m4b\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mka\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mp2\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mp3\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mpc\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.oga\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.ogg\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.opus\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.spx\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.tta\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.wav\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.weba\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.wma\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.wv\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Audio"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ac3"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aif"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aifc"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aiff"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".alac"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".amr"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ape"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".au"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".caf"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dff"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dsf"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dts"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".eac3"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4b"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mka"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp2"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpc"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".oga"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".spx"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tta"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".weba"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wma"; ValueData: "IrysPlayer.Audio"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wv"; ValueData: "IrysPlayer.Audio"; Tasks: associate

; Playlist files: Open with, then Default apps.
Root: HKA; Subkey: "Software\Classes\.m3u\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Playlist"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.m3u8\OpenWithProgids"; ValueType: string; ValueName: "IrysPlayer.Playlist"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "IrysPlayer.Playlist"; Tasks: associate
Root: HKA; Subkey: "Software\Irys Player\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "IrysPlayer.Playlist"; Tasks: associate

[Run]
Filename: "{app}\Irys.exe"; Description: "{cm:LaunchProgram,Irys Player}"; Flags: nowait postinstall skipifsilent
