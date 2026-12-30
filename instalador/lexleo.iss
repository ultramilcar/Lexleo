; Instalador de LexLeo (Inno Setup). Se instala solo para el usuario, sin pedir permisos de administrador.
#ifndef Version
  #define Version "0.0.0"
#endif
#define Exe "lexleo.exe"

[Setup]
AppId={{6E0B4B0E-3C5B-4E0F-9A52-7C1B0C6D51A7}
AppName=LexLeo
AppVersion={#Version}
AppVerName=LexLeo {#Version}
AppPublisher=LexLeo
AppPublisherURL=https://github.com/ultramilcar/lexleo
VersionInfoVersion={#Version}
DefaultDirName={autopf}\LexLeo
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\salida
OutputBaseFilename=LexLeo-Instalador
SetupIconFile=..\recursos\icono\lexleo.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName=LexLeo
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ChangesAssociations=yes
CloseApplications=force
RestartApplications=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "escritorio"; Description: "Crear un acceso directo en el escritorio"

[Files]
Source: "..\salida\app\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\salida\app\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENCIAS.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\LexLeo"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\LexLeo"; Filename: "{app}\{#Exe}"; Tasks: escritorio

[Registry]
; Tipo de documento e icono de los PDF.
Root: HKCU; Subkey: "Software\Classes\LexLeo.pdf"; ValueType: string; ValueData: "Documento PDF"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\LexLeo.pdf\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Exe},0"
Root: HKCU; Subkey: "Software\Classes\LexLeo.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "LexLeo.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Applications\{#Exe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "LexLeo"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\{#Exe}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Applications\{#Exe}\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
; Registro para que Windows lo ofrezca como predeterminado.
Root: HKCU; Subkey: "Software\LexLeo\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "LexLeo"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\LexLeo\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Lector de PDF con firma electrónica"
Root: HKCU; Subkey: "Software\LexLeo\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\{#Exe},0"
Root: HKCU; Subkey: "Software\LexLeo\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "LexLeo.pdf"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "LexLeo"; ValueData: "Software\LexLeo\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#Exe}"; Parameters: "--configurar"; Flags: runhidden
Filename: "{app}\{#Exe}"; Description: "Abrir LexLeo"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#Exe}"; Flags: nowait; Check: Actualizando

[UninstallRun]
Filename: "{app}\{#Exe}"; Parameters: "--detener-previa"; Flags: runhidden; RunOnceId: "Previa"

[Code]
function Actualizando: Boolean;
begin
  Result := ExpandConstant('{param:ACTUALIZA|0}') = '1';
end;

{ Detiene el componente de previsualización antes de reemplazar los archivos. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  R: Integer;
begin
  if FileExists(ExpandConstant('{app}\{#Exe}')) then
  begin
    Exec(ExpandConstant('{app}\{#Exe}'), '--detener-previa', '', SW_HIDE, ewWaitUntilTerminated, R);
    Sleep(900);
  end;
  Result := '';
end;

procedure CurUninstallStepChanged(Paso: TUninstallStep);
begin
  if Paso = usUninstall then
  begin
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'LexLeoPrevia');
    Sleep(900);
  end;
end;
