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
;
; The code is at the end. It looks at the PC, stops lazymkv, and after the files makes the tasks and starts lazymkv
; again (the design, 5.3). The decisions are not here but in lazymkvctl setup and lazymkv.exe: the code runs them, goes
; by their exit codes and shows what they write (docs/phase5/tasks-and-setup.md). Setup ends with 0; 7 for a refusal,
; with nothing changed; 5 for files that could not be replaced, also after "Cancel" in Inno Setup's box for a file that
; another program holds; or 100 and 101 (NoTasks and NotStarted). Inno Setup's other codes stay possible: 1 for a wrong
; Windows, or when Setup or a removal is open already, 2 for Cancel, and 3 and 4 for a fatal error.
;
; While lazymkv works on a disc, a box asks whether to wait for it, and a small window then stands there until lazymkv
; has stopped or somebody presses "Not now". That ends the run as a refusal does. A silent run asks nothing and never
; waits: a disc in work refuses it.
;
; The uninstaller runs the same code (the design, 5.7). It looks, asks whether the user's data goes too, stops lazymkv
; and removes the tasks. Then lazymkvctl setup undo deletes what lazymkv made itself, and Inno Setup the files. It has
; two codes: 0, and 1 for a removal that was broken off, with no file deleted. A silent one asks nothing. It keeps the
; user's data unless it has the switch /ALL.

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
; While one of the two is open already, Setup shows the first of these, where OK looks again, and the code of the
; uninstaller the second one, where OK ends it. Without an AppMutex Inno Setup shows neither for anything else.
SetupAppRunningError=lazymkv's Setup or its removal is open already. Finish that first, then click OK.
UninstallAppRunningError=lazymkv's Setup or its removal is open already. Finish that first.
; Asked on the page before the installation only: a refusal ends without a question, and nothing can be cancelled later.
ExitSetupMessage=Nothing has been changed. You can run Setup again at any time.%n%nExit Setup?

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

[Code]
const
  // The files are there, and the tasks are not.
  NoTasks = 100;
  // The files and the tasks are there, and the engine did not start.
  NotStarted = 101;
  // The title of the box while a disc is in work.
  DiscInWork = 'lazymkv is working on a disc';

var
  // The lazymkvctl.exe that this run calls: for Setup the new one, which it unpacks into its own temporary folder, and
  // for the uninstaller the installed one.
  Ctl: String;
  // Whether this run shows no window and asks nothing.
  Quiet: Boolean;
  // Whether a stop was asked for and lazymkv was not started after it.
  MustStart: Boolean;
  // Whether Windows' list of apps had lazymkv before this run.
  WasInstalled: Boolean;
  // Whether the files have begun to change, and whether the steps after them are through, well or not.
  FilesBegun, Finished: Boolean;
  // The exit code of a run that got to its end, and the text of its last page.
  EndCode: Integer;
  LastPage: String;
  // The page with the line of the step that runs, before the files.
  StepPage: TOutputMarqueeProgressWizardPage;
  // Whether a removal takes the user's settings, list of discs and passwords too.
  DataToo: Boolean;
  // What a removal could not delete beside the files, one line each.
  NotDeleted: String;
  // The small window that waits for lazymkvctl, nil while there is none, and its button, nil while it has none.
  WaitForm: TSetupForm;
  WaitButton: TNewButton;
  // The file in which lazymkvctl answers that window, how many names for it this run has used, and its lines.
  AnswerFile: String;
  AnswerFiles: Integer;
  Answer: TArrayOfString;
  // How often the window has looked for the answer, since it opened or since "Not now".
  Looks: Integer;
  // Whether "Not now" was pressed in that window, and whether it may close.
  NotNow, WaitOver: Boolean;
  // Whether this run ends because somebody chose "Not now", there or in the box before it, and lazymkv goes on.
  PutOff: Boolean;

function GetCurrentProcessId: DWORD; external 'GetCurrentProcessId@kernel32.dll stdcall';

function SetTimer(Wnd: HWND; Id: UINT_PTR; Elapse: UINT; Proc: NativeInt): UINT_PTR;
external 'SetTimer@user32.dll stdcall';

function KillTimer(Wnd: HWND; Id: UINT_PTR): BOOL; external 'KillTimer@user32.dll stdcall';

function GetKeyState(Key: Integer): Integer; external 'GetKeyState@user32.dll stdcall';

// Whether the key with this number of Windows is held down. Windows' answer has 16 bits, and the highest one says it.
function IsDown(const Key: Integer): Boolean;
begin
  Result := (GetKeyState(Key) and $8000) <> 0;
end;

// Shows which step runs. Setup shows it on StepPage before the files and above the bar after them, and only one of the
// two is ever seen. The uninstaller has one window, and none before usUninstall and after the files: the line is then
// left out, since no exception may come out of here.
procedure ShowLine(const Line: String);
begin
  if IsUninstaller then begin
    try
      UninstallProgressForm.StatusLabel.Caption := Line;
    except
      Log('No window shows this line: ' + Line);
    end;
  end else begin
    StepPage.SetText(Line, '');
    WizardForm.StatusLabel.Caption := Line;
  end;
end;

// Writes Text to the log, and shows it in a box unless this run is silent. After "Not now" nothing went wrong, so that
// box has another sign.
procedure Say(const Text: String);
begin
  Log(Text);
  if Quiet then
    Exit;
  if PutOff then
    MsgBox(Text, mbInformation, MB_OK)
  else
    MsgBox(Text, mbError, MB_OK);
end;

// The sentence for a program of ours that did not start, or that failed without a word.
function CouldNotRun(const Exe: String): String;
begin
  Result := 'A part of lazymkv, ' + ExtractFileName(Exe) +
    ', could not run. Windows or a virus scanner may have blocked it.';
end;

// Runs one of our programs hidden and waits for its end. False when it did not start, and then Code is 1, as for one
// that failed. Said is what it wrote, lines joined by #13#10, or the sentence of CouldNotRun when it failed and wrote
// nothing. All of it goes to the log. No exception comes out of it.
function RunOurs(const Exe, Words: String; var Code: Integer; var Said: String): Boolean;
var
  Output: TExecOutput;
  Errors: String;
begin
  Said := '';
  Log('Running ' + Exe + ' ' + Words);
  try
    Result := ExecAndCaptureOutput(Exe, Words, '', SW_HIDE, ewWaitUntilTerminated, Code, Output);
    if Result then begin
      Said := StringJoin(#13#10, Output.StdOut);
      Errors := StringJoin(#13#10, Output.StdErr);
      Log('It ended with the code ' + IntToStr(Code) + ' and wrote: ' + Said);
      if Errors <> '' then
        Log('Its standard error: ' + Errors);
    end else
      Log('It could not be started. Windows gave the code ' + IntToStr(Code) + ': ' + SysErrorMessage(Code));
  except
    Result := False;
    Log('It could not be run: ' + GetExceptionMessage);
  end;
  if not Result then
    Code := 1;
  if (Code <> 0) and (Said = '') then
    Said := CouldNotRun(Exe);
end;

// Starts lazymkv when it was stopped and not started since (IN-R8), up to 3 minutes. '' unless that failed, else what
// lazymkvctl says. Only "Not now" shows that, and for all others it goes to the log only. lazymkvctl expects the engine
// of its own version. So in an update that is broken off early it takes the engine of before for a failure, although
// that runs again, as it should. The installed lazymkvctl is not asked in its place: one of an early build does not
// know the command.
function StartAgain: String;
var
  Code: Integer;
  Said: String;
begin
  Result := '';
  if not MustStart then
    Exit;
  MustStart := False;
  ShowLine('Starting lazymkv');
  RunOurs(Ctl, 'setup start', Code, Said);
  if (Code <> 0) and (Pos('Another version of lazymkv answers', Said) = 0) then
    Result := Said;
end;

// Asks what to do about the disc in work. Said is lazymkvctl's sentence about it. The result is the switch for another
// stop, or '' for "Not now". Esc, X and a box that could not be shown mean "Not now" too.
function AskAboutDisc(const Removal: Boolean; const Said: String): String;
var
  Button: Integer;
begin
  Result := '';
  if Removal then
    Button := TaskDialogMsgBox(DiscInWork, Said, mbConfirmation, MB_YESNOCANCEL, ['Wait',
      'Stop now'#10'lazymkv gives up the disc it is working on. You can put it in again later.', 'Not now'], 0)
  else
    Button := TaskDialogMsgBox(DiscInWork, Said, mbConfirmation, MB_OKCANCEL, ['Wait', 'Not now'], 0);
  Log('The box about the disc in work gave ' + IntToStr(Button));
  if (Button = IDOK) or (Button = IDYES) then
    Result := '--wait'
  else if Button = IDNO then
    Result := '--force';
end;

// Asks the lazymkvctl that answers in AnswerFile to end. It looks for this file four times a second.
procedure EndTheStop;
begin
  if not SaveStringToFile(AnswerFile + '.end', '', False) then
    Log('This file could not be written: ' + AnswerFile + '.end');
end;

// "Not now" in the waiting window. The window stays until lazymkvctl has ended, or lazymkv would be started while it
// is still asked to stop.
procedure PressNotNow(Sender: TObject);
begin
  if NotNow or (WaitButton = nil) then
    Exit;
  // The window takes the letter N alone for Alt+N, and a stray one must not end a wait of hours.
  if IsDown($4E) and not IsDown($12) then begin
    Log('The letter N without Alt does not press "Not now".');
    Exit;
  end;
  Log('"Not now" was pressed.');
  NotNow := True;
  Looks := 0;
  WaitButton.Enabled := False;
  EndTheStop;
end;

// Asked before the waiting window closes, whoever closes it. X and Esc are "Not now".
procedure MayItClose(Sender: TObject; var CanClose: Boolean);
begin
  CanClose := WaitOver;
  if not WaitOver then
    PressNotNow(Sender);
end;

// Windows calls this twice a second while the waiting window is open, and perhaps once more after KillTimer. The answer
// can be read as soon as lazymkvctl has ended. After "Not now" that has 15 seconds, and the file itself has 30 to
// appear. An exception must neither get out nor leave the window open.
procedure LookForAnswer(Wnd: HWND; Msg: UINT; Id: UINT_PTR; Time: DWORD);
begin
  if WaitForm = nil then
    Exit;
  try
    Looks := Looks + 1;
    if LoadStringsFromFile(AnswerFile, Answer) then
      WaitOver := True
    else if NotNow then
      WaitOver := Looks >= 30
    else
      WaitOver := (Looks >= 60) and not FileExists(AnswerFile);
  except
    Log('The look for the answer failed: ' + GetExceptionMessage);
    WaitOver := True;
  end;
  if WaitOver then
    WaitForm.Close;
end;

// Runs lazymkvctl setup stop with Words and shows a small window with Text until it has ended, which can take hours.
// With MayEnd the window has the button "Not now". Without it nobody can close the window. False when "Not now" was
// pressed. Code and Said are as those of RunOurs, and a program that ended without an answer has failed too.
function WaitForStop(const Words, Text: String; const MayEnd: Boolean; var Code: Integer; var Said: String): Boolean;
var
  All: String;
  Timer: UINT_PTR;
  Shown: TNewStaticText;
  Height, At: Integer;
begin
  Result := True;
  Said := '';
  SetArrayLength(Answer, 0);
  Looks := 0;
  NotNow := False;
  WaitOver := False;
  // No name twice, since the file that ends one stop would end the next one too.
  AnswerFiles := AnswerFiles + 1;
  AnswerFile := ExpandConstant('{tmp}\stop-') + IntToStr(AnswerFiles) + '.txt';
  All := 'setup stop --watch ' + IntToStr(GetCurrentProcessId) + ' ' + Words + ' --answer "' + AnswerFile + '"';
  Log('Running ' + Ctl + ' ' + All);
  if not Exec(Ctl, All, '', SW_HIDE, ewNoWait, Code) then begin
    Log('It could not be started. Windows gave the code ' + IntToStr(Code) + ': ' + SysErrorMessage(Code));
    Code := 1;
    Said := CouldNotRun(Ctl);
    Exit;
  end;
  try
    // Room for three lines of text, and the button below them.
    Height := 72;
    if MayEnd then
      Height := 108;
    WaitForm := CreateCustomForm(400, Height, True, True);
    try
      WaitForm.OnCloseQuery := @MayItClose;
      if not MayEnd then
        WaitForm.BorderIcons := [];
      Shown := TNewStaticText.Create(WaitForm);
      Shown.Parent := WaitForm;
      Shown.Left := ScaleX(16);
      Shown.Top := ScaleY(16);
      Shown.Width := WaitForm.ClientWidth - ScaleX(2 * 16);
      Shown.WordWrap := True;
      Shown.Caption := Text;
      // The text has the focus, not the button. So a key that is still held from the box, or a stray one hours later,
      // presses nothing, and a screen reader reads the text.
      WaitForm.ActiveControl := Shown;
      if MayEnd then begin
        WaitButton := TNewButton.Create(WaitForm);
        WaitButton.Parent := WaitForm;
        WaitButton.Caption := '&Not now';
        WaitButton.Width := WaitForm.CalculateButtonWidth([WaitButton.Caption]);
        WaitButton.Height := ScaleY(23);
        WaitButton.Left := WaitForm.ClientWidth - ScaleX(16) - WaitButton.Width;
        WaitButton.Top := WaitForm.ClientHeight - ScaleY(12) - WaitButton.Height;
        WaitButton.Cancel := True;
        WaitButton.OnClick := @PressNotNow;
      end;
      if IsUninstaller then begin
        WaitForm.Caption := UninstallProgressForm.Caption;
        WaitForm.FlipAndCenterIfNeeded(True, UninstallProgressForm, False);
      end else begin
        WaitForm.Caption := WizardForm.Caption;
        WaitForm.FlipAndCenterIfNeeded(True, WizardForm, False);
      end;
      Timer := SetTimer(0, 0, 500, CreateCallback(@LookForAnswer));
      if Timer = 0 then
        RaiseException('Windows gave no timer.');
      try
        WaitForm.ShowModal;
      finally
        KillTimer(0, Timer);
      end;
    finally
      WaitForm.Free;
      WaitForm := nil;
      WaitButton := nil;
    end;
  except
    Log('The waiting window failed: ' + GetExceptionMessage);
  end;
  if GetArrayLength(Answer) > 0 then begin
    Code := StrToIntDef(Answer[0], 1);
    for At := 1 to GetArrayLength(Answer) - 1 do begin
      if At > 1 then
        Said := Said + #13#10;
      Said := Said + Answer[At];
    end;
  end else begin
    // One that still runs, or that Windows starts only now, must not stop lazymkv later.
    Code := 1;
    EndTheStop;
  end;
  if (Code <> 0) and (Said = '') and not NotNow then
    Said := 'lazymkv did not say whether it stopped.';
  Log('The wait ended with the code ' + IntToStr(Code) + ': ' + Said);
  Result := not NotNow;
end;

// Stops lazymkv, for an update or, with Removal, for its removal. '' when it has stopped, else the sentence to end
// with. The caller then calls StartAgain, since a stop that failed can have ended a part of lazymkv. Each lazymkvctl
// ends when this program does, and the engine then takes a waiting stop back.
function StopIt(const Removal: Boolean): String;
var
  Remove, Text, Way, Said: String;
  Code: Integer;
  GoesOn: Boolean;
begin
  Result := '';
  ShowLine('Stopping lazymkv');
  Remove := '';
  Text := 'lazymkv is finishing its current step. Then the update goes on by itself. You can use this PC meanwhile.';
  if Removal then begin
    Remove := ' --remove';
    Text := 'lazymkv is finishing its current step. Then the removal goes on by itself. You can use this PC meanwhile.';
  end;
  MustStart := True;
  RunOurs(Ctl, 'setup stop --watch ' + IntToStr(GetCurrentProcessId) + Remove, Code, Said);
  if Code = 3 then begin
    // It works on a disc, so nothing was stopped.
    MustStart := False;
    if not Quiet then begin
      Way := AskAboutDisc(Removal, Said);
      // This stop may end lazymkv, also in the very second in which "Not now" is pressed.
      MustStart := Way <> '';
      GoesOn := False;
      if Way = '--force' then
        GoesOn := WaitForStop('--force' + Remove,
          'lazymkv gives up the disc and stops. This can take some minutes.', False, Code, Said)
      else if Way <> '' then
        GoesOn := WaitForStop('--wait' + Remove, Text, True, Code, Said);
      if not GoesOn then begin
        Code := 3;
        // It goes on only when it runs.
        Said := StartAgain;
        if Said = '' then begin
          Said := 'Nothing was changed, and lazymkv goes on with the disc. Run this file again at any time.';
          if Removal then
            Said := 'Nothing was removed, and lazymkv goes on with the disc.';
          PutOff := True;
        end;
      end;
    end;
  end;
  if Code <> 0 then
    Result := Said;
end;

// Who lazymkv is installed for, as the page before the installation says it: ' for ' and the name of the user.
// lazymkvctl is asked for the name, since with Windows' "Administrator protection" Setup runs as a hidden account.
// '' when there is no answer, and then the page names nobody: that is no reason to stop (AP-R15).
function ForTheUser: String;
var
  Said: String;
  Code: Integer;
begin
  Result := '';
  try
    ExtractTemporaryFile('lazymkvctl.exe');
    RunOurs(Ctl, 'setup who', Code, Said);
    if (Code = 0) and (Said <> '') then
      Result := ' for ' + Said;
  except
    Log('Setup could not ask who the user is: ' + GetExceptionMessage);
  end;
end;

// Looks whether lazymkv can be installed here, and changes nothing. '' when it can, else the sentence to end with.
function LookAtPC: String;
var
  Folder, Installed, Words, Said: String;
  Code: Integer;
begin
  Result := '';
  // No page asks for a folder, but the switch /DIR= sets one all the same.
  Folder := ExpandConstant('{commonpf64}\lazymkv');
  if not PathSame(RemoveBackslashUnlessRoot(WizardDirValue), Folder) then begin
    Result := 'lazymkv can only be installed in ' + Folder + '.';
    Exit;
  end;
  ShowLine('Looking at this PC');
  // Only an installation by Setup has this entry (IN-R7).
  Installed := '';
  WasInstalled := RegQueryStringValue(HKLM64, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\lazymkv_is1',
    'DisplayVersion', Installed);
  Words := 'setup check';
  if Installed <> '' then
    Words := Words + ' --installed ' + AddQuotes(Installed);
  ExtractTemporaryFile('lazymkvctl.exe');
  RunOurs(Ctl, Words, Code, Said);
  if Code <> 0 then
    Result := Said;
end;

// IN-R18: Inno Setup says nothing about a file of [InstallDelete] that it could not delete. That is no failure, since
// no program of this version reads the file.
procedure LookAfterRetired(const Name: String);
begin
  if FileExists(ExpandConstant('{app}\') + Name) then
    Log('A file that this version no longer has could not be deleted: ' + Name);
end;

// One call for each line of the list, made as the entries of [InstallDelete] are.
procedure LookAfterAllRetired;
begin
#sub LookAfterOne
  #define RetiredLine = Trim(FileRead(RetiredFile))
  #if RetiredLine != ""
  LookAfterRetired('{#RetiredLine}');
  #endif
#endsub
#for {RetiredFile = FileOpen(Retired); RetiredFile && !FileEof(RetiredFile); ""} LookAfterOne
#if RetiredFile
  #expr FileClose(RetiredFile)
#endif
end;

// The sentence for files that have begun to change and steps that are not through.
function DidNotFinish: String;
begin
  if WasInstalled then
    Result := 'The update did not finish. Run this file again.'
  else
    Result := 'The installation did not finish. Run this file again.';
end;

// The steps after the files. A failure takes nothing back: the last page has the reason (IN-R13), and running Setup
// again goes on from there. EndCode is set before each step and LastPage before the first, so both also hold when a
// step raises an exception.
procedure SetUpAndStart;
var
  Code: Integer;
  Said: String;
begin
  EndCode := NoTasks;
  LastPage := DidNotFinish;
  LookAfterAllRetired;
  ShowLine('Setting up the start at sign-in');
  RunOurs(ExpandConstant('{app}\bin\lazymkv.exe'), '--install-tasks --quiet', Code, Said);
  if Code <> 0 then begin
    LastPage := Said + #13#10#13#10 + 'Run this file again.';
    StartAgain;
  end else begin
    EndCode := NotStarted;
    ShowLine('Starting lazymkv');
    RunOurs(Ctl, 'setup start', Code, Said);
    MustStart := False;
    if Code <> 0 then
      LastPage := Said
    else begin
      EndCode := 0;
      LastPage := 'lazymkv is installed. You''ll find it in the Start menu and as an icon beside the clock.';
      // It has two sentences for the code 0, and only this one belongs on the page.
      if Pos('still starting', Said) > 0 then
        LastPage := LastPage + ' ' + Said;
    end;
  end;
  Log('The last page: ' + LastPage);
  Finished := True;
end;

function InitializeSetup: Boolean;
begin
  Quiet := WizardSilent;
  Ctl := ExpandConstant('{tmp}\lazymkvctl.exe');
  Result := True;
end;

procedure InitializeWizard;
begin
  StepPage := CreateOutputMarqueeProgressPage(SetupMessage(msgWizardReady), '');
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpReady then begin
    WizardForm.ReadyLabel.Caption := 'lazymkv will be installed' + ForTheUser + ' on this PC. It starts by itself ' +
      'when you sign in. It also needs MakeMKV, a program of another maker. lazymkv shows you how to get it.';
    WizardForm.AdjustLabelHeight(WizardForm.ReadyLabel);
  end else if CurPageID = wpPreparing then begin
    // Inno Setup shows its error sign on this page before it calls this, and hides it again before the next look at the
    // PC. After "Not now" nothing failed (IN-E10).
    if PutOff then
      WizardForm.PreparingErrorBitmapImage.Visible := False;
  end else if CurPageID = wpFinished then begin
    WizardForm.FinishedLabel.Caption := LastPage;
    WizardForm.AdjustLabelHeight(WizardForm.FinishedLabel);
  end;
end;

// Everything before the first change. Only a refusal here ends Setup with 7, and an exception that got out would not
// (IN-R6). Only the unpacking of lazymkvctl.exe is known to raise one.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  // Setup can come here again, by "Back" on the page that ends a run.
  PutOff := False;
  try
    StepPage.Show;
    try
      Result := LookAtPC;
      if Result = '' then
        Result := StopIt(False);
      if Result <> '' then
        StartAgain;
    finally
      StepPage.Hide;
    end;
  except
    Log('Setup could not go on: ' + GetExceptionMessage);
    Result := CouldNotRun(Ctl);
    StartAgain;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    FilesBegun := True
  else if CurStep = ssPostInstall then
    SetUpAndStart;
end;

function GetCustomSetupExitCode: Integer;
begin
  Result := EndCode;
end;

// Always runs, also after a refusal and after a file that could not be replaced.
procedure DeinitializeSetup;
begin
  // The start comes first. The box waits for a click, and lazymkv would stay stopped until then; and somebody who runs
  // the file again, as it says, would find this Setup still open for as long as the start takes.
  StartAgain;
  if FilesBegun and not Finished then
    Say(DidNotFinish);
end;

// Inno Setup takes the names of SetupMutex for Setup alone, so the uninstaller looks for them and takes them itself.
// They are free again when it ends.
function InitializeUninstall: Boolean;
begin
  Quiet := UninstallSilent;
  Ctl := ExpandConstant('{app}\bin\lazymkvctl.exe');
  Result := not CheckForMutexes('lazymkv-setup,Global\lazymkv-setup');
  if Result then begin
    CreateMutex('lazymkv-setup');
    CreateMutex('Global\lazymkv-setup');
  end else
    Say(SetupMessage(msgUninstallAppRunningError));
end;

// Looks whether lazymkv can be removed, and changes nothing. '' when it can, else the sentence to end with.
function LookAtRemoval: String;
var
  Said: String;
  Code: Integer;
begin
  Result := '';
  if not FileExists(Ctl) or not FileExists(ExpandConstant('{app}\bin\lazymkv.exe')) then begin
    Result := 'A part of lazymkv is missing, so it can''t be removed. Run its Setup again, then remove it.';
    Exit;
  end;
  RunOurs(Ctl, 'setup check --remove', Code, Said);
  if Code <> 0 then
    Result := Said;
end;

// Asks whether the user's data goes too. A silent run asks nothing and takes the switch /ALL alone for "Yes".
function DataGoesToo: Boolean;
var
  At: Integer;
begin
  Result := False;
  if Quiet then begin
    for At := 1 to ParamCount do
      if CompareText(ParamStr(At), '/ALL') = 0 then
        Result := True;
  end else
    Result := SuppressibleMsgBox(
      'Also delete your settings, lazymkv''s list of discs, and the stored passwords?' + #13#10#13#10 +
      'Your movies and shows stay where they are in any case, and so do unfinished rips.',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

// The steps before the files. '' when the files can go, else the sentence to end with: until the tasks are gone no file
// is deleted, and the removal can be broken off. After that it goes on in any case. What could not be deleted then is
// kept in NotDeleted (IN-R23).
function TakeAway: String;
var
  App, Words, Said, Again: String;
  Code: Integer;
begin
  Result := StopIt(True);
  if Result <> '' then
    Exit;
  // Inno Setup's own line for the rest, which it does not set again.
  ShowLine(FmtMessage(SetupMessage(msgStatusUninstalling), ['lazymkv']));
  App := ExpandConstant('{app}\bin\lazymkv.exe');
  RunOurs(App, '--remove-tasks --quiet', Code, Said);
  if Code <> 0 then begin
    Result := Said;
    // It takes back nothing of what it did before the step that failed, and lazymkv stays installed. So the tasks are
    // made again. What this says goes to the log only.
    RunOurs(App, '--install-tasks --quiet', Code, Again);
    Exit;
  end;
  MustStart := False;
  Words := 'setup undo';
  if DataToo then
    Words := Words + ' --all';
  // It says itself what it left, but not when it never ran.
  if not RunOurs(Ctl, Words, Code, Said) and DataToo then
    Said := Said + #13#10 + 'Your settings, lazymkv''s list of discs and the stored passwords are still there.';
  if Code <> 0 then
    NotDeleted := Said;
end;

// A refusal comes only in the first two of these steps, before the files. There Abort ends the uninstaller with 1.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Refusal: String;
begin
  Refusal := '';
  if CurUninstallStep = usAppMutexCheck then begin
    Refusal := LookAtRemoval;
    if Refusal = '' then
      DataToo := DataGoesToo;
  end else if CurUninstallStep = usUninstall then
    Refusal := TakeAway
  else if (CurUninstallStep = usPostUninstall) and (NotDeleted <> '') then
    Say(NotDeleted);
  if Refusal <> '' then begin
    // As in DeinitializeSetup, the start comes before the box.
    StartAgain;
    Say(Refusal);
    Abort;
  end;
end;

// Always runs. It has something to start only after an exception that nobody foresaw.
procedure DeinitializeUninstall;
begin
  StartAgain;
end;
