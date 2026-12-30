//! Estado de cada documento abierto.
use crate::escritura::{Existente, Marca};
use crate::firma::verificar::Firma;
use crate::geom::{Afin, R};
use crate::motor::{Caracter, Id, por_lineas};
use eframe::egui::*;
use lopdf::ObjectId;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

pub const PUNTO: f32 = 96.0 / 72.0;
pub const ENTRE: f32 = 18.0;
pub const MARGEN: f32 = 28.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Estado {
    Cargando,
    PideClave { error: bool },
    Listo,
    Error(String),
}

pub struct Imagen {
    pub tex: TextureHandle,
    pub pw: u32,
    pub ph: u32,
    pub version: u32,
}
pub struct Detalle {
    pub pag: usize,
    pub pw: u32,
    pub region: [u32; 4],
    pub version: u32,
    pub tex: TextureHandle,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seleccion {
    pub ancla: (usize, usize),
    pub cabeza: (usize, usize),
}

#[derive(Clone, Debug)]
pub enum Accion {
    Agregar(Vec<Marca>),
    Borrar(Marca),
    Mover { id: u64, dx: f32, dy: f32 },
    Quitar(usize, ObjectId),
}

#[derive(Default)]
pub struct Busqueda {
    pub abierta: bool,
    pub texto: String,
    pub turno: u64,
    pub hallazgos: Vec<(usize, Vec<R>)>,
    pub actual: usize,
    pub buscando: bool,
    pub enfocar: bool,
}

pub struct Documento {
    pub id: Id,
    pub ruta: PathBuf,
    /// Contenido tal como está en el disco.
    pub datos: Arc<Vec<u8>>,
    pub modificado_en: Option<SystemTime>,
    pub version: u32,
    pub clave: Option<String>,
    pub estado: Estado,
    pub paginas: Vec<(f32, f32)>,
    pub afines: HashMap<usize, Afin>,
    pub protegido: bool,
    pub zoom: f32,
    pub zoom_dst: f32,
    pub ancla_zoom: Option<Pos2>,
    pub desp: Vec2,
    pub salto: Option<f32>,
    pub quieto_desde: f64,
    pub imagenes: HashMap<usize, Imagen>,
    pub detalle: Option<Detalle>,
    pub textos: HashMap<usize, Vec<Caracter>>,
    pub textos_pedidos: HashSet<usize>,
    pub marcas: Vec<Marca>,
    pub quitar: Vec<(usize, ObjectId)>,
    pub hechas: Vec<Accion>,
    pub deshechas: Vec<Accion>,
    pub existentes: Vec<Existente>,
    pub firmas: Vec<Firma>,
    pub analizado: bool,
    pub seleccion: Option<Seleccion>,
    pub menu_seleccion: Option<Pos2>,
    pub elegida: Option<u64>,
    pub elegida_vieja: Option<ObjectId>,
    pub busqueda: Busqueda,
    pub ocupado: Option<&'static str>,
    pub celebrar: Option<f64>,
}

impl Documento {
    pub fn nuevo(id: Id, ruta: PathBuf, zoom: f32) -> Self {
        Documento {
            id,
            ruta,
            datos: Arc::default(),
            modificado_en: None,
            version: 0,
            clave: None,
            estado: Estado::Cargando,
            paginas: vec![],
            afines: HashMap::new(),
            protegido: false,
            zoom,
            zoom_dst: zoom,
            ancla_zoom: None,
            // Una página más ancha que la vista empieza mostrando su orilla izquierda.
            desp: vec2(-1.0e6, 0.0),
            salto: None,
            quieto_desde: 0.0,
            imagenes: HashMap::new(),
            detalle: None,
            textos: HashMap::new(),
            textos_pedidos: HashSet::new(),
            marcas: vec![],
            quitar: vec![],
            hechas: vec![],
            deshechas: vec![],
            existentes: vec![],
            firmas: vec![],
            analizado: false,
            seleccion: None,
            menu_seleccion: None,
            elegida: None,
            elegida_vieja: None,
            busqueda: Busqueda::default(),
            ocupado: None,
            celebrar: None,
        }
    }
    pub fn nombre(&self) -> String {
        self.ruta.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }
    pub fn con_cambios(&self) -> bool {
        !self.marcas.is_empty() || !self.quitar.is_empty()
    }
    pub fn editable(&self) -> bool {
        self.estado == Estado::Listo && !self.protegido && self.ocupado.is_none()
    }
    pub fn firmado(&self) -> bool {
        !self.firmas.is_empty()
    }
    pub fn escala(&self) -> f32 {
        PUNTO * self.zoom
    }
    /// Posición vertical y tamaño de cada página en la vista continua.
    pub fn paginas_en(&self, zoom: f32) -> (Vec<(f32, Vec2)>, f32) {
        let mut y = MARGEN;
        let v = self.paginas.iter().map(|(w, h)| {
            let t = vec2(*w, *h) * PUNTO * zoom;
            let r = (y, t);
            y += t.y + ENTRE;
            r
        }).collect();
        (v, y - ENTRE + MARGEN)
    }
    pub fn ancho_maximo(&self) -> f32 {
        self.paginas.iter().map(|p| p.0).fold(0.0, f32::max)
    }
    pub fn pagina_actual(&self, alto_vista: f32) -> usize {
        let (v, _) = self.paginas_en(self.zoom);
        let m = self.desp.y + alto_vista * 0.4;
        v.iter().rposition(|(y, _)| *y <= m).unwrap_or(0)
    }
    pub fn ir_a(&mut self, pag: usize, y_visual: f32) {
        let (v, _) = self.paginas_en(self.zoom_dst);
        if let Some((y, _)) = v.get(pag) {
            self.salto = Some(y + y_visual * PUNTO * self.zoom_dst - 14.0);
        }
    }
    pub fn afin(&self, pag: usize) -> Afin {
        self.afines.get(&pag).copied().unwrap_or(Afin { a: 1.0, b: 0.0, c: 0.0, d: -1.0, e: 0.0, f: self.paginas.get(pag).map_or(792.0, |p| p.1) })
    }

    // ───────────── Selección de texto ─────────────
    /// Posición del cursor de texto más cercana al punto (en espacio PDF).
    pub fn caracter_en(&self, pag: usize, p: [f32; 2], margen: f32) -> Option<usize> {
        let t = self.textos.get(&pag)?;
        let mut mejor = (f32::MAX, 0);
        for (i, c) in t.iter().enumerate().filter(|(_, c)| c.r.w() > 0.0) {
            let dx = (c.r.x0 - p[0]).max(p[0] - c.r.x1).max(0.0);
            let dy = (c.r.y0 - p[1]).max(p[1] - c.r.y1).max(0.0);
            let d = dx + dy * 4.0;
            if d < mejor.0 {
                mejor = (d, if p[0] > (c.r.x0 + c.r.x1) / 2.0 { i + 1 } else { i });
            }
        }
        (mejor.0 <= margen).then_some(mejor.1)
    }
    pub fn rango(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        let Some(s) = self.seleccion else { return vec![] };
        let (a, b) = if s.ancla <= s.cabeza { (s.ancla, s.cabeza) } else { (s.cabeza, s.ancla) };
        (a.0..=b.0)
            .filter_map(|p| {
                let n = self.textos.get(&p)?.len();
                let r = (if p == a.0 { a.1 } else { 0 }).min(n)..(if p == b.0 { b.1 } else { n }).min(n);
                (!r.is_empty()).then_some((p, r))
            })
            .collect()
    }
    pub fn texto_elegido(&self) -> String {
        self.rango().into_iter().map(|(p, r)| self.textos[&p][r].iter().map(|c| c.c).filter(|c| *c != '\0').collect::<String>()).collect::<Vec<_>>().join("\n")
    }
    pub fn cajas_elegidas(&self) -> Vec<(usize, Vec<R>)> {
        self.rango().into_iter().map(|(p, r)| (p, por_lineas(&self.textos[&p][r]))).filter(|(_, v)| !v.is_empty()).collect()
    }
    pub fn palabra(&self, pag: usize, i: usize) -> (usize, usize) {
        let t = &self.textos[&pag];
        let es = |k: usize| t.get(k).is_some_and(|c| c.c.is_alphanumeric());
        let i = if es(i) { i } else { i.saturating_sub(1) };
        let (mut a, mut b) = (i, i);
        while a > 0 && es(a - 1) {
            a -= 1;
        }
        while es(b) {
            b += 1;
        }
        (a, b)
    }

    // ───────────── Historial ─────────────
    pub fn hacer(&mut self, a: Accion) {
        self.ejecutar(&a, false);
        self.hechas.push(a);
        self.deshechas.clear();
    }
    /// Registra un movimiento que ya se aplicó mientras se arrastraba.
    pub fn anotar(&mut self, a: Accion) {
        self.hechas.push(a);
        self.deshechas.clear();
    }
    fn ejecutar(&mut self, a: &Accion, inverso: bool) {
        match a {
            Accion::Agregar(v) if !inverso => self.marcas.extend(v.iter().cloned()),
            Accion::Agregar(v) => self.marcas.retain(|m| !v.iter().any(|x| x.id == m.id)),
            Accion::Borrar(m) if !inverso => self.marcas.retain(|x| x.id != m.id),
            Accion::Borrar(m) => self.marcas.push(m.clone()),
            Accion::Mover { id, dx, dy } => {
                let s = if inverso { -1.0 } else { 1.0 };
                if let Some(m) = self.marcas.iter_mut().find(|m| m.id == *id) {
                    m.mover(dx * s, dy * s);
                }
            }
            Accion::Quitar(p, id) if !inverso => self.quitar.push((*p, *id)),
            Accion::Quitar(_, id) => self.quitar.retain(|q| q.1 != *id),
        }
    }
    /// Devuelve `true` si hay que volver a dibujar el documento.
    pub fn deshacer(&mut self, rehacer: bool) -> bool {
        self.elegida = None;
        let a = if rehacer { self.deshechas.pop() } else { self.hechas.pop() };
        let Some(a) = a else { return false };
        self.ejecutar(&a, !rehacer);
        let r = matches!(a, Accion::Quitar(..));
        if rehacer { self.hechas.push(a) } else { self.deshechas.push(a) }
        r
    }
    pub fn olvidar_cambios(&mut self) {
        self.marcas.clear();
        self.quitar.clear();
        self.hechas.clear();
        self.deshechas.clear();
        self.elegida = None;
        self.elegida_vieja = None;
    }
}
