//! Pruebas de punta a punta con documentos ficticios (carpeta indicada en LEXLEO_PRUEBAS).
use crate::escritura::*;
use crate::firma::{almacen, apariencia::*, crear::*, verificar::revisar};
use crate::geom::R;
use crate::motor;
use crate::pdfium::Pdfium;
use std::path::PathBuf;

fn marcas(pf: &Pdfium, datos: &[u8]) -> Vec<Marca> {
    let d = pf.abrir(datos, None).unwrap();
    let mut v = vec![];
    for pag in 0..unsafe { (pf.FPDF_GetPageCount)(d.h) } as usize {
        let t = pf.tamano(&d, pag);
        let pg = unsafe { (pf.FPDF_LoadPage)(d.h, pag as i32) };
        let af = motor::afin(pf, pg, t.0, t.1);
        let inv = af.inversa();
        let cajas = motor::buscar(&motor::caracteres(pf, pg), "documento ficticio de prueba");
        assert!(!cajas.is_empty(), "página {pag}");
        let vis = |x0, y0, x1, y1| inv.r(R { x0, y0, x1, y1 });
        let m = |tipo, color| Marca { id: 0, pag, color, grosor: 1.8, giro: af.giro(), tipo };
        v.push(m(Tipo::Resaltado(cajas[0].clone()), [255, 224, 102]));
        v.push(m(Tipo::Subrayado(cajas[0].clone()), [214, 64, 60]));
        v.push(m(Tipo::Marco(vis(60.0, 200.0, 220.0, 260.0)), [214, 64, 60]));
        v.push(m(Tipo::Flecha(inv.p([240.0, 300.0]), inv.p([320.0, 230.0])), [17, 33, 45]));
        v.push(m(Tipo::Trazo((0..40).map(|i| inv.p([60.0 + i as f32 * 3.0, 320.0 + (i as f32 / 4.0).sin() * 9.0])).collect()), [17, 33, 45]));
        v.push(m(Tipo::Texto(vis(200.0, 350.0, 330.0, 384.0), "Nota añadida\nsegundo renglón".into(), 12.0), [214, 64, 60]));
        unsafe { (pf.FPDF_ClosePage)(pg) };
    }
    pf.cerrar(d);
    v
}

#[test]
fn marcar_firmar_y_comprobar() {
    let Some(dir) = std::env::var_os("LEXLEO_PRUEBAS").map(PathBuf::from) else { return };
    let sal = dir.join("sal");
    std::fs::create_dir_all(&sal).unwrap();
    let pf = Pdfium::cargar_de(std::path::Path::new(&std::env::var_os("LEXLEO_PDFIUM").unwrap())).unwrap();
    importar(&dir.join("rubrica.png"), &sal.join("r.png"), true).unwrap();
    // En Windows hay un certificado por cada tipo de proveedor de claves.
    let certs: Vec<_> = almacen::listar().into_iter().filter(|c| c.cert.nombre.contains("EJEMPLO")).collect();
    println!("certificados: {}", certs.len());
    assert!(certs.len() >= if cfg!(windows) { 2 } else { 1 });
    for c in certs {
    let f = almacen::firmante(&c, 0);
    let mut pl = Plantilla { rubrica: Some("r.png".into()), ..Default::default() };
    pl.elementos[1].visible = false;
    let campos = Datos { nombre: c.cert.nombre.clone(), calidad: c.cert.titulo.clone(), cuando: chrono::Local::now() };
    let im = |n: &str| Imagen::abrir(&sal.join(n)).ok();
    std::fs::write(sal.join("muestra.pdf"), muestra(&pl, &campos, 230.0, 78.0, &im)).unwrap();
    for n in ["Escrito de prueba", "objstm", "girado", "roto"] {
        let datos = std::fs::read(dir.join(format!("{n}.pdf"))).unwrap();
        let ms = marcas(&pf, &datos);
        let m = aplicar(&datos, &ms, &[]).unwrap();
        if n != "roto" {
            assert!(m.starts_with(&datos), "{n}: el original no debe cambiar");
        }
        let doc = lopdf::Document::load_mem(&m).unwrap();
        let ex = existentes(&doc);
        assert_eq!(ex.len(), ms.len());
        // Quitar todas y comprobar que desaparecen.
        let q = aplicar(&m, &[], &ex.iter().map(|e| (e.pag, e.id)).collect::<Vec<_>>()).unwrap();
        assert!(existentes(&lopdf::Document::load_mem(&q).unwrap()).is_empty());
        // Dos firmas sucesivas, en páginas distintas.
        let d = pf.abrir(&m, None).unwrap();
        // El documento abierto sigue leyendo `m`: debe vivir hasta cerrarlo.
        let mut v = m.clone();
        for pag in 0..3usize {
            let t = pf.tamano(&d, pag);
            let pg = unsafe { (pf.FPDF_LoadPage)(d.h, pag as i32) };
            let af = motor::afin(&pf, pg, t.0, t.1);
            let caja = af.inversa().r(R { x0: 150.0, y0: 480.0, x1: 380.0, y1: 558.0 });
            unsafe { (pf.FPDF_ClosePage)(pg) };
            v = firmar(&v, &Lugar { pag, caja, giro: af.giro() }, &pl, &campos, &im, &*f).unwrap();
            let r = revisar(&v);
            assert_eq!(r.len(), pag + 1);
            assert!(r.iter().all(|x| x.integra == Some(true) && x.vigente == Some(true)), "{r:?}");
            assert!(r.last().unwrap().cubre_todo && r.last().unwrap().pag == Some(pag));
            assert!(pag == 0 || !r[0].cubre_todo);
        }
        pf.cerrar(d);
        // Un solo byte distinto dentro de lo firmado debe detectarse.
        let mut z = v.clone();
        let i = z.windows(6).position(|w| w == b"endobj").unwrap();
        z[i - 3] ^= 1;
        assert!(revisar(&z).iter().all(|x| x.integra == Some(false)));
        // La firma debe verse en la página.
        let d = pf.abrir(&v, None).unwrap();
        let pg = unsafe { (pf.FPDF_LoadPage)(d.h, 0) };
        let (w, h) = pf.tamano(&d, 0);
        let (w, h) = (w as i32, h as i32);
        let px = pf.dibujar(&d, pg, w, h, [0, 0, w, h], crate::pdfium::CON_ANOTACIONES | crate::pdfium::RGBA, true);
        let azules = px.chunks_exact(4).filter(|p| p[2] as i32 - p[0] as i32 > 60).count();
        assert!(azules > 60, "{n}: la rúbrica no se ve ({azules})");
        image::save_buffer(sal.join(format!("{n}.png")), &px, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
        unsafe { (pf.FPDF_ClosePage)(pg) };
        pf.cerrar(d);
        std::fs::write(sal.join(format!("{n}.pdf")), v).unwrap();
    }
    }
    assert_eq!(aplicar(&std::fs::read(dir.join("protegido.pdf")).unwrap(), &marcas(&pf, &std::fs::read(dir.join("Escrito de prueba.pdf")).unwrap()), &[]), Err(Fallo::Protegido));
    // Firma real hecha con Adobe y un certificado del BCR, si está a mano (nunca se publica).
    if let Some(p) = std::env::var_os("LEXLEO_FIRMA_REAL") {
        for x in revisar(&std::fs::read(p).unwrap()) {
            println!("real: íntegra={:?} bcr={} vigente={:?} todo={} sello={} {} {:?} pag={:?}", x.integra, x.del_bcr, x.vigente, x.cubre_todo, x.con_sello_de_tiempo, x.titulo, x.cuando, x.pag);
        }
    }
}

/// Imprime a través de la impresora virtual de Windows y comprueba el resultado.
#[cfg(windows)]
#[test]
fn imprimir() {
    let Some(dir) = std::env::var_os("LEXLEO_PRUEBAS").map(PathBuf::from) else { return };
    let sal = dir.join("sal");
    std::fs::create_dir_all(&sal).unwrap();
    let pf = Pdfium::cargar_de(std::path::Path::new(&std::env::var_os("LEXLEO_PDFIUM").unwrap())).unwrap();
    for n in ["Escrito de prueba", "girado"] {
        let datos = std::fs::read(dir.join(format!("{n}.pdf"))).unwrap();
        let d = pf.abrir(&datos, None).unwrap();
        let t: Vec<_> = (0..4).map(|i| pf.tamano(&d, i)).collect();
        let r = sal.join(format!("impreso {n}.pdf"));
        let _ = std::fs::remove_file(&r);
        let Some(j) = crate::sistema::impresora_por_nombre("Microsoft Print to PDF", 4, r.clone()) else { return println!("sin impresora virtual") };
        j.ejecutar(&pf, &d, &t).unwrap();
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Ok(b) = std::fs::read(&r)
                && let Ok(x) = pf.abrir(&b, None)
            {
                println!("{n}: {} páginas impresas", unsafe { (pf.FPDF_GetPageCount)(x.h) });
                assert_eq!(unsafe { (pf.FPDF_GetPageCount)(x.h) }, 4);
                break;
            }
        }
        assert!(r.exists());
    }
}
