//! Enlace mínimo con el motor PDFium. Solo se usan las funciones necesarias.
#![allow(non_snake_case, clippy::too_many_arguments)]
use std::ffi::{c_char, c_double, c_float, c_int, c_uint, c_ulong, c_void};
use std::path::{Path, PathBuf};

type Crudo = *mut c_void;
/// Documento abierto junto con su entorno de formularios, que es el que dibuja las firmas.
pub struct Doc {
    pub h: Crudo,
    form: *mut c_void,
    _info: Box<[usize; 64]>,
}
pub type Pagina = *mut c_void;
pub type PagTexto = *mut c_void;
pub type Mapa = *mut c_void;

macro_rules! funciones {
    ($($n:ident($($a:ty),*) $(-> $r:ty)?;)*) => {
        pub struct Pdfium { $(pub $n: unsafe extern "C" fn($($a),*) $(-> $r)?,)* _lib: libloading::Library }
        impl Pdfium {
            unsafe fn enlazar(lib: libloading::Library) -> Result<Self, libloading::Error> {
                unsafe { Ok(Self { $($n: *lib.get(concat!(stringify!($n), "\0").as_bytes())?,)* _lib: lib }) }
            }
        }
    };
}

funciones! {
    FPDF_InitLibrary();
    FPDF_LoadMemDocument64(*const c_void, usize, *const c_char) -> Crudo;
    FPDF_CloseDocument(Crudo);
    FPDF_GetLastError() -> c_ulong;
    FPDF_GetPageCount(Crudo) -> c_int;
    FPDF_GetPageSizeByIndexF(Crudo, c_int, *mut Tam) -> c_int;
    FPDF_GetSecurityHandlerRevision(Crudo) -> c_int;
    FPDFDOC_InitFormFillEnvironment(Crudo, *mut c_void) -> *mut c_void;
    FPDFDOC_ExitFormFillEnvironment(*mut c_void);
    FPDF_SetFormFieldHighlightAlpha(*mut c_void, u8);
    FPDF_FFLDraw(*mut c_void, Mapa, Pagina, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDF_LoadPage(Crudo, c_int) -> Pagina;
    FPDF_ClosePage(Pagina);
    FPDF_PageToDevice(Pagina, c_int, c_int, c_int, c_int, c_int, c_double, c_double, *mut c_int, *mut c_int) -> c_int;
    FPDFBitmap_CreateEx(c_int, c_int, c_int, *mut c_void, c_int) -> Mapa;
    FPDFBitmap_Destroy(Mapa);
    FPDF_RenderPageBitmap(Mapa, Pagina, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDFText_LoadPage(Pagina) -> PagTexto;
    FPDFText_ClosePage(PagTexto);
    FPDFText_CountChars(PagTexto) -> c_int;
    FPDFText_GetUnicode(PagTexto, c_int) -> c_uint;
    FPDFText_GetLooseCharBox(PagTexto, c_int, *mut RectF) -> c_int;
}

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Tam {
    pub w: c_float,
    pub h: c_float,
}
/// Rectángulo de PDFium: izquierda, arriba, derecha, abajo.
#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct RectF {
    pub l: c_float,
    pub t: c_float,
    pub r: c_float,
    pub b: c_float,
}

pub const CON_ANOTACIONES: c_int = 0x01;
pub const RGBA: c_int = 0x10;
#[cfg(windows)]
pub const PARA_IMPRIMIR: c_int = 0x800;

/// En Windows, junto al programa. En Android la resuelve el sistema por su nombre.
fn ruta_biblioteca() -> PathBuf {
    if cfg!(target_os = "android") {
        return "libpdfium.so".into();
    }
    #[cfg(not(windows))]
    if let Some(p) = std::env::var_os("LEXLEO_PDFIUM") {
        return p.into();
    }
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    dir.join(if cfg!(windows) { "pdfium.dll" } else { "libpdfium.so" })
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErrorAbrir {
    Clave,
    Danado,
}

impl Pdfium {
    pub fn cargar() -> Result<Self, String> {
        Self::cargar_de(&ruta_biblioteca())
    }
    pub fn cargar_de(ruta: &Path) -> Result<Self, String> {
        unsafe {
            let lib = libloading::Library::new(ruta).map_err(|e| format!("No se pudo cargar el motor PDF: {e}"))?;
            let p = Self::enlazar(lib).map_err(|e| format!("El motor PDF no es compatible: {e}"))?;
            (p.FPDF_InitLibrary)();
            Ok(p)
        }
    }

    /// Los datos deben vivir mientras el documento esté abierto.
    pub fn abrir(&self, datos: &[u8], clave: Option<&str>) -> Result<Doc, ErrorAbrir> {
        let c = clave.and_then(|c| std::ffi::CString::new(c).ok());
        unsafe {
            let d = (self.FPDF_LoadMemDocument64)(datos.as_ptr().cast(), datos.len(), c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()));
            self.preparar(d)
        }
    }

    fn preparar(&self, h: Crudo) -> Result<Doc, ErrorAbrir> {
        if h.is_null() {
            return Err(self.error());
        }
        // Estructura FPDF_FORMFILLINFO versión 1, sin funciones de respuesta: solo se dibuja.
        let mut info = Box::new([0usize; 64]);
        info[0] = 1;
        unsafe {
            let form = (self.FPDFDOC_InitFormFillEnvironment)(h, info.as_mut_ptr().cast());
            if !form.is_null() {
                (self.FPDF_SetFormFieldHighlightAlpha)(form, 0);
            }
            Ok(Doc { h, form, _info: info })
        }
    }
    pub fn cerrar(&self, d: Doc) {
        unsafe {
            if !d.form.is_null() {
                (self.FPDFDOC_ExitFormFillEnvironment)(d.form);
            }
            (self.FPDF_CloseDocument)(d.h);
        }
    }
    /// Dibuja contenido, anotaciones y campos en un mapa de bits ya creado.
    pub unsafe fn pintar(&self, m: Mapa, d: &Doc, pag: Pagina, x: c_int, y: c_int, w: c_int, h: c_int, giro: c_int, banderas: c_int) {
        unsafe {
            (self.FPDF_RenderPageBitmap)(m, pag, x, y, w, h, giro, banderas);
            if !d.form.is_null() && banderas & CON_ANOTACIONES != 0 {
                (self.FPDF_FFLDraw)(d.form, m, pag, x, y, w, h, giro, banderas);
            }
        }
    }

    pub fn error(&self) -> ErrorAbrir {
        if unsafe { (self.FPDF_GetLastError)() } == 4 { ErrorAbrir::Clave } else { ErrorAbrir::Danado }
    }

    pub fn tamano(&self, doc: &Doc, i: usize) -> (f32, f32) {
        let mut t = Tam::default();
        unsafe { (self.FPDF_GetPageSizeByIndexF)(doc.h, i as c_int, &mut t) };
        if t.w < 1.0 || t.h < 1.0 { (612.0, 792.0) } else { (t.w, t.h) }
    }

    /// Dibuja una región (en píxeles de la página completa de `pw`×`ph`) sobre fondo blanco o transparente.
    pub fn dibujar(&self, d: &Doc, pag: Pagina, pw: i32, ph: i32, region: [i32; 4], banderas: c_int, opaco: bool) -> Vec<u8> {
        let [x, y, w, h] = region;
        let mut buf = vec![if opaco { 255u8 } else { 0 }; (w * h * 4) as usize];
        unsafe {
            // Formato 4 = 32 bits con alfa.
            let m = (self.FPDFBitmap_CreateEx)(w, h, 4, buf.as_mut_ptr().cast(), w * 4);
            if !m.is_null() {
                self.pintar(m, d, pag, -x, -y, pw, ph, 0, banderas);
                (self.FPDFBitmap_Destroy)(m);
            }
        }
        if opaco {
            for p in buf.chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        buf
    }
}
