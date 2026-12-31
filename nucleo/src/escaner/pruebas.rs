use super::*;

#[test]
fn giros_y_pagina_en_disco() {
    let mut f = Foto::nueva(3, 2);
    f.px.iter_mut().enumerate().for_each(|(i, p)| *p = i as u8);
    let g = f.clone().girar(1);
    assert_eq!((g.w, g.h, g.px[3]), (2, 3, 0));
    assert_eq!(f.clone().girar(1).girar(3).px, f.px);
    let (p, _) = procesar(&Foto::nueva(300, 400), &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Filtro::Negro, 0, Tamano::Carta, 200);
    assert_eq!(Pagina::de_bytes(&p.a_bytes()), Some(p));
}

fn foto(n: &str) -> Foto {
    let i = image::open(format!("{}/../pruebas/fotos/{n}.jpg", env!("CARGO_MANIFEST_DIR"))).unwrap().to_rgb8();
    Foto { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() }
}

/// Fotos ficticias con las esquinas conocidas: error máximo, 0.4 % del alto.
#[test]
fn encuentra_la_hoja() {
    for (n, q) in [
        ("noche", [[0.12, 0.09], [0.9, 0.12], [0.95, 0.9], [0.05, 0.87]]),
        ("blanca", [[0.09, 0.08], [0.9, 0.1], [0.93, 0.91], [0.07, 0.9]]),
        ("lateral", [[0.233, 0.3415], [0.6803, 0.1875], [0.911, 0.744], [0.3117, 0.8262]]),
        ("formulario", [[0.2558, 0.2046], [0.8025, 0.2771], [0.784, 0.8436], [0.0981, 0.7962]]),
        ("tarjeta", [[0.1599999964237213, 0.36000001430511475], [0.8500000238418579, 0.3400000035762787], [0.8700000047683716, 0.6399999856948853], [0.14000000059604645, 0.6600000262260437]]),
        ("cortada", [[0.2488, 0.1832], [0.9619, 0.1851], [0.9925, 0.9361], [0.1777, 0.9003]]),
    ] {
        let d = detectar(&foto(n), 560).unwrap_or_else(|| panic!("{n}: no se halló la hoja"));
        let e = (0..4).flat_map(|i| (0..2).map(move |k| (i, k))).map(|(i, k)| (d.q[i][k] - q[i][k] as f32).abs()).fold(0.0, f32::max);
        assert!(e < 0.004, "{n}: error {e} {:?}", d.q);
        assert!(d.seguridad > 0.6, "{n}: {}", d.seguridad);
    }
}

#[test]
fn no_inventa_hojas() {
    for n in ["mesa-madera", "mesa-gris", "solo-texto"] {
        if let Some(d) = detectar(&foto(n), 400) {
            assert!(d.seguridad < 0.6, "{n}: {d:?}");
        }
    }
}

#[test]
fn papel_blanco_y_archivo_liviano() {
    let f = foto("noche");
    let q = detectar(&f, 560).unwrap().q;
    let (p, v) = procesar(&f, &q, Filtro::Documento, 0, Tamano::Auto, 200);
    assert_eq!((p.ancho, p.alto), (612.0, 792.0));
    let blancos = v.px.chunks_exact(3).filter(|p| p.iter().all(|&c| c > 245)).count();
    assert!(blancos * 100 / (v.w * v.h) > 85, "solo {} % de papel blanco", blancos * 100 / (v.w * v.h));
    assert!(p.peso() < 200_000, "{}", p.peso());
    let (n, _) = procesar(&f, &q, Filtro::Negro, 0, Tamano::Auto, 200);
    assert!(n.peso() < 60_000, "{}", n.peso());
    let pdf = escribir_pdf(&[p, n], Hojas::Una, "Prueba ñ");
    let d = lopdf::Document::load_mem(&pdf).unwrap();
    assert_eq!(d.get_pages().len(), 2);
}
