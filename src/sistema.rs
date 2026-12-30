//! Integración con Windows: instancia única, impresión, programa predeterminado y utilidades.
use crate::pdfium::{Doc, Pdfium};
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
pub use otro::*;

pub fn elegir_nombre_copia(p: &Path) -> String {
    format!("{} - copia.pdf", p.file_stem().unwrap_or_default().to_string_lossy())
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::io::{Read, Write};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Dwm::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Pipes::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Controls::Dialogs::*;
    use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, ShellExecuteW};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::*;

    fn ancho(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.as_ref().encode_wide().chain([0]).collect()
    }

    pub fn procesos() -> Vec<String> {
        let mut v = vec![];
        unsafe {
            let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(s, &mut e).is_ok();
            while ok {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                v.push(String::from_utf16_lossy(&e.szExeFile[..n]));
                ok = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
        v
    }

    pub fn abrir(que: impl AsRef<std::ffi::OsStr>) {
        let q = ancho(que);
        unsafe { ShellExecuteW(None, w!("open"), PCWSTR(q.as_ptr()), None, None, SW_SHOWNORMAL) };
    }
    pub fn mostrar_en_carpeta(p: &Path) {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
    }

    fn tuberia() -> String {
        format!(r"\\.\pipe\LexLeo-{}", std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect::<String>())
    }
    /// Entrega los archivos a la ventana ya abierta. Devuelve `false` si no hay ninguna.
    pub fn enviar_a_existente(rutas: &[PathBuf]) -> bool {
        for _ in 0..20 {
            match std::fs::OpenOptions::new().read(true).write(true).open(tuberia()) {
                Ok(mut f) => {
                    unsafe {
                        let _ = AllowSetForegroundWindow(ASFW_ANY);
                    }
                    let t = rutas.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
                    return f.write_all(format!("{t}\0").as_bytes()).is_ok() && f.read(&mut [0u8; 1]).is_ok();
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => std::thread::sleep(std::time::Duration::from_millis(50)),
                Err(_) => return false,
            }
        }
        false
    }
    pub fn escuchar(recibir: impl Fn(Vec<PathBuf>) + Send + 'static) {
        std::thread::spawn(move || {
            let n = ancho(tuberia());
            loop {
                unsafe {
                    let h = CreateNamedPipeW(PCWSTR(n.as_ptr()), windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, None);
                    if h.is_invalid() {
                        return;
                    }
                    let con = ConnectNamedPipe(h, None);
                    if con.is_err() && GetLastError() != ERROR_PIPE_CONNECTED {
                        let _ = CloseHandle(h);
                        continue;
                    }
                    use std::os::windows::io::FromRawHandle;
                    let mut f = std::fs::File::from_raw_handle(h.0 as _);
                    let (mut v, mut b) = (vec![], [0u8; 4096]);
                    while !v.contains(&0) && v.len() < 1 << 20 {
                        match f.read(&mut b) {
                            Ok(n) if n > 0 => v.extend_from_slice(&b[..n]),
                            _ => break,
                        }
                    }
                    let _ = f.write_all(&[1]);
                    let _ = f.flush();
                    let t = String::from_utf8_lossy(&v).trim_end_matches('\0').to_string();
                    recibir(t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect());
                }
            }
        });
    }

    pub fn traer_al_frente(hwnd: isize) {
        unsafe {
            let h = HWND(hwnd as _);
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }

    /// Esquinas redondeadas y borde del color del tema (Windows 11; en 10 no tiene efecto).
    pub fn vestir_ventana(hwnd: isize, borde: [u8; 3]) {
        unsafe {
            let h = HWND(hwnd as _);
            let r = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, std::ptr::from_ref(&r).cast(), 4);
            let c = u32::from_le_bytes([borde[0], borde[1], borde[2], 0]);
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, std::ptr::from_ref(&c).cast(), 4);
        }
    }

    /// Pregunta a Windows qué programa abre hoy los PDF.
    pub fn es_predeterminado() -> bool {
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!(".pdf"), w!("open"), Some(PWSTR(b.as_mut_ptr())), &mut n) }.is_ok();
        let s = String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(b.len())]);
        ok && Path::new(&s).file_name().is_some_and(|f| f.eq_ignore_ascii_case("lexleo.exe"))
    }
    /// Área útil de la pantalla principal, en puntos: x, y, ancho y alto.
    pub fn area_de_trabajo() -> Option<[f32; 4]> {
        unsafe {
            let mut r = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(std::ptr::from_mut(&mut r).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
            let e = windows::Win32::UI::HiDpi::GetDpiForSystem().max(96) as f32 / 96.0;
            Some([r.left, r.top, r.right - r.left, r.bottom - r.top].map(|v| v as f32 / e))
        }
    }
    pub fn ceder_frente() {
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    }
    pub fn elegir_predeterminado() {
        abrir("ms-settings:defaultapps?registeredAppUser=LexLeo");
    }

    const CLAVE_INICIO: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Activa o desactiva el componente de previsualización, ahora y al iniciar Windows.
    pub fn configurar_previa(activa: bool) {
        let Ok((k, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(CLAVE_INICIO) else { return };
        let Ok(exe) = std::env::current_exe() else { return };
        if activa {
            let _ = k.set_value("LexLeoPrevia", &format!("\"{}\" --previa", exe.display()));
            let _ = std::process::Command::new(exe).arg("--previa").spawn();
        } else {
            let _ = k.delete_value("LexLeoPrevia");
            detener_previa();
        }
    }
    pub fn detener_previa() {
        unsafe {
            if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, w!("Local\\LexLeoPreviaFin")) {
                let _ = SetEvent(e);
                let _ = CloseHandle(e);
            }
        }
    }

    pub fn elegir_abrir() -> Vec<PathBuf> {
        rfd::FileDialog::new().set_title("Abrir PDF").add_filter("Documentos PDF", &["pdf"]).pick_files().unwrap_or_default()
    }
    pub fn elegir_guardar(sugerido: &Path) -> Option<PathBuf> {
        let mut d = rfd::FileDialog::new().set_title("Guardar como copia").add_filter("Documento PDF", &["pdf"]).set_file_name(elegir_nombre_copia(sugerido));
        if let Some(c) = sugerido.parent() {
            d = d.set_directory(c);
        }
        d.save_file().map(|p| if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { p } else { PathBuf::from(format!("{}.pdf", p.display())) })
    }
    pub fn elegir_imagen() -> Option<PathBuf> {
        rfd::FileDialog::new().set_title("Elegir imagen").add_filter("Imágenes", &["png", "jpg", "jpeg", "bmp", "webp"]).pick_file()
    }

    // ───────────── Impresión ─────────────
    pub struct TrabajoImpresion {
        hdc: HDC,
        pub desde: usize,
        pub hasta: usize,
        pub titulo: String,
        /// Archivo de salida para impresoras virtuales; solo en pruebas automáticas.
        pub archivo: Option<PathBuf>,
    }
    unsafe impl Send for TrabajoImpresion {}

    pub fn pedir_impresora(hwnd: isize, paginas: usize, titulo: String) -> Option<TrabajoImpresion> {
        unsafe {
            let mut pd = PRINTDLGW {
                lStructSize: size_of::<PRINTDLGW>() as u32,
                hwndOwner: HWND(hwnd as _),
                Flags: PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE,
                nMinPage: 1,
                nMaxPage: paginas.min(65535) as u16,
                nFromPage: 1,
                nToPage: paginas.min(65535) as u16,
                nCopies: 1,
                ..Default::default()
            };
            if !PrintDlgW(&mut pd).as_bool() {
                return None;
            }
            for h in [pd.hDevMode, pd.hDevNames] {
                if !h.is_invalid() {
                    let _ = GlobalFree(Some(h));
                }
            }
            let (d, h) = if pd.Flags.contains(PD_PAGENUMS) { (pd.nFromPage as usize, pd.nToPage as usize) } else { (1, paginas) };
            Some(TrabajoImpresion { hdc: pd.hDC, desde: d.max(1) - 1, hasta: h.min(paginas), titulo, archivo: None })
        }
    }
    /// Trabajo directo a una impresora por su nombre (pruebas automáticas).
    #[cfg(test)]
    pub fn impresora_por_nombre(nombre: &str, paginas: usize, archivo: PathBuf) -> Option<TrabajoImpresion> {
        let n = ancho(nombre);
        let hdc = unsafe { CreateDCW(w!("WINSPOOL"), PCWSTR(n.as_ptr()), None, None) };
        (!hdc.is_invalid()).then(|| TrabajoImpresion { hdc, desde: 0, hasta: paginas, titulo: "Prueba".into(), archivo: Some(archivo) })
    }

    impl TrabajoImpresion {
        pub fn ejecutar(self, pf: &Pdfium, doc: &Doc, paginas: &[(f32, f32)]) -> std::result::Result<(), String> {
            unsafe {
                let (t, a) = (ancho(&self.titulo), self.archivo.as_ref().map(ancho));
                let di = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(t.as_ptr()), lpszOutput: a.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), ..Default::default() };
                let cap = |c| GetDeviceCaps(Some(self.hdc), c);
                let (rw, rh, dx, dy) = (cap(HORZRES), cap(VERTRES), cap(LOGPIXELSX).max(1) as f32, cap(LOGPIXELSY).max(1) as f32);
                let r = if StartDocW(self.hdc, &di) <= 0 {
                    Err("No se pudo enviar el documento a la impresora.".to_string())
                } else {
                    let mut ok = true;
                    for i in self.desde..self.hasta {
                        let (w, h) = paginas[i];
                        // Gira la hoja si el documento es horizontal y el papel vertical, o al revés.
                        let girar = (w > h) != (rw > rh) && (w - h).abs() > 1.0;
                        let (pw, ph) = if girar { (h, w) } else { (w, h) };
                        // Tamaño real, salvo que no quepa en el área imprimible.
                        let k = (rw as f32 / (pw / 72.0 * dx)).min(rh as f32 / (ph / 72.0 * dy)).min(1.0);
                        let (dw, dh) = ((pw / 72.0 * dx * k) as i32, (ph / 72.0 * dy * k) as i32);
                        let red = (300.0 / dx).min(1.0);
                        let (bw, bh) = (((dw as f32 * red) as i32).max(1), ((dh as f32 * red) as i32).max(1));
                        let mut buf = vec![255u8; (bw * bh * 4) as usize];
                        let pg = (pf.FPDF_LoadPage)(doc.h, i as i32);
                        if !pg.is_null() {
                            let m = (pf.FPDFBitmap_CreateEx)(bw, bh, 4, buf.as_mut_ptr().cast(), bw * 4);
                            pf.pintar(m, doc, pg, 0, 0, bw, bh, i32::from(girar), crate::pdfium::CON_ANOTACIONES | crate::pdfium::PARA_IMPRIMIR);
                            (pf.FPDFBitmap_Destroy)(m);
                            (pf.FPDF_ClosePage)(pg);
                        }
                        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw, biHeight: -bh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
                        ok &= StartPage(self.hdc) > 0;
                        SetStretchBltMode(self.hdc, HALFTONE);
                        StretchDIBits(self.hdc, (rw - dw) / 2, (rh - dh) / 2, dw, dh, 0, 0, bw, bh, Some(buf.as_ptr().cast()), &bi, DIB_RGB_COLORS, SRCCOPY);
                        ok &= EndPage(self.hdc) > 0;
                        if !ok {
                            break;
                        }
                    }
                    if ok {
                        EndDoc(self.hdc);
                        Ok(())
                    } else {
                        AbortDoc(self.hdc);
                        Err("La impresora interrumpió el trabajo.".into())
                    }
                };
                let _ = DeleteDC(self.hdc);
                r
            }
        }
    }
}

#[cfg(not(windows))]
mod otro {
    use super::*;
    pub fn abrir(_que: impl AsRef<std::ffi::OsStr>) {}
    pub fn mostrar_en_carpeta(_p: &Path) {}
    pub fn enviar_a_existente(_r: &[PathBuf]) -> bool {
        false
    }
    pub fn escuchar(_f: impl Fn(Vec<PathBuf>) + Send + 'static) {}
    pub fn traer_al_frente(_h: isize) {}
    pub fn vestir_ventana(_h: isize, _b: [u8; 3]) {}
    pub fn es_predeterminado() -> bool {
        false
    }
    pub fn elegir_predeterminado() {}
    pub fn area_de_trabajo() -> Option<[f32; 4]> {
        None
    }
    pub fn ceder_frente() {}
    pub fn configurar_previa(_a: bool) {}
    pub fn elegir_abrir() -> Vec<PathBuf> {
        vec![]
    }
    pub fn elegir_guardar(p: &Path) -> Option<PathBuf> {
        Some(p.with_file_name(elegir_nombre_copia(p)))
    }
    pub fn elegir_imagen() -> Option<PathBuf> {
        None
    }
    pub struct TrabajoImpresion;
    pub fn pedir_impresora(_h: isize, _p: usize, _t: String) -> Option<TrabajoImpresion> {
        None
    }
    impl TrabajoImpresion {
        pub fn ejecutar(self, _pf: &Pdfium, _d: &Doc, _p: &[(f32, f32)]) -> Result<(), String> {
            Ok(())
        }
    }
}
