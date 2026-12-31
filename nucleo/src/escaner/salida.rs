//! Compresión de las páginas y escritura del PDF.
use super::Foto;
use fax::{Color as Tinta, VecWriter, encoder::Encoder as Fax};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use std::io::Write;

#[derive(Clone, PartialEq, Debug)]
pub enum Datos {
    Color(Vec<u8>),
    Gris(Vec<u8>),
    /// CCITT grupo 4, el formato de un bit que todos los lectores entienden.
    Negro(Vec<u8>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pagina {
    /// Medidas en puntos.
    pub ancho: f32,
    pub alto: f32,
    pub w: usize,
    pub h: usize,
    pub tarjeta: bool,
    pub datos: Datos,
}

fn con(px: &[u8], w: usize, h: usize, q: u8, t: ColorType) -> Vec<u8> {
    let mut o = vec![];
    let mut e = Encoder::new(&mut o, q);
    e.set_sampling_factor(SamplingFactor::F_2_2);
    e.set_optimized_huffman_tables(true);
    e.encode(px, w as u16, h as u16, t).expect("las medidas ya están limitadas");
    o
}

pub fn jpeg(f: &Foto, q: u8) -> Datos {
    Datos::Color(con(&f.px, f.w, f.h, q, ColorType::Rgb))
}

pub fn jpeg_gris(f: &Foto, q: u8) -> Datos {
    let g: Vec<u8> = f.px.chunks_exact(3).map(|p| ((77 * p[0] as u32 + 151 * p[1] as u32 + 28 * p[2] as u32) >> 8) as u8).collect();
    Datos::Gris(con(&g, f.w, f.h, q, ColorType::Luma))
}

pub fn tinta(bits: &[bool], w: usize, h: usize) -> Datos {
    let mut e = Fax::new(VecWriter::new());
    for l in bits.chunks(w).take(h) {
        let _ = e.encode_line(l.iter().map(|&b| if b { Tinta::Black } else { Tinta::White }), w as u16);
    }
    Datos::Negro(e.finish().unwrap().finish())
}

impl Pagina {
    pub fn peso(&self) -> usize {
        match &self.datos {
            Datos::Color(d) | Datos::Gris(d) | Datos::Negro(d) => d.len(),
        }
    }
    /// Para guardar la página en disco mientras se arma el documento.
    pub fn a_bytes(&self) -> Vec<u8> {
        let (t, d) = match &self.datos {
            Datos::Color(d) => (0u8, d),
            Datos::Gris(d) => (1, d),
            Datos::Negro(d) => (2, d),
        };
        let mut o = vec![b'L', b'X', t, self.tarjeta as u8];
        o.extend(self.ancho.to_le_bytes());
        o.extend(self.alto.to_le_bytes());
        o.extend((self.w as u32).to_le_bytes());
        o.extend((self.h as u32).to_le_bytes());
        o.extend(d);
        o
    }
    pub fn de_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < 20 || &b[..2] != b"LX" {
            return None;
        }
        let q = |i: usize| <[u8; 4]>::try_from(&b[i..i + 4]).unwrap();
        let d = b[20..].to_vec();
        Some(Self {
            ancho: f32::from_le_bytes(q(4)),
            alto: f32::from_le_bytes(q(8)),
            w: u32::from_le_bytes(q(12)) as usize,
            h: u32::from_le_bytes(q(16)) as usize,
            tarjeta: b[3] == 1,
            datos: match b[2] {
                0 => Datos::Color(d),
                1 => Datos::Gris(d),
                2 => Datos::Negro(d),
                _ => return None,
            },
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hojas {
    /// Una página por escaneo.
    Una,
    /// Las tarjetas seguidas (anverso y reverso) comparten una hoja carta, ampliadas al 150 %.
    JuntarTarjetas,
}

pub fn escribir_pdf(pags: &[Pagina], modo: Hojas, titulo: &str) -> Vec<u8> {
    // Cada hoja: medidas y qué imagen va en qué lugar.
    let mut hojas: Vec<(f32, f32, Vec<(usize, [f32; 4])>)> = vec![];
    let mut i = 0;
    while i < pags.len() {
        let p = &pags[i];
        if modo == Hojas::JuntarTarjetas && p.tarjeta {
            let (w, h) = (612.0f32, 792.0f32);
            let par = pags.get(i + 1).filter(|q| q.tarjeta);
            let caja = |q: &Pagina| {
                let k = 1.5f32.min(480.0 / q.ancho).min(330.0 / q.alto);
                (q.ancho * k, q.alto * k)
            };
            let (a, b) = caja(p);
            let mut v = vec![];
            if let Some(q) = par {
                let (c, d) = caja(q);
                v.push((i, [(w - a) / 2.0, h * 0.71 - b / 2.0, a, b]));
                v.push((i + 1, [(w - c) / 2.0, h * 0.29 - d / 2.0, c, d]));
                i += 1;
            } else {
                v.push((i, [(w - a) / 2.0, h * 0.71 - b / 2.0, a, b]));
            }
            hojas.push((w, h, v));
        } else {
            hojas.push((p.ancho, p.alto, vec![(i, [0.0, 0.0, p.ancho, p.alto])]));
        }
        i += 1;
    }
    let mut o: Vec<u8> = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut pos: Vec<usize> = vec![];
    let abrir = |o: &mut Vec<u8>, pos: &mut Vec<usize>| {
        pos.push(o.len());
        let _ = write!(o, "{} 0 obj\n", pos.len());
    };
    // 1 catálogo, 2 páginas, 3 información; luego las imágenes y dos objetos por hoja.
    let img0 = 4;
    let hoja0 = img0 + pags.len();
    abrir(&mut o, &mut pos);
    o.extend(b"<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
    abrir(&mut o, &mut pos);
    let ks: Vec<String> = (0..hojas.len()).map(|i| format!("{} 0 R", hoja0 + i * 2)).collect();
    let _ = write!(o, "<</Type/Pages/Count {}/Kids[{}]>>\nendobj\n", hojas.len(), ks.join(" "));
    abrir(&mut o, &mut pos);
    let tit: String = titulo.encode_utf16().map(|u| format!("{u:04X}")).collect();
    let f = chrono::Local::now().format("%Y%m%d%H%M%S%z").to_string();
    let _ = write!(o, "<</Title<FEFF{tit}>/Producer(LexLeo)/Creator(LexLeo)/CreationDate(D:{}'{}')>>\nendobj\n", &f[..17], &f[17..]);
    for p in pags {
        abrir(&mut o, &mut pos);
        let (d, esp) = match &p.datos {
            Datos::Color(d) => (d, "/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode".to_string()),
            Datos::Gris(d) => (d, "/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/DCTDecode".to_string()),
            Datos::Negro(d) => (d, format!("/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns {}/Rows {}>>", p.w, p.h)),
        };
        let _ = write!(o, "<</Type/XObject/Subtype/Image/Width {}/Height {}{esp}/Length {}>>\nstream\n", p.w, p.h, d.len());
        o.extend(d);
        o.extend(b"\nendstream\nendobj\n");
    }
    for (n, (w, h, v)) in hojas.iter().enumerate() {
        abrir(&mut o, &mut pos);
        let xs: String = v.iter().map(|(i, _)| format!("/I{i} {} 0 R", img0 + i)).collect();
        let _ = write!(o, "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Resources<</XObject<<{xs}>>>>/Contents {} 0 R>>\nendobj\n", hoja0 + n * 2 + 1);
        let c: String = v.iter().map(|(i, r)| format!("q {:.3} 0 0 {:.3} {:.3} {:.3} cm /I{i} Do Q\n", r[2], r[3], r[0], r[1])).collect();
        abrir(&mut o, &mut pos);
        let _ = write!(o, "<</Length {}>>\nstream\n{c}endstream\nendobj\n", c.len());
    }
    let x = o.len();
    let _ = write!(o, "xref\n0 {}\n0000000000 65535 f \n", pos.len() + 1);
    for p in &pos {
        let _ = write!(o, "{p:010} 00000 n \n");
    }
    let id: String = {
        use sha1::Digest;
        sha1::Sha1::digest(&o).iter().take(16).map(|b| format!("{b:02X}")).collect()
    };
    let _ = write!(o, "trailer\n<</Size {}/Root 1 0 R/Info 3 0 R/ID[<{id}><{id}>]>>\nstartxref\n{x}\n%%EOF\n", pos.len() + 1);
    o
}

/// Imagen para mostrar en pantalla.
pub fn vista(f: &Foto) -> Vec<u8> {
    con(&f.px, f.w, f.h, 84, ColorType::Rgb)
}
