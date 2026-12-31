//! Hilo dueño de PDFium: abre documentos, dibuja páginas, extrae texto, busca e imprime.
use crate::geom::{Afin, R};
pub use crate::texto::*;
use crate::pdfium::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

pub type Id = u64;

#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDibujo {
    pub doc: Id,
    pub version: u32,
    pub pag: usize,
    /// Tamaño de la página completa en píxeles.
    pub pw: u32,
    pub ph: u32,
    /// Región solicitada; `None` es la página completa.
    pub region: Option<[u32; 4]>,
}

pub enum Orden {
    Abrir { doc: Id, version: u32, datos: Arc<Vec<u8>>, clave: Option<String> },
    Texto { doc: Id, version: u32, pag: usize },
    Buscar { doc: Id, turno: u64, que: String },
    Imprimir { doc: Id, trabajo: crate::sistema::TrabajoImpresion },
    Cerrar { doc: Id },
    /// Dibuja la primera página de un PDF pequeño con fondo transparente (vista de la firma).
    Muestra { turno: u64, datos: Vec<u8>, w: u32, h: u32 },
}

pub enum Respuesta {
    Abierto { doc: Id, version: u32, paginas: Vec<(f32, f32)>, protegido: bool },
    Fallo { doc: Id, version: u32, error: ErrorAbrir },
    Dibujo { pedido: PedidoDibujo, w: usize, h: usize, rgba: Vec<u8>, afin: Afin },
    Texto { doc: Id, version: u32, pag: usize, texto: Vec<Caracter>, afin: Afin },
    Hallazgos { doc: Id, turno: u64, pag: usize, cajas: Vec<Vec<R>>, afin: Afin, fin: bool },
    Muestra { turno: u64, w: usize, h: usize, rgba: Vec<u8> },
    Impreso(Result<(), String>),
    SinMotor(String),
}

#[derive(Default)]
struct Cola {
    ordenes: VecDeque<Orden>,
    dibujos: Vec<PedidoDibujo>,
    salir: bool,
}

pub struct Motor {
    cola: Arc<(Mutex<Cola>, Condvar)>,
    pub respuestas: Receiver<Respuesta>,
}

impl Motor {
    pub fn iniciar(avisar: impl Fn() + Send + 'static) -> Self {
        let cola = Arc::new((Mutex::new(Cola::default()), Condvar::new()));
        let (tx, rx) = channel();
        let c2 = cola.clone();
        std::thread::Builder::new().name("motor-pdf".into()).stack_size(16 << 20).spawn(move || trabajar(c2, tx, avisar)).expect("hilo del motor");
        Motor { cola, respuestas: rx }
    }
    pub fn pedir(&self, o: Orden) {
        self.cola.0.lock().unwrap().ordenes.push_back(o);
        self.cola.1.notify_one();
    }
    /// Sustituye la lista de dibujos deseados; lo que ya no se ve deja de calcularse.
    pub fn dibujar(&self, pedidos: Vec<PedidoDibujo>) {
        let mut c = self.cola.0.lock().unwrap();
        if c.dibujos != pedidos {
            c.dibujos = pedidos;
            self.cola.1.notify_one();
        }
    }
}
impl Drop for Motor {
    fn drop(&mut self) {
        self.cola.0.lock().unwrap().salir = true;
        self.cola.1.notify_one();
    }
}

struct Abierto {
    h: Doc,
    _datos: Arc<Vec<u8>>,
    version: u32,
    paginas: Vec<(f32, f32)>,
}

struct Busqueda {
    doc: Id,
    turno: u64,
    que: String,
    sig: usize,
}

fn trabajar(cola: Arc<(Mutex<Cola>, Condvar)>, tx: Sender<Respuesta>, avisar: impl Fn()) {
    let enviar = |r| {
        let _ = tx.send(r);
        avisar();
    };
    let pf = match Pdfium::cargar() {
        Ok(p) => p,
        Err(e) => return enviar(Respuesta::SinMotor(e)),
    };
    let mut docs: HashMap<Id, Abierto> = HashMap::new();
    let mut hechos: HashSet<String> = HashSet::new();
    let mut busqueda: Option<Busqueda> = None;
    loop {
        let (orden, dibujo) = {
            let mut c = cola.0.lock().unwrap();
            loop {
                if c.salir {
                    return;
                }
                if let Some(o) = c.ordenes.pop_front() {
                    break (Some(o), None);
                }
                if let Some(p) = c.dibujos.iter().find(|p| !hechos.contains(&format!("{p:?}")) && docs.get(&p.doc).is_some_and(|d| d.version == p.version)) {
                    break (None, Some(p.clone()));
                }
                // Recuerda solo lo que aún se desea, para poder volver a dibujarlo más tarde.
                let vigentes: HashSet<String> = c.dibujos.iter().map(|p| format!("{p:?}")).collect();
                hechos.retain(|h| vigentes.contains(h));
                if busqueda.is_some() {
                    break (None, None);
                }
                c = cola.1.wait(c).unwrap();
            }
        };
        if let Some(p) = dibujo {
            hechos.insert(format!("{p:?}"));
            let Some(d) = docs.get(&p.doc) else { continue };
            let tam = d.paginas.get(p.pag).copied().unwrap_or((612.0, 792.0));
            let reg = p.region.unwrap_or([0, 0, p.pw, p.ph]);
            unsafe {
                let pg = (pf.FPDF_LoadPage)(d.h.h, p.pag as i32);
                let (rgba, af) = if pg.is_null() {
                    (vec![255; (reg[2] * reg[3] * 4) as usize], Afin { a: 1.0, b: 0.0, c: 0.0, d: -1.0, e: 0.0, f: tam.1 })
                } else {
                    (pf.dibujar(&d.h, pg, p.pw as i32, p.ph as i32, reg.map(|x| x as i32), CON_ANOTACIONES | RGBA, true), afin(&pf, pg, tam.0, tam.1))
                };
                if !pg.is_null() {
                    (pf.FPDF_ClosePage)(pg);
                }
                enviar(Respuesta::Dibujo { w: reg[2] as usize, h: reg[3] as usize, pedido: p, rgba, afin: af });
            }
            continue;
        }
        let Some(orden) = orden else {
            // Turno libre: avanza una página de la búsqueda.
            if let Some(b) = &mut busqueda {
                match docs.get(&b.doc) {
                    Some(d) if b.sig < d.paginas.len() => {
                        let (i, tam) = (b.sig, d.paginas[b.sig]);
                        b.sig += 1;
                        let fin = b.sig == d.paginas.len();
                        let (doc, turno) = (b.doc, b.turno);
                        let pg = unsafe { (pf.FPDF_LoadPage)(d.h.h, i as i32) };
                        if !pg.is_null() {
                            let cajas = buscar(&caracteres(&pf, pg), &b.que);
                            let af = afin(&pf, pg, tam.0, tam.1);
                            unsafe { (pf.FPDF_ClosePage)(pg) };
                            if !cajas.is_empty() || fin {
                                enviar(Respuesta::Hallazgos { doc, turno, pag: i, cajas, afin: af, fin });
                            }
                        }
                        if fin {
                            busqueda = None;
                        }
                    }
                    _ => busqueda = None,
                }
            }
            continue;
        };
        match orden {
            Orden::Abrir { doc, version, datos, clave } => match pf.abrir(&datos, clave.as_deref()) {
                Ok(h) => {
                    let n = unsafe { (pf.FPDF_GetPageCount)(h.h) }.max(0) as usize;
                    let paginas: Vec<_> = (0..n).map(|i| pf.tamano(&h, i)).collect();
                    let protegido = unsafe { (pf.FPDF_GetSecurityHandlerRevision)(h.h) } != -1;
                    if let Some(v) = docs.insert(doc, Abierto { h, _datos: datos, version, paginas: paginas.clone() }) {
                        pf.cerrar(v.h);
                    }
                    if n == 0 {
                        enviar(Respuesta::Fallo { doc, version, error: ErrorAbrir::Danado });
                    } else {
                        enviar(Respuesta::Abierto { doc, version, paginas, protegido });
                    }
                }
                Err(error) => enviar(Respuesta::Fallo { doc, version, error }),
            },
            Orden::Texto { doc, version, pag } => {
                if let Some(d) = docs.get(&doc).filter(|d| d.version == version && pag < d.paginas.len()) {
                    let pg = unsafe { (pf.FPDF_LoadPage)(d.h.h, pag as i32) };
                    if !pg.is_null() {
                        let t = d.paginas[pag];
                        let r = Respuesta::Texto { doc, version, pag, texto: caracteres(&pf, pg), afin: afin(&pf, pg, t.0, t.1) };
                        unsafe { (pf.FPDF_ClosePage)(pg) };
                        enviar(r);
                    }
                }
            }
            Orden::Buscar { doc, turno, que } => busqueda = (!que.trim().is_empty()).then_some(Busqueda { doc, turno, que, sig: 0 }),
            Orden::Imprimir { doc, trabajo } => {
                if let Some(d) = docs.get(&doc) {
                    enviar(Respuesta::Impreso(trabajo.ejecutar(&pf, &d.h, &d.paginas)));
                }
            }
            Orden::Muestra { turno, datos, w, h } => {
                if let Ok(d) = pf.abrir(&datos, None) {
                    unsafe {
                        let pg = (pf.FPDF_LoadPage)(d.h, 0);
                        if !pg.is_null() {
                            let rgba = pf.dibujar(&d, pg, w as i32, h as i32, [0, 0, w as i32, h as i32], RGBA, false);
                            (pf.FPDF_ClosePage)(pg);
                            enviar(Respuesta::Muestra { turno, w: w as usize, h: h as usize, rgba });
                        }
                    }
                    pf.cerrar(d);
                }
            }
            Orden::Cerrar { doc } => {
                if let Some(d) = docs.remove(&doc) {
                    pf.cerrar(d.h);
                }
            }
        }
    }
}
