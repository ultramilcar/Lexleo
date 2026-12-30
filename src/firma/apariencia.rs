//! Aspecto visible de la firma: plantillas con elementos que se mueven, agrandan u ocultan.
use crate::escritura::{Cambios, flujo, rect_obj};
use crate::geom::R;
use crate::trazos::{self, Peso};
use lopdf::{Dictionary, Object, ObjectId, dictionary};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Clase {
    Rubrica,
    Sello,
    Texto,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Alineado {
    Izquierda,
    Centro,
    Derecha,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Elemento {
    pub clase: Clase,
    pub titulo: String,
    pub visible: bool,
    /// Caja en fracciones del recuadro, con `y` hacia abajo.
    pub caja: R,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub fuerte: bool,
    pub alineado: Alineado,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plantilla {
    pub nombre: String,
    /// Tamaño inicial en puntos.
    pub ancho: f32,
    pub alto: f32,
    pub rubrica: Option<String>,
    pub sello: Option<String>,
    pub borde: bool,
    pub elementos: Vec<Elemento>,
}

impl Default for Plantilla {
    fn default() -> Self {
        let img = |clase, titulo: &str, visible, caja| Elemento { clase, titulo: titulo.into(), visible, caja, texto: String::new(), fuerte: false, alineado: Alineado::Centro };
        let t = |titulo: &str, texto: &str, fuerte, y0, y1| Elemento {
            clase: Clase::Texto,
            titulo: titulo.into(),
            visible: true,
            caja: R { x0: 0.43, y0, x1: 0.98, y1 },
            texto: texto.into(),
            fuerte,
            alineado: Alineado::Izquierda,
        };
        Plantilla {
            nombre: "Principal".into(),
            ancho: 230.0,
            alto: 78.0,
            rubrica: None,
            sello: None,
            borde: false,
            elementos: vec![
                img(Clase::Rubrica, "Rúbrica", true, R { x0: 0.02, y0: 0.06, x1: 0.40, y1: 0.94 }),
                img(Clase::Sello, "Sello", true, R { x0: 0.02, y0: 0.55, x1: 0.40, y1: 0.96 }),
                t("Leyenda", "Firmado electrónicamente por", false, 0.10, 0.24),
                t("Nombre", "{nombre}", true, 0.25, 0.60),
                t("Calidad", "{calidad}", false, 0.62, 0.76),
                t("Fecha y hora", "{fecha} {hora}", false, 0.77, 0.90),
            ],
        }
    }
}

/// Datos que sustituyen a los campos entre llaves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Datos {
    pub nombre: String,
    pub calidad: String,
    pub cuando: chrono::DateTime<chrono::Local>,
}
/// Escribe “ABOGADO” como “Abogado”.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|p| p.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
}
impl Datos {
    pub fn aplicar(&self, t: &str) -> String {
        t.replace("{nombre}", &self.nombre)
            .replace("{calidad}", &capital(&self.calidad))
            .replace("{fecha}", &self.cuando.format("%d/%m/%Y").to_string())
            .replace("{hora}", &self.cuando.format("%H:%M").to_string())
    }
}

/// Imagen preparada para incrustarse: color y transparencia ya comprimidos.
#[derive(Clone)]
pub struct Imagen {
    pub w: u32,
    pub h: u32,
    rgb: Vec<u8>,
    alfa: Vec<u8>,
}
impl Imagen {
    pub fn abrir(ruta: &std::path::Path) -> Result<Self, String> {
        let img = image::open(ruta).map_err(|e| e.to_string())?;
        let img = if img.width().max(img.height()) > 900 { img.resize(900, 900, image::imageops::FilterType::Lanczos3) } else { img };
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        let (rgb, alfa): (Vec<[u8; 3]>, Vec<u8>) = img.pixels().map(|p| ([p[0], p[1], p[2]], p[3])).unzip();
        Ok(Imagen { w, h, rgb: crate::escritura::comprimir(rgb.as_flattened()), alfa: crate::escritura::comprimir(&alfa) })
    }
}

/// Prepara una imagen elegida por el usuario: recorta los márgenes vacíos y vuelve transparente el fondo blanco.
pub fn importar(origen: &std::path::Path, destino: &std::path::Path, quitar_fondo: bool) -> Result<(), String> {
    let img = image::open(origen).map_err(|_| "No se pudo leer esa imagen. Usa PNG o JPG.".to_string())?;
    let img = if img.width().max(img.height()) > 1600 { img.resize(1600, 1600, image::imageops::FilterType::Lanczos3) } else { img };
    let mut img = img.to_rgba8();
    if quitar_fondo {
        for p in img.pixels_mut() {
            // La tinta conserva su color y el papel se desvanece según su claridad.
            let claro = p[0].min(p[1]).min(p[2]) as f32;
            let a = ((245.0 - claro) / 60.0).clamp(0.0, 1.0);
            if a < 1.0 && a > 0.0 {
                for k in 0..3 {
                    p[k] = ((p[k] as f32 - 255.0 * (1.0 - a)) / a).clamp(0.0, 255.0) as u8;
                }
            }
            p[3] = (p[3] as f32 * a) as u8;
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 12 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x0 > x1 {
        return Err("La imagen quedó vacía al quitar el fondo. Prueba sin esa opción.".into());
    }
    let img = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    img.save_with_format(destino, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// Crea el objeto visual de la firma. Devuelve el diccionario del formulario y su contenido.
pub fn formulario(c: &mut Cambios, p: &Plantilla, datos: &Datos, w: f32, h: f32, imagenes: &dyn Fn(&str) -> Option<Imagen>) -> (Dictionary, Vec<u8>) {
    let mut s = String::new();
    let mut xo = Dictionary::new();
    if p.borde {
        let _ = write!(s, "q 0.290 0.361 0.416 RG 0.7 w 0.5 0.5 {:.2} {:.2} re S Q\n", w - 1.0, h - 1.0);
    }
    for (i, e) in p.elementos.iter().enumerate().filter(|(_, e)| e.visible) {
        let (bx, by, bw, bh) = (e.caja.x0 * w, (1.0 - e.caja.y1) * h, e.caja.w() * w, e.caja.h() * h);
        match e.clase {
            Clase::Texto => {
                let peso = if e.fuerte { Peso::Fuerte } else { Peso::Normal };
                let t = datos.aplicar(&e.texto);
                if t.trim().is_empty() {
                    continue;
                }
                let (tam, r) = trazos::ajustar(&t, bw, bh, peso);
                let sobra = (bh - r.len() as f32 * tam * trazos::INTERLINEA) / 2.0;
                s.push_str("0.067 0.129 0.176 rg ");
                for (k, l) in r.iter().enumerate() {
                    let a = trazos::ancho(l, tam, peso);
                    let x = bx + match e.alineado { Alineado::Izquierda => 0.0, Alineado::Centro => (bw - a) / 2.0, Alineado::Derecha => bw - a };
                    let y = by + bh - sobra - tam * (0.98 + k as f32 * trazos::INTERLINEA);
                    trazos::escribir(&mut s, l, tam, x, y, peso);
                }
            }
            Clase::Rubrica | Clase::Sello => {
                let ruta = if e.clase == Clase::Rubrica { &p.rubrica } else { &p.sello };
                let Some(im) = ruta.as_deref().and_then(imagenes) else { continue };
                let k = (bw / im.w as f32).min(bh / im.h as f32);
                let (iw, ih) = (im.w as f32 * k, im.h as f32 * k);
                let comun = |cs: &str| dictionary! {"Type" => "XObject", "Subtype" => "Image", "Width" => im.w as i64, "Height" => im.h as i64, "ColorSpace" => cs, "BitsPerComponent" => 8, "Filter" => "FlateDecode"};
                let mascara = c.agregar(lopdf::Stream::new(comun("DeviceGray"), im.alfa.clone()));
                let mut d = comun("DeviceRGB");
                d.set("SMask", mascara);
                let id = c.agregar(lopdf::Stream::new(d, im.rgb.clone()));
                xo.set(format!("I{i}"), id);
                let _ = write!(s, "q {iw:.2} 0 0 {ih:.2} {:.2} {:.2} cm /I{i} Do Q\n", bx + (bw - iw) / 2.0, by + (bh - ih) / 2.0);
            }
        }
    }
    let mut rec = Dictionary::new();
    if !xo.is_empty() {
        rec.set("XObject", xo);
    }
    let f = dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => rect_obj(R { x0: 0.0, y0: 0.0, x1: w, y1: h }), "Resources" => rec};
    (f, s.into_bytes())
}

/// PDF de una sola página con la firma, para mostrarla exactamente como quedará.
pub fn muestra(p: &Plantilla, datos: &Datos, w: f32, h: f32, imagenes: &dyn Fn(&str) -> Option<Imagen>) -> Vec<u8> {
    let vacio = lopdf::Document::with_version("1.7");
    let mut c = Cambios::nuevo(&vacio);
    let (f, s) = formulario(&mut c, p, datos, w, h, imagenes);
    let rec = f.get(b"Resources").cloned().unwrap_or(Object::Null);
    let cont = c.agregar(flujo(Dictionary::new(), &s));
    let pags: ObjectId = (9000, 0);
    let pag = c.agregar(dictionary! {"Type" => "Page", "Parent" => pags, "MediaBox" => rect_obj(R { x0: 0.0, y0: 0.0, x1: w, y1: h }), "Resources" => rec, "Contents" => cont});
    c.poner(pags, dictionary! {"Type" => "Pages", "Count" => 1, "Kids" => vec![pag.into()]});
    let raiz = c.agregar(dictionary! {"Type" => "Catalog", "Pages" => pags});
    let mut v = b"%PDF-1.7\n".to_vec();
    c.volcar(&mut v, raiz);
    v
}
