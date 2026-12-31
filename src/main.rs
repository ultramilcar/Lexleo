#![cfg_attr(windows, windows_subsystem = "windows")]
mod actualizar;
mod ajustes;
mod app;
mod documento;
mod editor;
mod firma;
mod lector;
mod motor;
mod panel;
#[cfg(windows)]
mod previa;
mod sistema;
mod tema;
#[cfg(test)]
mod pruebas;

use nucleo::{escritura, geom, pdfium, texto, trazos};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if args.first().is_some_and(|a| a == "--previa") {
        return previa::vigilar();
    }
    #[cfg(windows)]
    if args.first().is_some_and(|a| a == "--detener-previa") {
        return sistema::detener_previa();
    }
    // Lo llama el instalador: respeta si el usuario apagó la previsualización.
    #[cfg(windows)]
    if args.first().is_some_and(|a| a == "--configurar") {
        return sistema::configurar_previa(ajustes::Ajustes::cargar().previa);
    }
    let rutas: Vec<PathBuf> = args.iter().filter(|a| !a.starts_with("--")).map(PathBuf::from).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
    if sistema::enviar_a_existente(&rutas) {
        return;
    }
    if let Err(e) = app::ejecutar(rutas) {
        app::aviso_fatal(&e.to_string());
    }
}
