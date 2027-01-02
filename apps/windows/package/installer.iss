; Installer untuk Windows, dibuat oleh bundle.sh dengan Inno Setup 6.

#define Root "..\..\.."
; Kosong di build lokal.
#define Version GetEnv("NOTCH_TAIL_VERSION")

[Setup]
; Jangan pernah diganti, karena dari sinilah Windows mengenali pemasangan yang sudah ada.
AppId={{8242EEF1-0B7A-4782-8017-383AC501B700}
AppName=Notch Tail
; Tanpa nomor versi, karena auto-update mengganti versinya tanpa installer ini.
AppVerName=Notch Tail
AppPublisher=ludfiwahyu
AppPublisherURL=https://github.com/ludfiwahyu/notch-tail
; Hanya untuk pengguna ini, di folder yang filenya boleh diganti auto-update tanpa izin admin.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Notch Tail
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyMemo=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Versi pertama yang bisa memberi tahu lagu yang sedang diputar.
MinVersion=10.0.17763
; Aplikasinya ditutup oleh CloseApp.
CloseApplications=no
ShowLanguageDialog=auto
WizardStyle=modern dynamic
WizardImageFile=wizard.png
WizardImageFileDynamicDark=wizard.png
WizardSmallImageFile=icon.png
WizardSmallImageFileDynamicDark=icon.png
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\notch-tail.exe
SolidCompression=yes
OutputDir={#Root}\target
OutputBaseFilename=notch-tail-windows-x64-setup
#if Version != ""
VersionInfoVersion={#Version}
#endif

[Languages]
Name: "indonesian"; MessagesFile: "compiler:Default.isl,indonesian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
indonesian.StillRunning=Notch Tail masih berjalan. Tutup dulu lewat ikonnya di taskbar, lalu coba lagi.
english.StillRunning=Notch Tail is still running. Close it from its icon in the taskbar, then try again.

[Files]
; Versi yang lebih baru, misalnya dari auto-update, tidak ditimpa.
Source: "{#Root}\target\release\notch-tail.exe"; DestDir: "{app}"; Flags: replacesameversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Notch Tail"; Filename: "{app}\notch-tail.exe"

[Run]
Filename: "{app}\notch-tail.exe"; Description: "{cm:LaunchProgram,Notch Tail}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Sisa auto-update.
Type: files; Name: "{app}\notch-tail.old.exe"
Type: files; Name: "{app}\notch-tail.new.exe"

[Code]
const
  // Nama-namanya sama dengan yang di src/app/mod.rs dan src/app/autostart.rs.
  Instance = 'NotchTail';
  CloseMessage = 'NotchTailClose';
  Run = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunName = 'NotchTail';

// Meminta Notch Tail yang sedang berjalan untuk keluar. Hasilnya False bila pengguna membatalkan,
// misalnya karena editor liriknya masih berisi perubahan yang belum disimpan.
function CloseApp: Boolean;
var
  Attempt: Integer;
begin
  repeat
    PostBroadcastMessage(RegisterWindowMessage(CloseMessage), 0, 0);
    for Attempt := 1 to 50 do
      if CheckForMutexes(Instance) then
        Sleep(100);
    Result := not CheckForMutexes(Instance);
  until Result or (SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_RETRYCANCEL,
    IDCANCEL) = IDCANCEL);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not CloseApp then
    Result := CustomMessage('StillRunning');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if Step <> usUninstall then
    exit;
  if not CloseApp then
    Abort;
  // Salinan di folder lain boleh tetap dibuka saat login.
  if RegQueryStringValue(HKCU, Run, RunName, Command)
    and (CompareText(Command, '"' + ExpandConstant('{app}\notch-tail.exe') + '"') = 0) then
    RegDeleteValue(HKCU, Run, RunName);
end;
