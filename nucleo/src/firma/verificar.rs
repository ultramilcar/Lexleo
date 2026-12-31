//! Comprobación de las firmas que trae un documento.
use super::asn1::{Certificado, Nodo, comprobar, resumir};
use crate::escritura::leer_txt;
use lopdf::{Document, Object};

#[derive(Clone, Debug)]
pub struct Firma {
    pub nombre: String,
    pub titulo: String,
    pub emisor: String,
    pub cuando: Option<String>,
    /// `Some(true)`: el contenido firmado no cambió. `None`: algoritmo no contemplado.
    pub integra: Option<bool>,
    pub del_bcr: bool,
    /// El certificado estaba vigente en la fecha declarada de la firma.
    pub vigente: Option<bool>,
    /// La firma abarca el archivo completo, hasta el último byte.
    pub cubre_todo: bool,
    pub fin: usize,
    pub pag: Option<usize>,
    pub con_sello_de_tiempo: bool,
}

/// Clave pública de la autoridad “BCR CA1”, con la que el Banco Central de Reserva emite los certificados.
/// Se obtuvo de certificados emitidos por el propio BCR; es información pública.
static BCR_CA1: std::sync::LazyLock<rsa::RsaPublicKey> = std::sync::LazyLock::new(|| {
    let n = rsa::BigUint::parse_bytes(include_str!("../../../recursos/bcr-ca1.hex").trim().as_bytes(), 16).unwrap();
    rsa::RsaPublicKey::new(n, rsa::BigUint::from(65537u32)).unwrap()
});

pub fn revisar(datos: &[u8]) -> Vec<Firma> {
    match Document::load_mem(datos) {
        Ok(doc) => revisar_doc(datos, &doc),
        Err(_) => vec![],
    }
}

pub fn revisar_doc(datos: &[u8], doc: &Document) -> Vec<Firma> {
    let paginas = doc.get_pages();
    let mut v: Vec<Firma> = vec![];
    for (id, o) in &doc.objects {
        let Ok(d) = o.as_dict() else { continue };
        let (Ok(br), Ok(Object::String(cont, _))) = (d.get_deref(b"ByteRange", doc).and_then(|o| o.as_array()), d.get_deref(b"Contents", doc)) else { continue };
        let n: Vec<usize> = br.iter().filter_map(|x| x.as_i64().ok()?.try_into().ok()).collect();
        let [a, b, c, e] = n[..] else { continue };
        let (Some(p1), Some(p2)) = (datos.get(a..a.saturating_add(b)), datos.get(c..c.saturating_add(e))) else { continue };
        let fin = c + e;
        // El único hueco permitido es el que ocupa la propia firma.
        let hueco = datos.get(b..c).is_some_and(|h| a == 0 && h.len() <= cont.len() * 2 + 4 && h.starts_with(b"<") && h.ends_with(b">"));
        let cuando = d.get(b"M").ok().and_then(|o| o.as_str().ok()).map(leer_txt);
        // Página del campo que muestra la firma.
        let pag = doc.objects.iter().find_map(|(k, x)| {
            let x = x.as_dict().ok()?;
            (x.get(b"V").ok()?.as_reference().ok()? == *id).then(|| {
                let p = x.get(b"P").ok().and_then(|p| p.as_reference().ok());
                paginas.iter().find(|(_, q)| Some(**q) == p || doc.get_dictionary(**q).ok().and_then(|d| d.get_deref(b"Annots", doc).ok()?.as_array().ok()).is_some_and(|l| l.iter().any(|r| r.as_reference().is_ok_and(|r| r == *k)))).map(|(n, _)| *n as usize - 1)
            })
        }).flatten();
        let base = Firma {
            nombre: d.get(b"Name").ok().and_then(|o| o.as_str().ok()).map(leer_txt).unwrap_or("Firmante desconocido".into()),
            titulo: String::new(),
            emisor: String::new(),
            cuando: cuando.as_deref().and_then(legible),
            integra: None,
            del_bcr: false,
            vigente: None,
            cubre_todo: hueco && datos[fin..].iter().all(u8::is_ascii_whitespace),
            fin,
            pag,
            con_sello_de_tiempo: false,
        };
        let f = analizar(base.clone(), cont, p1, p2, cuando.as_deref()).unwrap_or(base);
        v.push(Firma { integra: if hueco { f.integra } else { Some(false) }, ..f });
    }
    v.sort_by_key(|f| f.fin);
    v
}

fn instante(m: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let s = m.strip_prefix("D:").unwrap_or(m);
    let f = chrono::NaiveDateTime::parse_from_str(s.get(..14)?, "%Y%m%d%H%M%S").ok()?;
    let z: String = s[14..].chars().filter(|c| *c != '\'').collect();
    let seg = match z.get(..5) {
        Some(z) if z.starts_with(['+', '-']) => (z[1..3].parse::<i64>().ok()? * 60 + z[3..5].parse::<i64>().ok()?) * if z.starts_with('-') { -60 } else { 60 },
        _ => 0,
    };
    Some((f - chrono::Duration::seconds(seg)).and_utc())
}
fn legible(m: &str) -> Option<String> {
    let s = m.strip_prefix("D:").unwrap_or(m);
    chrono::NaiveDateTime::parse_from_str(s.get(..14)?, "%Y%m%d%H%M%S").ok().map(|f| f.format("%d/%m/%Y, %H:%M").to_string())
}

fn analizar(mut f: Firma, cms: &[u8], p1: &[u8], p2: &[u8], cuando: Option<&str>) -> Option<Firma> {
    let (ci, _) = Nodo::leer(cms)?;
    let sd = *ci.hijos().get(1)?.hijos().first()?;
    let h = sd.hijos();
    let certs: Vec<Certificado> = h.iter().find(|n| n.tag == 0xA0)?.hijos().iter().filter_map(|c| Certificado::leer(c.todo)).collect();
    let si = *h.last()?.hijos().first()?;
    let s = si.hijos();
    let sid = s.get(1)?;
    let cert = if sid.tag == 0x30 {
        let q = sid.hijos();
        certs.iter().find(|c| c.emisor == q[0].todo && c.serie == q[1].todo)?
    } else {
        certs.iter().find(|c| c.para_firmar)?
    };
    f.nombre = cert.nombre.clone();
    f.titulo = super::apariencia::capital(&cert.titulo);
    f.emisor = cert.emisor_nombre.clone();
    f.del_bcr = cert.emitido_con(&BCR_CA1);
    f.vigente = cuando.and_then(instante).map(|t| t >= cert.desde && t <= cert.hasta);
    f.con_sello_de_tiempo = s.last().is_some_and(|u| u.tag == 0xA1 && u.hijos().iter().any(|a| a.hijos().first().is_some_and(|o| o.es_oid("1.2.840.113549.1.9.16.2.14"))));

    let ad = s.get(2)?.hijos();
    let alg_res = ad.first()?;
    let (resumen, _) = resumir(alg_res, &[p1, p2])?;
    let clave = cert.clave.as_ref()?;
    let (atrib, i) = match s.get(3)? {
        n if n.tag == 0xA0 => (Some(*n), 4),
        _ => (None, 3),
    };
    let alg = s.get(i)?.hijos();
    let sig = s.get(i + 1)?.cont;
    f.integra = match atrib {
        Some(a) => {
            let md = a.hijos().iter().map(|x| x.hijos()).find(|x| x.first().is_some_and(|o| o.es_oid("1.2.840.113549.1.9.4")))?;
            let igual = md.get(1)?.hijos().first()?.cont == resumen;
            let mut der = a.todo.to_vec();
            der[0] = 0x31;
            comprobar(clave, alg.first()?, Some(alg_res), &der, sig).map(|ok| ok && igual)
        }
        None => comprobar(clave, alg.first()?, Some(alg_res), &[p1, p2].concat(), sig),
    };
    Some(f)
}
