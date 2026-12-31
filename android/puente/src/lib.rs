//! Enlace JNI con `com.bernardofunes.lexleo.Nucleo`.
pub mod logica;

use jni::JNIEnv;
use jni::objects::{JByteBuffer, JClass, JFloatArray, JObjectArray, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jintArray, jlong, jstring};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn leer(env: &mut JNIEnv, s: &JString) -> Option<String> {
    (!s.is_null()).then(|| env.get_string(s).ok().map(Into::into)).flatten()
}
fn texto(env: &mut JNIEnv, s: Option<String>) -> jstring {
    s.and_then(|s| env.new_string(s).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}
fn reales(env: &mut JNIEnv, v: Option<Vec<f32>>) -> jfloatArray {
    v.and_then(|v| {
        let a = env.new_float_array(v.len() as i32).ok()?;
        env.set_float_array_region(&a, 0, &v).ok()?;
        Some(a.into_raw())
    })
    .unwrap_or(std::ptr::null_mut())
}
/// Un fallo interno se convierte en respuesta vacía: nunca debe cerrar la aplicación.
fn sin_caer<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok().flatten()
}
/// La memoria pertenece al ByteBuffer directo de Kotlin, vivo durante toda la llamada.
fn memoria<'a>(env: &JNIEnv, b: &JByteBuffer) -> Option<&'a mut [u8]> {
    let (p, n) = (env.get_direct_buffer_address(b).ok()?, env.get_direct_buffer_capacity(b).ok()?);
    (!p.is_null()).then(|| unsafe { std::slice::from_raw_parts_mut(p, n) })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_abrir(mut env: JNIEnv, _: JClass, ruta: JString, clave: JString) -> jstring {
    let (r, c) = (leer(&mut env, &ruta), leer(&mut env, &clave));
    let o = sin_caer(|| Some(logica::abrir(&r?, c.as_deref())));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_cerrar(_: JNIEnv, _: JClass, id: jlong) {
    sin_caer(|| {
        logica::cerrar(id);
        Some(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_dibujar(mut env: JNIEnv, _: JClass, id: jlong, pag: jint, pw: jint, ph: jint, x: jint, y: jint, w: jint, h: jint, b: JByteBuffer) -> jfloatArray {
    let m = memoria(&env, &b);
    let o = sin_caer(|| logica::dibujar(id, pag as usize, pw, ph, [x, y, w, h], m?).map(|a| a.to_vec()));
    reales(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_cursor(_: JNIEnv, _: JClass, id: jlong, pag: jint, x: jfloat, y: jfloat, margen: jfloat) -> jint {
    sin_caer(|| Some(logica::cursor(id, pag as usize, [x, y], margen))).unwrap_or(-1)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_palabra(env: JNIEnv, _: JClass, id: jlong, pag: jint, i: jint) -> jintArray {
    sin_caer(|| {
        let v = logica::palabra(id, pag as usize, i.max(0) as usize)?;
        let a = env.new_int_array(2).ok()?;
        env.set_int_array_region(&a, 0, &v).ok()?;
        Some(a.into_raw())
    })
    .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_cajas(mut env: JNIEnv, _: JClass, id: jlong, pag: jint, a: jint, b: jint) -> jfloatArray {
    let o = sin_caer(|| Some(logica::cajas_de(id, pag as usize, a.max(0) as usize, b.max(0) as usize)));
    reales(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_copiar(mut env: JNIEnv, _: JClass, id: jlong, pag: jint, a: jint, b: jint) -> jstring {
    let o = sin_caer(|| Some(logica::copiar(id, pag as usize, a.max(0) as usize, b.max(0) as usize)));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_buscar(mut env: JNIEnv, _: JClass, id: jlong, pag: jint, que: JString) -> jstring {
    let q = leer(&mut env, &que);
    let o = sin_caer(|| Some(logica::buscar(id, pag as usize, &q?)));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_analizar(mut env: JNIEnv, _: JClass, id: jlong) -> jstring {
    let o = sin_caer(|| Some(logica::analizar(id)));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_guardar(mut env: JNIEnv, _: JClass, id: jlong, marcas: JString, quitar: JString, destino: JString) -> jstring {
    let (m, q, d) = (leer(&mut env, &marcas), leer(&mut env, &quitar), leer(&mut env, &destino));
    // Aquí la respuesta vacía significa éxito, así que un fallo interno se avisa con palabras.
    let o = catch_unwind(AssertUnwindSafe(|| logica::guardar(id, m.as_deref().unwrap_or("[]"), q.as_deref().unwrap_or("[]"), d.as_deref().unwrap_or_default()))).unwrap_or_else(|_| Some("El documento no admite este cambio.".into()));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_sinMarcas(mut env: JNIEnv, _: JClass, id: jlong, quitar: JString) -> jstring {
    let q = leer(&mut env, &quitar);
    let o = sin_caer(|| Some(logica::sin_marcas(id, &q?)));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_comparar(mut env: JNIEnv, _: JClass, a: JString, b: JString) -> jstring {
    let (a, b) = (leer(&mut env, &a), leer(&mut env, &b));
    let o = sin_caer(|| Some(logica::comparar(&a?, &b?)));
    texto(&mut env, o)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_detectar(mut env: JNIEnv, _: JClass, b: JByteBuffer, w: jint, h: jint, paso: jint, lado: jint) -> jfloatArray {
    let m = memoria(&env, &b);
    let o = sin_caer(|| logica::detectar(m?, w as usize, h as usize, paso as usize, lado as usize).map(|v| v.to_vec()));
    reales(&mut env, o)
}

/// Devuelve los datos de la página en JSON, o el motivo del fallo precedido de `!`.
#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_procesar(
    mut env: JNIEnv, _: JClass, b: JByteBuffer, w: jint, h: jint, paso: jint, q: JFloatArray, filtro: jint, giro: jint, tamano: jint, ppp: jint, salida: JString, vista: JString,
) -> jstring {
    let mut e = [0f32; 8];
    let bien = env.get_float_array_region(&q, 0, &mut e).is_ok();
    let (s, v) = (leer(&mut env, &salida), leer(&mut env, &vista));
    let m = memoria(&env, &b);
    let o = sin_caer(|| {
        let (s, v) = (s?, v?);
        let r = logica::procesar(m?, w as usize, h as usize, paso as usize, logica::Encargo { q: e, filtro, giro, tamano, ppp, salida: &s, vista: &v });
        bien.then(|| r.unwrap_or_else(|e| format!("!{e}")))
    });
    texto(&mut env, o)
}

/// Tamaño del PDF escrito; negativo si falló.
#[unsafe(no_mangle)]
extern "system" fn Java_com_bernardofunes_lexleo_Nucleo_componer(mut env: JNIEnv, _: JClass, paginas: JObjectArray, juntar: jboolean, titulo: JString, destino: JString) -> jlong {
    let n = env.get_array_length(&paginas).unwrap_or(0);
    let mut v = vec![];
    for i in 0..n {
        if let Ok(o) = env.get_object_array_element(&paginas, i) {
            v.extend(leer(&mut env, &JString::from(o)));
        }
    }
    let (t, d) = (leer(&mut env, &titulo), leer(&mut env, &destino));
    sin_caer(|| logica::componer(&v, juntar != 0, &t?, &d?).ok()).unwrap_or(-1)
}
