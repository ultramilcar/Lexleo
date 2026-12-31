//! Escritura de cambios al final del archivo (actualización incremental): el contenido original nunca se altera.
use crate::geom::R;
use crate::trazos::{self, Peso};
use lopdf::xref::XrefType;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub enum Fallo {
    Protegido,
    Danado(String),
}
impl std::fmt::Display for Fallo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fallo::Protegido => f.write_str("El documento está protegido y no permite cambios."),
            Fallo::Danado(e) => write!(f, "No se pudo leer la estructura del documento ({e})."),
        }
    }
}

/// Lee la estructura del PDF. Si está dañada, devuelve una versión reparada.
pub fn leer(datos: &[u8]) -> Result<(Cow<'_, [u8]>, Document), Fallo> {
    let mal = |e: lopdf::Error| Fallo::Danado(e.to_string());
    let mut doc = Document::load_mem(datos).map_err(mal)?;
    if doc.is_encrypted() || doc.was_encrypted() || doc.encryption_state.is_some() {
        return Err(Fallo::Protegido);
    }
    if doc.xref_recovery.is_some() || doc.xref_start == 0 || !datos.starts_with(b"%PDF") {
        if tiene_firmas(&doc) {
            return Err(Fallo::Danado("está firmado y su índice interno no es estándar".into()));
        }
        let mut v = vec![];
        doc.save_to(&mut v).map_err(|e| Fallo::Danado(e.to_string()))?;
        let doc = Document::load_mem(&v).map_err(mal)?;
        return Ok((Cow::Owned(v), doc));
    }
    Ok((Cow::Borrowed(datos), doc))
}

pub fn tiene_firmas(doc: &Document) -> bool {
    doc.objects.values().any(|o| o.as_dict().is_ok_and(|d| d.has(b"ByteRange") && d.has(b"Contents")))
}

pub struct Cambios<'a> {
    pub doc: &'a Document,
    objetos: BTreeMap<ObjectId, Object>,
    max: u32,
}

impl<'a> Cambios<'a> {
    pub fn nuevo(doc: &'a Document) -> Self {
        let max = doc.max_id.max(doc.reference_table.max_id());
        Cambios { doc, objetos: BTreeMap::new(), max }
    }
    pub fn agregar(&mut self, o: impl Into<Object>) -> ObjectId {
        self.max += 1;
        self.objetos.insert((self.max, 0), o.into());
        (self.max, 0)
    }
    pub fn poner(&mut self, id: ObjectId, o: impl Into<Object>) {
        self.objetos.insert(id, o.into());
    }
    pub fn ver(&self, id: ObjectId) -> Option<&Object> {
        self.objetos.get(&id).or_else(|| self.doc.objects.get(&id))
    }
    /// Sigue una referencia, si lo es.
    pub fn seguir<'b>(&'b self, o: &'b Object) -> (Option<ObjectId>, Option<&'b Object>) {
        match o {
            Object::Reference(id) => (Some(*id), self.ver(*id)),
            o => (None, Some(o)),
        }
    }
    pub fn raiz(&self) -> Result<ObjectId, Fallo> {
        self.doc.trailer.get(b"Root").and_then(Object::as_reference).map_err(|e| Fallo::Danado(e.to_string()))
    }
    pub fn pagina(&self, i: usize) -> Result<ObjectId, Fallo> {
        self.doc.get_pages().get(&(i as u32 + 1)).copied().ok_or(Fallo::Danado("falta una página".into()))
    }
    /// Modifica la lista de anotaciones de una página.
    pub fn anotaciones(&mut self, pag: ObjectId, f: impl FnOnce(&mut Vec<Object>)) -> Result<(), Fallo> {
        let mut dic = self.ver(pag).and_then(|o| o.as_dict().ok()).cloned().ok_or(Fallo::Danado("página ilegible".into()))?;
        let (id, mut lista) = match dic.get(b"Annots") {
            Ok(o) => {
                let (id, v) = self.seguir(o);
                (id, v.and_then(|v| v.as_array().ok()).cloned().unwrap_or_default())
            }
            Err(_) => (None, vec![]),
        };
        f(&mut lista);
        match id {
            Some(id) => self.poner(id, Object::Array(lista)),
            None => {
                dic.set("Annots", Object::Array(lista));
                self.poner(pag, dic);
            }
        }
        Ok(())
    }

    /// Escribe un documento nuevo con los objetos agregados.
    pub fn volcar(self, v: &mut Vec<u8>, raiz: ObjectId) {
        let mut pos = BTreeMap::new();
        for (id, o) in &self.objetos {
            pos.insert(*id, v.len());
            v.extend_from_slice(format!("{} {} obj\n", id.0, id.1).as_bytes());
            serializar(o, v);
            v.extend_from_slice(b"\nendobj\n");
        }
        let inicio = v.len();
        v.extend_from_slice(b"xref\n0 1\n0000000000 65535 f\r\n");
        for g in tramos(pos.keys().copied()) {
            v.extend_from_slice(format!("{} {}\n", g[0].0, g.len()).as_bytes());
            g.iter().for_each(|id| v.extend_from_slice(format!("{:010} 00000 n\r\n", pos[id]).as_bytes()));
        }
        let max = pos.keys().last().map_or(1, |i| i.0 + 1);
        v.extend_from_slice(format!("trailer\n<</Size {max}/Root {} 0 R>>\nstartxref\n{inicio}\n%%EOF\n", raiz.0).as_bytes());
    }

    /// Devuelve el archivo original con los cambios agregados y la posición de cada objeto escrito.
    pub fn escribir(self, base: &[u8]) -> (Vec<u8>, BTreeMap<ObjectId, usize>) {
        let mut v = Vec::with_capacity(base.len() + 64 * 1024);
        v.extend_from_slice(base);
        if !v.ends_with(b"\n") {
            v.push(b'\n');
        }
        let mut pos = BTreeMap::new();
        for (id, o) in &self.objetos {
            pos.insert(*id, v.len());
            v.extend_from_slice(format!("{} {} obj\n", id.0, id.1).as_bytes());
            serializar(o, &mut v);
            v.extend_from_slice(b"\nendobj\n");
        }
        let mut t = self.doc.trailer.clone();
        for k in ["Type", "W", "Index", "Filter", "DecodeParms", "Length", "XRefStm", "Prev", "Size"] {
            t.remove(k.as_bytes());
        }
        t.set("Prev", self.doc.xref_start as i64);
        let inicio = v.len();
        match self.doc.reference_table.cross_reference_type {
            XrefType::CrossReferenceTable => {
                v.extend_from_slice(b"xref\n");
                for grupo in tramos(pos.keys().copied()) {
                    v.extend_from_slice(format!("{} {}\n", grupo[0].0, grupo.len()).as_bytes());
                    for id in grupo {
                        v.extend_from_slice(format!("{:010} {:05} n\r\n", pos[&id], id.1).as_bytes());
                    }
                }
                t.set("Size", (self.max + 1) as i64);
                v.extend_from_slice(b"trailer\n");
                serializar(&Object::Dictionary(t), &mut v);
            }
            XrefType::CrossReferenceStream => {
                let id = (self.max + 1, 0);
                let mut todo = pos.clone();
                todo.insert(id, inicio);
                let (mut indice, mut cont) = (vec![], vec![]);
                for grupo in tramos(todo.keys().copied()) {
                    indice.extend([Object::from(grupo[0].0 as i64), Object::from(grupo.len() as i64)]);
                    for id in grupo {
                        cont.push(1);
                        cont.extend_from_slice(&(todo[&id] as u32).to_be_bytes());
                        cont.extend_from_slice(&id.1.to_be_bytes());
                    }
                }
                t.set("Type", Object::Name(b"XRef".to_vec()));
                t.set("Size", (self.max + 2) as i64);
                t.set("W", vec![1.into(), 4.into(), 2.into()]);
                t.set("Index", indice);
                v.extend_from_slice(format!("{} 0 obj\n", id.0).as_bytes());
                serializar(&Object::Stream(Stream::new(t, cont)), &mut v);
                v.extend_from_slice(b"\nendobj");
            }
        }
        v.extend_from_slice(format!("\nstartxref\n{inicio}\n%%EOF\n").as_bytes());
        (v, pos)
    }
}

fn tramos(ids: impl Iterator<Item = ObjectId>) -> Vec<Vec<ObjectId>> {
    let mut v: Vec<Vec<ObjectId>> = vec![];
    for id in ids {
        match v.last_mut() {
            Some(g) if g.last().unwrap().0 + 1 == id.0 => g.push(id),
            _ => v.push(vec![id]),
        }
    }
    v
}

fn nombre(n: &[u8], v: &mut Vec<u8>) {
    v.push(b'/');
    for &b in n {
        if b.is_ascii_alphanumeric() || b"_-.+*:;,'\"!?@$&^~`|\\".contains(&b) {
            v.push(b);
        } else {
            v.extend_from_slice(format!("#{b:02X}").as_bytes());
        }
    }
}

pub fn serializar(o: &Object, v: &mut Vec<u8>) {
    let dic = |d: &Dictionary, v: &mut Vec<u8>| {
        v.extend_from_slice(b"<<");
        for (k, o) in d.iter() {
            nombre(k, v);
            v.push(b' ');
            serializar(o, v);
        }
        v.extend_from_slice(b">>");
    };
    match o {
        Object::Null => v.extend_from_slice(b"null"),
        Object::Boolean(b) => v.extend_from_slice(if *b { b"true" } else { b"false" }),
        Object::Integer(i) => v.extend_from_slice(i.to_string().as_bytes()),
        Object::Real(r) => {
            let s = format!("{r:.5}");
            v.extend_from_slice(s.trim_end_matches('0').trim_end_matches('.').as_bytes());
        }
        Object::Name(n) => nombre(n, v),
        Object::String(s, f) => {
            if *f == StringFormat::Literal && s.iter().all(|b| (32..127).contains(b) && !b"()\\".contains(b)) {
                v.push(b'(');
                v.extend_from_slice(s);
                v.push(b')');
            } else {
                v.push(b'<');
                for b in s {
                    v.extend_from_slice(format!("{b:02X}").as_bytes());
                }
                v.push(b'>');
            }
        }
        Object::Array(a) => {
            v.push(b'[');
            for (i, o) in a.iter().enumerate() {
                if i > 0 {
                    v.push(b' ');
                }
                serializar(o, v);
            }
            v.push(b']');
        }
        Object::Dictionary(d) => dic(d, v),
        Object::Stream(s) => {
            let mut d = s.dict.clone();
            d.set("Length", s.content.len() as i64);
            dic(&d, v);
            v.extend_from_slice(b"stream\n");
            v.extend_from_slice(&s.content);
            v.extend_from_slice(b"\nendstream");
        }
        Object::Reference(id) => v.extend_from_slice(format!("{} {} R", id.0, id.1).as_bytes()),
    }
}

/// Cadena de texto de PDF (Unicode cuando hace falta).
pub fn txt(s: &str) -> Object {
    if s.is_ascii() {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut b = vec![0xFE, 0xFF];
        s.encode_utf16().for_each(|u| b.extend_from_slice(&u.to_be_bytes()));
        Object::String(b, StringFormat::Hexadecimal)
    }
}
pub fn leer_txt(b: &[u8]) -> String {
    if b.starts_with(&[0xFE, 0xFF]) {
        String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&b[3..]).into()
    } else {
        b.iter().map(|&c| c as char).collect()
    }
}
pub fn fecha_pdf() -> String {
    let f = chrono::Local::now();
    let z = f.format("%z").to_string();
    format!("D:{}{}'{}'", f.format("%Y%m%d%H%M%S"), &z[..3], &z[3..])
}
pub fn comprimir(b: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    let _ = e.write_all(b);
    e.finish().unwrap_or_default()
}
pub fn flujo(mut d: Dictionary, cont: &[u8]) -> Stream {
    d.set("Filter", Object::Name(b"FlateDecode".to_vec()));
    Stream::new(d, comprimir(cont))
}
fn reales(v: &[f32]) -> Object {
    Object::Array(v.iter().map(|x| Object::Real(*x as f64)).collect())
}
pub fn rect_obj(r: R) -> Object {
    reales(&[r.x0, r.y0, r.x1, r.y1])
}
/// Matriz para que el contenido se vea derecho en una página girada.
pub fn matriz_giro(giro: i32) -> Object {
    reales(match giro {
        90 => &[0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
        180 => &[-1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        270 => &[0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
        _ => &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    })
}

// ───────────────────────────── Marcas ─────────────────────────────

/// Marca nueva, con coordenadas en espacio PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct Marca {
    pub id: u64,
    pub pag: usize,
    pub color: [u8; 3],
    pub grosor: f32,
    pub giro: i32,
    pub tipo: Tipo,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Tipo {
    Resaltado(Vec<R>),
    Subrayado(Vec<R>),
    Tachado(Vec<R>),
    Marco(R),
    Flecha([f32; 2], [f32; 2]),
    Trazo(Vec<[f32; 2]>),
    /// Caja del texto y tamaño de letra en puntos.
    Texto(R, String, f32),
}
impl Marca {
    pub fn caja(&self) -> R {
        let m = self.grosor;
        match &self.tipo {
            Tipo::Resaltado(v) | Tipo::Subrayado(v) | Tipo::Tachado(v) => v.iter().skip(1).fold(v[0], |a, b| a.unir(b)),
            Tipo::Marco(r) => r.crecer(m),
            Tipo::Flecha(a, b) => R::nuevo(*a, *b).crecer(m * 5.0 + 2.0),
            Tipo::Trazo(p) => p.iter().fold(R::nuevo(p[0], p[0]), |a, b| a.unir(&R::nuevo(*b, *b))).crecer(m + 1.0),
            Tipo::Texto(r, ..) => *r,
        }
    }
    pub fn mover(&mut self, dx: f32, dy: f32) {
        let q = |p: &mut [f32; 2]| {
            p[0] += dx;
            p[1] += dy;
        };
        match &mut self.tipo {
            Tipo::Marco(r) | Tipo::Texto(r, ..) => *r = R { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy },
            Tipo::Flecha(a, b) => {
                q(a);
                q(b);
            }
            Tipo::Trazo(v) => v.iter_mut().for_each(q),
            _ => {}
        }
    }
    pub fn movible(&self) -> bool {
        !matches!(self.tipo, Tipo::Resaltado(_) | Tipo::Subrayado(_) | Tipo::Tachado(_))
    }
}

/// Puntas de la flecha que termina en `b`.
pub fn punta(a: [f32; 2], b: [f32; 2], g: f32) -> [[f32; 2]; 2] {
    let ang = (b[1] - a[1]).atan2(b[0] - a[0]);
    let l = g * 4.0 + 3.0;
    [2.65f32, -2.65].map(|d| [b[0] + l * (ang + d).cos(), b[1] + l * (ang + d).sin()])
}

fn color(c: [u8; 3]) -> String {
    format!("{:.3} {:.3} {:.3}", c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
}

fn anotacion(m: &Marca) -> (Dictionary, String, Dictionary) {
    let (mut s, mut d) = (String::new(), Dictionary::new());
    let mut rec = Dictionary::new();
    let nom = |n: &str| Object::Name(n.as_bytes().to_vec());
    let quads = |v: &[R]| reales(&v.iter().flat_map(|r| [r.x0, r.y1, r.x1, r.y1, r.x0, r.y0, r.x1, r.y0]).collect::<Vec<_>>());
    let c = color(m.color);
    match &m.tipo {
        Tipo::Resaltado(v) => {
            d.set("Subtype", nom("Highlight"));
            d.set("QuadPoints", quads(v));
            rec.set("ExtGState", dictionary! {"G" => dictionary! {"Type" => "ExtGState", "BM" => "Multiply", "ca" => 1}});
            let _ = write!(s, "/G gs {c} rg ");
            v.iter().for_each(|r| {
                let _ = write!(s, "{:.2} {:.2} {:.2} {:.2} re f ", r.x0, r.y0, r.w(), r.h());
            });
        }
        Tipo::Subrayado(v) | Tipo::Tachado(v) => {
            let sub = matches!(m.tipo, Tipo::Subrayado(_));
            d.set("Subtype", nom(if sub { "Underline" } else { "StrikeOut" }));
            d.set("QuadPoints", quads(v));
            let _ = write!(s, "{c} RG ");
            v.iter().for_each(|r| {
                let y = r.y0 + r.h() * if sub { 0.08 } else { 0.42 };
                let _ = write!(s, "{:.2} w {:.2} {y:.2} m {:.2} {y:.2} l S ", (r.h() * 0.07).max(0.7), r.x0, r.x1);
            });
        }
        Tipo::Marco(r) => {
            d.set("Subtype", nom("Square"));
            let _ = write!(s, "{c} RG {:.2} w {:.2} {:.2} {:.2} {:.2} re S", m.grosor, r.x0, r.y0, r.w(), r.h());
        }
        Tipo::Flecha(a, b) => {
            d.set("Subtype", nom("Line"));
            d.set("L", reales(&[a[0], a[1], b[0], b[1]]));
            d.set("LE", vec![nom("None"), nom("OpenArrow")]);
            let [p, q] = punta(*a, *b, m.grosor);
            let _ = write!(s, "{c} RG {:.2} w 1 J 1 j {:.2} {:.2} m {:.2} {:.2} l S {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l S", m.grosor, a[0], a[1], b[0], b[1], p[0], p[1], b[0], b[1], q[0], q[1]);
        }
        Tipo::Trazo(v) => {
            d.set("Subtype", nom("Ink"));
            d.set("InkList", vec![reales(&v.iter().flatten().copied().collect::<Vec<_>>())]);
            let _ = write!(s, "{c} RG {:.2} w 1 J 1 j {:.2} {:.2} m ", m.grosor, v[0][0], v[0][1]);
            v.iter().skip(1).for_each(|p| {
                let _ = write!(s, "{:.2} {:.2} l ", p[0], p[1]);
            });
            s.push('S');
        }
        Tipo::Texto(r, t, tam) => {
            d.set("Subtype", nom("FreeText"));
            d.set("DA", txt(&format!("{c} rg /Helv {tam:.1} Tf")));
            d.set("Contents", txt(t));
            d.set("BS", dictionary! {"W" => 0});
            let h = if m.giro % 180 == 0 { r.h() } else { r.w() };
            let _ = write!(s, "{c} rg ");
            for (i, l) in t.lines().enumerate() {
                trazos::escribir(&mut s, l, *tam, 1.0, h - tam * (1.02 + i as f32 * trazos::INTERLINEA), Peso::Normal);
            }
        }
    }
    if matches!(m.tipo, Tipo::Marco(_) | Tipo::Flecha(..) | Tipo::Trazo(_)) {
        d.set("BS", dictionary! {"W" => Object::Real(m.grosor as f64), "S" => "S"});
    }
    d.set("C", reales(&m.color.map(|x| x as f32 / 255.0)));
    (d, s, rec)
}

/// Agrega marcas y quita las anotaciones indicadas.
pub fn aplicar(datos: &[u8], marcas: &[Marca], quitar: &[(usize, ObjectId)]) -> Result<Vec<u8>, Fallo> {
    if marcas.is_empty() && quitar.is_empty() {
        return Ok(datos.to_vec());
    }
    let (base, doc) = leer(datos)?;
    let mut c = Cambios::nuevo(&doc);
    for (pag, id) in quitar {
        let p = c.pagina(*pag)?;
        let ventana = doc.get_dictionary(*id).ok().and_then(|d| d.get(b"Popup").ok()).and_then(|o| o.as_reference().ok());
        c.anotaciones(p, |v| v.retain(|o| !o.as_reference().is_ok_and(|r| r == *id || Some(r) == ventana)))?;
    }
    for (i, m) in marcas.iter().enumerate() {
        let p = c.pagina(m.pag)?;
        let caja = m.caja();
        let (mut d, s, rec) = anotacion(m);
        let mut f = dictionary! {"Type" => "XObject", "Subtype" => "Form", "Resources" => rec};
        if matches!(m.tipo, Tipo::Texto(..)) {
            let (w, h) = if m.giro % 180 == 0 { (caja.w(), caja.h()) } else { (caja.h(), caja.w()) };
            f.set("BBox", reales(&[0.0, 0.0, w, h]));
            f.set("Matrix", matriz_giro(m.giro));
        } else {
            f.set("BBox", rect_obj(caja));
        }
        let ap = c.agregar(flujo(f, s.as_bytes()));
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Rect", rect_obj(caja));
        d.set("AP", dictionary! {"N" => ap});
        d.set("F", 4);
        d.set("P", p);
        d.set("M", txt(&fecha_pdf()));
        d.set("NM", txt(&format!("LexLeo-{}-{i}", chrono::Local::now().timestamp_micros())));
        let id = c.agregar(d);
        c.anotaciones(p, |v| v.push(id.into()))?;
    }
    Ok(c.escribir(&base).0)
}

/// Marca que ya estaba guardada en el documento.
#[derive(Clone, Debug)]
pub struct Existente {
    pub pag: usize,
    pub id: ObjectId,
    pub caja: R,
}
pub fn existentes(doc: &Document) -> Vec<Existente> {
    let mut v = vec![];
    for (n, p) in doc.get_pages() {
        let Some(lista) = doc.get_dictionary(p).ok().and_then(|d| d.get_deref(b"Annots", doc).ok()).and_then(|o| o.as_array().ok()) else { continue };
        for id in lista.iter().filter_map(|o| o.as_reference().ok()) {
            let Ok(d) = doc.get_dictionary(id) else { continue };
            let sub = d.get(b"Subtype").and_then(Object::as_name).unwrap_or_default();
            if ![&b"Highlight"[..], b"Underline", b"StrikeOut", b"Squiggly", b"Square", b"Circle", b"Line", b"Ink", b"FreeText", b"Text", b"Polygon", b"PolyLine", b"Stamp"].contains(&sub) {
                continue;
            }
            if let Some(r) = d.get_deref(b"Rect", doc).ok().and_then(|o| o.as_array().ok()).filter(|a| a.len() == 4) {
                let q: Vec<f32> = r.iter().map(|o| o.as_float().unwrap_or(0.0)).collect();
                v.push(Existente { pag: n as usize - 1, id, caja: R::nuevo([q[0], q[1]], [q[2], q[3]]) });
            }
        }
    }
    v
}
