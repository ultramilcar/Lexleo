//! Preferencias guardadas en la computadora del usuario. Nada de esto sale del equipo.
use crate::firma::apariencia::Plantilla;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub claro: bool,
    pub zoom: f32,
    pub previa: bool,
    pub espera_ms: u32,
    pub certificado: Option<String>,
    pub plantillas: Vec<Plantilla>,
    pub plantilla: usize,
    pub recientes: Vec<PathBuf>,
    pub ventana: Option<[f32; 2]>,
    pub buscar_versiones: bool,
    pub color: usize,
    /// Documentos que se vuelven a abrir después de actualizar.
    pub reabrir: Vec<PathBuf>,
}
impl Default for Ajustes {
    fn default() -> Self {
        Ajustes {
            claro: false,
            zoom: 1.0,
            previa: true,
            espera_ms: 1000,
            certificado: None,
            plantillas: vec![Plantilla::default()],
            plantilla: 0,
            recientes: vec![],
            ventana: None,
            buscar_versiones: true,
            color: 0,
            reabrir: vec![],
        }
    }
}

pub fn carpeta() -> PathBuf {
    #[cfg(not(windows))]
    if let Some(d) = std::env::var_os("LEXLEO_DATOS") {
        return d.into();
    }
    let base = std::env::var_os(if cfg!(windows) { "APPDATA" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    base.join(if cfg!(windows) { "LexLeo" } else { ".config/lexleo" })
}
pub fn carpeta_firmas() -> PathBuf {
    carpeta().join("firmas")
}

impl Ajustes {
    pub fn cargar() -> Self {
        let ruta = carpeta().join("ajustes.json");
        let Ok(b) = std::fs::read(&ruta) else { return Self::default() };
        let mut a: Ajustes = serde_json::from_slice(&b).unwrap_or_else(|_| {
            // Conserva el archivo ilegible por si contiene plantillas recuperables.
            let _ = std::fs::rename(&ruta, ruta.with_extension("json.anterior"));
            Self::default()
        });
        if a.plantillas.is_empty() {
            a.plantillas.push(Plantilla::default());
        }
        a.plantilla = a.plantilla.min(a.plantillas.len() - 1);
        a.zoom = a.zoom.clamp(0.5, 3.0);
        a.espera_ms = a.espera_ms.clamp(200, 5000);
        a
    }
    pub fn guardar(&self) {
        let _ = std::fs::create_dir_all(carpeta());
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = escribir_seguro(&carpeta().join("ajustes.json"), &b);
        }
    }
    pub fn reciente(&mut self, p: &Path) {
        self.recientes.retain(|r| r != p);
        self.recientes.insert(0, p.to_path_buf());
        self.recientes.truncate(8);
    }
}

/// Escribe en un archivo temporal contiguo y luego lo pone en su lugar, para no dejar nunca un archivo a medias.
pub fn escribir_seguro(ruta: &Path, datos: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let nombre = ruta.file_name().unwrap_or_default().to_string_lossy();
    let tmp = ruta.with_file_name(format!("~{nombre}.{}.tmp", std::process::id()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(datos)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, ruta)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
