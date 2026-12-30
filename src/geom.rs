//! Geometría: transformación entre el espacio de la página PDF y la página tal como se ve.
use serde::{Deserialize, Serialize};

/// Rectángulo simple. En espacio PDF `y0 < y1` hacia arriba; en espacio visual, hacia abajo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct R {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}
impl R {
    pub fn nuevo(a: [f32; 2], b: [f32; 2]) -> Self {
        R { x0: a[0].min(b[0]), y0: a[1].min(b[1]), x1: a[0].max(b[0]), y1: a[1].max(b[1]) }
    }
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn unir(&self, o: &R) -> R {
        R { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn crecer(&self, d: f32) -> R {
        R { x0: self.x0 - d, y0: self.y0 - d, x1: self.x1 + d, y1: self.y1 + d }
    }
    pub fn contiene(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x0 && p[0] <= self.x1 && p[1] >= self.y0 && p[1] <= self.y1
    }
}

/// Transformación afín `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afin {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}
impl Afin {
    pub fn p(&self, p: [f32; 2]) -> [f32; 2] {
        [self.a * p[0] + self.c * p[1] + self.e, self.b * p[0] + self.d * p[1] + self.f]
    }
    pub fn r(&self, r: R) -> R {
        R::nuevo(self.p([r.x0, r.y0]), self.p([r.x1, r.y1]))
    }
    pub fn inversa(&self) -> Afin {
        let det = self.a * self.d - self.b * self.c;
        let det = if det.abs() < 1e-9 { 1.0 } else { det };
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Afin { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) }
    }
    /// Giro de la página (0, 90, 180 o 270) deducido de la transformación.
    pub fn giro(&self) -> i32 {
        if self.a.abs() > self.b.abs() {
            if self.a > 0.0 { 0 } else { 180 }
        } else if self.b > 0.0 {
            90
        } else {
            270
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let m = Afin { a: 0.0, b: 1.0, c: 1.0, d: 0.0, e: 5.0, f: -3.0 };
        let q = m.inversa().p(m.p([12.0, 40.0]));
        assert!((q[0] - 12.0).abs() < 1e-4 && (q[1] - 40.0).abs() < 1e-4);
        assert_eq!(m.giro(), 90);
    }
}
