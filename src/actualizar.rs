//! Revisión de versiones nuevas en GitHub e instalación.
use serde::Deserialize;
use std::path::PathBuf;

/// LEXLEO_VERSION solo se usa al compilar la prueba de actualización.
pub const VERSION: &str = match option_env!("LEXLEO_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
const FUENTE: &str = "https://api.github.com/repos/ultramilcar/lexleo/releases/latest";
const INSTALADOR: &str = "LexLeo-Instalador.exe";

#[derive(Deserialize)]
struct Publicacion {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    assets: Vec<Archivo>,
}
#[derive(Deserialize)]
struct Archivo {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nueva {
    pub version: String,
    pub notas: String,
    url: String,
    sha256: String,
}

fn numeros(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect()
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .timeout_global(Some(std::time::Duration::from_secs(600)))
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .user_agent(format!("LexLeo/{VERSION}"))
        .build()
        .into()
}

/// `Ok(None)`: ya está al día.
pub fn revisar() -> Result<Option<Nueva>, String> {
    revisar_desde(VERSION)
}
fn revisar_desde(actual: &str) -> Result<Option<Nueva>, String> {
    let r = agente().get(FUENTE).header("Accept", "application/vnd.github+json").call();
    let mut r = match r {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(_) => return Err("No se pudo consultar GitHub. Revisa tu conexión a internet.".into()),
    };
    let p: Publicacion = r.body_mut().read_json().map_err(|_| "GitHub respondió algo inesperado.".to_string())?;
    if numeros(&p.tag_name) <= numeros(actual) {
        return Ok(None);
    }
    let a = p.assets.into_iter().find(|a| a.name == INSTALADOR).ok_or("La versión nueva aún no tiene instalador.")?;
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or("La versión nueva no trae su comprobación de integridad.")?.to_lowercase();
    Ok(Some(Nueva { version: p.tag_name.trim_start_matches('v').into(), notas: p.body.unwrap_or_default(), url: a.browser_download_url, sha256 }))
}

/// Descarga el instalador y confirma que llegó íntegro.
pub fn descargar(n: &Nueva) -> Result<PathBuf, String> {
    use sha2::Digest;
    let mal = |_| "La descarga se interrumpió. Intenta de nuevo.".to_string();
    let mut r = agente().get(&n.url).call().map_err(mal)?;
    let b = r.body_mut().with_config().limit(200 << 20).read_to_vec().map_err(mal)?;
    let h: String = sha2::Sha256::digest(&b).iter().map(|b| format!("{b:02x}")).collect();
    if h != n.sha256 {
        return Err("El instalador descargado no coincide con el publicado. No se instaló.".into());
    }
    let ruta = std::env::temp_dir().join(format!("LexLeo-{}-Instalador.exe", n.version));
    std::fs::write(&ruta, b).map_err(|e| e.to_string())?;
    Ok(ruta)
}

/// Lanza el instalador en silencio; este cierra LexLeo, lo reemplaza y lo vuelve a abrir.
pub fn instalar(ruta: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(ruta).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/ACTUALIZA=1"]).spawn().map(|_| ()).map_err(|e| format!("No se pudo iniciar el instalador: {e}"))
}

#[cfg(test)]
mod pruebas {
    /// Con LEXLEO_RED=1 consulta GitHub de verdad y descarga el instalador publicado.
    #[test]
    fn version_publicada() {
        if std::env::var_os("LEXLEO_RED").is_none() {
            return;
        }
        let n = super::revisar_desde("0.0.1").unwrap().expect("hay una versión publicada");
        let r = super::descargar(&n).unwrap();
        println!("publicada {} en {} ({} bytes)", n.version, r.display(), std::fs::metadata(&r).unwrap().len());
        let malo = super::Nueva { sha256: "00".into(), ..n };
        assert!(super::descargar(&malo).is_err());
    }
    #[test]
    fn orden_de_versiones() {
        assert!(super::numeros("v1.10.0") > super::numeros("1.9.3"));
        assert!(super::numeros("1.0.0") <= super::numeros("1.0.0"));
    }
}
