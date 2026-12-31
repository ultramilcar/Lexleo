//! Escáner de documentos: localizar la hoja, enderezarla, limpiarla y escribir un PDF ligero.
//! Todo ocurre en el propio aparato y sin servicios externos.
mod hoja;
mod limpieza;
mod salida;

pub use hoja::{Hoja, detectar};
pub use limpieza::{Filtro, Tamano, procesar};
pub use salida::{Hojas, Pagina, escribir_pdf, vista};

/// Imagen en color de 8 bits por canal, sin transparencia.
#[derive(Clone)]
pub struct Foto {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Foto {
    pub fn nueva(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0; w * h * 3] }
    }
    pub fn de_rgba(datos: &[u8], w: usize, h: usize, paso: usize) -> Option<Self> {
        if w == 0 || h == 0 || paso < w * 4 || datos.len() < paso * (h - 1) + w * 4 {
            return None;
        }
        let mut px = Vec::with_capacity(w * h * 3);
        for f in datos.chunks(paso).take(h) {
            for p in f[..w * 4].chunks_exact(4) {
                px.extend_from_slice(&p[..3]);
            }
        }
        Some(Self { w, h, px })
    }
    pub fn rgba(&self) -> Vec<u8> {
        self.px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()
    }
    /// Reducción por promedio hasta que el lado largo mida como mucho `lado`.
    pub fn reducir(&self, lado: usize) -> Foto {
        let e = (self.w.max(self.h) as f32 / lado as f32).max(1.0);
        let (w, h) = (((self.w as f32 / e).round() as usize).max(1), ((self.h as f32 / e).round() as usize).max(1));
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let mut o = Foto::nueva(w, h);
        use rayon::prelude::*;
        o.px.par_chunks_mut(w * 3).enumerate().for_each(|(y, fila)| {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h).div_ceil(h).min(self.h));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w).div_ceil(w).min(self.w));
                let mut s = [0u32; 3];
                for yy in y0..y1 {
                    for p in self.px[(yy * self.w + x0) * 3..(yy * self.w + x1) * 3].chunks_exact(3) {
                        s[0] += p[0] as u32;
                        s[1] += p[1] as u32;
                        s[2] += p[2] as u32;
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                for c in 0..3 {
                    fila[x * 3 + c] = ((s[c] + n / 2) / n) as u8;
                }
            }
        });
        o
    }
    /// Giro de un cuarto de vuelta a la derecha, `n` veces.
    pub fn girar(self, n: u8) -> Foto {
        let (w, h) = (self.w, self.h);
        let mut o = match n % 4 {
            0 => return self,
            2 => Foto::nueva(w, h),
            _ => Foto::nueva(h, w),
        };
        let ow = o.w;
        for y in 0..h {
            for x in 0..w {
                let (nx, ny) = match n % 4 {
                    1 => (h - 1 - y, x),
                    2 => (w - 1 - x, h - 1 - y),
                    _ => (y, w - 1 - x),
                };
                let (a, b) = ((y * w + x) * 3, (ny * ow + nx) * 3);
                o.px[b..b + 3].copy_from_slice(&self.px[a..a + 3]);
            }
        }
        o
    }
}

#[cfg(test)]
mod pruebas;
