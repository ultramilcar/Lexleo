//! Ventana principal: pestañas, mensajes entre hilos y órdenes.
use crate::actualizar::{self, Nueva};
use crate::ajustes::{Ajustes, carpeta_firmas, escribir_seguro};
use crate::documento::*;
use crate::escritura::{self, Existente, Marca};
use crate::firma::almacen::{self, Disponible, Ukc};
use crate::firma::apariencia::{self, Clase, Datos};
use crate::firma::crear::{ErrorFirma, Lugar};
use crate::firma::verificar::{self, Firma};
use crate::geom::R;
use crate::motor::{Id, Motor, Orden, Respuesta};
use crate::pdfium::ErrorAbrir;
use crate::sistema;
use crate::tema::{self, Tema, ico, *};
use eframe::egui::{self, *};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Herramienta {
    Elegir,
    Resaltar,
    Subrayar,
    Tachar,
    Marco,
    Flecha,
    Lapiz,
    Texto,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Vista {
    Principal,
    Firmar,
    Plantilla,
    Firmas,
    Ajustes,
}
impl Vista {
    pub fn nivel(self) -> i32 {
        match self {
            Vista::Principal => 0,
            Vista::Plantilla => 2,
            _ => 1,
        }
    }
}

pub const COLORES: [[u8; 3]; 6] = [[255, 224, 102], [158, 224, 160], [140, 200, 245], [246, 170, 200], [214, 64, 60], [22, 24, 28]];

pub enum Mensaje {
    Leido(Id, Result<(Vec<u8>, Option<SystemTime>), String>),
    Analizado { doc: Id, version: u32, firmas: Vec<Firma>, existentes: Vec<Existente> },
    Guardado { doc: Id, ruta: PathBuf, copia: bool, firmado: bool, r: Result<(Arc<Vec<u8>>, Option<SystemTime>), Falla> },
    Certificados(Vec<Disponible>, Ukc),
    Abrir(Vec<PathBuf>),
    Version { manual: bool, r: Result<Option<Nueva>, String> },
    Descargado(Result<PathBuf, String>),
    Imagen { plantilla: usize, clase: Clase, r: Result<Option<String>, String> },
    Impresora(Id, Option<sistema::TrabajoImpresion>),
    Copia(Id, Option<PathBuf>, bool),
}
pub enum Falla {
    Firma(ErrorFirma),
    /// Otro programa cambió el archivo desde que se abrió.
    CambioAjeno,
    Otro(String),
}

pub struct Aviso {
    pub texto: String,
    pub icono: &'static str,
    pub malo: bool,
    pub desde: f64,
    pub dura: f64,
}

pub enum Modal {
    Cerrar { doc: Id, salir: bool },
    CambioAjeno { doc: Id },
}

pub enum EstadoVersion {
    Nada,
    Buscando,
    AlDia,
    Hay(Nueva),
    Bajando(Nueva),
    Error(String),
}

/// Recuadro de la firma sobre la página, en puntos visuales (y hacia abajo).
#[derive(Clone, Debug)]
pub struct Colocacion {
    pub doc: Id,
    pub puesta: Option<(usize, R)>,
}

pub struct TextoNuevo {
    pub doc: Id,
    pub pag: usize,
    /// Esquina superior izquierda en puntos visuales.
    pub en: [f32; 2],
    pub texto: String,
    pub enfocar: bool,
}

pub struct App {
    pub aj: Ajustes,
    aj_guardados: Ajustes,
    pub t: Tema,
    pub motor: Motor,
    pub docs: Vec<Documento>,
    pub activo: Option<Id>,
    serie: u64,
    pub herr: Herramienta,
    pub grosor: f32,
    pub letra: f32,
    pub vista: Vista,
    pub vista_previa: (Vista, f64),
    pub tx: Sender<Mensaje>,
    rx: Receiver<Mensaje>,
    pub avisos: Vec<Aviso>,
    pub certs: Vec<Disponible>,
    pub ukc: Ukc,
    pub certs_en: f64,
    pub buscando_certs: bool,
    pub colocando: Option<Colocacion>,
    pub renombrando: Option<(Id, String, bool)>,
    pub modal: Option<Modal>,
    pub version: EstadoVersion,
    pub texto_nuevo: Option<TextoNuevo>,
    pub trazo: Vec<[f32; 2]>,
    pub arrastre: Option<crate::lector::Arrastre>,
    pub elemento: Option<usize>,
    pub quitar_fondo: bool,
    pub muestra: Option<TextureHandle>,
    muestra_pedida: String,
    muestra_turno: u64,
    pub imagenes: RefCell<HashMap<String, Option<apariencia::Imagen>>>,
    pub logo: TextureHandle,
    pub hwnd: isize,
    vestida: Option<bool>,
    pub predeterminado: bool,
    pub panel_abierto: bool,
    salir: bool,
    sin_motor: Option<String>,
    pub menu_guardar: bool,
    pub menu_firmar: bool,
}

pub fn ejecutar(rutas: Vec<PathBuf>) -> eframe::Result {
    let aj = Ajustes::cargar();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../recursos/icono/lexleo-256.png")).unwrap_or_default();
    let mut t = aj.ventana.unwrap_or([1180.0, 860.0]);
    let mut marco = ViewportBuilder::default();
    // Nunca más grande que la pantalla, y centrada sobre la barra de tareas.
    let area = sistema::area_de_trabajo();
    if let Some([x, y, w, h]) = area {
        t = [t[0].min(w * 0.94), t[1].min(h * 0.94)];
        marco = marco.with_position([x + (w - t[0]) / 2.0, y + (h - t[1]) / 2.0]);
    }
    let op = eframe::NativeOptions {
        viewport: marco.with_title("LexLeo").with_app_id("LexLeo").with_icon(icon).with_decorations(false).with_resizable(true).with_inner_size(t).with_min_inner_size([820.0, 560.0]),
        centered: area.is_none(),
        ..Default::default()
    };
    eframe::run_native("LexLeo", op, Box::new(|cc| Ok(Box::new(App::nueva(cc, aj, rutas)))))
}

pub fn aviso_fatal(e: &str) {
    #[cfg(windows)]
    {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("LexLeo").set_description(format!("LexLeo no pudo iniciar: {e}")).show();
    }
    #[cfg(not(windows))]
    eprintln!("{e}");
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub fn motivo(e: &std::io::Error) -> String {
    match (e.kind(), e.raw_os_error()) {
        (_, Some(32 | 33)) => "Otro programa tiene abierto ese archivo. Ciérralo ahí e intenta de nuevo.".into(),
        (std::io::ErrorKind::NotFound, _) => "El archivo ya no está en esa ubicación.".into(),
        (std::io::ErrorKind::PermissionDenied, _) => "Windows no permite escribir en esa carpeta o archivo.".into(),
        (std::io::ErrorKind::StorageFull, _) => "No hay espacio suficiente en el disco.".into(),
        _ => e.to_string(),
    }
}

impl App {
    fn nueva(cc: &eframe::CreationContext, aj: Ajustes, rutas: Vec<PathBuf>) -> Self {
        let ctx = cc.egui_ctx.clone();
        tema::preparar(&ctx);
        let t = Tema::mezcla(if aj.claro { 1.0 } else { 0.0 });
        t.aplicar(&ctx, aj.claro);
        let (tx, rx) = channel();
        let c = ctx.clone();
        let motor = Motor::iniciar(move || c.request_repaint());
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            }
        };
        let (t2, c2) = (tx.clone(), ctx.clone());
        sistema::escuchar(move |v| {
            // Minimizada, la ventana no procesa mensajes: primero hay que mostrarla.
            sistema::traer_al_frente(hwnd);
            let _ = t2.send(Mensaje::Abrir(v));
            c2.request_repaint();
        });
        let im = image::load_from_memory(include_bytes!("../recursos/icono/lexleo-256.png")).unwrap().to_rgba8();
        let logo = ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], &im), TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR });
        let mut a = App {
            aj_guardados: aj.clone(),
            t,
            motor,
            docs: vec![],
            activo: None,
            serie: 0,
            herr: Herramienta::Elegir,
            grosor: 1.8,
            letra: 12.0,
            vista: Vista::Principal,
            vista_previa: (Vista::Principal, -1.0),
            tx,
            rx,
            avisos: vec![],
            certs: vec![],
            ukc: Ukc::default(),
            certs_en: -100.0,
            buscando_certs: false,
            colocando: None,
            renombrando: None,
            modal: None,
            version: EstadoVersion::Nada,
            texto_nuevo: None,
            trazo: vec![],
            arrastre: None,
            elemento: None,
            quitar_fondo: true,
            muestra: None,
            muestra_pedida: String::new(),
            muestra_turno: 0,
            imagenes: RefCell::default(),
            logo,
            hwnd,
            vestida: None,
            predeterminado: sistema::es_predeterminado(),
            panel_abierto: true,
            salir: false,
            sin_motor: None,
            menu_guardar: false,
            menu_firmar: false,
            aj,
        };
        a.buscar_certificados(&ctx);
        if a.aj.buscar_versiones {
            a.revisar_version(&ctx, false);
        }
        let mut v = std::mem::take(&mut a.aj.reabrir);
        v.retain(|r| r.exists());
        v.extend(rutas);
        a.abrir(&ctx, v);
        a
    }

    pub fn id(&mut self) -> u64 {
        self.serie += 1;
        self.serie
    }
    pub fn en_hilo(&self, ctx: &Context, f: impl FnOnce() -> Mensaje + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        }).ok();
    }
    pub fn avisar(&mut self, ctx: &Context, texto: impl Into<String>, icono: &'static str, malo: bool) {
        let texto = texto.into();
        let dura = if malo { 7.0 } else { 3.2 } + texto.len() as f64 * 0.02;
        self.avisos.retain(|a| a.texto != texto);
        self.avisos.push(Aviso { texto, icono, malo, desde: ctx.input(|i| i.time), dura });
        ctx.request_repaint();
    }
    pub fn doc(&self) -> Option<&Documento> {
        self.docs.iter().find(|d| Some(d.id) == self.activo)
    }
    pub fn doc_mut(&mut self) -> Option<&mut Documento> {
        self.docs.iter_mut().find(|d| Some(d.id) == self.activo)
    }
    pub fn por_id(&mut self, id: Id) -> Option<&mut Documento> {
        self.docs.iter_mut().find(|d| d.id == id)
    }
    pub fn ir_vista(&mut self, ctx: &Context, v: Vista) {
        if v != self.vista {
            self.vista_previa = (self.vista, ctx.input(|i| i.time));
            self.vista = v;
            if !matches!(v, Vista::Firmar | Vista::Plantilla) {
                self.colocando = None;
            }
            self.menu_firmar = false;
            self.menu_guardar = false;
        }
    }

    // ───────────── Abrir ─────────────
    pub fn abrir(&mut self, ctx: &Context, rutas: Vec<PathBuf>) {
        for r in rutas {
            if let Some(d) = self.docs.iter().find(|d| d.ruta == r) {
                self.activo = Some(d.id);
                continue;
            }
            let id = self.id();
            self.docs.push(Documento::nuevo(id, r.clone(), self.aj.zoom));
            self.activar(ctx, id);
            self.en_hilo(ctx, move || {
                let m = mtime(&r);
                Mensaje::Leido(id, std::fs::read(&r).map(|d| (d, m)).map_err(|e| motivo(&e)))
            });
        }
    }
    pub fn activar(&mut self, ctx: &Context, id: Id) {
        if self.activo != Some(id) {
            self.activo = Some(id);
            self.colocando = None;
            self.renombrando = None;
            self.texto_nuevo = None;
            if matches!(self.vista, Vista::Firmar | Vista::Firmas) {
                self.ir_vista(ctx, Vista::Principal);
            }
        }
    }
    pub fn elegir_archivos(&self, ctx: &Context) {
        self.en_hilo(ctx, || Mensaje::Abrir(sistema::elegir_abrir()));
    }

    /// Vuelve a cargar el documento en el motor con su contenido vigente.
    pub fn recargar(&mut self, ctx: &Context, id: Id) {
        let Some(i) = self.docs.iter().position(|d| d.id == id) else { return };
        let d = &mut self.docs[i];
        d.version += 1;
        d.textos_pedidos.clear();
        d.seleccion = None;
        let datos = if d.quitar.is_empty() { d.datos.clone() } else { escritura::aplicar(&d.datos, &[], &d.quitar).map(Arc::new).unwrap_or(d.datos.clone()) };
        self.motor.pedir(Orden::Abrir { doc: id, version: d.version, datos, clave: d.clave.clone() });
        let (version, datos) = (d.version, d.datos.clone());
        if d.quitar.is_empty() {
            self.en_hilo(ctx, move || {
                let (firmas, existentes) = match lopdf::Document::load_mem(&datos) {
                    Ok(x) => (verificar::revisar_doc(&datos, &x), if x.is_encrypted() || x.was_encrypted() { vec![] } else { escritura::existentes(&x) }),
                    Err(_) => (vec![], vec![]),
                };
                Mensaje::Analizado { doc: id, version, firmas, existentes }
            });
        }
    }

    // ───────────── Certificados ─────────────
    pub fn buscar_certificados(&mut self, ctx: &Context) {
        if !self.buscando_certs {
            self.buscando_certs = true;
            self.en_hilo(ctx, || Mensaje::Certificados(almacen::listar(), almacen::ukc()));
        }
    }
    pub fn certificado(&self) -> Option<&Disponible> {
        self.certs.iter().find(|c| Some(&c.huella) == self.aj.certificado.as_ref()).or(self.certs.first())
    }
    pub fn datos_firma(&self) -> Datos {
        let c = self.certificado();
        Datos {
            nombre: c.map_or("NOMBRE DEL FIRMANTE".into(), |c| c.cert.nombre.clone()),
            calidad: c.map_or("Abogado".into(), |c| c.cert.titulo.clone()),
            cuando: chrono::Local::now(),
        }
    }
    pub fn imagen_firma(&self, n: &str) -> Option<apariencia::Imagen> {
        self.imagenes.borrow_mut().entry(n.to_string()).or_insert_with(|| apariencia::Imagen::abrir(&carpeta_firmas().join(n)).ok()).clone()
    }
    /// Pide al motor el aspecto exacto de la firma al tamaño indicado.
    pub fn pedir_muestra(&mut self, w: f32, h: f32, esc_px: f32) {
        let p = self.aj.plantillas[self.aj.plantilla].clone();
        let d = self.datos_firma();
        let k = esc_px.min(2400.0 / w.max(h)).max(0.5);
        let clave = format!("{p:?}|{}|{}|{}|{w:.1}|{h:.1}|{k:.2}", d.nombre, d.calidad, d.cuando.format("%d %H:%M"));
        if clave != self.muestra_pedida && w > 4.0 && h > 4.0 {
            self.muestra_pedida = clave;
            self.muestra_turno += 1;
            let datos = apariencia::muestra(&p, &d, w, h, &|n| self.imagen_firma(n));
            self.motor.pedir(Orden::Muestra { turno: self.muestra_turno, datos, w: (w * k) as u32, h: (h * k) as u32 });
        }
    }

    // ───────────── Guardar y firmar ─────────────
    pub fn guardar(&mut self, ctx: &Context) {
        let Some(d) = self.doc() else { return };
        if !d.con_cambios() || !d.editable() {
            return;
        }
        // En un documento firmado lo normal es dejar intacto el original.
        if d.firmado() { self.guardar_copia(ctx) } else { self.escribir(ctx, d.id, d.ruta.clone(), false, false) }
    }
    pub fn guardar_copia(&mut self, ctx: &Context) {
        if let Some(d) = self.doc().filter(|d| d.estado == Estado::Listo) {
            let (id, r) = (d.id, d.ruta.clone());
            self.en_hilo(ctx, move || Mensaje::Copia(id, sistema::elegir_guardar(&r), false));
        }
    }
    fn escribir(&mut self, ctx: &Context, id: Id, ruta: PathBuf, copia: bool, forzar: bool) {
        let Some(d) = self.por_id(id) else { return };
        d.ocupado = Some("Guardando…");
        let (datos, marcas, quitar, visto) = (d.datos.clone(), d.marcas.clone(), d.quitar.clone(), d.modificado_en);
        self.en_hilo(ctx, move || {
            let r = (|| {
                if !copia && !forzar && mtime(&ruta) != visto && ruta.exists() {
                    return Err(Falla::CambioAjeno);
                }
                let v = escritura::aplicar(&datos, &marcas, &quitar).map_err(|e| Falla::Otro(e.to_string()))?;
                escribir_seguro(&ruta, &v).map_err(|e| Falla::Otro(motivo(&e)))?;
                Ok((Arc::new(v), mtime(&ruta)))
            })();
            Mensaje::Guardado { doc: id, ruta, copia, firmado: false, r }
        });
    }
    pub fn firmar(&mut self, ctx: &Context, copia: bool) {
        let Some((id, r)) = self.colocando.as_ref().filter(|c| c.puesta.is_some()).and_then(|c| self.docs.iter().find(|d| d.id == c.doc)).map(|d| (d.id, d.ruta.clone())) else { return };
        if copia {
            self.en_hilo(ctx, move || Mensaje::Copia(id, sistema::elegir_guardar(&r), true));
        } else {
            self.firmar_en(ctx, id, r, false);
        }
    }
    fn firmar_en(&mut self, ctx: &Context, id: Id, ruta: PathBuf, copia: bool) {
        let Some(cert) = self.certificado().cloned() else { return };
        let Some((pag, caja)) = self.colocando.as_ref().and_then(|c| c.puesta) else { return };
        let p = self.aj.plantillas[self.aj.plantilla].clone();
        let mut ims: HashMap<String, apariencia::Imagen> = HashMap::new();
        for n in [&p.rubrica, &p.sello].into_iter().flatten() {
            if let Some(i) = self.imagen_firma(n) {
                ims.insert(n.clone(), i);
            }
        }
        let mut campos = self.datos_firma();
        let ventana = self.hwnd;
        let Some(d) = self.por_id(id) else { return };
        let af = d.afin(pag);
        let lugar = Lugar { pag, caja: af.inversa().r(caja), giro: af.giro() };
        d.ocupado = Some("Esperando tu contraseña en UKC…");
        // Deja que la ventana de UKC aparezca al frente.
        sistema::ceder_frente();
        let (datos, marcas, quitar, visto) = (d.datos.clone(), d.marcas.clone(), d.quitar.clone(), d.modificado_en);
        self.en_hilo(ctx, move || {
            let r = (|| {
                if !copia && mtime(&ruta) != visto && ruta.exists() {
                    return Err(Falla::CambioAjeno);
                }
                let v = escritura::aplicar(&datos, &marcas, &quitar).map_err(|e| Falla::Otro(e.to_string()))?;
                campos.cuando = chrono::Local::now();
                let f = almacen::firmante(&cert, ventana);
                let v = crate::firma::crear::firmar(&v, &lugar, &p, &campos, &|n| ims.get(n).cloned(), &*f).map_err(Falla::Firma)?;
                escribir_seguro(&ruta, &v).map_err(|e| Falla::Otro(motivo(&e)))?;
                Ok((Arc::new(v), mtime(&ruta)))
            })();
            Mensaje::Guardado { doc: id, ruta, copia, firmado: true, r }
        });
    }

    /// Cambia el nombre del archivo sin cerrarlo.
    pub fn renombrar(&mut self, ctx: &Context, id: Id, nuevo: &str) {
        let n = nuevo.trim().trim_end_matches(['.', ' ']);
        let n = if n.to_lowercase().ends_with(".pdf") { n[..n.len() - 4].trim_end() } else { n };
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else { return };
        if n.is_empty() || n == d.nombre() {
            return;
        }
        if let Some(c) = n.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || c.is_control()) {
            return self.avisar(ctx, format!("Windows no permite el carácter {c} en los nombres."), ico::WARNING_CIRCLE, true);
        }
        let destino = d.ruta.with_file_name(format!("{n}.pdf"));
        // Cambiar solo mayúsculas apunta al mismo archivo; eso sí se permite.
        let mismo = destino.to_string_lossy().to_lowercase() == d.ruta.to_string_lossy().to_lowercase();
        if destino.exists() && !mismo {
            return self.avisar(ctx, "Ya hay un archivo con ese nombre en la misma carpeta.", ico::WARNING_CIRCLE, true);
        }
        match std::fs::rename(&d.ruta, &destino) {
            Ok(()) => {
                let vieja = std::mem::replace(&mut d.ruta, destino.clone());
                self.aj.recientes.retain(|r| *r != vieja);
                self.aj.reciente(&destino);
                self.avisar(ctx, "Nombre cambiado", ico::CHECK, false);
            }
            Err(e) => {
                let m = motivo(&e);
                self.avisar(ctx, format!("No se cambió el nombre. {m}"), ico::WARNING_CIRCLE, true);
            }
        }
    }

    pub fn cerrar(&mut self, ctx: &Context, id: Id, forzar: bool) {
        let Some(i) = self.docs.iter().position(|d| d.id == id) else { return };
        if self.docs[i].ocupado.is_some() {
            return;
        }
        if self.docs[i].con_cambios() && !forzar {
            self.activar(ctx, id);
            self.modal = Some(Modal::Cerrar { doc: id, salir: false });
            return;
        }
        self.docs.remove(i);
        self.motor.pedir(Orden::Cerrar { doc: id });
        if self.activo == Some(id) {
            self.activo = None;
            self.colocando = None;
            self.texto_nuevo = None;
            self.renombrando = None;
            if self.vista != Vista::Ajustes {
                self.ir_vista(ctx, Vista::Principal);
            }
            if let Some(d) = self.docs.get(i.min(self.docs.len().saturating_sub(1))) {
                self.activo = Some(d.id);
            }
        }
    }

    pub fn revisar_version(&mut self, ctx: &Context, manual: bool) {
        if !matches!(self.version, EstadoVersion::Buscando | EstadoVersion::Bajando(_)) {
            self.version = EstadoVersion::Buscando;
            self.en_hilo(ctx, move || Mensaje::Version { manual, r: actualizar::revisar() });
        }
    }
    pub fn instalar_version(&mut self, ctx: &Context) {
        if let Some(d) = self.docs.iter().find(|d| d.con_cambios()) {
            let m = format!("Antes de actualizar, guarda los cambios de “{}”.", d.nombre());
            return self.avisar(ctx, m, ico::INFO, true);
        }
        if let EstadoVersion::Hay(n) = &self.version {
            let n = n.clone();
            self.version = EstadoVersion::Bajando(n.clone());
            self.en_hilo(ctx, move || Mensaje::Descargado(actualizar::descargar(&n)));
        }
    }
    pub fn imprimir(&mut self, ctx: &Context) {
        let hwnd = self.hwnd;
        if let Some(d) = self.doc().filter(|d| d.estado == Estado::Listo) {
            let (id, n, t) = (d.id, d.paginas.len(), d.nombre());
            self.en_hilo(ctx, move || Mensaje::Impresora(id, sistema::pedir_impresora(hwnd, n, t)));
        }
    }

    // ───────────── Mensajes ─────────────
    fn atender(&mut self, ctx: &Context) {
        while let Ok(m) = self.rx.try_recv() {
            self.mensaje(ctx, m);
        }
        while let Ok(r) = self.motor.respuestas.try_recv() {
            self.respuesta(ctx, r);
        }
    }

    fn mensaje(&mut self, ctx: &Context, m: Mensaje) {
        match m {
            Mensaje::Leido(id, r) => {
                let Some(d) = self.por_id(id) else { return };
                match r {
                    Ok((b, m)) => {
                        d.datos = Arc::new(b);
                        d.modificado_en = m;
                        let r = d.ruta.clone();
                        self.aj.reciente(&r);
                        self.recargar(ctx, id);
                    }
                    Err(e) => {
                        d.estado = Estado::Error(e);
                        let r = d.ruta.clone();
                        self.aj.recientes.retain(|x| *x != r);
                    }
                }
            }
            Mensaje::Analizado { doc, version, firmas, existentes } => {
                if let Some(d) = self.por_id(doc).filter(|d| d.version == version) {
                    d.firmas = firmas;
                    d.existentes = existentes;
                    d.analizado = true;
                }
            }
            Mensaje::Guardado { doc, ruta, copia, firmado, r } => {
                let ahora = ctx.input(|i| i.time);
                let Some(d) = self.por_id(doc) else { return };
                d.ocupado = None;
                match r {
                    Ok((datos, m)) => {
                        // Tras guardar una copia se sigue trabajando en ella; el original queda como estaba.
                        d.ruta = ruta.clone();
                        d.datos = datos;
                        d.modificado_en = m;
                        d.olvidar_cambios();
                        if firmado {
                            d.celebrar = Some(ahora);
                        }
                        self.aj.reciente(&ruta);
                        self.recargar(ctx, doc);
                        if firmado {
                            self.colocando = None;
                            self.ir_vista(ctx, Vista::Firmas);
                        } else {
                            self.avisar(ctx, if copia { "Copia guardada" } else { "Guardado" }, ico::CHECK, false);
                        }
                        if let Some(Modal::Cerrar { doc: x, salir }) = self.modal {
                            self.modal = None;
                            if x == doc {
                                self.cerrar(ctx, doc, true);
                                if salir {
                                    self.pedir_salida(ctx);
                                }
                            }
                        }
                    }
                    Err(f) => {
                        self.modal = None;
                        match f {
                            Falla::Firma(ErrorFirma::Cancelada) => self.avisar(ctx, "Firma cancelada. El archivo no cambió.", ico::INFO, false),
                            Falla::Firma(ErrorFirma::SinClave(x)) => {
                                self.buscar_certificados(ctx);
                                self.avisar(ctx, format!("UKC no entregó tu clave. Ábrelo, inicia sesión e intenta de nuevo ({x})."), ico::WARNING_CIRCLE, true);
                            }
                            Falla::Firma(ErrorFirma::Otro(x)) => self.avisar(ctx, x, ico::WARNING_CIRCLE, true),
                            Falla::CambioAjeno => self.modal = Some(Modal::CambioAjeno { doc }),
                            Falla::Otro(x) => self.avisar(ctx, format!("No se guardó. {x}"), ico::WARNING_CIRCLE, true),
                        }
                    }
                }
            }
            Mensaje::Certificados(c, u) => {
                self.certs = c;
                self.ukc = u;
                self.buscando_certs = false;
                self.certs_en = ctx.input(|i| i.time);
            }
            Mensaje::Abrir(v) => self.abrir(ctx, v),
            Mensaje::Version { manual, r } => {
                self.version = match r {
                    Ok(Some(n)) => {
                        if !manual {
                            self.avisar(ctx, format!("Hay una versión nueva de LexLeo: {}. Está en Ajustes.", n.version), ico::DOWNLOAD_SIMPLE, false);
                        }
                        EstadoVersion::Hay(n)
                    }
                    Ok(None) if manual => EstadoVersion::AlDia,
                    Err(e) if manual => EstadoVersion::Error(e),
                    _ => EstadoVersion::Nada,
                }
            }
            Mensaje::Descargado(r) => match r.and_then(|p| actualizar::instalar(&p)) {
                Ok(()) => {
                    self.aj.reabrir = self.docs.iter().map(|d| d.ruta.clone()).collect();
                    self.salir = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Err(e) => self.version = EstadoVersion::Error(e),
            },
            Mensaje::Imagen { plantilla, clase, r } => match r {
                Ok(Some(n)) => {
                    if let Some(p) = self.aj.plantillas.get_mut(plantilla) {
                        *(if clase == Clase::Rubrica { &mut p.rubrica } else { &mut p.sello }) = Some(n);
                        p.elementos.iter_mut().filter(|e| e.clase == clase).for_each(|e| e.visible = true);
                    }
                }
                Ok(None) => {}
                Err(e) => self.avisar(ctx, e, ico::WARNING_CIRCLE, true),
            },
            Mensaje::Impresora(id, t) => {
                if let Some(t) = t {
                    self.avisar(ctx, "Enviando a la impresora…", ico::PRINTER, false);
                    self.motor.pedir(Orden::Imprimir { doc: id, trabajo: t });
                }
            }
            Mensaje::Copia(id, ruta, firma) => {
                if let Some(r) = ruta {
                    if firma { self.firmar_en(ctx, id, r, true) } else { self.escribir(ctx, id, r, true, true) }
                }
            }
        }
    }

    fn respuesta(&mut self, ctx: &Context, r: Respuesta) {
        match r {
            Respuesta::Abierto { doc, version, paginas, protegido } => {
                if let Some(d) = self.por_id(doc).filter(|d| d.version == version) {
                    d.paginas = paginas;
                    d.protegido = protegido;
                    d.estado = Estado::Listo;
                    d.textos.retain(|_, _| false);
                }
            }
            Respuesta::Fallo { doc, version, error } => {
                if let Some(d) = self.por_id(doc).filter(|d| d.version == version) {
                    d.estado = match error {
                        ErrorAbrir::Clave => Estado::PideClave { error: d.clave.is_some() },
                        ErrorAbrir::Danado => Estado::Error("El archivo está dañado o no es un PDF.".into()),
                    };
                }
            }
            Respuesta::Dibujo { pedido: p, w, h, rgba, afin } => {
                let Some(d) = self.docs.iter_mut().find(|d| d.id == p.doc && d.version == p.version) else { return };
                d.afines.insert(p.pag, afin);
                let img = ColorImage::from_rgba_premultiplied([w, h], &rgba);
                let op = TextureOptions::LINEAR;
                match p.region {
                    None => match d.imagenes.get_mut(&p.pag) {
                        Some(i) => {
                            i.tex.set(img, op);
                            (i.pw, i.ph, i.version) = (p.pw, p.ph, p.version);
                        }
                        None => {
                            let tex = ctx.load_texture(format!("p{}-{}", p.doc, p.pag), img, op);
                            d.imagenes.insert(p.pag, Imagen { tex, pw: p.pw, ph: p.ph, version: p.version });
                        }
                    },
                    Some(region) => d.detalle = Some(Detalle { pag: p.pag, pw: p.pw, region, version: p.version, tex: ctx.load_texture("detalle", img, op) }),
                }
            }
            Respuesta::Texto { doc, version, pag, texto, afin } => {
                if let Some(d) = self.por_id(doc).filter(|d| d.version == version) {
                    d.afines.insert(pag, afin);
                    d.textos.insert(pag, texto);
                }
            }
            Respuesta::Hallazgos { doc, turno, pag, cajas, afin, fin } => {
                if let Some(d) = self.por_id(doc).filter(|d| d.busqueda.turno == turno) {
                    let primero = d.busqueda.hallazgos.is_empty() && !cajas.is_empty();
                    d.afines.insert(pag, afin);
                    d.busqueda.hallazgos.extend(cajas.into_iter().filter(|c| !c.is_empty()).map(|c| (pag, c)));
                    if fin {
                        d.busqueda.buscando = false;
                    }
                    if primero {
                        d.busqueda.actual = 0;
                        crate::lector::ir_a_hallazgo(d);
                    }
                }
            }
            Respuesta::Muestra { turno, w, h, rgba } => {
                if turno == self.muestra_turno {
                    // PDFium entrega el color sin multiplicar por la transparencia.
                    let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                    match &mut self.muestra {
                        Some(t) => t.set(img, TextureOptions::LINEAR),
                        None => self.muestra = Some(ctx.load_texture("muestra", img, TextureOptions::LINEAR)),
                    }
                }
            }
            Respuesta::Impreso(r) => match r {
                Ok(()) => self.avisar(ctx, "Documento enviado a la impresora", ico::PRINTER, false),
                Err(e) => self.avisar(ctx, e, ico::WARNING_CIRCLE, true),
            },
            Respuesta::SinMotor(e) => self.sin_motor = Some(e),
        }
    }

    pub fn pedir_salida(&mut self, ctx: &Context) {
        if let Some(d) = self.docs.iter().find(|d| d.con_cambios()) {
            let id = d.id;
            self.activar(ctx, id);
            self.modal = Some(Modal::Cerrar { doc: id, salir: true });
        } else {
            self.salir = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    pub fn deshacer(&mut self, ctx: &Context, rehacer: bool) {
        if let Some((id, true)) = self.doc_mut().filter(|d| d.editable()).map(|d| (d.id, d.deshacer(rehacer))) {
            self.recargar(ctx, id);
        }
    }
    pub fn agregar_marcas(&mut self, v: Vec<Marca>) {
        if !v.is_empty()
            && let Some(d) = self.doc_mut()
        {
            d.hacer(Accion::Agregar(v));
        }
    }
    pub fn borrar_elegida(&mut self, ctx: &Context) {
        let Some(d) = self.doc_mut().filter(|d| d.editable()) else { return };
        if let Some(m) = d.elegida.take().and_then(|id| d.marcas.iter().find(|m| m.id == id).cloned()) {
            d.hacer(Accion::Borrar(m));
        } else if let Some(x) = d.elegida_vieja.take().and_then(|id| d.existentes.iter().find(|e| e.id == id).cloned()) {
            d.hacer(Accion::Quitar(x.pag, x.id));
            let id = d.id;
            self.recargar(ctx, id);
        }
    }
    pub fn elegir_imagen(&self, ctx: &Context, clase: Clase) {
        let (plantilla, fondo, n) = (self.aj.plantilla, self.quitar_fondo, format!("{}-{}.png", if clase == Clase::Rubrica { "rubrica" } else { "sello" }, chrono::Local::now().timestamp_millis()));
        self.en_hilo(ctx, move || {
            let r = match sistema::elegir_imagen() {
                None => Ok(None),
                Some(o) => {
                    let _ = std::fs::create_dir_all(carpeta_firmas());
                    apariencia::importar(&o, &carpeta_firmas().join(&n), fondo).map(|_| Some(n))
                }
            };
            Mensaje::Imagen { plantilla, clase, r }
        });
    }

    fn teclado(&mut self, ctx: &Context) {
        if self.modal.is_some() {
            return;
        }
        let escribiendo = ctx.egui_wants_keyboard_input();
        let ctrl = Modifiers::COMMAND;
        let tecla = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if tecla(ctrl, Key::O) {
            self.elegir_archivos(ctx);
        }
        if tecla(ctrl | Modifiers::SHIFT, Key::S) {
            self.guardar_copia(ctx);
        }
        if tecla(ctrl, Key::S) {
            self.guardar(ctx);
        }
        if tecla(ctrl, Key::P) {
            self.imprimir(ctx);
        }
        if tecla(ctrl, Key::W)
            && let Some(id) = self.activo
        {
            self.cerrar(ctx, id, false);
        }
        let paso = if tecla(ctrl | Modifiers::SHIFT, Key::Tab) { -1 } else if tecla(ctrl, Key::Tab) { 1 } else { 0 };
        if paso != 0
            && let Some(i) = self.docs.iter().position(|d| Some(d.id) == self.activo)
        {
            let id = self.docs[(i as i32 + paso).rem_euclid(self.docs.len() as i32) as usize].id;
            self.activar(ctx, id);
        }
        if tecla(ctrl, Key::F)
            && let Some(d) = self.doc_mut()
        {
            d.busqueda.abierta = true;
            d.busqueda.enfocar = true;
        }
        if tecla(Modifiers::NONE, Key::F2) {
            self.empezar_renombrar();
        }
        if tecla(ctrl, Key::Plus) || tecla(ctrl, Key::Equals) {
            self.ampliar(1);
        }
        if tecla(ctrl, Key::Minus) {
            self.ampliar(-1);
        }
        if tecla(ctrl, Key::Num0) {
            self.poner_zoom(1.0);
        }
        if !escribiendo {
            if tecla(ctrl | Modifiers::SHIFT, Key::Z) || tecla(ctrl, Key::Y) {
                self.deshacer(ctx, true);
            }
            if tecla(ctrl, Key::Z) {
                self.deshacer(ctx, false);
            }
            if tecla(Modifiers::NONE, Key::Delete) {
                self.borrar_elegida(ctx);
            }
            if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
                && let Some(t) = self.doc().map(|d| d.texto_elegido()).filter(|t| !t.is_empty())
            {
                ctx.copy_text(t);
                self.avisar(ctx, "Texto copiado", ico::COPY, false);
            }
            if tecla(Modifiers::NONE, Key::Escape) {
                if self.vista == Vista::Plantilla {
                    self.ir_vista(ctx, Vista::Firmar);
                } else if self.vista == Vista::Firmar && self.doc().is_some_and(|d| d.ocupado.is_none()) {
                    self.ir_vista(ctx, Vista::Principal);
                }
                self.herr = Herramienta::Elegir;
                if let Some(d) = self.doc_mut() {
                    d.seleccion = None;
                    d.menu_seleccion = None;
                    d.elegida = None;
                    d.elegida_vieja = None;
                    d.busqueda.abierta = false;
                    d.busqueda.hallazgos.clear();
                }
            }
        }
    }
    pub fn empezar_renombrar(&mut self) {
        if let Some(d) = self.doc().filter(|d| d.ocupado.is_none()) {
            self.renombrando = Some((d.id, d.nombre(), true));
            self.panel_abierto = true;
            self.vista = Vista::Principal;
        }
    }
    pub fn ampliar(&mut self, s: i32) {
        const PASOS: [f32; 17] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0];
        if let Some(z) = self.doc().map(|d| d.zoom_dst) {
            let n = if s > 0 { PASOS.iter().find(|p| **p > z + 0.005) } else { PASOS.iter().rev().find(|p| **p < z - 0.005) };
            self.poner_zoom(n.copied().unwrap_or(z));
        }
    }
    pub fn poner_zoom(&mut self, z: f32) {
        if let Some(d) = self.doc_mut() {
            d.zoom_dst = z.clamp(0.25, 6.0);
            d.ancla_zoom = None;
        }
    }

    // ───────────── Barra superior ─────────────
    fn barra(&mut self, ui: &mut Ui) {
        let t = self.t;
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let fondo = ui.interact(rect, egui::Id::unique("barra"), Sense::click_and_drag());
        if fondo.double_clicked() {
            let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!m));
        } else if fondo.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let p = ui.painter().clone();
        p.image(self.logo.id(), Rect::from_center_size(pos2(rect.left() + 27.0, rect.center().y), Vec2::splat(25.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

        // Controles de la ventana.
        let mut x = rect.right();
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        for (k, (ic, n)) in [(ico::X, "Cerrar"), (if max { ico::COPY_SIMPLE } else { ico::SQUARE }, if max { "Restaurar" } else { "Maximizar" }), (ico::MINUS, "Minimizar")].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(x - 44.0, rect.top()), vec2(44.0, rect.height()));
            x -= 44.0;
            let q = ui.interact(r, egui::Id::unique(("ventana", k)), Sense::click());
            let e = encima(ui, &q, 0.12);
            p.rect_filled(r, 0.0, (if k == 0 { Color32::from_rgb(0xB8, 0x45, 0x45) } else { t.alto }).gamma_multiply(e));
            p.text(r.center(), Align2::CENTER_CENTER, ic, icono(15.0), if k == 0 { t.suave.lerp_to_gamma(Color32::WHITE, e) } else { t.suave.lerp_to_gamma(t.texto, e) });
            accesible(ui, &q, n);
            if q.clicked() {
                match k {
                    0 => self.pedir_salida(&ctx),
                    1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!max)),
                    _ => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                }
            }
        }

        // Mostrar u ocultar el panel derecho.
        x -= 42.0;
        if self.doc().is_some() {
            let mut u = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(pos2(x + 19.0, rect.center().y), Vec2::splat(32.0))));
            if boton_icono(&mut u, &t, ico::SIDEBAR_SIMPLE, if self.panel_abierto { "Ocultar opciones" } else { "Mostrar opciones" }, 32.0, false).clicked() {
                self.panel_abierto = !self.panel_abierto;
            }
        }

        // Pestañas.
        let ini = rect.left() + 52.0;
        let disp = x - ini - 58.0;
        let n = self.docs.len().max(1) as f32;
        let ancho = (disp / n).clamp(64.0, 210.0);
        let (mut cerrar, mut activar) = (None, None);
        let mut px = ini;
        for d in &self.docs {
            let ap = suave(nacer(&ctx, egui::Id::unique(("nace", d.id)), 0.28));
            let w = ancho * if d.estado == Estado::Cargando { ap.max(0.3) } else { 1.0 };
            let r = Rect::from_min_max(pos2(px + 2.0, rect.top() + 7.0), pos2(px + w - 2.0, rect.bottom() - 7.0));
            px += w;
            if px > x - 40.0 {
                break;
            }
            let q = ui.interact(r, egui::Id::unique(("pestaña", d.id)), Sense::click());
            let act = self.activo == Some(d.id);
            let a = suave(ctx.animate_bool_with_time(q.id.with("a"), act, 0.22));
            let e = encima(ui, &q, 0.14);
            let cr = CornerRadius::same(10);
            p.rect_filled(r, cr, t.panel.gamma_multiply(e * 0.7 * (1.0 - a)));
            // La pestaña activa se acerca al tono más claro de cada versión.
            p.rect_filled(r, cr, (if self.aj.claro { t.panel } else { t.alto }).gamma_multiply(a));
            let cierre = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), Vec2::splat(22.0));
            let qc = ui.interact(cierre, egui::Id::unique(("cerrar", d.id)), Sense::click());
            let sobre = q.hovered() || qc.hovered();
            let texto_r = Rect::from_min_max(pos2(r.left() + 14.0, r.top()), pos2(cierre.left() - 2.0, r.bottom()));
            let col = t.suave.lerp_to_gamma(t.texto, a.max(e * 0.6));
            let mut job = text::LayoutJob::simple_singleline(d.nombre(), normal(12.5), col);
            job.wrap = text::TextWrapping::truncate_at_width(texto_r.width());
            let g = p.layout_job(job);
            p.galley(pos2(texto_r.left(), r.center().y - g.size().y / 2.0), g, col);
            if d.con_cambios() && !sobre {
                p.circle_filled(cierre.center(), 3.5, t.texto);
            } else if (act || sobre) && w > 70.0 {
                let ec = encima(ui, &qc, 0.12);
                p.circle_filled(cierre.center(), 10.0, t.borde.gamma_multiply(ec));
                p.text(cierre.center(), Align2::CENTER_CENTER, ico::X, icono(12.0), t.suave.lerp_to_gamma(t.texto, ec));
            }
            accesible(ui, &q, &d.nombre());
            accesible(ui, &qc, "Cerrar documento");
            if qc.clicked() || q.middle_clicked() {
                cerrar = Some(d.id);
            } else if q.clicked() {
                activar = Some(d.id);
            }
            q.on_hover_ui_at_pointer(|ui| ayuda_flotante(ui, &d.ruta.to_string_lossy()));
        }
        let mas = Rect::from_center_size(pos2(px + 20.0, rect.center().y), Vec2::splat(30.0));
        let mut u = ui.new_child(UiBuilder::new().max_rect(mas));
        if boton_icono(&mut u, &t, ico::PLUS, "Abrir otro PDF (Ctrl+O)", 30.0, false).clicked() {
            self.elegir_archivos(&ctx);
        }
        if let Some(id) = activar {
            self.activar(&ctx, id);
        }
        if let Some(id) = cerrar {
            self.cerrar(&ctx, id, false);
        }
    }

    /// Permite cambiar el tamaño de la ventana desde sus bordes.
    fn bordes(&self, ctx: &Context) {
        let (max, p) = ctx.input(|i| (i.viewport().maximized.unwrap_or(false), i.pointer.latest_pos()));
        let (Some(p), false) = (p, max) else { return };
        let r = ctx.content_rect();
        let m = 5.0;
        let (o, e, n, s) = (p.x < r.left() + m, p.x > r.right() - m, p.y < r.top() + m, p.y > r.bottom() - m);
        use viewport::ResizeDirection as D;
        let (d, c) = match (n, s, o, e) {
            (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNwSe),
            (true, _, _, true) => (D::NorthEast, CursorIcon::ResizeNeSw),
            (_, true, true, _) => (D::SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeNwSe),
            (true, ..) => (D::North, CursorIcon::ResizeVertical),
            (_, true, ..) => (D::South, CursorIcon::ResizeVertical),
            (_, _, true, _) => (D::West, CursorIcon::ResizeHorizontal),
            (_, _, _, true) => (D::East, CursorIcon::ResizeHorizontal),
            _ => return,
        };
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }

    fn mostrar_avisos(&mut self, ctx: &Context, area: Rect) {
        let ahora = ctx.input(|i| i.time);
        self.avisos.retain(|a| ahora - a.desde < a.dura);
        let t = self.t;
        let mut y = area.bottom() - 74.0;
        let mut quitar = None;
        for (i, a) in self.avisos.iter().enumerate().rev() {
            let v = (ahora - a.desde) as f32;
            let k = suave(v / 0.3) * suave(((a.dura as f32) - v) / 0.25);
            let r = Area::new(egui::Id::unique(("aviso", a.desde.to_bits()))).order(Order::Foreground).fixed_pos(pos2(area.center().x, y + 14.0 * (1.0 - k))).pivot(Align2::CENTER_BOTTOM).sense(Sense::click()).show(ctx, |ui| {
                ui.set_opacity(k);
                Frame::new().fill(t.principal).corner_radius(12).inner_margin(Margin::symmetric(16, 11)).show(ui, |ui| {
                    ui.set_max_width((area.width() - 80.0).min(460.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(a.icono).font(icono(18.0)).color(if a.malo { if self.aj.claro { OSCURO.mal } else { CLARO.mal } } else { t.sobre_principal }));
                        ui.add_space(10.0);
                        ui.add(Label::new(RichText::new(&a.texto).font(normal(13.0)).color(t.sobre_principal)).wrap());
                    });
                });
            });
            if r.response.clicked() {
                quitar = Some(i);
            }
            y -= r.response.rect.height() + 10.0;
        }
        if let Some(i) = quitar {
            self.avisos.remove(i);
        }
        if !self.avisos.is_empty() {
            let animando = self.avisos.iter().any(|a| { let v = ahora - a.desde; v < 0.35 || a.dura - v < 0.3 });
            if animando { ctx.request_repaint() } else { ctx.request_repaint_after_secs(0.1) }
        }
    }

    fn mostrar_modal(&mut self, ctx: &Context) {
        let Some(m) = &self.modal else { return };
        let t = self.t;
        let (id, titulo, texto, si, no) = match m {
            Modal::Cerrar { doc, .. } => (*doc, "¿Guardar los cambios?", "Hiciste cambios que aún no se han guardado.", "Guardar", "No guardar"),
            Modal::CambioAjeno { doc } => (*doc, "El archivo cambió fuera de LexLeo", "Otro programa lo modificó después de que lo abriste. Para no perder esa versión, guarda la tuya como copia.", "Guardar como copia", "Reemplazar"),
        };
        let nombre = self.docs.iter().find(|d| d.id == id).map(|d| d.nombre()).unwrap_or_default();
        let ocupado = self.docs.iter().find(|d| d.id == id).is_some_and(|d| d.ocupado.is_some());
        let mut que = 0;
        let r = egui::Modal::new(egui::Id::unique("modal")).backdrop_color(Color32::from_black_alpha(140)).frame(Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.borde)).corner_radius(18).inner_margin(26)).show(ctx, |ui| {
            ui.set_width(390.0);
            ui.label(RichText::new(titulo).font(fuerte(19.0)));
            ui.add_space(8.0);
            ui.label(RichText::new(&nombre).font(media(13.0)).color(t.suave));
            ui.add_space(6.0);
            ui.label(RichText::new(texto).font(normal(13.5)).color(t.suave));
            ui.add_space(22.0);
            ui.add_enabled_ui(!ocupado, |ui| {
                ui.horizontal(|ui| {
                    if boton(ui, &t, "", si, 0.0, true).clicked() {
                        que = 1;
                    }
                    ui.add_space(8.0);
                    if boton(ui, &t, "", no, 0.0, false).clicked() {
                        que = 2;
                    }
                    ui.add_space(8.0);
                    if boton(ui, &t, "", "Volver", 0.0, false).clicked() {
                        que = 3;
                    }
                });
            });
        });
        if r.should_close() && !ocupado {
            que = 3;
        }
        let cerrar = match m { Modal::Cerrar { salir, .. } => Some(*salir), _ => None };
        match (que, cerrar) {
            (0, _) => {}
            (1, Some(_)) => {
                self.activar(ctx, id);
                self.guardar(ctx);
            }
            (2, Some(salir)) => {
                self.modal = None;
                self.cerrar(ctx, id, true);
                if salir {
                    self.pedir_salida(ctx);
                }
            }
            (1, None) => {
                self.modal = None;
                self.activar(ctx, id);
                if self.colocando.as_ref().is_some_and(|c| c.puesta.is_some()) { self.firmar(ctx, true) } else { self.guardar_copia(ctx) }
            }
            (2, None) => {
                self.modal = None;
                if self.colocando.as_ref().is_some_and(|c| c.puesta.is_some()) {
                    if let Some(d) = self.por_id(id) {
                        d.modificado_en = mtime(&d.ruta);
                    }
                    self.firmar(ctx, false);
                } else if let Some(r) = self.por_id(id).map(|d| d.ruta.clone()) {
                    self.escribir(ctx, id, r, false, true);
                }
            }
            _ => self.modal = None,
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Cerrar desde la barra de tareas con la ventana minimizada: si hay cambios, se muestra para preguntar.
        let (min, cerrar) = ctx.input(|i| (i.viewport().minimized.unwrap_or(false), i.viewport().close_requested()));
        if min && cerrar && !self.salir && self.docs.iter().any(|d| d.con_cambios()) {
            sistema::traer_al_frente(self.hwnd);
        }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.atender(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.salir {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.pedir_salida(&ctx);
        }
        let k = ctx.animate_bool_with_time(egui::Id::unique("claro"), self.aj.claro, 0.35);
        let t = Tema::mezcla(k);
        if t != self.t {
            self.t = t;
            t.aplicar(&ctx, k > 0.5);
        }
        if self.vestida != Some(self.aj.claro) {
            self.vestida = Some(self.aj.claro);
            let b = if self.aj.claro { CLARO.borde } else { OSCURO.borde };
            sistema::vestir_ventana(self.hwnd, [b.r(), b.g(), b.b()]);
        }
        let soltados: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !soltados.is_empty() {
            self.abrir(&ctx, soltados.into_iter().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))).collect());
        }
        // Al volver a la ventana se revisa si UKC ya inició sesión o si cambió el programa predeterminado.
        let (foco, ahora) = ctx.input(|i| (i.focused && !i.events.is_empty() && i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true))), i.time));
        if foco && ahora - self.certs_en > 1.0 {
            self.buscar_certificados(&ctx);
            self.predeterminado = sistema::es_predeterminado();
        }
        self.teclado(&ctx);

        let todo = ui.max_rect();
        ui.painter().rect_filled(todo, 0.0, t.barra);
        let barra = Rect::from_min_size(todo.min, vec2(todo.width(), 46.0));
        let ap = suave(ctx.animate_bool_with_time(egui::Id::unique("panel"), self.panel_abierto, 0.26));
        let wp = 316.0;
        let resto = Rect::from_min_max(barra.left_bottom(), todo.max);
        let lect = Rect::from_min_max(resto.min, pos2(resto.right() - wp * ap, resto.bottom()));
        let pan = Rect::from_min_size(pos2(lect.right(), resto.top()), vec2(wp, resto.height()));

        if let Some(e) = self.sin_motor.clone() {
            ui.painter().text(lect.center(), Align2::CENTER_CENTER, e, normal(14.0), t.mal);
        } else {
            let mut u = ui.new_child(UiBuilder::new().id_salt("lector").max_rect(lect));
            u.set_clip_rect(lect);
            if self.vista == Vista::Plantilla { self.editor(&mut u) } else { self.lector(&mut u) }
        }
        if ap > 0.0 {
            let mut u = ui.new_child(UiBuilder::new().id_salt("panel").max_rect(pan));
            u.set_clip_rect(pan.intersect(todo));
            self.panel(&mut u);
        }
        let mut u = ui.new_child(UiBuilder::new().id_salt("barra").max_rect(barra));
        self.barra(&mut u);
        self.bordes(&ctx);
        self.mostrar_modal(&ctx);
        self.mostrar_avisos(&ctx, lect);

        if let Some(r) = ctx.input(|i| (!i.viewport().maximized.unwrap_or(false) && !i.viewport().minimized.unwrap_or(false)).then_some(i.viewport().inner_rect).flatten()) {
            // El tamaño se guarda al salir, no en cada cuadro.
            self.aj.ventana = Some([r.width().round(), r.height().round()]);
            self.aj_guardados.ventana = self.aj.ventana;
        }
        if self.aj != self.aj_guardados && !ctx.input(|i| i.pointer.any_down()) {
            self.aj_guardados = self.aj.clone();
            self.aj.guardar();
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.aj.guardar();
    }
    fn clear_color(&self, _v: &Visuals) -> [f32; 4] {
        self.t.lectura.to_normalized_gamma_f32()
    }
}
