//! Previsualización al dejar el cursor sobre un PDF en el Explorador o en el escritorio.
//! Es un proceso aparte, sin ventana visible, que solo trabaja cuando el cursor se detiene sobre un archivo.
use crate::ajustes::{Ajustes, carpeta};
use crate::escritura::{Cambios, flujo, rect_obj};
use crate::geom::R;
use crate::pdfium::{CON_ANOTACIONES, Doc, Pdfium, RGBA};
use crate::tema::{CLARO, OSCURO};
use crate::trazos::{self, Peso};
use eframe::egui::Color32;
use lopdf::{Dictionary, Object, dictionary};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

static RUEDA: AtomicI32 = AtomicI32::new(0);
static OCULTAR: AtomicBool = AtomicBool::new(false);

/// Con la vista abierta, la rueda pasa de página y un clic la cierra.
unsafe extern "system" fn gancho(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        match w.0 as u32 {
            WM_MOUSEWHEEL => {
                let d = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).mouseData } >> 16;
                RUEDA.fetch_add(d as i16 as i32, Ordering::Relaxed);
                return LRESULT(1);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => OCULTAR.store(true, Ordering::Relaxed),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, n, w, l) }
}
unsafe extern "system" fn ventana(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

struct Pedido {
    turno: u64,
    ruta: PathBuf,
    pag: usize,
    max: (f32, f32),
    esc: f32,
    claro: bool,
}
struct Tarjeta {
    turno: u64,
    w: i32,
    h: i32,
    margen: i32,
    /// BGRA con el color multiplicado por la transparencia.
    px: Vec<u8>,
    pag: usize,
    total: usize,
}

/// Archivo bajo el cursor y su recuadro en pantalla.
struct Bajo {
    ruta: PathBuf,
    caja: RECT,
}

struct Buscador {
    uia: IUIAutomation,
    paso: IUIAutomationTreeWalker,
    ventanas: IShellWindows,
}
impl Buscador {
    fn nuevo() -> Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?;
            let paso = uia.ControlViewWalker()?;
            Ok(Buscador { uia, paso, ventanas: CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)? })
        }
    }
    fn bajo(&self, p: POINT) -> Option<Bajo> {
        unsafe {
            let v = WindowFromPoint(p);
            let mut b = [0u16; 64];
            let n = GetClassNameW(GetAncestor(v, GA_ROOT), &mut b) as usize;
            if !["CabinetWClass", "ExploreWClass", "Progman", "WorkerW"].contains(&String::from_utf16_lossy(&b[..n]).as_str()) {
                return None;
            }
            let mut e = self.uia.ElementFromPoint(p).ok()?;
            let mut i = 0;
            while e.CurrentControlType().ok()? != UIA_ListItemControlTypeId {
                i += 1;
                if i > 6 {
                    return None;
                }
                e = self.paso.GetParentElement(&e).ok()?;
            }
            let nombre = String::from_utf16_lossy(&e.CurrentName().ok()?);
            let indice = e.CurrentAutomationId().ok().and_then(|s| String::from_utf16_lossy(&s).parse::<i32>().ok());
            let caja = e.CurrentBoundingRectangle().ok()?;
            let ruta = self.vista(v)?.ruta(&nombre, indice)?;
            ruta.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")).then_some(Bajo { ruta, caja })
        }
    }
    /// Carpeta que se muestra en la ventana indicada, incluida la pestaña activa y el escritorio.
    fn vista(&self, bajo: HWND) -> Option<Vista> {
        unsafe {
            let probar = |d: IDispatch| -> Option<Vista> {
                let s: IServiceProvider = d.cast().ok()?;
                let b: IShellBrowser = s.QueryService(&SID_STopLevelBrowser).ok()?;
                let v = b.QueryActiveShellView().ok()?;
                let h = v.GetWindow().ok()?;
                (h == bajo || IsChild(h, bajo).as_bool()).then(|| v.cast().ok().map(Vista)).flatten()
            };
            for i in 0..self.ventanas.Count().unwrap_or(0) {
                if let Ok(d) = self.ventanas.Item(&VARIANT::from(i))
                    && let Some(v) = probar(d)
                {
                    return Some(v);
                }
            }
            let mut h = 0;
            let vacio = VARIANT::default();
            let d = self.ventanas.FindWindowSW(&VARIANT::from(0i32), &vacio, SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH).ok()?;
            probar(d)
        }
    }
}
struct Vista(IFolderView2);
impl Vista {
    fn dato(&self, i: i32, que: SIGDN) -> Option<String> {
        unsafe {
            let it: IShellItem = self.0.GetItem(i).ok()?;
            let p = it.GetDisplayName(que).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            s
        }
    }
    fn ruta(&self, nombre: &str, indice: Option<i32>) -> Option<PathBuf> {
        let es = |i: i32| self.dato(i, SIGDN_NORMALDISPLAY).is_some_and(|n| n == nombre);
        let i = match indice.filter(|i| es(*i)) {
            Some(i) => i,
            None => {
                let n = unsafe { self.0.ItemCount(SVGIO_ALLVIEW) }.ok()?.min(5000);
                let mut v = (0..n).filter(|i| es(*i));
                let a = v.next()?;
                // Con las extensiones ocultas puede haber dos iguales: mejor no adivinar.
                if v.next().is_some() {
                    return None;
                }
                a
            }
        };
        self.dato(i, SIGDN_FILESYSPATH).map(PathBuf::from)
    }
}

pub fn vigilar() {
    unsafe {
        let Ok(unico) = CreateMutexW(None, true, w!("Local\\LexLeoPrevia")) else { return };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let Ok(fin) = CreateEventW(None, false, false, w!("Local\\LexLeoPreviaFin")) else { return };
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let Ok(mi) = GetModuleHandleW(None) else { return };
        let clase = WNDCLASSW { lpfnWndProc: Some(ventana), hInstance: mi.into(), lpszClassName: w!("LexLeoPrevia"), ..Default::default() };
        RegisterClassW(&clase);
        let Ok(hwnd) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("LexLeoPrevia"), w!("LexLeo"), WS_POPUP, 0, 0, 1, 1, None, None, Some(mi.into()), None) else { return };
        let (tx, rx) = channel();
        let (tr, rr) = channel();
        std::thread::Builder::new().stack_size(16 << 20).spawn(move || dibujante(rx, tr)).ok();
        let mut v = Vigia { hwnd, tx, rr, buscador: None, aj: Ajustes::cargar(), visto: None, pos: POINT::default(), quieto: Instant::now(), revisado: false, bajo: None, turno: 0, tarjeta: None, desde: None, saliendo: None, lugar: POINT::default(), gancho: None, frente: HWND::default(), ultima: None, pag: 0 };
        loop {
            let animando = v.desde.is_some_and(|d| d.elapsed() < Duration::from_millis(220)) || v.saliendo.is_some();
            let espera = if animando { 10 } else if v.bajo.is_some() { 30 } else { 100 };
            if MsgWaitForMultipleObjects(Some(&[fin]), false, espera, QS_ALLINPUT) == WAIT_OBJECT_0 {
                break;
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            v.paso();
        }
        v.soltar();
        let _ = ReleaseMutex(unico);
    }
}

struct Vigia {
    hwnd: HWND,
    tx: Sender<Option<Pedido>>,
    rr: Receiver<Tarjeta>,
    buscador: Option<Buscador>,
    aj: Ajustes,
    visto: Option<SystemTime>,
    pos: POINT,
    quieto: Instant,
    revisado: bool,
    bajo: Option<Bajo>,
    turno: u64,
    tarjeta: Option<Tarjeta>,
    desde: Option<Instant>,
    saliendo: Option<Instant>,
    lugar: POINT,
    gancho: Option<HHOOK>,
    frente: HWND,
    /// Cuándo se cerró la vista anterior: las siguientes aparecen más rápido.
    ultima: Option<Instant>,
    pag: usize,
}

impl Vigia {
    unsafe fn paso(&mut self) {
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p).is_err() {
                return;
            }
            if let Some(s) = self.saliendo {
                let k = s.elapsed().as_secs_f32() / 0.12;
                if k >= 1.0 {
                    self.saliendo = None;
                    self.tarjeta = None;
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                } else {
                    self.mostrar(1.0 - k);
                }
            }
            let movio = (p.x - self.pos.x).abs() + (p.y - self.pos.y).abs() > 3;
            if movio {
                self.pos = p;
                if self.bajo.is_none() {
                    self.quieto = Instant::now();
                    self.revisado = false;
                }
            }
            let boton = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
            if let Some(b) = &self.bajo {
                let r = b.caja;
                let fuera = p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom;
                if fuera || boton || OCULTAR.swap(false, Ordering::Relaxed) || GetForegroundWindow() != self.frente {
                    self.quieto = Instant::now();
                    // Tras un clic no vuelve a aparecer hasta que el cursor se mueva.
                    self.revisado = !fuera;
                    return self.soltar();
                }
            } else {
                let reciente = self.ultima.is_some_and(|u| u.elapsed() < Duration::from_millis(1500));
                let espera = if reciente { 260 } else { self.aj.espera_ms as u64 };
                let q = self.quieto.elapsed().as_millis() as u64;
                // Se prepara un poco antes, para que aparezca justo al cumplirse el tiempo.
                if !self.revisado && !boton && q >= espera / 2 {
                    self.revisado = true;
                    self.releer();
                    if self.aj.previa {
                        self.preparar(p);
                    }
                }
                return;
            }
            // Llegó una página dibujada.
            while let Ok(t) = self.rr.try_recv() {
                if t.turno == self.turno {
                    self.pag = t.pag;
                    let nueva = self.desde.is_some();
                    self.tarjeta = Some(t);
                    if nueva {
                        self.ubicar();
                        self.mostrar(1.0);
                    }
                }
            }
            let reciente = self.ultima.is_some_and(|u| u.elapsed() < Duration::from_millis(1500));
            let espera = Duration::from_millis(if reciente { 260 } else { self.aj.espera_ms as u64 });
            if self.desde.is_none() && self.tarjeta.is_some() && self.quieto.elapsed() >= espera {
                self.desde = Some(Instant::now());
                self.saliendo = None;
                RUEDA.store(0, Ordering::Relaxed);
                OCULTAR.store(false, Ordering::Relaxed);
                self.gancho = SetWindowsHookExW(WH_MOUSE_LL, Some(gancho), GetModuleHandleW(None).ok().map(Into::into), 0).ok();
                self.ubicar();
                self.mostrar(0.0);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            if let Some(d) = self.desde {
                let k = d.elapsed().as_secs_f32() / 0.2;
                if k < 1.2 {
                    self.mostrar(k.min(1.0));
                }
                // Se mantiene por encima del cuadrito de información del Explorador.
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW);
                let r = RUEDA.load(Ordering::Relaxed);
                if r.abs() >= 120 {
                    RUEDA.store(0, Ordering::Relaxed);
                    let total = self.tarjeta.as_ref().map_or(1, |t| t.total);
                    let n = (self.pag as i32 - r / 120).clamp(0, total as i32 - 1) as usize;
                    if n != self.pag {
                        self.pag = n;
                        self.pedir(n);
                    }
                }
            }
        }
    }

    fn releer(&mut self) {
        let m = std::fs::metadata(carpeta().join("ajustes.json")).and_then(|m| m.modified()).ok();
        if m != self.visto {
            self.visto = m;
            self.aj = Ajustes::cargar();
        }
    }

    unsafe fn preparar(&mut self, p: POINT) {
        if self.buscador.is_none() {
            self.buscador = Buscador::nuevo().ok();
        }
        self.bajo = self.buscador.as_ref().and_then(|b| b.bajo(p));
        if self.bajo.is_some() {
            self.frente = unsafe { GetForegroundWindow() };
            self.pag = 0;
            self.pedir(0);
        }
    }

    fn monitor(&self) -> (RECT, f32) {
        unsafe {
            let m = MonitorFromPoint(self.pos, MONITOR_DEFAULTTONEAREST);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (i.rcWork, x as f32 / 96.0)
        }
    }

    fn pedir(&mut self, pag: usize) {
        let Some(b) = &self.bajo else { return };
        let (r, esc) = self.monitor();
        let max = (((r.right - r.left) as f32 * 0.42).min(620.0 * esc), ((r.bottom - r.top) as f32 * 0.68).min(760.0 * esc));
        self.turno += 1;
        let _ = self.tx.send(Some(Pedido { turno: self.turno, ruta: b.ruta.clone(), pag, max, esc, claro: self.aj.claro }));
    }

    /// A un lado del cursor, sin salirse de la pantalla.
    fn ubicar(&mut self) {
        let (r, esc) = self.monitor();
        let Some(t) = &self.tarjeta else { return };
        let (w, h, m) = (t.w - t.margen * 2, t.h - t.margen * 2, (26.0 * esc) as i32);
        let borde = (10.0 * esc) as i32;
        let mut x = self.pos.x + m;
        if x + w > r.right - borde {
            x = self.pos.x - m - w;
        }
        let x = x.max(r.left + borde);
        let y = (self.pos.y - h / 3).clamp(r.top + borde, (r.bottom - borde - h).max(r.top + borde));
        self.lugar = POINT { x: x - t.margen, y: y - t.margen };
    }

    fn mostrar(&self, k: f32) {
        let Some(t) = &self.tarjeta else { return };
        let k = crate::tema::suave(k);
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: t.w, biHeight: -t.h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            if let Ok(b) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(t.px.as_ptr(), bits.cast(), t.px.len());
                let a = SelectObject(dc, b.into());
                let dst = POINT { x: self.lugar.x, y: self.lugar.y + ((1.0 - k) * 12.0) as i32 };
                let f = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (k * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ = UpdateLayeredWindow(self.hwnd, None, Some(&dst), Some(&SIZE { cx: t.w, cy: t.h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&f), ULW_ALPHA);
                SelectObject(dc, a);
                let _ = DeleteObject(b.into());
            }
            let _ = DeleteDC(dc);
        }
    }

    fn soltar(&mut self) {
        if let Some(g) = self.gancho.take() {
            let _ = unsafe { UnhookWindowsHookEx(g) };
        }
        if self.desde.take().is_some() {
            self.saliendo = Some(Instant::now());
            self.ultima = Some(Instant::now());
        } else {
            self.tarjeta = None;
        }
        self.bajo = None;
        self.turno += 1;
        let _ = self.tx.send(None);
    }
}

// ───────────── Dibujo ─────────────

enum Abierto {
    Listo { doc: Doc, _datos: Box<[u8]>, total: usize, firmado: bool },
    Aviso(&'static str),
}

fn abrir(pf: &Pdfium, ruta: &Path) -> Abierto {
    use std::os::windows::fs::MetadataExt;
    let Ok(m) = std::fs::metadata(ruta) else { return Abierto::Aviso("No se pudo leer el archivo") };
    // Fuera de línea, o que se descargaría al abrirlo.
    if m.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0 {
        return Abierto::Aviso("Este archivo está solo en la nube. Ábrelo para descargarlo.");
    }
    if m.len() > 400 << 20 {
        return Abierto::Aviso("El archivo es muy pesado para previsualizarlo");
    }
    let Ok(d) = std::fs::read(ruta) else { return Abierto::Aviso("No se pudo leer el archivo") };
    let d = d.into_boxed_slice();
    match pf.abrir(&d, None) {
        Ok(doc) => {
            let total = unsafe { (pf.FPDF_GetPageCount)(doc.h) }.max(1) as usize;
            let firmado = d.windows(10).any(|w| w == b"/ByteRange");
            Abierto::Listo { doc, _datos: d, total, firmado }
        }
        Err(crate::pdfium::ErrorAbrir::Clave) => Abierto::Aviso("Este documento tiene contraseña"),
        Err(_) => Abierto::Aviso("No se pudo previsualizar"),
    }
}

/// Hilo que dibuja. El motor PDF se carga con el primer archivo y se libera tras un rato sin uso.
fn dibujante(rx: Receiver<Option<Pedido>>, tx: Sender<Tarjeta>) {
    loop {
        let Ok(mut p) = rx.recv() else { return };
        if p.is_none() {
            continue;
        }
        let Ok(pf) = Pdfium::cargar() else { continue };
        let mut act: Option<(PathBuf, Option<SystemTime>, Abierto)> = None;
        loop {
            // Solo importa el pedido más reciente.
            while let Ok(n) = rx.try_recv() {
                p = n;
            }
            match p {
                Some(q) => {
                    let m = std::fs::metadata(&q.ruta).and_then(|m| m.modified()).ok();
                    if act.as_ref().is_none_or(|a| a.0 != q.ruta || a.1 != m) {
                        if let Some((_, _, Abierto::Listo { doc, .. })) = act.take() {
                            pf.cerrar(doc);
                        }
                        act = Some((q.ruta.clone(), m, abrir(&pf, &q.ruta)));
                    }
                    if tx.send(tarjeta(&pf, &act.as_ref().unwrap().2, &q)).is_err() {
                        return;
                    }
                }
                None => {
                    if let Some((_, _, Abierto::Listo { doc, .. })) = act.take() {
                        pf.cerrar(doc);
                    }
                }
            }
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(n) => p = n,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if act.is_none() => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => match rx.recv() {
                    Ok(n) => p = n,
                    Err(_) => return,
                },
                Err(_) => return,
            }
        }
    }
}

/// Dibuja texto con la letra de LexLeo sobre fondo transparente.
fn rotulo(pf: &Pdfium, texto: &str, tam: f32, w: i32, h: i32, c: Color32, centrado: bool) -> Vec<u8> {
    let vacio = lopdf::Document::with_version("1.7");
    let mut k = Cambios::nuevo(&vacio);
    let r = trazos::renglones(texto, tam, w as f32, Peso::Normal);
    let mut s = format!("{:.3} {:.3} {:.3} rg ", c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let alto = r.len() as f32 * tam * trazos::INTERLINEA;
    for (i, l) in r.iter().enumerate() {
        let x = if centrado { (w as f32 - trazos::ancho(l, tam, Peso::Normal)) / 2.0 } else { 0.0 };
        trazos::escribir(&mut s, l, tam, x, (h as f32 + alto) / 2.0 - tam * (0.98 + i as f32 * trazos::INTERLINEA), Peso::Normal);
    }
    let cont = k.agregar(flujo(Dictionary::new(), s.as_bytes()));
    let pags = (9000, 0);
    let pag = k.agregar(dictionary! {"Type" => "Page", "Parent" => pags, "MediaBox" => rect_obj(R { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 }), "Contents" => cont});
    k.poner(pags, dictionary! {"Type" => "Pages", "Count" => 1, "Kids" => vec![Object::Reference(pag)]});
    let raiz = k.agregar(dictionary! {"Type" => "Catalog", "Pages" => pags});
    let mut v = b"%PDF-1.7\n".to_vec();
    k.volcar(&mut v, raiz);
    let Ok(d) = pf.abrir(&v, None) else { return vec![0; (w * h * 4) as usize] };
    let px = unsafe {
        let pg = (pf.FPDF_LoadPage)(d.h, 0);
        let px = pf.dibujar(&d, pg, w, h, [0, 0, w, h], RGBA, false);
        (pf.FPDF_ClosePage)(pg);
        px
    };
    pf.cerrar(d);
    px
}

/// Distancia con signo al borde de un rectángulo redondeado (negativa adentro).
fn distancia(x: f32, y: f32, r: [f32; 4], rad: f32) -> f32 {
    let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let qx = (x - cx).abs() - (r[2] - r[0]) / 2.0 + rad;
    let qy = (y - cy).abs() - (r[3] - r[1]) / 2.0 + rad;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

fn tarjeta(pf: &Pdfium, a: &Abierto, q: &Pedido) -> Tarjeta {
    let t = if q.claro { CLARO } else { OSCURO };
    let e = q.esc;
    let (borde, pie, margen) = ((10.0 * e) as i32, (34.0 * e) as i32, (30.0 * e) as i32);
    let (mut pw, mut ph) = ((300.0 * e) as i32, (130.0 * e) as i32);
    let (mut hoja, mut total, mut firmado, mut pag) = (None, 1, false, 0);
    if let Abierto::Listo { doc, total: n, firmado: f, .. } = a {
        (total, firmado, pag) = (*n, *f, q.pag.min(*n - 1));
        let (w, h) = pf.tamano(doc, pag);
        let k = ((q.max.0 - 2.0 * borde as f32) / w).min((q.max.1 - (borde + pie) as f32) / h);
        (pw, ph) = (((w * k) as i32).max(40), ((h * k) as i32).max(40));
        unsafe {
            let pg = (pf.FPDF_LoadPage)(doc.h, pag as i32);
            if !pg.is_null() {
                hoja = Some(pf.dibujar(doc, pg, pw, ph, [0, 0, pw, ph], CON_ANOTACIONES | RGBA, true));
                (pf.FPDF_ClosePage)(pg);
            }
        }
    }
    let aviso = if let Abierto::Aviso(s) = a { Some(rotulo(pf, s, 13.0 * e, pw, ph, t.texto, true)) } else { None };
    let pie = if aviso.is_some() { borde } else { pie };
    let texto_pie = (aviso.is_none()).then(|| {
        let s = format!("{} de {total}{}", pag + 1, if firmado { "  ·  Con firma electrónica" } else { "" });
        rotulo(pf, &s, 11.5 * e, pw, pie, t.suave, true)
    });
    let (cw, ch) = (pw + borde * 2, borde + ph + pie);
    let (w, h) = (cw + margen * 2, ch + margen * 2);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let m = margen as f32;
    let caja = [m, m, m + cw as f32, m + ch as f32];
    let (hx, hy) = (margen + borde, margen + borde);
    let cr = [hx as f32, hy as f32, (hx + pw) as f32, (hy + ph) as f32];
    let mezcla = |a: [f32; 3], b: [f32; 3], k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
    let rgb = |c: Color32| [c.r() as f32, c.g() as f32, c.b() as f32];
    let tomar = |b: &[u8], x: i32, y: i32, w: i32| {
        let i = ((y * w + x) * 4) as usize;
        ([b[i] as f32, b[i + 1] as f32, b[i + 2] as f32], b[i + 3] as f32 / 255.0)
    };
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = distancia(fx, fy, caja, 16.0 * e);
            let dentro = (0.5 - d).clamp(0.0, 1.0);
            // Sombra suave, un poco desplazada hacia abajo.
            let s = distancia(fx, fy - 6.0 * e, caja, 16.0 * e);
            let s = ((24.0 * e - s) / (46.0 * e)).clamp(0.0, 1.0);
            let s = s * s * (3.0 - 2.0 * s) * 0.5;
            let mut c = rgb(t.panel);
            if d > -1.2 * e {
                c = mezcla(c, rgb(t.suave), 0.35);
            }
            let (ix, iy) = (x - hx, y - hy);
            if ix >= 0 && ix < pw && iy >= 0 {
                if iy < ph {
                    if let Some(b) = &hoja {
                        let k = (0.5 - distancia(fx, fy, cr, 8.0 * e)).clamp(0.0, 1.0);
                        c = mezcla(c, tomar(b, ix, iy, pw).0, k);
                    } else if let Some(b) = &aviso {
                        let (o, k) = tomar(b, ix, iy, pw);
                        c = mezcla(c, o, k);
                    }
                } else if iy - ph < pie
                    && let Some(b) = &texto_pie
                {
                    let (o, k) = tomar(b, ix, iy - ph, pw);
                    c = mezcla(c, o, k);
                }
            }
            let alfa = dentro + s * (1.0 - dentro);
            let i = ((y * w + x) * 4) as usize;
            for (j, v) in [c[2], c[1], c[0]].into_iter().enumerate() {
                px[i + j] = (v * dentro) as u8;
            }
            px[i + 3] = (alfa * 255.0) as u8;
        }
    }
    Tarjeta { turno: q.turno, w, h, margen, px, pag, total }
}
