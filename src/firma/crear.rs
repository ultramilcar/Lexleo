//! Creación de la firma: reserva el espacio, calcula el resumen, pide la firma al certificado y la incrusta.
use super::apariencia::{self, Datos, Imagen, Plantilla};
use super::asn1::{Certificado, conjunto, oid, sec, tlv};
use crate::escritura::{Cambios, Fallo, fecha_pdf, flujo, leer, matriz_giro, rect_obj, txt};
use crate::geom::R;
use lopdf::{Dictionary, Object, StringFormat, dictionary};
use sha2::{Digest, Sha256};

pub trait Firmante {
    fn certificado(&self) -> &Certificado;
    /// Certificados intermedios y raíz, si se conocen.
    fn cadena(&self) -> Vec<Vec<u8>>;
    /// Firma RSA PKCS#1 v1.5 con SHA-256 de los datos indicados.
    fn firmar(&self, datos: &[u8]) -> Result<Vec<u8>, ErrorFirma>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErrorFirma {
    Cancelada,
    /// La clave no está disponible: normalmente UKC sin sesión iniciada.
    SinClave(String),
    Otro(String),
}
impl From<Fallo> for ErrorFirma {
    fn from(f: Fallo) -> Self {
        ErrorFirma::Otro(f.to_string())
    }
}

pub struct Lugar {
    pub pag: usize,
    /// Rectángulo en espacio PDF.
    pub caja: R,
    pub giro: i32,
}

const RESERVA: usize = 16 * 1024;

pub fn firmar(datos: &[u8], lugar: &Lugar, plantilla: &Plantilla, campos: &Datos, imagenes: &dyn Fn(&str) -> Option<Imagen>, f: &dyn Firmante) -> Result<Vec<u8>, ErrorFirma> {
    let (base, doc) = leer(datos)?;
    let mut c = Cambios::nuevo(&doc);
    let raiz_id = c.raiz()?;
    let mut raiz = c.ver(raiz_id).and_then(|o| o.as_dict().ok()).cloned().ok_or(ErrorFirma::Otro("El documento no tiene catálogo.".into()))?;
    if bloqueado(&c, &raiz) {
        return Err(ErrorFirma::Otro("Quien certificó este documento no permite agregarle más firmas.".into()));
    }

    // Aspecto visible.
    let (w, h) = if lugar.giro % 180 == 0 { (lugar.caja.w(), lugar.caja.h()) } else { (lugar.caja.h(), lugar.caja.w()) };
    let (mut fd, cont) = apariencia::formulario(&mut c, plantilla, campos, w, h, imagenes);
    fd.set("Matrix", matriz_giro(lugar.giro));
    let ap = c.agregar(flujo(fd, &cont));

    // Espacio reservado para la firma.
    let hueco = Object::Integer(9_999_999_999);
    let firma = c.agregar(dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached",
        "ByteRange" => vec![0.into(), hueco.clone(), hueco.clone(), hueco],
        "Contents" => Object::String(vec![0; RESERVA], StringFormat::Hexadecimal),
        "M" => txt(&fecha_pdf()), "Name" => txt(&f.certificado().nombre),
        "Prop_Build" => dictionary! {"App" => dictionary! {"Name" => "LexLeo"}},
    });

    // Campo del formulario.
    let pag = c.pagina(lugar.pag)?;
    let (af_id, mut af) = match raiz.get(b"AcroForm") {
        Ok(o) => {
            let (id, v) = c.seguir(o);
            (id, v.and_then(|v| v.as_dict().ok()).cloned().unwrap_or_default())
        }
        Err(_) => (None, Dictionary::new()),
    };
    let (ca_id, mut lista) = match af.get(b"Fields") {
        Ok(o) => {
            let (id, v) = c.seguir(o);
            (id, v.and_then(|v| v.as_array().ok()).cloned().unwrap_or_default())
        }
        Err(_) => (None, vec![]),
    };
    let usados: Vec<String> = doc.objects.values().filter_map(|o| o.as_dict().ok()?.get(b"T").ok()?.as_str().ok().map(crate::escritura::leer_txt)).collect();
    let nombre = (1..).map(|i| format!("Firma{i}")).find(|n| !usados.contains(n)).unwrap();
    let campo = c.agregar(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig", "T" => txt(&nombre), "V" => firma, "F" => 132, "P" => pag,
        "Rect" => rect_obj(lugar.caja), "AP" => dictionary! {"N" => ap}, "MK" => dictionary! {"R" => lugar.giro as i64},
    });
    c.anotaciones(pag, |v| v.push(campo.into()))?;
    lista.push(campo.into());
    match ca_id {
        Some(id) => c.poner(id, Object::Array(lista)),
        None => af.set("Fields", lista),
    }
    af.set("SigFlags", 3);
    // Pedir a otros lectores que rehagan las apariencias alteraría el aspecto de la firma.
    af.remove(b"NeedAppearances");
    match af_id {
        Some(id) => c.poner(id, af),
        None => {
            raiz.set("AcroForm", af);
            c.poner(raiz_id, raiz);
        }
    }

    let (mut v, pos) = c.escribir(&base);
    let ini = pos[&firma];
    let hallar = |v: &[u8], q: &[u8]| v[ini..].windows(q.len()).position(|x| x == q).map(|i| i + ini);
    let a = hallar(&v, b"/Contents <").ok_or(ErrorFirma::Otro("Estructura inesperada.".into()))? + 10;
    let b = a + 2 + RESERVA * 2;
    let br = hallar(&v, b"/ByteRange [").ok_or(ErrorFirma::Otro("Estructura inesperada.".into()))? + 11;
    let fin = br + v[br..].iter().position(|x| *x == b']').unwrap() + 1;
    let mut r = format!("[0 {a} {b} {}", v.len() - b);
    r.push_str(&" ".repeat(fin - br - r.len() - 1));
    r.push(']');
    v[br..fin].copy_from_slice(r.as_bytes());

    let mut hh = Sha256::new();
    hh.update(&v[..a]);
    hh.update(&v[b..]);
    let cms = cms(&hh.finalize(), f)?;
    if cms.len() > RESERVA {
        return Err(ErrorFirma::Otro("La firma es más grande de lo previsto.".into()));
    }
    let hexa: String = cms.iter().map(|b| format!("{b:02x}")).collect();
    v[a + 1..a + 1 + hexa.len()].copy_from_slice(hexa.as_bytes());

    // Nunca se entrega un archivo cuya firma no se compruebe a sí misma.
    match super::verificar::revisar(&v).last() {
        Some(x) if x.integra == Some(true) && x.cubre_todo => Ok(v),
        _ => Err(ErrorFirma::Otro("El certificado devolvió una firma que no corresponde. No se modificó tu archivo.".into())),
    }
}

fn bloqueado(c: &Cambios, raiz: &Dictionary) -> bool {
    (|| {
        let dic = |o: &Object| c.seguir(o).1.and_then(|v| v.as_dict().ok()).cloned();
        let perms = dic(raiz.get(b"Perms").ok()?)?;
        let sig = dic(perms.get(b"DocMDP").ok()?)?;
        let refs = c.seguir(sig.get(b"Reference").ok()?).1?.as_array().ok()?.clone();
        let par = dic(dic(refs.first()?)?.get(b"TransformParams").ok()?)?;
        Some(par.get(b"P").and_then(Object::as_i64).unwrap_or(2) == 1)
    })()
    .unwrap_or(false)
}

fn cms(resumen: &[u8], f: &dyn Firmante) -> Result<Vec<u8>, ErrorFirma> {
    let cert = f.certificado();
    let sha256 = sec(&[&oid("2.16.840.1.101.3.4.2.1"), &[5, 0]]);
    let atributo = |id: &str, valor: Vec<u8>| sec(&[&oid(id), &tlv(0x31, &valor)]);
    let hora = chrono::Utc::now().format("%y%m%d%H%M%SZ").to_string();
    let ess = sec(&[&sec(&[&sec(&[&tlv(4, &Sha256::digest(&cert.der)), &sec(&[&sec(&[&tlv(0xA4, &cert.emisor)]), &cert.serie])])])]);
    let atributos = conjunto(
        0x31,
        vec![
            atributo("1.2.840.113549.1.9.3", oid("1.2.840.113549.1.7.1")),
            atributo("1.2.840.113549.1.9.5", tlv(0x17, hora.as_bytes())),
            atributo("1.2.840.113549.1.9.4", tlv(4, resumen)),
            atributo("1.2.840.113549.1.9.16.2.47", ess),
        ],
    );
    let firma = f.firmar(&atributos)?;
    let mut con_etiqueta = atributos;
    con_etiqueta[0] = 0xA0;
    let firmante = sec(&[&[2, 1, 1], &sec(&[&cert.emisor, &cert.serie]), &sha256, &con_etiqueta, &sec(&[&oid("1.2.840.113549.1.1.1"), &[5, 0]]), &tlv(4, &firma)]);
    let mut certs = vec![cert.der.clone()];
    certs.extend(f.cadena().into_iter().filter(|d| *d != cert.der));
    let sd = sec(&[&[2, 1, 1], &tlv(0x31, &sha256), &sec(&[&oid("1.2.840.113549.1.7.1")]), &conjunto(0xA0, certs), &tlv(0x31, &firmante)]);
    Ok(sec(&[&oid("1.2.840.113549.1.7.2"), &tlv(0xA0, &sd)]))
}
