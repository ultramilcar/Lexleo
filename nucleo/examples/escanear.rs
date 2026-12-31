//! Prueba del escáner con fotos sueltas: escanear <carpeta de salida> <foto>...
use nucleo::escaner::*;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for r in &a[1..] {
        let n = std::path::Path::new(r).file_stem().unwrap().to_string_lossy().to_string();
        let i = image::open(r).unwrap().to_rgb8();
        let f = Foto { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() };
        let vivo = f.reducir(640);
        let t = Instant::now();
        let v = detectar(&vivo, 320);
        let tv = t.elapsed().as_millis();
        let t = Instant::now();
        let d = detectar(&f, 560);
        let td = t.elapsed().as_millis();
        println!("{{\"n\":\"{n}\",\"ms\":[{tv},{td}],\"vivo\":{},\"q\":{}}}", json(v), json(d));
        let q = d.map_or([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], |d| d.q);
        let mut ps = vec![];
        for (k, fi) in [("doc", Filtro::Documento), ("gris", Filtro::Grises), ("negro", Filtro::Negro), ("foto", Filtro::Foto)] {
            let t = Instant::now();
            let (p, v) = procesar(&f, &q, fi, 0, Tamano::Auto, 200);
            eprintln!("  {n} {k}: {}x{} {:.0}x{:.0} pt, {} KB, {} ms", p.w, p.h, p.ancho, p.alto, p.peso() / 1024, t.elapsed().as_millis());
            image::RgbImage::from_raw(v.w as u32, v.h as u32, v.px).unwrap().save(format!("{}/{n}-{k}.png", a[0])).unwrap();
            ps.push(p);
        }
        std::fs::write(format!("{}/{n}.pdf", a[0]), escribir_pdf(&ps, Hojas::JuntarTarjetas, &n)).unwrap();
    }
}
fn json(h: Option<Hoja>) -> String {
    h.map_or("null".into(), |h| format!("{{\"q\":{:?},\"s\":{:.2}}}", h.q, h.seguridad))
}
