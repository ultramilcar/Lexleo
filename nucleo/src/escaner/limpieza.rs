//! Endereza la hoja y la limpia: papel blanco, sombras fuera y letra nítida.
use super::Foto;
use super::salida::{Pagina, jpeg, jpeg_gris, tinta};
use rayon::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filtro {
    /// Color con el papel blanco: conserva tintas, sellos y resaltados.
    Documento,
    Grises,
    /// Un bit por punto: el archivo más liviano y la letra más nítida al imprimir.
    Negro,
    /// La foto tal cual, solo enderezada.
    Foto,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tamano {
    Auto,
    Carta,
    /// 8.5 × 13 pulgadas.
    Oficio,
    /// 8.5 × 14 pulgadas.
    Legal,
    A4,
    /// Documento de identidad o tarjeta.
    Tarjeta,
    /// Con las proporciones que tenga.
    Libre,
}

const TARJETA: (f32, f32) = (242.6, 153.0);

impl Tamano {
    /// Lado corto y lado largo, en puntos.
    fn medida(self) -> Option<(f32, f32)> {
        Some(match self {
            Tamano::Carta => (612.0, 792.0),
            Tamano::Oficio => (612.0, 936.0),
            Tamano::Legal => (612.0, 1008.0),
            Tamano::A4 => (595.28, 841.89),
            Tamano::Tarjeta => (TARJETA.1, TARJETA.0),
            _ => return None,
        })
    }
}

/// Transformación que lleva el rectángulo (0,0)-(1,1) a las cuatro esquinas.
struct Persp([f32; 8]);

impl Persp {
    fn nueva(q: &[[f32; 2]; 4]) -> Self {
        let [a, b, c, d] = *q;
        let (sx, sy) = (a[0] - b[0] + c[0] - d[0], a[1] - b[1] + c[1] - d[1]);
        let (x1, y1, x2, y2) = (b[0] - c[0], b[1] - c[1], d[0] - c[0], d[1] - c[1]);
        let det = x1 * y2 - x2 * y1;
        let (g, h) = ((sx * y2 - x2 * sy) / det, (x1 * sy - sx * y1) / det);
        Self([b[0] - a[0] + g * b[0], d[0] - a[0] + h * d[0], a[0], b[1] - a[1] + g * b[1], d[1] - a[1] + h * d[1], a[1], g, h])
    }
    fn en(&self, u: f32, v: f32) -> (f32, f32) {
        let m = &self.0;
        let k = 1.0 / (m[6] * u + m[7] * v + 1.0);
        ((m[0] * u + m[1] * v + m[2]) * k, (m[3] * u + m[4] * v + m[5]) * k)
    }
}

/// Proporción real (ancho entre alto) de la hoja, descontando la inclinación de la cámara.
fn proporcion(q: &[[f32; 2]; 4], w: f32, h: f32) -> f32 {
    let l = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let simple = (l(q[0], q[1]) + l(q[3], q[2])) / (l(q[1], q[2]) + l(q[0], q[3])).max(1.0);
    // La cámara principal de un teléfono equivale a unos 26 mm.
    let f = 0.75 * w.max(h);
    let p = Persp::nueva(q).0;
    let col = |i: usize, j: usize, k: f32| [(p[i] - k * w / 2.0) / f, (p[j] - k * h / 2.0) / f, k];
    let (n, m) = (col(0, 3, p[6]), col(1, 4, p[7]));
    let norma = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let real = norma(n) / norma(m).max(1e-6);
    // Una foto recortada antes engaña a este cálculo: no se le permite alejarse demasiado.
    real.clamp(simple * 0.7, simple * 1.45)
}

/// Medidas de la página en puntos y si es una tarjeta.
fn pagina(tam: Tamano, r: f32) -> (f32, f32, bool) {
    let echada = r > 1.0;
    let largo = if echada { r } else { 1.0 / r };
    let poner = |(a, b): (f32, f32), t| if echada { (b, a, t) } else { (a, b, t) };
    if let Some(m) = tam.medida() {
        return poner(m, tam == Tamano::Tarjeta);
    }
    if tam == Tamano::Auto {
        if echada && (1.50..1.80).contains(&largo) {
            return poner((TARJETA.1, TARJETA.0), true);
        }
        let mejor = [Tamano::Carta, Tamano::A4, Tamano::Oficio, Tamano::Legal]
            .map(|t| t.medida().unwrap())
            .into_iter()
            .map(|m| ((largo / (m.1 / m.0)).ln().abs(), m))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        if mejor.0 < 0.055 {
            return poner(mejor.1, false);
        }
    }
    let k = (612.0f32).min(792.0 / largo);
    poner((k, k * largo), false)
}

/// Endereza y limpia. `q` en fracciones de la foto; `giro` en cuartos de vuelta a la derecha.
pub fn procesar(foto: &Foto, q: &[[f32; 2]; 4], filtro: Filtro, giro: u8, tam: Tamano, ppp: u32) -> (Pagina, Foto) {
    let (fw, fh) = (foto.w as f32, foto.h as f32);
    let mut e = q.map(|p| [p[0] * fw, p[1] * fh]);
    // El giro solo cambia qué esquina se toma como primera.
    e.rotate_right(giro as usize % 4);
    let r = proporcion(&e, fw, fh);
    let (pw, ph, tarjeta) = pagina(tam, r);
    let l = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let real = (l(e[0], e[1]).max(l(e[3], e[2])) / pw).max(l(e[1], e[2]).max(l(e[0], e[3])) / ph) * 72.0;
    let quiere = if tarjeta { ppp as f32 * 1.7 } else { ppp as f32 };
    let ppp = if filtro == Filtro::Negro { (quiere * 1.5).min(real * 2.0) } else { quiere.min(real * 1.05) }.max(60.0);
    // Un margen mínimo hacia dentro evita que asome la mesa por el canto.
    let m = 0.0022;
    let (w, h) = (((pw / 72.0 * ppp).round() as usize).clamp(16, 6000), ((ph / 72.0 * ppp).round() as usize).clamp(16, 6000));
    let mut o = enderezar(foto, &e, w, h, m, real / ppp);
    let (datos, vista) = match filtro {
        Filtro::Foto => (jpeg(&o, 74), o),
        Filtro::Documento => {
            let color = limpiar(&mut o, true);
            (if color { jpeg(&o, 55) } else { jpeg_gris(&o, 55) }, o)
        }
        Filtro::Grises => {
            limpiar(&mut o, false);
            (jpeg_gris(&o, 55), o)
        }
        Filtro::Negro => {
            let bits = umbral(&o);
            let d = tinta(&bits, w, h);
            for (p, &b) in o.px.chunks_exact_mut(3).zip(&bits) {
                p.fill(if b { 0 } else { 255 });
            }
            (d, o)
        }
    };
    (Pagina { ancho: pw, alto: ph, w, h, tarjeta, datos }, vista)
}

fn enderezar(f: &Foto, q: &[[f32; 2]; 4], w: usize, h: usize, m: f32, escala: f32) -> Foto {
    let p = Persp::nueva(q);
    let n = if escala > 1.35 { 2 } else { 1 } * if escala > 2.6 { 2 } else { 1 };
    let mut o = Foto::nueva(w, h);
    let (fw, fh) = (f.w as f32 - 1.001, f.h as f32 - 1.001);
    o.px.par_chunks_mut(w * 3).enumerate().for_each(|(y, fila)| {
        for x in 0..w {
            let mut s = [0f32; 3];
            for sy in 0..n {
                for sx in 0..n {
                    let u = (x as f32 + (sx as f32 + 0.5) / n as f32) / w as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / n as f32) / h as f32;
                    let (a, b) = p.en(m + u * (1.0 - 2.0 * m), m + v * (1.0 - 2.0 * m));
                    let (a, b) = ((a - 0.5).clamp(0.0, fw), (b - 0.5).clamp(0.0, fh));
                    let (i, j) = (a as usize, b as usize);
                    let (fx, fy) = (a - i as f32, b - j as f32);
                    let k = (j * f.w + i) * 3;
                    let k2 = k + f.w * 3;
                    for c in 0..3 {
                        let t = f.px[k + c] as f32 * (1.0 - fx) + f.px[k + 3 + c] as f32 * fx;
                        let d = f.px[k2 + c] as f32 * (1.0 - fx) + f.px[k2 + 3 + c] as f32 * fx;
                        s[c] += t * (1.0 - fy) + d * fy;
                    }
                }
            }
            for c in 0..3 {
                fila[x * 3 + c] = (s[c] / (n * n) as f32 + 0.5) as u8;
            }
        }
    });
    o
}

/// Color del papel, zona por zona, con las letras y los dibujos descontados.
struct Fondo {
    cw: usize,
    ch: usize,
    b: f32,
    v: Vec<[f32; 3]>,
}

fn luz(p: &[f32; 3]) -> f32 {
    0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2]
}

fn fondo(o: &Foto) -> Fondo {
    let b = (o.w.max(o.h) as f32 / 140.0).max(4.0);
    let (cw, ch) = ((o.w as f32 / b).ceil() as usize, (o.h as f32 / b).ceil() as usize);
    // Por zona: el color de su parte más clara y si esa parte es lisa.
    let z: Vec<([f32; 3], bool)> = (0..cw * ch)
        .into_par_iter()
        .map(|i| {
            let (cx, cy) = (i % cw, i / cw);
            let lim = |c: usize, m: usize| (((c as f32 * b) as usize).min(m - 1), (((c + 1) as f32 * b) as usize).clamp(1, m));
            let ((x0, x1), (y0, y1)) = (lim(cx, o.w), lim(cy, o.h));
            let mut hist = [0u32; 256];
            let mut total = 0;
            let y_de = |p: &[u8]| (77 * p[0] as u32 + 151 * p[1] as u32 + 28 * p[2] as u32) >> 8;
            let fila = |y: usize| o.px[(y * o.w + x0) * 3..(y * o.w + x1.max(x0 + 1)) * 3].chunks_exact(3);
            for y in y0..y1.max(y0 + 1) {
                for p in fila(y) {
                    hist[y_de(p) as usize] += 1;
                    total += 1;
                }
            }
            let baja = |parte: u32| {
                let (mut ac, mut u) = (0, 255);
                while u > 0 && ac + hist[u] < total * parte / 100 {
                    ac += hist[u];
                    u -= 1;
                }
                u
            };
            let (u, arriba) = (baja(45), baja(6));
            let (mut s, mut n) = ([0f32; 3], 0.0);
            for y in y0..y1.max(y0 + 1) {
                for p in fila(y) {
                    if y_de(p) as usize >= u {
                        (0..3).for_each(|c| s[c] += p[c] as f32);
                        n += 1.0;
                    }
                }
            }
            (s.map(|c| (c / n).max(1.0)), (arriba - u) as f32 <= 7.0 + 0.14 * u as f32)
        })
        .collect();
    let tono = |p: &[f32; 3]| [p[0] / luz(p), p[2] / luz(p)];
    let lejos = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    // Superficie suave que pasa por lo más claro de toda la hoja.
    let sup = superficie(&z, cw, ch);
    let razon = |i: usize| luz(&z[i].0) / sup[i];
    let mut firmes: Vec<usize> = (0..z.len()).filter(|&i| z[i].1 && (0.9..1.12).contains(&razon(i))).collect();
    let medio = |v: &mut Vec<f32>| -> f32 {
        let n = v.len() / 2;
        *v.select_nth_unstable_by(n, |a, b| a.total_cmp(b)).1
    };
    let mut papel = vec![false; z.len()];
    if firmes.len() * 12 > z.len() {
        let t = [0, 1].map(|k| medio(&mut firmes.iter().map(|&i| tono(&z[i].0)[k]).collect()));
        firmes.retain(|&i| lejos(tono(&z[i].0), t) < 0.09);
        firmes.iter().for_each(|&i| papel[i] = true);
        // El papel se extiende de zona en zona mientras la luz cambie poco a poco, como en una sombra.
        crecer(&mut papel, &mut firmes, &z, cw, ch, t);
        // Una sombra de borde duro: lisa, del mismo tono que el papel y no demasiado oscura.
        let mut mas: Vec<usize> = (0..z.len()).filter(|&i| !papel[i] && z[i].1 && razon(i) > 0.36 && lejos(tono(&z[i].0), t) < 0.05).collect();
        mas.iter().for_each(|&i| papel[i] = true);
        crecer(&mut papel, &mut mas, &z, cw, ch, t);
    }
    let v = if papel.iter().filter(|p| **p).count() * 14 > z.len() {
        rellenar(z.iter().map(|a| a.0).collect(), papel, cw, ch)
    } else {
        // Casi no hay papel a la vista (una foto a página completa): solo se ajusta la luz general.
        let mut l: Vec<f32> = z.iter().map(|a| luz(&a.0)).collect();
        let k = l.len() * 97 / 100;
        let m = l.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1.max(60.0);
        vec![[m; 3]; z.len()]
    };
    let mut f = Fondo { cw, ch, b, v };
    f.suavizar();
    f.suavizar();
    f
}

/// Curvatura de segundo grado ajustada a la luz de las zonas claras.
fn superficie(z: &[([f32; 3], bool)], cw: usize, ch: usize) -> Vec<f32> {
    let base = |i: usize| {
        let (x, y) = ((i % cw) as f32 / cw as f32 * 2.0 - 1.0, (i / cw) as f32 / ch as f32 * 2.0 - 1.0);
        [1.0, x, y, x * x, x * y, y * y]
    };
    let l: Vec<f32> = z.iter().map(|a| luz(&a.0)).collect();
    let mut orden = l.clone();
    let k = orden.len() * 7 / 10;
    let alto = *orden.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1;
    let mut s = vec![alto; z.len()];
    for vuelta in 0..8 {
        let mut m = [[0f64; 7]; 6];
        for i in 0..z.len() {
            let r = l[i] / s[i];
            // Lo que queda por debajo casi no cuenta; así la superficie se apoya en el papel.
            let p = if !z[i].1 { 0.02 } else if r > 0.93 { 1.0 } else if vuelta < 3 { (r / 0.93).powi(8) as f64 } else { (r / 0.93).powi(16) as f64 };
            let b = base(i);
            for a in 0..6 {
                for c in 0..6 {
                    m[a][c] += p * (b[a] * b[c]) as f64;
                }
                m[a][6] += p * (b[a] * l[i]) as f64;
            }
        }
        (0..6).for_each(|a| m[a][a] += 1e-3 * z.len() as f64 * if a == 0 { 0.0 } else { 1.0 });
        for a in 0..6 {
            let d = m[a][a];
            if d.abs() < 1e-9 {
                return s;
            }
            (a..7).for_each(|c| m[a][c] /= d);
            for f in 0..6 {
                if f != a {
                    let k = m[f][a];
                    (a..7).for_each(|c| m[f][c] -= k * m[a][c]);
                }
            }
        }
        for (i, v) in s.iter_mut().enumerate() {
            let b = base(i);
            *v = (0..6).map(|a| b[a] * m[a][6] as f32).sum::<f32>().clamp(alto * 0.3, 260.0);
        }
    }
    s
}

fn crecer(papel: &mut [bool], pila: &mut Vec<usize>, z: &[([f32; 3], bool)], cw: usize, ch: usize, t: [f32; 2]) {
    let tono = |p: &[f32; 3]| [p[0] / luz(p), p[2] / luz(p)];
    while let Some(i) = pila.pop() {
        let (x, y) = (i % cw, i / cw);
        let (li, ti) = (luz(&z[i].0), tono(&z[i].0));
        for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if nx >= cw || ny >= ch {
                continue;
            }
            let j = ny * cw + nx;
            if papel[j] || !z[j].1 {
                continue;
            }
            let (r, tj) = (luz(&z[j].0) / li, tono(&z[j].0));
            let salto = (ti[0] - tj[0]).abs().max((ti[1] - tj[1]).abs());
            let total = (t[0] - tj[0]).abs().max((t[1] - tj[1]).abs());
            if (0.84..1.2).contains(&r) && salto < 0.045 && total < 0.16 {
                papel[j] = true;
                pila.push(j);
            }
        }
    }
}

/// Completa las zonas sin papel visible con el papel de alrededor.
fn rellenar(mut v: Vec<[f32; 3]>, mut hay: Vec<bool>, cw: usize, ch: usize) -> Vec<[f32; 3]> {
    let fijas = hay.clone();
    let vecinos = |i: usize| {
        let (x, y) = (i % cw, i / cw);
        [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].into_iter().filter(|&(a, b)| a < cw && b < ch).map(|(a, b)| b * cw + a)
    };
    let promedio = |v: &[[f32; 3]], hay: &[bool], i: usize| {
        let (mut s, mut n) = ([0f32; 3], 0.0);
        for j in vecinos(i).filter(|&j| hay[j]) {
            (0..3).for_each(|c| s[c] += v[j][c]);
            n += 1.0;
        }
        (n > 0.0).then(|| s.map(|c| c / n))
    };
    let mut faltan: Vec<usize> = (0..v.len()).filter(|&i| !hay[i]).collect();
    while !faltan.is_empty() {
        let nuevas: Vec<(usize, [f32; 3])> = faltan.iter().filter_map(|&i| promedio(&v, &hay, i).map(|p| (i, p))).collect();
        if nuevas.is_empty() {
            break;
        }
        for (i, p) in nuevas {
            v[i] = p;
            hay[i] = true;
        }
        faltan.retain(|&i| !hay[i]);
    }
    let libres: Vec<usize> = (0..v.len()).filter(|&i| !fijas[i]).collect();
    for _ in 0..60 {
        for &i in &libres {
            if let Some(p) = promedio(&v, &hay, i) {
                v[i] = p;
            }
        }
    }
    v
}

impl Fondo {
    fn suavizar(&mut self) {
        let a = self.v.clone();
        for y in 0..self.ch {
            for x in 0..self.cw {
                let (mut s, mut n) = ([0f32; 3], 0.0);
                for yy in y.saturating_sub(1)..(y + 2).min(self.ch) {
                    for xx in x.saturating_sub(1)..(x + 2).min(self.cw) {
                        (0..3).for_each(|c| s[c] += a[yy * self.cw + xx][c]);
                        n += 1.0;
                    }
                }
                self.v[y * self.cw + x] = s.map(|c| c / n);
            }
        }
    }
    /// Inverso del papel en cada punto de una fila, listo para multiplicar.
    fn fila(&self, y: usize, w: usize) -> Vec<[f32; 3]> {
        let ej = |p: usize, m: usize| {
            let t = ((p as f32 + 0.5) / self.b - 0.5).clamp(0.0, (m - 1) as f32);
            let i = (t as usize).min(m.saturating_sub(2));
            (i, (i + 1).min(m - 1), t - i as f32)
        };
        let (y0, y1, fy) = ej(y, self.ch);
        (0..w)
            .map(|x| {
                let (x0, x1, fx) = ej(x, self.cw);
                let mut o = [0.0; 3];
                for (c, v) in o.iter_mut().enumerate() {
                    let g = |x: usize, y: usize| self.v[y * self.cw + x][c];
                    *v = 1.0 / ((g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx) * (1.0 - fy) + (g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx) * fy).max(12.0);
                }
                o
            })
            .collect()
    }
}

/// Promedio en una ventana de 3 × 3 de un solo canal.
fn borroso(v: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut t = vec![0.0; v.len()];
    t.par_chunks_mut(w).zip(v.par_chunks(w)).for_each(|(o, a)| {
        for x in 0..w {
            o[x] = (a[x.saturating_sub(1)] + 2.0 * a[x] + a[(x + 1).min(w - 1)]) / 4.0;
        }
    });
    let mut s = vec![0.0; v.len()];
    s.par_chunks_mut(w).enumerate().for_each(|(y, o)| {
        let (a, b) = (y.saturating_sub(1) * w, (y + 1).min(h - 1) * w);
        for x in 0..w {
            o[x] = (t[a + x] + 2.0 * t[y * w + x] + t[b + x]) / 4.0;
        }
    });
    s
}

/// Cuánto tiembla la foto, en niveles de 0 a 255, medido en el papel liso.
fn ruido(y: &[f32], by: &[f32], f: &Fondo, w: usize) -> f32 {
    let mut d: Vec<f32> = vec![];
    for j in (0..y.len() / w).step_by(23) {
        for (x, k) in f.fila(j, w).iter().enumerate().step_by(7) {
            let i = j * w + x;
            if by[i] > 0.85 {
                d.push((y[i] - by[i]).abs() / k[1]);
            }
        }
    }
    if d.len() < 50 {
        return 2.0;
    }
    let n = d.len() / 2;
    *d.select_nth_unstable_by(n, |a, b| a.total_cmp(b)).1 * 1.7
}

/// Reparte la luz y deja el papel blanco. Devuelve si la página tiene colores que valga la pena guardar.
fn limpiar(o: &mut Foto, color: bool) -> bool {
    let (w, h) = (o.w, o.h);
    let f = fondo(o);
    let mut n: Vec<f32> = vec![0.0; w * h * 3];
    n.par_chunks_mut(w * 3).zip(o.px.par_chunks(w * 3)).enumerate().for_each(|(y, (s, a))| {
        for (x, k) in f.fila(y, w).iter().enumerate() {
            for c in 0..3 {
                s[x * 3 + c] = (a[x * 3 + c] as f32 * k[c]).min(1.25);
            }
        }
    });
    let y: Vec<f32> = n.par_chunks_exact(3).map(|p| 0.3 * p[0] + 0.59 * p[1] + 0.11 * p[2]).collect();
    let by = borroso(&y, w, h);
    let sigma = ruido(&y, &by, &f, w);
    // Qué tan oscura es la tinta de esta foto.
    let mut hist = [0u32; 256];
    by.iter().step_by(3).for_each(|v| hist[(v * 200.0).clamp(0.0, 255.0) as usize] += 1);
    let total: u32 = hist.iter().sum();
    let pct = |p: f32| {
        let mut ac = 0;
        hist.iter().position(|v| {
            ac += v;
            ac as f32 >= total as f32 * p
        }).unwrap_or(255) as f32 / 200.0
    };
    let negro = (pct(0.006) * 0.85).clamp(0.0, 0.38);
    let blanco = (pct(0.5) - 0.085).clamp(0.78, 0.93);
    let cr: Vec<Vec<f32>> = if color { (0..3)
            .map(|c| {
                let v = borroso(&n.par_chunks_exact(3).zip(&y).map(|(p, y)| p[c] - y).collect::<Vec<_>>(), w, h);
                // En una página pequeña los trazos son de uno o dos puntos: suavizar más les quitaría el color.
                if w.min(h) < 1200 { v } else { borroso(&v, w, h) }
            })
            .collect() } else { vec![] };
    let vivos: usize = o
        .px
        .par_chunks_mut(w * 3)
        .enumerate()
        .map(|(j, s)| {
            let mut vivos = 0;
            let ks = f.fila(j, w);
            for x in 0..w {
                let i = j * w + x;
                // En las zonas en sombra el ruido se aumenta junto con la luz: ahí se exige más.
                let g = sigma * ks[x][1];
                let blanco = blanco.min(0.98 - 5.0 * g).max(0.55);
                let v = by[i] + 1.7 * (y[i] - by[i]);
                let t = ((v - negro) / (blanco - negro)).clamp(0.0, 1.0);
                // Un poco más de cuerpo a los trazos finos.
                let t = t * t * (3.0 - 2.0 * t) * 0.45 + t * 0.55;
                let mut p = [t; 3];
                if color {
                    let c = [cr[0][i], cr[1][i], cr[2][i]];
                    let m = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                    let k = ((m - 0.045 - 2.2 * g) / 0.07).clamp(0.0, 1.0);
                    if k > 0.0 {
                        vivos += (k > 0.45) as usize;
                        // En lo claro y coloreado (resaltador) manda el color, no el blanco.
                        let t = t.min(1.0 - 0.6 * m * k);
                        (0..3).for_each(|z| p[z] = (t + 1.15 * k * c[z]).clamp(0.0, 1.0));
                    }
                }
                (0..3).for_each(|z| s[x * 3 + z] = (p[z] * 255.0 + 0.5) as u8);
            }
            vivos
        })
        .sum();
    vivos * 16000 > w * h
}

/// Blanco y negro según el entorno de cada punto, sin motas sueltas.
fn umbral(o: &Foto) -> Vec<bool> {
    let (w, h) = (o.w, o.h);
    let f = fondo(o);
    let mut y = vec![0f32; w * h];
    y.par_chunks_mut(w).zip(o.px.par_chunks(w * 3)).enumerate().for_each(|(j, (s, a))| {
        for (x, k) in f.fila(j, w).iter().enumerate() {
            let p = [0, 1, 2].map(|c| a[x * 3 + c] as f32 * k[c]);
            // Las tintas de color deben oscurecerse tanto como la negra.
            s[x] = (0.5 * luz(&p) + 0.5 * p[0].min(p[1]).min(p[2])).min(1.1);
        }
    });
    let b = borroso(&y, w, h);
    let bb = borroso(&borroso(&b, w, h), w, h);
    let v: Vec<f32> = b.par_iter().zip(&bb).map(|(a, c)| a + 1.4 * (a - c)).collect();
    let sigma = ruido(&y, &b, &f, w);
    // Media y variación locales con sumas acumuladas.
    let r = (w.max(h) / 90).max(6);
    let mut ac = vec![0f64; (w + 1) * (h + 1) * 2];
    for j in 0..h {
        let (mut s, mut q) = (0.0, 0.0);
        for x in 0..w {
            let a = v[j * w + x] as f64;
            s += a;
            q += a * a;
            let (i, up) = (((j + 1) * (w + 1) + x + 1) * 2, (j * (w + 1) + x + 1) * 2);
            ac[i] = ac[up] + s;
            ac[i + 1] = ac[up + 1] + q;
        }
    }
    let mut bits = vec![false; w * h];
    bits.par_chunks_mut(w).enumerate().for_each(|(j, l)| {
        let (y0, y1) = (j.saturating_sub(r), (j + r + 1).min(h));
        let ks = f.fila(j, w);
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let s = |k: usize| ac[(y1 * (w + 1) + x1) * 2 + k] - ac[(y0 * (w + 1) + x1) * 2 + k] - ac[(y1 * (w + 1) + x0) * 2 + k] + ac[(y0 * (w + 1) + x0) * 2 + k];
            let n = ((y1 - y0) * (x1 - x0)) as f64;
            let m = s(0) / n;
            let d = (s(1) / n - m * m).max(0.0).sqrt();
            let t = (m * (1.0 + 0.22 * (d / 0.32 - 1.0))).clamp(0.42, 0.80) as f32;
            l[x] = v[j * w + x] < t && v[j * w + x] < (m as f32 - 0.05 - 4.0 * sigma * ks[x][1]).max(0.42);
        }
    });
    motas(&mut bits, w, h, (w.max(h) / 420).max(3));
    bits
}

/// Quita los grupos de puntos más pequeños que `minimo`.
fn motas(b: &mut [bool], w: usize, h: usize, minimo: usize) {
    let mut visto = vec![false; b.len()];
    let mut pila = vec![];
    let mut grupo = vec![];
    for i in 0..b.len() {
        if !b[i] || visto[i] {
            continue;
        }
        pila.push(i);
        visto[i] = true;
        grupo.clear();
        while let Some(k) = pila.pop() {
            grupo.push(k);
            let (x, y) = (k % w, k / w);
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    let z = yy * w + xx;
                    if b[z] && !visto[z] {
                        visto[z] = true;
                        pila.push(z);
                    }
                }
            }
        }
        if grupo.len() < minimo {
            grupo.iter().for_each(|&k| b[k] = false);
        }
    }
}
