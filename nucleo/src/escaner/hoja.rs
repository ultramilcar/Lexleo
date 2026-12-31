//! Localiza las cuatro esquinas de la hoja en una fotografía.
use super::Foto;

/// Esquinas en fracciones de la foto (0 a 1): arriba izquierda, arriba derecha, abajo derecha, abajo izquierda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hoja {
    pub q: [[f32; 2]; 4],
    /// De 0 a 1; por debajo de 0.5 no conviene fiarse.
    pub seguridad: f32,
}

struct Plano {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Plano {
    fn en(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        self.v[(y + 0.5) as usize * self.w + (x + 0.5) as usize]
    }
    /// Mínimo o máximo en una ventana cuadrada, por filas y columnas.
    fn extremo(&self, r: usize, mayor: bool) -> Plano {
        let f = |a: f32, b: f32| if mayor { a.max(b) } else { a.min(b) };
        let mut t = vec![0.0; self.v.len()];
        for y in 0..self.h {
            let l = &self.v[y * self.w..(y + 1) * self.w];
            for x in 0..self.w {
                t[y * self.w + x] = l[x.saturating_sub(r)..(x + r + 1).min(self.w)].iter().copied().reduce(f).unwrap();
            }
        }
        let mut o = t.clone();
        for y in 0..self.h {
            for yy in y.saturating_sub(r)..(y + r + 1).min(self.h) {
                if yy != y {
                    for x in 0..self.w {
                        o[y * self.w + x] = f(o[y * self.w + x], t[yy * self.w + x]);
                    }
                }
            }
        }
        Plano { w: self.w, h: self.h, v: o }
    }
    fn suave(&self) -> Plano {
        const K: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
        let (w, h) = (self.w, self.h);
        let mut t = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                t[y * w + x] = (0..5).map(|k| K[k] * self.v[y * w + (x + k).saturating_sub(2).min(w - 1)]).sum();
            }
        }
        let mut o = vec![0.0; w * h];
        for y in 0..h {
            for k in 0..5 {
                let yy = (y + k).saturating_sub(2).min(h - 1);
                for x in 0..w {
                    o[y * w + x] += K[k] * t[yy * w + x];
                }
            }
        }
        Plano { w, h, v: o }
    }
}

struct Bordes {
    w: usize,
    h: usize,
    gx: Vec<f32>,
    gy: Vec<f32>,
    m: Vec<f32>,
    /// Fuerza a partir de la cual un borde deja de ser ruido.
    k: f32,
}

fn bordes(planos: &[Plano]) -> Bordes {
    let (w, h) = (planos[0].w, planos[0].h);
    let mut b = Bordes { w, h, gx: vec![0.0; w * h], gy: vec![0.0; w * h], m: vec![0.0; w * h], k: 0.0 };
    for p in planos {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let v = |dx: isize, dy: isize| p.v[(i as isize + dy * w as isize + dx) as usize];
                let gx = (v(1, -1) + 2.0 * v(1, 0) + v(1, 1) - v(-1, -1) - 2.0 * v(-1, 0) - v(-1, 1)) / 8.0;
                let gy = (v(-1, 1) + 2.0 * v(0, 1) + v(1, 1) - v(-1, -1) - 2.0 * v(0, -1) - v(1, -1)) / 8.0;
                let m = (gx * gx + gy * gy).sqrt();
                if m > b.m[i] {
                    (b.m[i], b.gx[i], b.gy[i]) = (m, gx, gy);
                }
            }
        }
    }
    let mut o: Vec<f32> = b.m.iter().step_by(3).copied().collect();
    let n = o.len() * 7 / 10;
    let tipico = *o.select_nth_unstable_by(n, |a, b| a.total_cmp(b)).1;
    b.k = (tipico * 1.6).clamp(0.7, 9.0);
    b
}

#[derive(Clone, Copy, Debug)]
struct Recta {
    /// nx·x + ny·y = r, con la normal unitaria.
    nx: f32,
    ny: f32,
    r: f32,
    /// Borde de la foto: no es un canto visible, solo un límite.
    marco: bool,
}

impl Recta {
    fn cruce(&self, o: &Recta) -> Option<[f32; 2]> {
        let d = self.nx * o.ny - self.ny * o.nx;
        (d.abs() > 0.35).then(|| [(self.r * o.ny - self.ny * o.r) / d, (self.nx * o.r - self.r * o.nx) / d])
    }
}

const GRADOS: usize = 180;

fn rectas(b: &Bordes, cuantas: usize) -> Vec<Recta> {
    let diag = ((b.w * b.w + b.h * b.h) as f32).sqrt();
    let nr = (diag * 2.0) as usize + 3;
    let tabla: Vec<(f32, f32)> = (0..GRADOS).map(|t| (t as f32).to_radians().sin_cos()).map(|(s, c)| (c, s)).collect();
    let mut votos = vec![0f32; GRADOS * nr];
    for y in 1..b.h - 1 {
        for x in 1..b.w - 1 {
            let i = y * b.w + x;
            let m = b.m[i];
            if m < b.k {
                continue;
            }
            // Solo la cresta del borde: así una línea gruesa no cuenta varias veces.
            let (ux, uy) = (b.gx[i] / m, b.gy[i] / m);
            let vec = |s: f32| {
                let (xx, yy) = ((x as f32 + s * ux).round() as usize, (y as f32 + s * uy).round() as usize);
                b.m[yy.min(b.h - 1) * b.w + xx.min(b.w - 1)]
            };
            if vec(1.0) > m || vec(-1.0) > m {
                continue;
            }
            let peso = m / (m + 2.0 * b.k);
            let g = uy.atan2(ux).to_degrees().round() as i32;
            for d in -2..=2i32 {
                let t = (g + d).rem_euclid(GRADOS as i32) as usize;
                let r = x as f32 * tabla[t].0 + y as f32 * tabla[t].1 + diag;
                let r0 = r as usize;
                let f = r - r0 as f32;
                let p = peso * (1.0 - d.abs() as f32 * 0.25);
                votos[t * nr + r0] += p * (1.0 - f);
                votos[t * nr + r0 + 1] += p * f;
            }
        }
    }
    let mut o: Vec<Recta> = vec![];
    let minimo = b.w.min(b.h) as f32 * 0.06;
    let margen = (b.w.max(b.h) as f32 * 0.011).max(3.0) as i32;
    for _ in 0..cuantas {
        let (i, v) = votos.iter().enumerate().fold((0, 0.0), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        if v < minimo {
            break;
        }
        let (t, r) = (i / nr, i % nr);
        o.push(Recta { nx: tabla[t].0, ny: tabla[t].1, r: r as f32 - diag, marco: false });
        for dt in -4..=4i32 {
            let tt = t as i32 + dt;
            let (tt, rr) = if tt < 0 || tt >= GRADOS as i32 {
                (tt.rem_euclid(GRADOS as i32), (2.0 * diag) as i32 - r as i32)
            } else {
                (tt, r as i32)
            };
            for dr in -margen..=margen {
                let q = rr + dr;
                if q >= 0 && (q as usize) < nr {
                    votos[tt as usize * nr + q as usize] = 0.0;
                }
            }
        }
    }
    o
}

/// Cuánto borde real hay entre dos puntos, siguiendo esa dirección, y el sentido claro–oscuro.
fn apoyo(b: &Bordes, p: [f32; 2], q: [f32; 2], n: usize) -> (f32, f32) {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1e-3);
    // Hacia dentro de la hoja si se recorre en el sentido de las agujas del reloj.
    let (nx, ny) = (-dy / l, dx / l);
    let (mut s, mut signo, mut vistos) = (0.0, 0.0, 0);
    for i in 0..n {
        let t = (i as f32 + 0.5) / n as f32;
        let (x, y) = (p[0] + dx * t, p[1] + dy * t);
        vistos += 1;
        if x < 1.0 || y < 1.0 || x > (b.w - 2) as f32 || y > (b.h - 2) as f32 {
            continue;
        }
        let mut mejor = 0.0f32;
        for d in -2..=2 {
            let (xx, yy) = (x + nx * d as f32, y + ny * d as f32);
            if xx < 0.0 || yy < 0.0 || xx >= (b.w - 1) as f32 || yy >= (b.h - 1) as f32 {
                continue;
            }
            let i = (yy + 0.5) as usize * b.w + (xx + 0.5) as usize;
            let a = b.gx[i] * nx + b.gy[i] * ny;
            if a.abs() > mejor.abs() && a.abs() > 0.85 * b.m[i] {
                mejor = a;
            }
        }
        let m = mejor.abs();
        s += ((m - 0.5 * b.k) / (1.8 * b.k)).clamp(0.0, 1.0);
        signo += mejor.signum() * (m / b.k).min(1.0);
    }
    (s / vistos.max(1) as f32, signo / vistos.max(1) as f32)
}

fn area(q: &[[f32; 2]; 4]) -> f32 {
    (0..4).map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1]).sum::<f32>() / 2.0
}

/// Cuántos lados de `a` quedan claramente por fuera de `b`, si los demás coinciden (si no, cero), y la mayor distancia.
fn envuelve(a: &[[f32; 2]; 4], b: &[[f32; 2]; 4], l: f32) -> (usize, f32) {
    let (a, b) = (ordenar(*a), ordenar(*b));
    let (mut cuantos, mut mayor) = (0, 0.0f32);
    let bien = (0..4).all(|i| {
        let (p, s) = (a[i], a[(i + 1) % 4]);
        let (dx, dy) = (s[0] - p[0], s[1] - p[1]);
        let k = (dx * dx + dy * dy).sqrt().max(1e-3);
        let d = [b[i], b[(i + 1) % 4]].map(|c| (dx * (c[1] - p[1]) - dy * (c[0] - p[0])) / k / l);
        let fuera = d[0].min(d[1]) > 0.0075;
        cuantos += fuera as usize;
        mayor = mayor.max(d[0].max(d[1]));
        fuera || d.iter().all(|x| x.abs() < 0.0075)
    });
    (if bien { cuantos } else { 0 }, mayor)
}

/// Ordena las esquinas como se leen: la primera es la de arriba a la izquierda.
pub fn ordenar(mut q: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
    if area(&q) < 0.0 {
        q.reverse();
    }
    // El lado superior es el que mejor apunta a la derecha.
    let dir = |i: usize| {
        let (a, b, c, d) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4], q[(i + 3) % 4]);
        let (x, y) = (b[0] - a[0] + c[0] - d[0], b[1] - a[1] + c[1] - d[1]);
        x / (x * x + y * y).sqrt().max(1e-6)
    };
    let i = (0..4).max_by(|a, b| dir(*a).total_cmp(&dir(*b))).unwrap();
    q.rotate_left(i);
    q
}

fn puntuar(b: &Bordes, claro: &Plano, q: &[[f32; 2]; 4], r: [&Recta; 4], fino: bool) -> (f32, f32) {
    let n = if fino { 48 } else { 18 };
    let (mut suma, mut menor, mut signo, mut fuera, mut sigue) = (0.0, 1.0f32, 0.0, 0.0, 0.0f32);
    for i in 0..4 {
        let (p, s) = (q[i], q[(i + 1) % 4]);
        let (dx, dy) = (s[0] - p[0], s[1] - p[1]);
        let (a, sg) = if r[i].marco { (0.42, 0.45) } else { apoyo(b, [p[0] + dx * 0.04, p[1] + dy * 0.04], [s[0] - dx * 0.04, s[1] - dy * 0.04], n) };
        suma += a / 4.0;
        menor = menor.min(a);
        signo += sg / 4.0;
        if !r[i].marco {
            // Si el canto continúa más allá de la esquina, es una línea de la mesa o del texto.
            let e = |c: [f32; 2], k: f32| apoyo(b, [c[0] + dx * 0.03 * k, c[1] + dy * 0.03 * k], [c[0] + dx * 0.15 * k, c[1] + dy * 0.15 * k], n / 3).0;
            let e = (e(p, -1.0) + e(s, 1.0)) / 2.0;
            fuera += e / 4.0;
            sigue = sigue.max(e);
        }
    }
    let total = (b.w * b.h) as f32;
    let a = (area(q) / total).min(1.0);
    let forma = 0.55 + 0.45 * (a / 0.42).min(1.0).powf(0.8);
    let mut v = (0.55 * suma + 0.45 * menor) * forma * (1.0 - 0.45 * fuera) + 0.13 * signo.clamp(-0.4, 1.0) * forma;
    if fino {
        // El papel suele ser más claro que lo que lo rodea.
        let c = [(q[0][0] + q[1][0] + q[2][0] + q[3][0]) / 4.0, (q[0][1] + q[1][1] + q[2][1] + q[3][1]) / 4.0];
        let (mut d, mut m) = (0.0, 0.0);
        for i in 0..4 {
            for t in [0.2f32, 0.4, 0.6, 0.8] {
                let p = [q[i][0] + (q[(i + 1) % 4][0] - q[i][0]) * t, q[i][1] + (q[(i + 1) % 4][1] - q[i][1]) * t];
                let en = |k: f32| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k];
                let (i, o) = (en(0.95), en(1.06));
                if o[0] > 0.0 && o[1] > 0.0 && o[0] < b.w as f32 && o[1] < b.h as f32 {
                    d += ((claro.en(i[0], i[1]) - claro.en(o[0], o[1])) / 25.0).clamp(-1.0, 1.0);
                    m += 1.0;
                }
            }
        }
        if m > 0.0 {
            v += 0.08 * d / m;
        }
    }
    (v, sigue)
}

fn planos(f: &Foto) -> [Plano; 3] {
    let mut p = [0, 1, 2].map(|_| Plano { w: f.w, h: f.h, v: Vec::with_capacity(f.w * f.h) });
    for c in f.px.chunks_exact(3) {
        let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32);
        p[0].v.push(0.3 * r + 0.59 * g + 0.11 * b);
        p[1].v.push(0.7 * (r - g));
        p[2].v.push(0.5 * ((r + g) / 2.0 - b));
    }
    p
}

/// `lado` es la resolución de trabajo: 320 en vivo, 560 para la foto definitiva.
pub fn detectar(foto: &Foto, lado: usize) -> Option<Hoja> {
    if foto.w < 40 || foto.h < 40 {
        return None;
    }
    let f = foto.reducir(lado);
    let (w, h) = (f.w as f32, f.h as f32);
    let ps = planos(&f);
    let r = (lado / 110).max(2);
    // Sin letras: cerrar los trazos oscuros sobre fondo claro deja solo el papel.
    let limpios: Vec<Plano> = ps.iter().enumerate().map(|(i, p)| if i == 0 { p.extremo(r, true).extremo(r, false).suave() } else { p.suave().suave() }).collect();
    let b1 = bordes(&limpios);
    let b2 = bordes(&[ps[0].suave()]);
    let marco = [
        Recta { nx: 0.0, ny: 1.0, r: 1.0, marco: true },
        Recta { nx: 1.0, ny: 0.0, r: w - 2.0, marco: true },
        Recta { nx: 0.0, ny: 1.0, r: h - 2.0, marco: true },
        Recta { nx: 1.0, ny: 0.0, r: 1.0, marco: true },
    ];
    let mut mejores: Vec<(f32, [[f32; 2]; 4], bool, f32)> = vec![];
    for b in [&b1, &b2] {
        let mut rs = rectas(b, 24);
        rs.extend(marco);
        let pares: Vec<(usize, usize)> = (0..rs.len())
            .flat_map(|i| (i + 1..rs.len()).map(move |j| (i, j)))
            .filter(|&(i, j)| (rs[i].nx * rs[j].nx + rs[i].ny * rs[j].ny).abs() > 0.80 && !(rs[i].marco && rs[j].marco))
            .collect();
        let mut hallados: Vec<(f32, [[f32; 2]; 4], [usize; 4])> = vec![];
        for (n, &(a, c)) in pares.iter().enumerate() {
            for &(d, e) in &pares[n + 1..] {
                if (rs[a].nx * rs[d].nx + rs[a].ny * rs[d].ny).abs() > 0.72 || [a, c, d, e].iter().filter(|&&i| rs[i].marco).count() > 1 {
                    continue;
                }
                let (Some(p0), Some(p1), Some(p2), Some(p3)) = (rs[a].cruce(&rs[d]), rs[d].cruce(&rs[c]), rs[c].cruce(&rs[e]), rs[e].cruce(&rs[a])) else { continue };
                let mut q = [p0, p1, p2, p3];
                let mut lados = [d, c, e, a];
                if q.iter().any(|p| p[0] < -0.12 * w || p[1] < -0.12 * h || p[0] > 1.12 * w || p[1] > 1.12 * h) {
                    continue;
                }
                let mut s = area(&q);
                if s < 0.0 {
                    q.reverse();
                    // Tras invertir, el lado i une q[i] con q[i+1].
                    lados = [e, c, d, a];
                    s = -s;
                }
                if s < 0.05 * w * h || !forma_valida(&q) {
                    continue;
                }
                let v = puntuar(b, &limpios[0], &q, lados.map(|i| &rs[i]), false).0;
                if hallados.len() < 24 || v > hallados.last().unwrap().0 {
                    let k = hallados.partition_point(|x| x.0 > v);
                    hallados.insert(k, (v, q, lados));
                    hallados.truncate(24);
                }
            }
        }
        for (_, q, l) in hallados {
            let (v, sigue) = puntuar(b, &limpios[0], &q, l.map(|i| &rs[i]), true);
            mejores.push((v, q, l.iter().any(|&i| rs[i].marco), sigue));
        }
    }
    mejores.sort_by(|a, b| b.0.total_cmp(&a.0));
    #[cfg(debug_assertions)]
    if std::env::var_os("LEXLEO_VER").is_some() {
        mejores.iter().take(12).for_each(|m| eprintln!("{:.3} {:?} {} {:.2}", m.0, m.1.map(|p| [p[0] / w, p[1] / h]), m.2, m.3));
    }
    let &(mut v, mut q, ..) = mejores.first()?;
    // Un recuadro o una franja impresos también forman un rectángulo: manda el de afuera.
    for m in mejores.iter().filter(|m| !m.2) {
        let minimo = match envuelve(&m.1, &q, w.max(h)) {
            (0, _) => continue,
            // Tres lados en común y el otro cerca: una franja o un margen del mismo papel.
            (1, d) if d < 0.055 && m.3 < 0.4 => 0.78,
            _ => 0.90,
        };
        if m.0 > v * minimo {
            (v, q) = (v.max(m.0), m.1);
        }
    }
    if v < 0.3 {
        return None;
    }
    let q = afinar(foto, ordenar(q).map(|p| [(p[0] + 0.5) / w, (p[1] + 0.5) / h]));
    Some(Hoja { q: q.map(|p| [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)]), seguridad: ((v - 0.2) / 0.7).clamp(0.0, 1.0) })
}

pub fn forma_valida(q: &[[f32; 2]; 4]) -> bool {
    let mut largo = [0.0; 4];
    for i in 0..4 {
        let (a, b, c) = (q[(i + 3) % 4], q[i], q[(i + 1) % 4]);
        let (u, v) = ([a[0] - b[0], a[1] - b[1]], [c[0] - b[0], c[1] - b[1]]);
        let (lu, lv) = ((u[0] * u[0] + u[1] * u[1]).sqrt(), (v[0] * v[0] + v[1] * v[1]).sqrt());
        // Convexo y con ángulos entre 45 y 135 grados.
        if v[0] * u[1] - v[1] * u[0] <= 0.0 || ((u[0] * v[0] + u[1] * v[1]) / (lu * lv).max(1e-6)).abs() > 0.71 {
            return false;
        }
        largo[i] = lv;
    }
    let r = |a: f32, b: f32| a.min(b) / a.max(b).max(1e-6);
    r(largo[0], largo[2]) > 0.45 && r(largo[1], largo[3]) > 0.45 && r(largo[0] + largo[2], largo[1] + largo[3]) > 0.3
}

/// Ajusta cada lado al canto exacto en la foto a tamaño completo.
fn afinar(f: &Foto, q: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
    let (w, h) = (f.w as f32, f.h as f32);
    let p = q.map(|a| [a[0] * w, a[1] * h]);
    let alcance = (w.max(h) * 0.0065).max(4.0) as i32;
    let k = ((w.max(h) / 900.0).round() as i32).max(1);
    let luz = |x: f32, y: f32| -> Option<[f32; 3]> {
        if x < 0.0 || y < 0.0 || x >= w - 1.0 || y >= h - 1.0 {
            return None;
        }
        let i = (y as usize * f.w + x as usize) * 3;
        Some([f.px[i] as f32, f.px[i + 1] as f32, f.px[i + 2] as f32])
    };
    let mut rs = vec![];
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        let (tx, ty, nx, ny) = (dx / l, dy / l, -dy / l, dx / l);
        let base = Recta { nx, ny, r: nx * a[0] + ny * a[1], marco: false };
        // Perfil perpendicular en muchos puntos; en cada uno, el salto más fuerte.
        let mut pts: Vec<(f32, f32, f32)> = vec![];
        for s in 0..72 {
            let t = 0.03 + 0.94 * s as f32 / 71.0;
            let (cx, cy) = (a[0] + dx * t, a[1] + dy * t);
            let perfil: Vec<Option<[f32; 3]>> = (-alcance - 2 * k..=alcance + 2 * k)
                .map(|d| {
                    let mut m = [0.0; 3];
                    for u in -3..=3 {
                        let c = luz(cx + nx * d as f32 + tx * (u * k) as f32, cy + ny * d as f32 + ty * (u * k) as f32)?;
                        (0..3).for_each(|j| m[j] += c[j] / 7.0);
                    }
                    Some(m)
                })
                .collect();
            let mut mejor = (0.0f32, 0.0f32);
            for d in -alcance..=alcance {
                let c = (d + alcance + 2 * k) as usize;
                let lado = |de: i32| -> Option<[f32; 3]> {
                    let mut m = [0.0; 3];
                    for j in 1..=2 * k {
                        let v = perfil[(c as i32 + de * j) as usize]?;
                        (0..3).for_each(|z| m[z] += v[z] / (2 * k) as f32);
                    }
                    Some(m)
                };
                let (Some(u), Some(v)) = (lado(-1), lado(1)) else { continue };
                let salto = (0..3).map(|z| (v[z] - u[z]).abs()).sum::<f32>() * (1.0 - 0.45 * (d as f32 / alcance as f32).abs());
                if salto > mejor.0 {
                    mejor = (salto, d as f32);
                }
            }
            if mejor.0 > 9.0 {
                pts.push((t * l, mejor.1, mejor.0));
            }
        }
        rs.push(ajuste(&pts, l, (k as f32 * 1.6).max(1.5)).map_or(base, |(m, c)| {
            // d = m·t + c, en el sistema del lado.
            let e = (1.0 + m * m).sqrt();
            let (nnx, nny) = ((nx - m * tx) / e, (ny - m * ty) / e);
            let (x, y) = (a[0] + nx * c, a[1] + ny * c);
            Recta { nx: nnx, ny: nny, r: nnx * x + nny * y, marco: false }
        }));
    }
    let mut o = p;
    for i in 0..4 {
        if let Some(c) = rs[(i + 3) % 4].cruce(&rs[i]) {
            let d = ((c[0] - p[i][0]).powi(2) + (c[1] - p[i][1]).powi(2)).sqrt();
            if d < alcance as f32 * 2.5 {
                o[i] = c;
            }
        }
    }
    if !forma_valida(&o) {
        o = p;
    }
    o.map(|a| [a[0] / w, a[1] / h])
}

/// Recta que pasa cerca de la mayoría de los puntos, sin dejarse llevar por los que se desvían.
fn ajuste(p: &[(f32, f32, f32)], l: f32, tol: f32) -> Option<(f32, f32)> {
    if p.len() < 18 {
        return None;
    }
    let mut mejor = (0.0, 0.0, 0.0);
    for i in (0..p.len()).step_by(2) {
        for j in (i + 1..p.len()).step_by(3) {
            if p[j].0 - p[i].0 < l * 0.3 {
                continue;
            }
            let m = (p[j].1 - p[i].1) / (p[j].0 - p[i].0);
            let c = p[i].1 - m * p[i].0;
            if m.abs() > 0.06 {
                continue;
            }
            let v: f32 = p.iter().filter(|a| (a.1 - m * a.0 - c).abs() < tol).map(|a| a.2 / (a.2 + 25.0)).sum();
            if v > mejor.0 {
                mejor = (v, m, c);
            }
        }
    }
    let dentro: Vec<_> = p.iter().filter(|a| (a.1 - mejor.1 * a.0 - mejor.2).abs() < tol).collect();
    if dentro.len() < 18 {
        return None;
    }
    let n = dentro.len() as f32;
    let (sx, sy) = dentro.iter().fold((0.0, 0.0), |s, a| (s.0 + a.0, s.1 + a.1));
    let (mx, my) = (sx / n, sy / n);
    let (xy, xx) = dentro.iter().fold((0.0, 0.0), |s, a| (s.0 + (a.0 - mx) * (a.1 - my), s.1 + (a.0 - mx) * (a.0 - mx)));
    let m = xy / xx.max(1e-3);
    Some((m, my - m * mx))
}
