//! Texto de las páginas: extracción, renglones y búsqueda sin distinguir tildes.
use crate::geom::{Afin, R};
use crate::pdfium::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Caracter {
    pub c: char,
    /// Caja en espacio PDF.
    pub r: R,
}

pub fn afin(pf: &Pdfium, pag: Pagina, w: f32, h: f32) -> Afin {
    const N: i32 = 1 << 24;
    let punto = |x: f64, y: f64| {
        let (mut a, mut b) = (0, 0);
        unsafe { (pf.FPDF_PageToDevice)(pag, 0, 0, N, N, 0, x, y, &mut a, &mut b) };
        [a as f32 / N as f32 * w, b as f32 / N as f32 * h]
    };
    // Base pequeña para no salir del rango de enteros en páginas con recorte.
    let (o, x, y) = (punto(0.0, 0.0), punto(100.0, 0.0), punto(0.0, 100.0));
    Afin { a: (x[0] - o[0]) / 100.0, b: (x[1] - o[1]) / 100.0, c: (y[0] - o[0]) / 100.0, d: (y[1] - o[1]) / 100.0, e: o[0], f: o[1] }
}

pub fn caracteres(pf: &Pdfium, pag: Pagina) -> Vec<Caracter> {
    unsafe {
        let t = (pf.FPDFText_LoadPage)(pag);
        if t.is_null() {
            return vec![];
        }
        let n = (pf.FPDFText_CountChars)(t).max(0);
        let mut v = Vec::with_capacity(n as usize);
        for i in 0..n {
            let c = char::from_u32((pf.FPDFText_GetUnicode)(t, i)).unwrap_or(' ');
            let mut b = RectF::default();
            (pf.FPDFText_GetLooseCharBox)(t, i, &mut b);
            v.push(Caracter { c: if c == '\u{2}' { '-' } else { c }, r: R { x0: b.l.min(b.r), y0: b.b.min(b.t), x1: b.l.max(b.r), y1: b.b.max(b.t) } });
        }
        (pf.FPDFText_ClosePage)(t);
        v
    }
}

/// Quita tildes y mayúsculas para que la búsqueda sea tolerante.
pub fn plegar(c: char) -> Option<char> {
    use unicode_normalization::UnicodeNormalization;
    if c.is_whitespace() || c == '\0' {
        return Some(' ');
    }
    std::iter::once(c).nfkd().find(|c| !unicode_normalization::char::is_combining_mark(*c)).and_then(|c| c.to_lowercase().next())
}

/// Une cajas de caracteres contiguos en una caja por línea.
pub fn por_lineas(cs: &[Caracter]) -> Vec<R> {
    let mut v: Vec<R> = vec![];
    for c in cs.iter().filter(|c| c.r.w() > 0.0 && c.r.h() > 0.0 && c.c != '\n' && c.c != '\r') {
        match v.last_mut() {
            Some(u) if {
                let sol = u.y1.min(c.r.y1) - u.y0.max(c.r.y0);
                sol > 0.5 * u.h().min(c.r.h()) && c.r.x0 >= u.x0 - 2.0 && c.r.x0 - u.x1 < 4.0 * c.r.h()
            } => *u = u.unir(&c.r),
            // Texto vertical (página girada).
            Some(u) if {
                let sol = u.x1.min(c.r.x1) - u.x0.max(c.r.x0);
                sol > 0.8 * u.w().min(c.r.w()) && u.h() > u.w() && (c.r.y0 - u.y1).abs().min((u.y0 - c.r.y1).abs()) < 0.5 * c.r.h()
            } => *u = u.unir(&c.r),
            _ => v.push(c.r),
        }
    }
    v
}

pub fn buscar(texto: &[Caracter], que: &str) -> Vec<Vec<R>> {
    let aguja: Vec<char> = que.trim().chars().filter_map(plegar).collect();
    if aguja.is_empty() {
        return vec![];
    }
    // Contrae espacios y saltos de línea para encontrar frases partidas entre renglones.
    let mut plano: Vec<(char, usize)> = Vec::with_capacity(texto.len());
    for (i, c) in texto.iter().enumerate() {
        if let Some(p) = plegar(c.c) {
            if p == ' ' && plano.last().is_none_or(|u| u.0 == ' ') {
                continue;
            }
            plano.push((p, i));
        }
    }
    let (mut v, mut i) = (vec![], 0);
    while i + aguja.len() <= plano.len() {
        if aguja.iter().zip(&plano[i..]).all(|(a, b)| *a == b.0) {
            let (d, h) = (plano[i].1, plano[i + aguja.len() - 1].1);
            v.push(por_lineas(&texto[d..=h]));
            i += aguja.len();
        } else {
            i += 1;
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn cs(s: &str) -> Vec<Caracter> {
        s.chars().enumerate().map(|(i, c)| Caracter { c, r: R { x0: i as f32 * 6.0, y0: 0.0, x1: i as f32 * 6.0 + 6.0, y1: 10.0 } }).collect()
    }
    #[test]
    fn busca_sin_tildes() {
        let t = cs("La RESOLUCIÓN\r\nfinal y la resolucion previa");
        assert_eq!(buscar(&t, "resolución").len(), 2);
        assert_eq!(buscar(&t, "Resolucion final").len(), 1);
        assert_eq!(buscar(&t, "  ").len(), 0);
    }
}
