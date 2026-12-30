//! Certificados disponibles para firmar. En Windows salen del almacén personal, donde UKC publica el del BCR.
use super::asn1::Certificado;
use super::crear::{ErrorFirma, Firmante};

#[derive(Clone, Debug)]
pub struct Disponible {
    pub cert: Certificado,
    pub huella: String,
    pub bcr: bool,
}
impl Disponible {
    fn nuevo(cert: Certificado) -> Self {
        Disponible { huella: cert.huella(), bcr: cert.es_bcr(), cert }
    }
    pub fn vigente(&self) -> bool {
        let t = chrono::Utc::now();
        t >= self.cert.desde && t <= self.cert.hasta
    }
}

/// Situación del programa UKC, que da acceso al certificado del BCR.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ukc {
    pub acceso: Option<std::path::PathBuf>,
    pub abierto: bool,
}

pub fn listar() -> Vec<Disponible> {
    let mut v: Vec<Disponible> = so::certificados().iter().filter_map(|d| Certificado::leer(d)).filter(|c| c.para_firmar && c.clave.is_some()).map(Disponible::nuevo).collect();
    v.sort_by_key(|d| (!d.bcr, !d.vigente(), std::cmp::Reverse(d.cert.hasta)));
    v.dedup_by(|a, b| a.huella == b.huella);
    v
}

pub fn ukc() -> Ukc {
    so::ukc()
}

pub fn firmante(d: &Disponible, ventana: isize) -> Box<dyn Firmante + Send> {
    Box::new(so::Clave { cert: d.cert.clone(), ventana })
}

#[cfg(windows)]
mod so {
    use super::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::Cryptography::*;
    use windows::core::*;

    /// Recorre el almacén personal del usuario; `f` devuelve `true` para detenerse.
    fn recorrer(mut f: impl FnMut(*const CERT_CONTEXT, &[u8]) -> bool) {
        unsafe {
            let Ok(al) = CertOpenSystemStoreW(None, w!("MY")) else { return };
            let mut ctx: *const CERT_CONTEXT = std::ptr::null();
            loop {
                ctx = CertEnumCertificatesInStore(al, (!ctx.is_null()).then_some(ctx));
                if ctx.is_null() {
                    break;
                }
                let der = std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize);
                if f(ctx, der) {
                    let _ = CertFreeCertificateContext(Some(ctx));
                    break;
                }
            }
            let _ = CertCloseStore(Some(al), 0);
        }
    }

    pub fn certificados() -> Vec<Vec<u8>> {
        let mut v = vec![];
        recorrer(|ctx, der| {
            let mut n = 0u32;
            // Solo interesan los que declaran tener clave privada.
            if unsafe { CertGetCertificateContextProperty(ctx, CERT_KEY_PROV_INFO_PROP_ID, None, &mut n) }.is_ok() {
                v.push(der.to_vec());
            }
            false
        });
        v
    }

    pub struct Clave {
        pub cert: Certificado,
        pub ventana: isize,
    }

    fn con_contexto<T>(cert: &Certificado, f: impl FnOnce(*const CERT_CONTEXT) -> T) -> Option<T> {
        let (mut f, mut r) = (Some(f), None);
        recorrer(|ctx, der| {
            if der == cert.der {
                r = f.take().map(|f| f(ctx));
                return true;
            }
            false
        });
        r
    }

    fn traducir(e: &Error, paso: &str) -> ErrorFirma {
        let c = e.code();
        let codigo = c.0 as u32;
        // Cancelaciones: usuario, tarjeta inteligente y NTE_USER_CANCELLED.
        if c == ERROR_CANCELLED.to_hresult() || [0x8010_006E, 0x8009_0036, 0x8010_0002].contains(&codigo) {
            return ErrorFirma::Cancelada;
        }
        let detalle = format!("{paso}, código {codigo:08X}");
        // Contenedor o proveedor inexistente, clave ausente, tarjeta retirada, servicio detenido.
        if [0x8009_0016, 0x8009_0014, 0x8009_000D, 0x8009_0019, 0x8009_001D, 0x8009_0003, 0x8009_0030, 0x8010_0009, 0x8010_000C, 0x8010_001D, 0x8010_0069, 0x8009_200B, 0x8009_2004].contains(&codigo) {
            return ErrorFirma::SinClave(detalle);
        }
        if [0x8010_006B, 0x8010_006C].contains(&codigo) {
            return ErrorFirma::Otro("La contraseña no es correcta. Intenta de nuevo.".into());
        }
        let m = e.message();
        ErrorFirma::Otro(format!("Windows no completó la firma: {} ({detalle})", m.trim()))
    }

    unsafe fn con_clave(ctx: *const CERT_CONTEXT, modo: CRYPT_ACQUIRE_FLAGS, hwnd: HWND, datos: &[u8]) -> std::result::Result<Vec<u8>, ErrorFirma> {
        unsafe {
            let mut h = HCRYPTPROV_OR_NCRYPT_KEY_HANDLE::default();
            let mut tipo = CERT_KEY_SPEC::default();
            let mut liberar = BOOL::default();
            let mut b = modo;
            let par: *const HWND = &hwnd;
            if !hwnd.is_invalid() {
                b |= CRYPT_ACQUIRE_WINDOW_HANDLE_FLAG;
            }
            CryptAcquireCertificatePrivateKey(ctx, b, (!hwnd.is_invalid()).then_some(par.cast()), &mut h, Some(&mut tipo), Some(&mut liberar)).map_err(|e| traducir(&e, "acceso a la clave"))?;
            let r = if tipo == CERT_NCRYPT_KEY_SPEC {
                use sha2::Digest;
                let res = sha2::Sha256::digest(datos);
                let k = NCRYPT_KEY_HANDLE(h.0);
                if !hwnd.is_invalid() {
                    let p = (hwnd.0 as isize).to_ne_bytes();
                    let _ = NCryptSetProperty(k.into(), NCRYPT_WINDOW_HANDLE_PROPERTY, &p, NCRYPT_FLAGS(0));
                }
                let rell = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
                let pr: *const core::ffi::c_void = std::ptr::from_ref(&rell).cast();
                let mut buf = vec![0u8; 1024];
                let mut n = 0u32;
                let r = NCryptSignHash(k, Some(pr), &res, Some(&mut buf), &mut n, NCRYPT_PAD_PKCS1_FLAG).map_err(|e| traducir(&e, "firma")).map(|_| {
                    buf.truncate(n as usize);
                    buf
                });
                if liberar.as_bool() {
                    let _ = NCryptFreeObject(k.into());
                }
                r
            } else {
                let prov = HCRYPTPROV_LEGACY(h.0);
                if !hwnd.is_invalid() {
                    let p = (hwnd.0 as isize).to_ne_bytes();
                    let _ = CryptSetProvParam(prov.0, PP_CLIENT_HWND, p.as_ptr(), 0);
                }
                let mut hh = 0usize;
                let r = (|| {
                    CryptCreateHash(prov.0, CALG_SHA_256, 0, 0, &mut hh).map_err(|e| traducir(&e, "resumen SHA-256"))?;
                    CryptHashData(hh, datos, 0).map_err(|e| traducir(&e, "resumen"))?;
                    let mut n = 1024u32;
                    let mut buf = vec![0u8; 1024];
                    CryptSignHashW(hh, tipo.0, PCWSTR::null(), 0, Some(buf.as_mut_ptr()), &mut n).map_err(|e| traducir(&e, "firma"))?;
                    buf.truncate(n as usize);
                    buf.reverse();
                    Ok(buf)
                })();
                if hh != 0 {
                    let _ = CryptDestroyHash(hh);
                }
                if liberar.as_bool() {
                    let _ = CryptReleaseContext(prov.0, 0);
                }
                r
            };
            r
        }
    }

    impl Firmante for Clave {
        fn certificado(&self) -> &Certificado {
            &self.cert
        }
        fn cadena(&self) -> Vec<Vec<u8>> {
            con_contexto(&self.cert, |ctx| unsafe {
                let mut v = vec![];
                let par = CERT_CHAIN_PARA { cbSize: size_of::<CERT_CHAIN_PARA>() as u32, ..Default::default() };
                let mut ch: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
                if CertGetCertificateChain(None, ctx, None, None, &par, CERT_CHAIN_REVOCATION_CHECK_CACHE_ONLY, None, &mut ch).is_ok() && !ch.is_null() {
                    if (*ch).cChain > 0 {
                        let s = &**(*ch).rgpChain;
                        for i in 1..s.cElement as usize {
                            let c = &*(**s.rgpElement.add(i)).pCertContext;
                            v.push(std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize).to_vec());
                        }
                    }
                    CertFreeCertificateChain(ch);
                }
                v
            })
            .unwrap_or_default()
        }
        fn firmar(&self, datos: &[u8]) -> std::result::Result<Vec<u8>, ErrorFirma> {
            let hwnd = HWND(self.ventana as *mut _);
            con_contexto(&self.cert, |ctx| unsafe {
                match con_clave(ctx, CRYPT_ACQUIRE_ALLOW_NCRYPT_KEY_FLAG, hwnd, datos) {
                    // NTE_BAD_ALGID: el proveedor clásico no ofrece SHA-256; se prueba por la vía moderna.
                    Err(ErrorFirma::Otro(m)) if m.contains("80090008") => con_clave(ctx, CRYPT_ACQUIRE_PREFER_NCRYPT_KEY_FLAG, hwnd, datos),
                    r => r,
                }
            })
            .unwrap_or(Err(ErrorFirma::SinClave("el certificado ya no aparece en Windows".into())))
        }
    }

    pub fn ukc() -> Ukc {
        let es = |n: &str| {
            let n = n.to_lowercase();
            n.contains("ukc") || n.contains("universal key chain") || n.contains("signcloud") || n.contains("firma365")
        };
        // Acceso directo en el menú Inicio, del usuario o del equipo.
        let mut acceso = None;
        let mut dirs: Vec<std::path::PathBuf> = ["APPDATA", "ProgramData"].iter().filter_map(std::env::var_os).map(|d| std::path::Path::new(&d).join("Microsoft\\Windows\\Start Menu\\Programs")).collect();
        let mut n = 0;
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                n += 1;
                let nom = e.file_name().to_string_lossy().into_owned();
                if e.path().is_dir() {
                    if n < 4000 {
                        dirs.push(e.path());
                    }
                } else if nom.to_lowercase().ends_with(".lnk") && es(&nom) && !nom.to_lowercase().contains("desinstalar") && !nom.to_lowercase().contains("uninstall") {
                    acceso = Some(e.path());
                }
            }
        }
        Ukc { acceso, abierto: crate::sistema::procesos().iter().any(|p| es(p)) }
    }
}

/// Fuera de Windows solo existe para las pruebas de desarrollo.
#[cfg(not(windows))]
mod so {
    use super::*;
    use rsa::pkcs8::DecodePrivateKey;
    use sha2::Digest;

    fn carpeta() -> Option<std::path::PathBuf> {
        std::env::var_os("LEXLEO_CERT_PRUEBA").map(Into::into)
    }
    pub fn certificados() -> Vec<Vec<u8>> {
        carpeta().and_then(|c| std::fs::read(c.join("cert.der")).ok()).into_iter().collect()
    }
    pub struct Clave {
        pub cert: Certificado,
        #[allow(dead_code)]
        pub ventana: isize,
    }
    impl Firmante for Clave {
        fn certificado(&self) -> &Certificado {
            &self.cert
        }
        fn cadena(&self) -> Vec<Vec<u8>> {
            vec![]
        }
        fn firmar(&self, datos: &[u8]) -> Result<Vec<u8>, ErrorFirma> {
            let c = carpeta().ok_or(ErrorFirma::Cancelada)?;
            let k = rsa::RsaPrivateKey::from_pkcs8_der(&std::fs::read(c.join("clave.p8")).map_err(|e| ErrorFirma::SinClave(e.to_string()))?).map_err(|e| ErrorFirma::Otro(e.to_string()))?;
            k.sign(rsa::Pkcs1v15Sign::new::<sha2::Sha256>(), &sha2::Sha256::digest(datos)).map_err(|e| ErrorFirma::Otro(e.to_string()))
        }
    }
    pub fn ukc() -> Ukc {
        Ukc::default()
    }
}
