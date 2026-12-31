; The script of lazymkv's Setup file, lazymkv-<version>-setup.exe, for Inno Setup 7.1.1 (the installer design, part
; 4.2). build.ps1 beside it compiles it and gives it three values: Version, the release's version; Tree, the full path
; of the release tree; and Retired, the full path of the list of files that a release no longer has.
;
; Setup installs the tree as it is. The list of its files is Get-ReleaseFiles in packaging\release\tree.ps1, so no file
; is listed here: this script names only the programs that it calls itself and the one its icons are for.
;
; Setup runs raised. With Windows' "Administrator protection" its account may be a hidden one, so nothing here may be a
; folder or a part of the registry that belongs to one account: common places only, and no {auto...} constant.
;
; Setup and the removal delete only files they name and folders that are empty. lazymkv's data folder is not theirs.

#ifndef Version
  #error Version is not given: this script is compiled by build.ps1
#endif
#ifndef Tree
  #error Tree is not given: this script is compiled by build.ps1
#endif
#ifndef Retired
  #error Retired is not given: this script is compiled by build.ps1
#endif

[Setup]
AppId=lazymkv
AppName=lazymkv
AppVersion={#Version}
AppVerName=lazymkv {#Version}
AppPublisher=lazymkv
AppPublisherURL=https://github.com/krcm0209/lazymkv
; Windows takes numbers alone here: 0.1.0 of 0.1.0-rc.1.
VersionInfoVersion={#Copy(Version, 1, Pos("-", Version + "-") - 1)}
OutputBaseFilename=lazymkv-{#Version}-setup
SetupIconFile=..\..\crates\ui\assets\icons\app.ico
UninstallDisplayName=lazymkv
UninstallDisplayIcon={app}\bin\lazymkv.exe
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
; The first Windows 11.
MinVersion=10.0.22000
PrivilegesRequired=admin
; One folder and no other: an ordinary program can change nothing in it.
DefaultDirName={commonpf64}\lazymkv
UsePreviousAppDir=no
; One page before the installation, the one that Inno Setup calls "Ready to Install", and one after it.
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
DisableReadyMemo=yes
DisableFinishedPage=no
AllowCancelDuringInstall=no
; Inno Setup would otherwise close the programs that have one of the files open, in the middle of a disc too.
CloseApplications=no
RestartApplications=no
RestartIfNeededByRun=no
; The second name is seen from every session of the PC.
SetupMutex=lazymkv-setup,Global\lazymkv-setup
SetupLogging=yes
UninstallLogging=yes
SolidCompression=yes
WizardStyle=modern dynamic

[Messages]
WizardReady=Install lazymkv
FinishedHeadingLabel=lazymkv
ClickFinish=
ConfirmUninstall=Remove lazymkv from this PC?
; Shown for a wrong processor too.
WindowsVersionNotSupported=lazymkv needs Windows 11 on a PC with a 64-bit Intel or AMD processor.
; Shown while another Setup holds SetupMutex.
SetupAppRunningError=lazymkv's Setup or its removal is open already. Finish that first.

; Each folder of the release. Without the flag, a folder that was there before Setup would stay after the removal.
[Dirs]
Name: "{app}"; Flags: uninsalwaysuninstall
Name: "{app}\bin"; Flags: uninsalwaysuninstall
Name: "{app}\resources"; Flags: uninsalwaysuninstall
Name: "{app}\menu-runtime"; Flags: uninsalwaysuninstall
Name: "{app}\menu-runtime\java"; Flags: uninsalwaysuninstall
Name: "{app}\licenses"; Flags: uninsalwaysuninstall

; A file that Setup unpacks early comes first, since with solid compression everything before it is unpacked too.
; ignoreversion replaces every file. Without it one with the same or a newer version number stays, and two builds of
; one version would be mixed.
[Files]
Source: "{#Tree}\bin\lazymkvctl.exe"; Flags: dontcopy
Source: "{#Tree}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{commonprograms}\lazymkv"; Filename: "{app}\bin\lazymkv.exe"

; One entry for each line of the list. FileOpen gives 0 for a file that is not there, and the loop would then end
; without a word, so the file is asked for first.
[InstallDelete]
#if !FileExists(Retired)
  #error the list of retired files is missing
#endif
#define RetiredFile
#define RetiredLine
#sub OneRetired
  #define RetiredLine = Trim(FileRead(RetiredFile))
  #if RetiredLine != ""
Type: files; Name: "{app}\{#RetiredLine}"
  #endif
#endsub
#for {RetiredFile = FileOpen(Retired); RetiredFile && !FileEof(RetiredFile); ""} OneRetired
#if RetiredFile
  #expr FileClose(RetiredFile)
#endif
