# Instala LexLeo, lo recorre como lo haría una persona y guarda capturas de pantalla.
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int a, bool r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  public static void Mover(int x, int y) { SetCursorPos(x, y); mouse_event(1, 1, 0, 0, UIntPtr.Zero); mouse_event(1, -1, 0, 0, UIntPtr.Zero); }
  public static void Clic(int x, int y) { Mover(x, y); System.Threading.Thread.Sleep(120); mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4,0,0,0,UIntPtr.Zero); }
  public static void Rueda(int d) { mouse_event(0x800, 0, 0, d, UIntPtr.Zero); }
}
'@
[U]::SetProcessDPIAware() | Out-Null
$dir = "$pwd\capturas"; New-Item -ItemType Directory -Force $dir | Out-Null
$reg = "$dir\registro.txt"
function Di($t) { "$t"; "$t" | Add-Content $reg }
function Foto($n) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $g.Dispose()
  $i.Save("$dir\$n.png"); $i.Dispose()
}
# “Start-Process -Wait” esperaría también al componente residente; aquí solo interesa el instalador.
function Correr($f, $a) { $q = Start-Process $f -ArgumentList $a -PassThru; if (-not $q.WaitForExit(90000)) { Di "se demoró: $f $a" } }
function Espera($ms) { Start-Sleep -Milliseconds $ms }
try { Set-DisplayResolution -Width 1600 -Height 900 -Force } catch { Di "resolución: $_" }
Espera 1500
Di ([Environment]::OSVersion.VersionString)

# Instalación silenciosa.
$t = Get-Date
Correr "$pwd\salida\LexLeo-Instalador.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$dir\instalar.txt")
Di "instalado en $([int]((Get-Date) - $t).TotalSeconds) s"
$app = "$env:LOCALAPPDATA\Programs\LexLeo"
Get-ChildItem $app | ForEach-Object { Di "$($_.Name) $($_.Length)" }
Di "arranque: $((Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run).LexLeoPrevia)"
Di "previa activa: $(@(Get-Process lexleo -ErrorAction SilentlyContinue).Count)"

# El equipo de pruebas no tiene tarjeta gráfica: se usa OpenGL por software solo aquí.
$m = (Invoke-RestMethod https://api.github.com/repos/pal1000/mesa-dist-win/releases/latest -Headers @{ Authorization = "Bearer $env:GH_TOKEN" } -ErrorAction SilentlyContinue).assets | Where-Object name -like '*release-msvc.7z' | Select-Object -First 1
if (-not $m) { $m = (Invoke-RestMethod https://api.github.com/repos/pal1000/mesa-dist-win/releases/latest).assets | Where-Object name -like '*release-msvc.7z' | Select-Object -First 1 }
Invoke-WebRequest $m.browser_download_url -OutFile mesa.7z
7z x mesa.7z -omesa x64\opengl32.dll x64\libgallium_wgl.dll -y | Select-Object -Last 2
Copy-Item mesa\x64\*.dll $app
$env:GALLIUM_DRIVER = 'llvmpipe'

$casos = 'C:\Casos'; New-Item -ItemType Directory -Force $casos | Out-Null
Copy-Item pruebas\*.pdf $casos
Copy-Item "pruebas\Escrito de prueba.pdf" ([Environment]::GetFolderPath('Desktop'))
$esc = "$casos\Escrito de prueba.pdf"

# Ventana principal y entrega de un segundo archivo a la misma ventana.
$t = Get-Date
$p = Start-Process "$app\lexleo.exe" -ArgumentList "`"$esc`"" -PassThru
Espera 6000; Foto '01-abierto'
$p.Refresh(); Di "ventana: $($p.MainWindowTitle) h=$($p.MainWindowHandle) memoria=$([int]($p.WorkingSet64/1MB)) MB vivo=$(-not $p.HasExited)"
Start-Process "$app\lexleo.exe" -ArgumentList "`"$casos\Resolución ficticia.pdf`""
Espera 3000; Foto '02-dos-pestanas'
Di "procesos lexleo: $(@(Get-Process lexleo).Count) (esperado 2: ventana y previa)"
[U]::MoveWindow($p.MainWindowHandle, 60, 30, 1240, 840, $true) | Out-Null; Espera 900; Foto '03-movida'
# Coordenadas relativas al panel derecho, de 304 puntos de ancho.
$x0 = 60 + 1240 - 304; $y0 = 30
[U]::Clic($x0 + 140, $y0 + 656); Espera 1200; Foto '03b-ajustes'; [U]::Clic($x0 + 32, $y0 + 76); Espera 700
[U]::Clic($x0 + 140, $y0 + 256); Espera 3000; Foto '04-firmar'
[U]::Clic(500, 520); Espera 900; Foto '05-colocada'
[U]::Clic($x0 + 120, $y0 + 840 - 42); Espera 1300; Foto '06-firmado'
Espera 2500; Foto '07-firmas'
$b = [IO.File]::ReadAllText("$casos\Resolución ficticia.pdf", [Text.Encoding]::Latin1)
Di "firma en el archivo: $($b.Contains('/ByteRange [0 '))"
$u = Start-Process "$app\lexleo.exe" -PassThru; Espera 500

# Cambiar el nombre con el archivo abierto.
[Windows.Forms.SendKeys]::SendWait('{F2}'); Espera 500
[Windows.Forms.SendKeys]::SendWait('^a'); [Windows.Forms.SendKeys]::SendWait('Renombrado en vivo'); Espera 300; Foto '08-nombre'
[Windows.Forms.SendKeys]::SendWait('{ENTER}'); Espera 900; Foto '09-renombrado'
Di "existe renombrado: $(Test-Path "$casos\Renombrado en vivo.pdf")"
[U]::ShowWindow($p.MainWindowHandle, 6) | Out-Null; Espera 800

# Previsualización en una carpeta.
Start-Process explorer.exe $casos; Espera 6000
$e = (New-Object -ComObject Shell.Application).Windows() | Select-Object -First 1
[U]::MoveWindow([IntPtr]$e.HWND, 40, 30, 1000, 700, $true) | Out-Null
foreach ($modo in 4, 1) {
  $e.Document.CurrentViewMode = $modo; Espera 1500
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $r = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]$e.HWND)
  $c = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $it = $r.FindAll([Windows.Automation.TreeScope]::Descendants, $c)
  foreach ($k in $it) { Di "elemento [$($k.Current.AutomationId)] $($k.Current.Name) $($k.Current.BoundingRectangle)" }
  $q = @($it | Where-Object { $_.Current.Name -like 'Escrito*' })[0].Current.BoundingRectangle
  [U]::Mover(1400, 850); Espera 1800
  [U]::Mover([int]($q.X + $q.Width / 3), [int]($q.Y + $q.Height / 2))
  Espera 700; Foto "10-$modo-antes"; Espera 1000; Foto "11-$modo-previa"
  [U]::Rueda(-120); Espera 700; Foto "12-$modo-pagina2"
  [U]::Mover(1400, 850); Espera 500; Foto "13-$modo-fuera"
}
# Previsualización en el escritorio.
(New-Object -ComObject Shell.Application).MinimizeAll(); Espera 1500
[U]::Mover(38, 645); Espera 2200; Foto '14-escritorio'; [U]::Mover(900, 500); Espera 500
# Consumo en reposo de la ventana y del componente residente.
$a = @{}; Get-Process lexleo | ForEach-Object { $a[$_.Id] = $_.CPU }; Espera 5000
Get-Process lexleo | ForEach-Object { Di "reposo $($_.Id): $([math]::Round(($_.CPU - $a[$_.Id]) / 5 * 100, 2)) % de un núcleo" }
# Elegir LexLeo como predeterminado desde la ventana de Windows y ver el icono de los archivos.
$e = (New-Object -ComObject Shell.Application).Windows() | Select-Object -First 1
if (-not $e) { Start-Process explorer.exe $casos; Espera 5000; $e = (New-Object -ComObject Shell.Application).Windows() | Select-Object -First 1 }
[U]::ShowWindow([IntPtr]$e.HWND, 9) | Out-Null; [U]::MoveWindow([IntPtr]$e.HWND, 40, 30, 1100, 700, $true) | Out-Null
Start-Process "$casos\girado.pdf"; Espera 4000; Foto '16-elegir'
[U]::Clic(664, 364); Espera 600; [U]::Clic(698, 732); Espera 5000; Foto '17-abierto-por-windows'
[U]::ShowWindow($p.MainWindowHandle, 6) | Out-Null; Espera 800
$e.Document.CurrentViewMode = 1; $e.Document.IconSize = 96; Espera 2500; Foto '18-iconos'
$e.Document.CurrentViewMode = 4; Espera 1500; Foto '19-lista'
Start-Process "$casos\objstm.pdf"; Espera 3000; Foto '19b-otro-desde-minimizada'
Di "procesos lexleo: $(@(Get-Process lexleo).Count) (esperado 2)"
[U]::MoveWindow($p.MainWindowHandle, 60, 30, 1240, 800, $true) | Out-Null; Espera 500
[U]::Clic($x0 + 140, $y0 + 656); Espera 1500; Foto '20-ajustes'
Get-Process lexleo | ForEach-Object { Di "proceso $($_.Id) memoria=$([int]($_.WorkingSet64/1MB)) MB cpu=$([math]::Round($_.CPU,2)) s" }

# Actualización desde GitHub con un clic, partiendo de una versión anterior y con documentos abiertos.
Get-Process lexleo | Stop-Process -Force; Espera 1000
Copy-Item antigua\lexleo.exe $app -Force
$p = Start-Process "$app\lexleo.exe" -ArgumentList "`"$esc`"" -PassThru; Espera 5000; $p.Refresh()
[U]::MoveWindow($p.MainWindowHandle, 60, 30, 1240, 800, $true) | Out-Null; Espera 700; Foto '21-version-antigua'
[U]::Clic($x0 + 140, $y0 + 656); Espera 1500; Foto '22-hay-version'
$q = Select-String -Path pruebas\recorrido.ps1 -Pattern 'actualizar-ahora=(\d+)' | Select-Object -First 1
[U]::Clic($x0 + 110, $y0 + [int]$q.Matches[0].Groups[1].Value); Espera 25000; Foto '23-actualizada'
# actualizar-ahora=494
Di "version instalada: $((Get-Item "$app\lexleo.exe").VersionInfo.FileVersion) tamaño $((Get-Item "$app\lexleo.exe").Length)"
Get-Process lexleo -ErrorAction SilentlyContinue | ForEach-Object { Di "tras actualizar solo: $($_.Id) $($_.MainWindowTitle)" }

# Actualización con todo abierto.
Correr "$pwd\salida\LexLeo-Instalador.exe" @('/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/ACTUALIZA=1', "/LOG=$dir\actualizar.txt")
Espera 5000; Foto '15-tras-actualizar'
Get-Process lexleo -ErrorAction SilentlyContinue | ForEach-Object { Di "tras actualizar: $($_.Id) $($_.MainWindowTitle)" }

# Desinstalación.
Get-Process lexleo -ErrorAction SilentlyContinue | Where-Object MainWindowTitle | Stop-Process
Correr "$app\unins000.exe" @('/VERYSILENT', '/SUPPRESSMSGBOXES'); Espera 2500
Di "tras desinstalar quedan: $((Get-ChildItem $app -ErrorAction SilentlyContinue).Name -join ', ') | procesos $(@(Get-Process lexleo -ErrorAction SilentlyContinue).Count)"
exit 0
