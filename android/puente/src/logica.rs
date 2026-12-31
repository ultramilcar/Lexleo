//! Lo que la aplicación Android le pide al núcleo, sin nada propio de Android para poder probarlo aparte.
use lopdf::ObjectId;
use nucleo::escaner::{self, Filtro, Foto, Hojas, Pagina, Tamano};
use nucleo::escritura::{self, Marca, Tipo};
use nucleo::firma::verificar;
use nucleo::geom::{Afin, R};
use nucleo::pdfium::*;
use nucleo::texto::{self, Caracter};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

struct Abierto {
    h: Doc,
    datos: Arc<Vec<u8>>,
    paginas: Vec<(f32, f32)>,
    textos: HashMap<usize, Vec<Caracter>>,
}

struct Taller {
    pf: Pdfium,
    docs: HashMap<i64, Abierto>,
    sig: i64,
}
// PDFium no admite uso simultáneo: todo pasa por este único candado.
unsafe impl Send for Taller {}

static TALLER: Mutex<Option<Taller>> = Mutex::new(None);

fn con<T>(f: impl FnOnce(&mut Taller) -> T) -> Result<T, String> {
    let mut t = TALLER.lock().unwrap_or_else(|e| e.into_inner());
    if t.is_none() {
        *t = Some(Taller { pf: Pdfium::cargar()?, docs: HashMap::new(), sig: 1 });
    }
    Ok(f(t.as_mut().unwrap()))
}

impl Taller {
    fn texto(&mut self, id: i64, pag: usize) -> Option<&Vec<Caracter>> {
        let d = self.docs.get_mut(&id)?;
        if pag >= d.paginas.len() {
            return None;
        }
        if !d.textos.contains_key(&pag) {
            let v = unsafe {
                let p = (self.pf.FPDF_LoadPage)(d.h.h, pag as i32);
                if p.is_null() {
                    vec![]
                } else {
                    let v = texto::caracteres(&self.pf, p);
                    (self.pf.FPDF_ClosePage)(p);
                    v
                }
            };
            d.textos.insert(pag, v);
        }
        d.textos.get(&pag)
    }
    fn cargar(&mut self, datos: Arc<Vec<u8>>, clave: Option<&str>) -> Value {
        match self.pf.abrir(&datos, clave) {
            Err(ErrorAbrir::Clave) => json!({"error": if clave.is_some() { "clave-mala" } else { "clave" }}),
            Err(ErrorAbrir::Danado) => json!({"error": "El archivo está dañado o no es un PDF."}),
            Ok(h) => {
                let n = unsafe { (self.pf.FPDF_GetPageCount)(h.h) }.max(0) as usize;
                let paginas: Vec<(f32, f32)> = (0..n).map(|i| self.pf.tamano(&h, i)).collect();
                let id = self.sig;
                self.sig += 1;
                let j = json!({"id": id, "paginas": paginas, "bytes": datos.len()});
                self.docs.insert(id, Abierto { h, datos, paginas, textos: HashMap::new() });
                j
            }
        }
    }
}

pub fn abrir(ruta: &str, clave: Option<&str>) -> String {
    let datos = match std::fs::read(ruta) {
        Ok(d) => d,
        Err(e) => return json!({"error": e.to_string()}).to_string(),
    };
    con(|t| t.cargar(Arc::new(datos), clave)).unwrap_or_else(|e| json!({"error": e})).to_string()
}

pub fn cerrar(id: i64) {
    let _ = con(|t| {
        if let Some(d) = t.docs.remove(&id) {
            t.pf.cerrar(d.h);
        }
    });
}

/// Dibuja una región en `destino` (RGBA) y devuelve la transformación de la página.
pub fn dibujar(id: i64, pag: usize, pw: i32, ph: i32, region: [i32; 4], destino: &mut [u8]) -> Option<[f32; 6]> {
    con(|t| {
        let d = t.docs.get(&id)?;
        let (w, h) = *d.paginas.get(pag)?;
        unsafe {
            let p = (t.pf.FPDF_LoadPage)(d.h.h, pag as i32);
            if p.is_null() {
                return None;
            }
            let v = t.pf.dibujar(&d.h, p, pw, ph, region, CON_ANOTACIONES | RGBA, true);
            let af = texto::afin(&t.pf, p, w, h);
            (t.pf.FPDF_ClosePage)(p);
            if v.len() > destino.len() {
                return None;
            }
            destino[..v.len()].copy_from_slice(&v);
            Some([af.a, af.b, af.c, af.d, af.e, af.f])
        }
    })
    .ok()
    .flatten()
}

fn cajas(v: &[R]) -> Vec<f32> {
    v.iter().flat_map(|r| [r.x0, r.y0, r.x1, r.y1]).collect()
}

/// Posición de texto más cercana a un punto (espacio PDF); -1 si no hay texto a esa distancia.
pub fn cursor(id: i64, pag: usize, p: [f32; 2], margen: f32) -> i32 {
    con(|t| t.texto(id, pag).and_then(|v| cerca(v, p, margen))).ok().flatten().map_or(-1, |i| i as i32)
}

fn cerca(t: &[Caracter], p: [f32; 2], margen: f32) -> Option<usize> {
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

/// Inicio y fin de la palabra que contiene la posición.
pub fn palabra(id: i64, pag: usize, i: usize) -> Option<[i32; 2]> {
    con(|t| {
        let v = t.texto(id, pag)?;
        let es = |k: usize| v.get(k).is_some_and(|c| c.c.is_alphanumeric());
        let i = if es(i) { i } else { i.saturating_sub(1) };
        let (mut a, mut b) = (i, i);
        while a > 0 && es(a - 1) {
            a -= 1;
        }
        while es(b) {
            b += 1;
        }
        (b > a).then_some([a as i32, b as i32])
    })
    .ok()
    .flatten()
}

pub fn cajas_de(id: i64, pag: usize, a: usize, b: usize) -> Vec<f32> {
    con(|t| t.texto(id, pag).map(|v| cajas(&texto::por_lineas(&v[a.min(v.len())..b.min(v.len()).max(a.min(v.len()))])))).ok().flatten().unwrap_or_default()
}

pub fn copiar(id: i64, pag: usize, a: usize, b: usize) -> String {
    con(|t| t.texto(id, pag).map(|v| v[a.min(v.len())..b.min(v.len()).max(a.min(v.len()))].iter().map(|c| c.c).filter(|c| *c != '\0' && *c != '\r').collect::<String>())).ok().flatten().unwrap_or_default()
}

/// Cajas de cada hallazgo en una página.
pub fn buscar(id: i64, pag: usize, que: &str) -> String {
    let v = con(|t| t.texto(id, pag).map(|v| texto::buscar(v, que).iter().map(|h| cajas(h)).collect::<Vec<_>>())).ok().flatten().unwrap_or_default();
    json!(v).to_string()
}

#[derive(Serialize, Deserialize)]
struct MarcaJ {
    id: u64,
    pag: usize,
    color: u32,
    grosor: f32,
    giro: i32,
    /// resaltado, subrayado, tachado, marco, flecha, trazo o texto.
    tipo: String,
    /// Cajas de a cuatro números, o puntos de a dos.
    n: Vec<f32>,
    #[serde(default)]
    texto: String,
    #[serde(default)]
    tam: f32,
}

fn marca(m: MarcaJ) -> Option<Marca> {
    let rs = || -> Vec<R> { m.n.chunks_exact(4).map(|c| R::nuevo([c[0], c[1]], [c[2], c[3]])).collect() };
    let ps = || -> Vec<[f32; 2]> { m.n.chunks_exact(2).map(|c| [c[0], c[1]]).collect() };
    if m.n.len() < 4 || m.n.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let tipo = match m.tipo.as_str() {
        "resaltado" => Tipo::Resaltado(rs()),
        "subrayado" => Tipo::Subrayado(rs()),
        "tachado" => Tipo::Tachado(rs()),
        "marco" => Tipo::Marco(rs()[0]),
        "flecha" => Tipo::Flecha(ps()[0], ps()[1]),
        "trazo" => Tipo::Trazo(ps()),
        "texto" => Tipo::Texto(rs()[0], m.texto.clone(), m.tam),
        _ => return None,
    };
    Some(Marca { id: m.id, pag: m.pag, color: [(m.color >> 16) as u8, (m.color >> 8) as u8, m.color as u8], grosor: m.grosor, giro: m.giro, tipo })
}

fn leer_quitar(q: &str) -> Vec<(usize, ObjectId)> {
    serde_json::from_str::<Vec<(usize, u32, u16)>>(q).unwrap_or_default().into_iter().map(|(p, a, b)| (p, (a, b))).collect()
}

/// Aplica marcas y retiros sobre el archivo `ruta` y devuelve el contenido nuevo.
fn con_marcas(datos: &[u8], marcas: &str, quitar: &str) -> Result<Vec<u8>, String> {
    let m: Vec<MarcaJ> = serde_json::from_str(marcas).map_err(|e| e.to_string())?;
    let m: Vec<Marca> = m.into_iter().filter_map(marca).collect();
    escritura::aplicar(datos, &m, &leer_quitar(quitar)).map_err(|e| e.to_string())
}

/// Escribe primero al lado y luego reemplaza: un corte a medias nunca deja el archivo dañado.
fn escribir(destino: &Path, datos: &[u8]) -> Result<(), String> {
    let mal = |e: std::io::Error| e.to_string();
    let tmp = destino.with_extension("lexleo-tmp");
    let r = std::fs::File::create(&tmp).and_then(|mut f| {
        std::io::Write::write_all(&mut f, datos)?;
        f.sync_all()
    });
    match r.and_then(|_| std::fs::rename(&tmp, destino)) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(destino, datos).map_err(mal)
        }
    }
}

/// `None` si todo salió bien; si no, el motivo.
pub fn guardar(id: i64, marcas: &str, quitar: &str, destino: &str) -> Option<String> {
    let datos = con(|t| t.docs.get(&id).map(|d| d.datos.clone())).ok().flatten()?;
    con_marcas(&datos, marcas, quitar).and_then(|v| escribir(Path::new(destino), &v)).err()
}

/// Documento tal como quedaría al quitar marcas que ya estaban guardadas.
pub fn sin_marcas(id: i64, quitar: &str) -> String {
    con(|t| {
        let datos = t.docs.get(&id)?.datos.clone();
        let v = con_marcas(&datos, "[]", quitar).ok()?;
        Some(t.cargar(Arc::new(v), None))
    })
    .ok()
    .flatten()
    .unwrap_or_else(|| json!({"error": "No se pudo quitar la marca."}))
    .to_string()
}

/// Estructura del documento: si admite cambios, marcas que ya trae y firmas.
pub fn analizar(id: i64) -> String {
    let Some(datos) = con(|t| t.docs.get(&id).map(|d| d.datos.clone())).ok().flatten() else { return "{}".into() };
    analizar_datos(&datos).to_string()
}

fn analizar_datos(datos: &[u8]) -> Value {
    let (editable, motivo, viejas, firmas) = match escritura::leer(datos) {
        Ok((base, doc)) => {
            // La estructura ya leída sirve también para las firmas, salvo que hubiera que repararla.
            let f = if matches!(base, std::borrow::Cow::Borrowed(_)) { verificar::revisar_doc(datos, &doc) } else { verificar::revisar(datos) };
            (true, String::new(), escritura::existentes(&doc), f)
        }
        Err(e) => (false, e.to_string(), vec![], verificar::revisar(datos)),
    };
    let firmas: Vec<Value> = firmas
        .iter()
        .map(|f| {
            json!({"nombre": f.nombre, "titulo": f.titulo, "emisor": f.emisor, "cuando": f.cuando, "integra": f.integra, "bcr": f.del_bcr,
                "vigente": f.vigente, "todo": f.cubre_todo, "pag": f.pag, "sello": f.con_sello_de_tiempo})
        })
        .collect();
    let viejas: Vec<Value> = viejas.iter().map(|e| json!({"pag": e.pag, "a": e.id.0, "b": e.id.1, "caja": [e.caja.x0, e.caja.y0, e.caja.x1, e.caja.y1]})).collect();
    json!({"editable": editable, "motivo": motivo, "viejas": viejas, "firmas": firmas})
}

/// Firmas válidas de un archivo suelto y si continúa, byte por byte, al original.
pub fn comparar(original: &str, recibido: &str) -> String {
    let (Ok(a), Ok(b)) = (std::fs::read(original), std::fs::read(recibido)) else { return json!({"continua": false, "firmas": 0}).to_string() };
    let n = |d: &[u8]| verificar::revisar(d).len();
    json!({"continua": b.len() > a.len() && b.starts_with(&a), "firmas": n(&b), "antes": n(&a)}).to_string()
}

pub fn invertir(m: [f32; 6]) -> [f32; 6] {
    let i = Afin { a: m[0], b: m[1], c: m[2], d: m[3], e: m[4], f: m[5] }.inversa();
    [i.a, i.b, i.c, i.d, i.e, i.f]
}

// ───────────────────────────── Escáner ─────────────────────────────

/// Ocho coordenadas (fracciones de la foto) y la seguridad.
pub fn detectar(rgba: &[u8], w: usize, h: usize, paso: usize, lado: usize) -> Option<[f32; 9]> {
    let d = escaner::detectar(&Foto::de_rgba(rgba, w, h, paso)?, lado)?;
    let mut o = [0.0; 9];
    d.q.iter().flatten().enumerate().for_each(|(i, v)| o[i] = *v);
    o[8] = d.seguridad;
    Some(o)
}

pub struct Encargo<'a> {
    pub q: [f32; 8],
    pub filtro: i32,
    pub giro: i32,
    pub tamano: i32,
    pub ppp: i32,
    pub salida: &'a str,
    pub vista: &'a str,
}

pub fn procesar(rgba: &[u8], w: usize, h: usize, paso: usize, e: Encargo) -> Result<String, String> {
    let f = Foto::de_rgba(rgba, w, h, paso).ok_or("La imagen no se pudo leer.")?;
    let q = [0, 1, 2, 3].map(|i| [e.q[i * 2], e.q[i * 2 + 1]]);
    let filtro = [Filtro::Documento, Filtro::Grises, Filtro::Negro, Filtro::Foto][e.filtro.clamp(0, 3) as usize];
    let tam = [Tamano::Auto, Tamano::Carta, Tamano::Oficio, Tamano::Legal, Tamano::A4, Tamano::Tarjeta, Tamano::Libre][e.tamano.clamp(0, 6) as usize];
    let (p, v) = escaner::procesar(&f, &q, filtro, e.giro.rem_euclid(4) as u8, tam, e.ppp.clamp(72, 400) as u32);
    std::fs::write(e.salida, p.a_bytes()).map_err(|x| x.to_string())?;
    std::fs::write(e.vista, escaner::vista(&v.reducir(1500))).map_err(|x| x.to_string())?;
    Ok(json!({"ancho": p.ancho, "alto": p.alto, "peso": p.peso(), "tarjeta": p.tarjeta}).to_string())
}

/// Une las páginas escaneadas en un PDF. Devuelve su tamaño.
pub fn componer(paginas: &[String], juntar: bool, titulo: &str, destino: &str) -> Result<i64, String> {
    let mut v = vec![];
    for r in paginas {
        v.push(Pagina::de_bytes(&std::fs::read(r).map_err(|e| e.to_string())?).ok_or("Una de las páginas no se pudo leer.")?);
    }
    let pdf = escaner::escribir_pdf(&v, if juntar { Hojas::JuntarTarjetas } else { Hojas::Una }, titulo);
    escribir(Path::new(destino), &pdf)?;
    Ok(pdf.len() as i64)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn del_escaner_al_pdf_marcado() {
        if std::env::var_os("LEXLEO_PDFIUM").is_none() {
            return;
        }
        let tmp = std::env::temp_dir().join("lexleo-puente");
        std::fs::create_dir_all(&tmp).unwrap();
        let r = |n: &str| tmp.join(n).to_string_lossy().into_owned();
        let i = image::open(format!("{}/../../pruebas/fotos/madera.jpg", env!("CARGO_MANIFEST_DIR"))).unwrap().to_rgba8();
        let (w, h) = (i.width() as usize, i.height() as usize);
        let d = detectar(&i, w, h, w * 4, 560).unwrap();
        let q: [f32; 8] = d[..8].try_into().unwrap();
        for (k, filtro) in [0, 2].into_iter().enumerate() {
            procesar(&i, w, h, w * 4, Encargo { q, filtro, giro: 0, tamano: 0, ppp: 200, salida: &r(&format!("{k}.pag")), vista: &r(&format!("{k}.jpg")) }).unwrap();
        }
        assert!(componer(&[r("0.pag"), r("1.pag")], false, "Prueba", &r("p.pdf")).unwrap() > 20_000);
        let a: Value = serde_json::from_str(&abrir(&r("p.pdf"), None)).unwrap();
        let id = a["id"].as_i64().unwrap();
        assert_eq!(a["paginas"][1], json!([612.0, 792.0]));
        let mut b = vec![0; 306 * 396 * 4];
        assert_eq!(dibujar(id, 1, 306, 396, [0, 0, 306, 396], &mut b).unwrap()[5].round(), 792.0);
        assert!(b.chunks_exact(4).any(|p| p[0] < 90) && b[0] > 240);
        let m = r#"[{"id":1,"pag":0,"color":16763904,"grosor":2.0,"giro":0,"tipo":"trazo","n":[100,100,200,150,210,160]},
            {"id":2,"pag":0,"color":255,"grosor":1.5,"giro":0,"tipo":"texto","n":[100,300,300,330],"texto":"Señal ñ","tam":14}]"#;
        assert_eq!(guardar(id, m, "[]", &r("m.pdf")), None);
        let a: Value = serde_json::from_str(&abrir(&r("m.pdf"), None)).unwrap();
        let id2 = a["id"].as_i64().unwrap();
        let x: Value = serde_json::from_str(&analizar(id2)).unwrap();
        assert_eq!(x["viejas"].as_array().unwrap().len(), 2);
        assert_eq!(serde_json::from_str::<Value>(&comparar(&r("p.pdf"), &r("m.pdf"))).unwrap()["continua"], true);
        cerrar(id);
        cerrar(id2);
    }
}
