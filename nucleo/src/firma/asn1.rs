//! Lectura y escritura DER, y lo necesario de los certificados X.509.
use std::ops::Range;

pub fn tlv(tag: u8, cont: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    let n = cont.len();
    if n < 128 {
        v.push(n as u8);
    } else {
        let b = n.to_be_bytes();
        let b = &b[b.iter().position(|x| *x != 0).unwrap()..];
        v.push(0x80 | b.len() as u8);
        v.extend_from_slice(b);
    }
    v.extend_from_slice(cont);
    v
}
pub fn sec(partes: &[&[u8]]) -> Vec<u8> {
    tlv(0x30, &partes.concat())
}
/// Conjunto con el orden que exige DER.
pub fn conjunto(tag: u8, mut partes: Vec<Vec<u8>>) -> Vec<u8> {
    partes.sort();
    tlv(tag, &partes.concat())
}
pub fn oid(s: &str) -> Vec<u8> {
    let n: Vec<u64> = s.split('.').map(|x| x.parse().unwrap()).collect();
    let mut v = vec![(n[0] * 40 + n[1]) as u8];
    for &x in &n[2..] {
        let mut t = vec![(x & 127) as u8];
        let mut y = x >> 7;
        while y > 0 {
            t.push((y & 127) as u8 | 128);
            y >>= 7;
        }
        v.extend(t.iter().rev());
    }
    tlv(6, &v)
}

#[derive(Clone, Copy, Debug)]
pub struct Nodo<'a> {
    pub tag: u8,
    pub cont: &'a [u8],
    pub todo: &'a [u8],
}
impl<'a> Nodo<'a> {
    pub fn leer(d: &'a [u8]) -> Option<(Nodo<'a>, &'a [u8])> {
        let (&tag, &l) = (d.first()?, d.get(1)?);
        if tag & 31 == 31 {
            return None;
        }
        let r: Range<usize> = if l < 128 {
            2..2 + l as usize
        } else if l == 0x80 {
            // Longitud indefinida: recorre los hijos hasta la marca de fin.
            let mut resto = d.get(2..)?;
            while !resto.starts_with(&[0, 0]) {
                resto = Nodo::leer(resto)?.1;
            }
            let fin = d.len() - resto.len();
            return Some((Nodo { tag, cont: &d[2..fin], todo: &d[..fin + 2] }, &d[fin + 2..]));
        } else {
            let k = (l & 127) as usize;
            if k > 4 {
                return None;
            }
            let n = d.get(2..2 + k)?.iter().fold(0usize, |a, b| a << 8 | *b as usize);
            2 + k..2 + k + n
        };
        let cont = d.get(r.clone())?;
        Some((Nodo { tag, cont, todo: &d[..r.end] }, &d[r.end..]))
    }
    pub fn hijos(&self) -> Vec<Nodo<'a>> {
        let (mut v, mut d) = (vec![], self.cont);
        while let Some((n, r)) = Nodo::leer(d) {
            v.push(n);
            d = r;
        }
        v
    }
    pub fn es_oid(&self, s: &str) -> bool {
        self.tag == 6 && self.todo == oid(s)
    }
    pub fn texto(&self) -> String {
        match self.tag {
            0x1E => String::from_utf16_lossy(&self.cont.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
            0x0C => String::from_utf8_lossy(self.cont).into(),
            _ => self.cont.iter().map(|&c| c as char).collect(),
        }
    }
    pub fn fecha(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        let s = std::str::from_utf8(self.cont).ok()?;
        let s = if self.tag == 0x17 { format!("{}{s}", if s.get(..2)?.parse::<u32>().ok()? < 50 { "20" } else { "19" }) } else { s.to_string() };
        chrono::NaiveDateTime::parse_from_str(s.get(..14)?, "%Y%m%d%H%M%S").ok().map(|d| d.and_utc())
    }
}

#[derive(Clone, Debug)]
pub struct Certificado {
    pub der: Vec<u8>,
    pub serie: Vec<u8>,
    pub emisor: Vec<u8>,
    pub nombre: String,
    pub emisor_nombre: String,
    pub titulo: String,
    pub desde: chrono::DateTime<chrono::Utc>,
    pub hasta: chrono::DateTime<chrono::Utc>,
    pub clave: Option<rsa::RsaPublicKey>,
    pub para_firmar: bool,
}

fn dato(nombre: &[u8], id: &str) -> Option<String> {
    let (n, _) = Nodo::leer(nombre)?;
    n.hijos().iter().flat_map(|c| c.hijos()).filter_map(|a| {
        let h = a.hijos();
        (h.len() == 2 && h[0].es_oid(id)).then(|| h[1].texto())
    }).next()
}

impl Certificado {
    pub fn leer(der: &[u8]) -> Option<Self> {
        let (c, _) = Nodo::leer(der)?;
        let tbs = *c.hijos().first()?;
        let h = tbs.hijos();
        let i = usize::from(h.first()?.tag == 0xA0);
        let (serie, emisor, validez, sujeto, spki) = (h.get(i)?, h.get(i + 2)?, h.get(i + 3)?, h.get(i + 4)?, h.get(i + 5)?);
        let v = validez.hijos();
        let clave = (|| {
            let k = spki.hijos();
            if !k.first()?.hijos().first()?.es_oid("1.2.840.113549.1.1.1") {
                return None;
            }
            let (rsa, _) = Nodo::leer(k.get(1)?.cont.get(1..)?)?;
            let n = rsa.hijos();
            rsa::RsaPublicKey::new_with_max_size(rsa::BigUint::from_bytes_be(n.first()?.cont), rsa::BigUint::from_bytes_be(n.get(1)?.cont), 8192).ok()
        })();
        // Uso de clave: firma digital (bit 0) o compromiso (bit 1); una autoridad emisora no sirve.
        let (mut uso, mut ca) = (None, false);
        for e in h.iter().filter(|n| n.tag == 0xA3).flat_map(|n| n.hijos()).flat_map(|n| n.hijos()) {
            let p = e.hijos();
            let (Some(id), Some(val)) = (p.first(), p.last()) else { continue };
            if id.es_oid("2.5.29.15") {
                uso = Nodo::leer(val.cont).and_then(|(b, _)| b.cont.get(1).copied());
            } else if id.es_oid("2.5.29.19") {
                ca = Nodo::leer(val.cont).is_some_and(|(b, _)| b.hijos().first().is_some_and(|x| x.tag == 1 && x.cont != [0]));
            }
        }
        let cn = |n: &[u8]| dato(n, "2.5.4.3").or_else(|| dato(n, "2.5.4.10")).unwrap_or_default();
        Some(Certificado {
            der: c.todo.to_vec(),
            serie: serie.todo.to_vec(),
            emisor: emisor.todo.to_vec(),
            nombre: cn(sujeto.todo),
            emisor_nombre: cn(emisor.todo),
            titulo: dato(sujeto.todo, "2.5.4.12").unwrap_or_default(),
            desde: v.first()?.fecha()?,
            hasta: v.get(1)?.fecha()?,
            clave,
            para_firmar: !ca && uso.is_none_or(|u| u & 0xC0 != 0),
        })
    }
    pub fn huella(&self) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(&self.der).iter().map(|b| format!("{b:02x}")).collect()
    }
    pub fn es_bcr(&self) -> bool {
        let e = self.emisor_nombre.to_uppercase();
        e.contains("BCR") || dato(&self.emisor, "2.5.4.10").is_some_and(|o| o.to_uppercase().contains("BANCO CENTRAL DE RESERVA DE EL SALVADOR"))
    }
    /// Comprueba que el certificado haya sido emitido con la clave indicada.
    pub fn emitido_con(&self, clave: &rsa::RsaPublicKey) -> bool {
        (|| {
            let (c, _) = Nodo::leer(&self.der)?;
            let h = c.hijos();
            let alg = h.get(1)?.hijos();
            comprobar(clave, alg.first()?, None, h.first()?.todo, h.get(2)?.cont.get(1..)?)
        })().unwrap_or(false)
    }
}

/// Resumen criptográfico según el identificador del algoritmo (de resumen o de firma RSA).
pub fn resumir(alg: &Nodo, d: &[&[u8]]) -> Option<(Vec<u8>, rsa::Pkcs1v15Sign)> {
    use sha2::Digest;
    macro_rules! h {
        ($t:ty) => {{
            let mut x = <$t>::new();
            d.iter().for_each(|p| x.update(p));
            Some((x.finalize().to_vec(), rsa::Pkcs1v15Sign::new::<$t>()))
        }};
    }
    let es = |v: &[&str]| v.iter().any(|o| alg.es_oid(o));
    if es(&["2.16.840.1.101.3.4.2.1", "1.2.840.113549.1.1.11"]) {
        h!(sha2::Sha256)
    } else if es(&["2.16.840.1.101.3.4.2.2", "1.2.840.113549.1.1.12"]) {
        h!(sha2::Sha384)
    } else if es(&["2.16.840.1.101.3.4.2.3", "1.2.840.113549.1.1.13"]) {
        h!(sha2::Sha512)
    } else if es(&["1.3.14.3.2.26", "1.2.840.113549.1.1.5"]) {
        h!(sha1::Sha1)
    } else {
        None
    }
}
/// `None` cuando el algoritmo no está contemplado.
pub fn comprobar(k: &rsa::RsaPublicKey, alg_firma: &Nodo, alg_resumen: Option<&Nodo>, datos: &[u8], firma: &[u8]) -> Option<bool> {
    let alg = if alg_firma.es_oid("1.2.840.113549.1.1.1") { alg_resumen? } else { alg_firma };
    let (d, e) = resumir(alg, &[datos])?;
    Some(k.verify(e, &d, firma).is_ok())
}
