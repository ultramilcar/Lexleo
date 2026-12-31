//! Texto convertido en trazos vectoriales de PDF: se ve igual en cualquier lector y no exige incrustar letras.
use std::fmt::Write;
use std::sync::LazyLock;

pub static POPPINS: &[u8] = include_bytes!("../../recursos/letras/Poppins_400Regular.ttf");
pub static POPPINS_FUERTE: &[u8] = include_bytes!("../../recursos/letras/Poppins_600SemiBold.ttf");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Peso {
    Normal,
    Fuerte,
}

static NORMAL: LazyLock<ttf_parser::Face<'static>> = LazyLock::new(|| ttf_parser::Face::parse(POPPINS, 0).unwrap());
static FUERTE: LazyLock<ttf_parser::Face<'static>> = LazyLock::new(|| ttf_parser::Face::parse(POPPINS_FUERTE, 0).unwrap());

fn letra(p: Peso) -> &'static ttf_parser::Face<'static> {
    match p {
        Peso::Normal => &NORMAL,
        Peso::Fuerte => &FUERTE,
    }
}

pub fn ancho(t: &str, tam: f32, p: Peso) -> f32 {
    let f = letra(p);
    let e = tam / f.units_per_em() as f32;
    t.chars().map(|c| f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)).unwrap_or(f.units_per_em() / 2) as f32 * e).sum()
}

struct Trazador<'a> {
    s: &'a mut String,
    e: f32,
    x: f32,
    y: f32,
    u: (f32, f32),
}
impl Trazador<'_> {
    fn t(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.e, self.y + y * self.e)
    }
}
impl ttf_parser::OutlineBuilder for Trazador<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.u = self.t(x, y);
        let _ = write!(self.s, "{:.2} {:.2} m ", self.u.0, self.u.1);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.u = self.t(x, y);
        let _ = write!(self.s, "{:.2} {:.2} l ", self.u.0, self.u.1);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (q, f, u) = (self.t(x1, y1), self.t(x, y), self.u);
        let k = 2.0 / 3.0;
        let _ = write!(self.s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", u.0 + k * (q.0 - u.0), u.1 + k * (q.1 - u.1), f.0 + k * (q.0 - f.0), f.1 + k * (q.1 - f.1), f.0, f.1);
        self.u = f;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, f) = (self.t(x1, y1), self.t(x2, y2), self.t(x, y));
        let _ = write!(self.s, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", a.0, a.1, b.0, b.1, f.0, f.1);
        self.u = f;
    }
    fn close(&mut self) {
        self.s.push_str("h ");
    }
}

/// Agrega a `s` los trazos del texto con la línea base en `(x, y)`.
pub fn escribir(s: &mut String, t: &str, tam: f32, x: f32, y: f32, p: Peso) {
    let f = letra(p);
    let e = tam / f.units_per_em() as f32;
    let mut cx = x;
    for c in t.chars() {
        if let Some(g) = f.glyph_index(c) {
            f.outline_glyph(g, &mut Trazador { s, e, x: cx, y, u: (0.0, 0.0) });
        }
        cx += ancho(c.encode_utf8(&mut [0; 4]), tam, p);
    }
    s.push_str("f\n");
}

/// Reparte el texto en renglones que quepan en `w`.
pub fn renglones(t: &str, tam: f32, w: f32, p: Peso) -> Vec<String> {
    let mut v = vec![];
    for linea in t.lines() {
        let mut a = String::new();
        for pal in linea.split_whitespace() {
            let prueba = if a.is_empty() { pal.to_string() } else { format!("{a} {pal}") };
            if !a.is_empty() && ancho(&prueba, tam, p) > w {
                v.push(std::mem::replace(&mut a, pal.to_string()));
            } else {
                a = prueba;
            }
        }
        v.push(a);
    }
    v
}

pub const INTERLINEA: f32 = 1.28;

/// El mayor tamaño de letra con el que el texto cabe en la caja, y sus renglones.
pub fn ajustar(t: &str, w: f32, h: f32, p: Peso) -> (f32, Vec<String>) {
    let (mut lo, mut hi) = (1.0f32, h.max(1.0));
    let cabe = |tam: f32| {
        let r = renglones(t, tam, w, p);
        r.len() as f32 * tam * INTERLINEA <= h + 0.01 && r.iter().all(|l| ancho(l, tam, p) <= w)
    };
    for _ in 0..18 {
        let m = (lo + hi) / 2.0;
        if cabe(m) { lo = m } else { hi = m }
    }
    (lo, renglones(t, lo, w, p))
}
