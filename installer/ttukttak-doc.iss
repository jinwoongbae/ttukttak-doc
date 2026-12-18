; 뚝딱문서 설치 프로그램 (Inno Setup 7)
; scripts\package.ps1 이 배포 폴더를 만든 뒤 이 스크립트로 설치 파일을 만듭니다.
; 직접 만들 때:  ISCC.exe /DAppVersion=0.1.0 /DSrcDir=..\dist\ttukttak-doc-0.1.0-windows-x64 installer\ttukttak-doc.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SrcDir
  #define SrcDir "..\dist\ttukttak-doc-" + AppVersion + "-windows-x64"
#endif
#define AppName "뚝딱문서"
#define AppExe "ttukttak-doc.exe"
#define ProgHwp "TtukttakDoc.hwp"
#define ProgHwpx "TtukttakDoc.hwpx"
#define ProgDocx "TtukttakDoc.docx"

[Setup]
; 같은 프로그램으로 알아보는 값: 바꾸면 업데이트가 따로 설치됩니다.
AppId={{B3E91C52-7A4D-4F0B-8E26-5C1D9A40F7E3}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=뚝딱문서
AppComments=무료 문서 편집기 (hwp, hwpx, docx)
AppCopyright=GPL-3.0-or-later
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; 기본은 "나만 설치": 관리자 권한 없이 설치됩니다. 모든 사용자용도 고를 수 있습니다.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir=..\dist
OutputBaseFilename=ttukttak-doc-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "바탕화면에 바로가기 만들기"; GroupDescription: "바로가기:"
Name: "assochwp"; Description: "HWP 파일을 더블클릭하면 뚝딱문서로 열기"; GroupDescription: "파일 연결:"; Flags: unchecked
Name: "assochwpx"; Description: "HWPX 파일을 더블클릭하면 뚝딱문서로 열기"; GroupDescription: "파일 연결:"; Flags: unchecked
Name: "assocdocx"; Description: "DOCX 파일을 더블클릭하면 뚝딱문서로 열기"; GroupDescription: "파일 연결:"; Flags: unchecked

[Files]
Source: "{#SrcDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SrcDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SrcDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SrcDir}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SrcDir}\fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; 파일 종류 등록. "연결 프로그램" 목록에는 언제나 들어가고,
; 기본 프로그램으로 바꾸는 것은 고른 경우에만 합니다.
Root: HKA; Subkey: "Software\Classes\{#ProgHwp}"; ValueType: string; ValueData: "한글 문서"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgHwp}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#AppExe},0"
Root: HKA; Subkey: "Software\Classes\{#ProgHwp}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\{#ProgHwpx}"; ValueType: string; ValueData: "한글 문서 (hwpx)"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgHwpx}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#AppExe},0"
Root: HKA; Subkey: "Software\Classes\{#ProgHwpx}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\{#ProgDocx}"; ValueType: string; ValueData: "워드 문서"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgDocx}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#AppExe},0"
Root: HKA; Subkey: "Software\Classes\{#ProgDocx}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.hwp\OpenWithProgids"; ValueType: string; ValueName: "{#ProgHwp}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hwpx\OpenWithProgids"; ValueType: string; ValueName: "{#ProgHwpx}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.docx\OpenWithProgids"; ValueType: string; ValueName: "{#ProgDocx}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.hwp"; ValueType: string; ValueData: "{#ProgHwp}"; Tasks: assochwp
Root: HKA; Subkey: "Software\Classes\.hwpx"; ValueType: string; ValueData: "{#ProgHwpx}"; Tasks: assochwpx
Root: HKA; Subkey: "Software\Classes\.docx"; ValueType: string; ValueData: "{#ProgDocx}"; Tasks: assocdocx
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".hwp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".hwpx"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".docx"; ValueData: ""

[Run]
Filename: "{app}\{#AppExe}"; Description: "뚝딱문서 실행"; Flags: nowait postinstall skipifsilent
