package com.bernardofunes.lexleo

import android.app.Application
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.roundToInt

/** De a una foto por vez: cada una ocupa mucha memoria mientras se limpia. */
@OptIn(ExperimentalCoroutinesApi::class)
private val HiloFoto: CoroutineDispatcher = Dispatchers.Default.limitedParallelism(1)

val FILTROS = listOf("Color", "Grises", "Blanco y negro", "Foto")
val TAMANOS = listOf("Automático", "Carta", "Oficio", "Legal", "A4", "Tarjeta", "Original")
val TODA = floatArrayOf(0f, 0f, 1f, 0f, 1f, 1f, 0f, 1f)

data class Hojita(
    val id: Long, val q: List<Float>? = null, val filtro: Int = 0, val giro: Int = 0, val tamano: Int = 0,
    val lista: Boolean = false, val vez: Int = 0, val ancho: Float = 612f, val alto: Float = 792f, val peso: Long = 0, val tarjeta: Boolean = false, val fallo: Boolean = false,
) {
    fun json() = JSONObject().put("id", id).put("q", q?.let { JSONArray(it.map { v -> v.toDouble() }) } ?: JSONObject.NULL).put("filtro", filtro).put("giro", giro).put("tamano", tamano)
        .put("lista", lista).put("ancho", ancho.toDouble()).put("alto", alto.toDouble()).put("peso", peso).put("tarjeta", tarjeta)

    companion object {
        fun de(j: JSONObject) = Hojita(
            j.getLong("id"), j.optJSONArray("q")?.let { a -> (0 until a.length()).map { a.getDouble(it).toFloat() } }, j.optInt("filtro"), j.optInt("giro"), j.optInt("tamano"),
            j.optBoolean("lista"), 0, j.optDouble("ancho", 612.0).toFloat(), j.optDouble("alto", 792.0).toFloat(), j.optLong("peso"), j.optBoolean("tarjeta"),
        )
    }
}

/** El escaneo en curso. Se conserva en disco: una llamada o un cierre no hace perder páginas. */
class Escaneo(private val app: App) {
    private val dir = File(app.getApplication<Application>().filesDir, "escaneo").apply { mkdirs() }
    private val sesion = File(dir, "sesion.json")
    var paginas by mutableStateOf(leer()); private set
    var filtro by mutableStateOf(0)
    var elegida by mutableStateOf(0)
    /** Página que se está volviendo a tomar. */
    var repetir by mutableStateOf<Long?>(null)
    var guardando by mutableStateOf(false); private set

    fun foto(id: Long) = File(dir, "$id.foto")
    fun vista(id: Long) = File(dir, "$id.jpg")
    private fun pagina(id: Long) = File(dir, "$id.pag")
    val ocupado get() = paginas.any { !it.lista && !it.fallo }
    val peso get() = paginas.sumOf { it.peso }

    private fun leer(): List<Hojita> = runCatching { JSONArray(sesion.readText()).objetos().map(Hojita::de).filter { foto(it.id).exists() } }.getOrDefault(emptyList())
    private fun anotar() { runCatching { sesion.writeText(JSONArray(paginas.map { it.json() }).toString()) } }
    private fun cambiar(id: Long, f: (Hojita) -> Hojita) { paginas = paginas.map { if (it.id == id) f(it) else it }; anotar() }

    init { app.viewModelScope.launch { paginas.filter { !it.lista || !vista(it.id).exists() }.forEach { rehacer(it.id) { h -> h } } } }

    fun nuevaFoto() = File(dir, "toma-${System.nanoTime()}.foto")

    /** Agrega (o repite) una página a partir de una foto ya guardada. */
    fun agregar(f: File, enVivo: List<Float>?) {
        val id = System.nanoTime()
        f.renameTo(foto(id))
        val r = repetir
        val n = Hojita(id, filtro = filtro, tamano = paginas.firstOrNull { it.id == r }?.tamano ?: 0)
        paginas = if (r != null && paginas.any { it.id == r }) paginas.map { if (it.id == r) n else it } else paginas + n
        elegida = paginas.indexOfFirst { it.id == id }
        repetir = null
        anotar()
        limpiarSueltos()
        app.viewModelScope.launch { procesar(id, enVivo) }
    }

    fun importar(v: List<Uri>) {
        val r = app.getApplication<Application>().contentResolver
        app.viewModelScope.launch {
            var malas = 0
            for (u in v) {
                val f = nuevaFoto()
                val bien = withContext(Dispatchers.IO) { runCatching { r.openInputStream(u)!!.use { e -> f.outputStream().use { e.copyTo(it) } }; f.length() > 0 }.getOrDefault(false) }
                if (bien) agregar(f, null) else malas++
            }
            if (paginas.isEmpty() && app.pantalla is Pantalla.Revisar) app.soloInicio()
            if (malas > 0) app.decir(if (malas == 1) "Una imagen no se pudo leer." else "$malas imágenes no se pudieron leer.")
        }
    }

    fun rehacer(id: Long, f: (Hojita) -> Hojita) {
        cambiar(id) { f(it).copy(lista = false, fallo = false) }
        app.viewModelScope.launch { procesar(id, null) }
    }

    private suspend fun procesar(id: Long, enVivo: List<Float>?) {
        val h = paginas.firstOrNull { it.id == id } ?: return
        val r = withContext(HiloFoto) {
            // Si mientras esperaba su turno se pidió otra cosa, esta vuelta ya no hace falta.
            val ahora = paginas.firstOrNull { it.id == id } ?: return@withContext null
            if (ahora.copy(lista = false) != h.copy(lista = false)) return@withContext null
            runCatching {
                val (b, w, a) = pixeles(foto(id), 4200)
                val q = h.q?.toFloatArray() ?: run {
                    val d = Nucleo.detectar(b, w, a, w * 4, 560)
                    if (d != null && d[8] >= .5f) d.copyOf(8) else enVivo?.toFloatArray() ?: if (d != null && d[8] >= .35f) d.copyOf(8) else TODA
                }
                val s = Nucleo.procesar(b, w, a, w * 4, q, h.filtro, h.giro, h.tamano, app.ppp, pagina(id).path, vista(id).path) ?: error("")
                if (s.startsWith("!")) error(s.drop(1))
                q.toList() to JSONObject(s)
            }
        } ?: return
        r.onSuccess { (q, j) ->
            cambiar(id) { it.copy(q = q, lista = true, fallo = false, vez = it.vez + 1, ancho = j.getDouble("ancho").toFloat(), alto = j.getDouble("alto").toFloat(), peso = j.getLong("peso"), tarjeta = j.getBoolean("tarjeta")) }
        }.onFailure {
            cambiar(id) { it.copy(fallo = true) }
            app.decir("Esa imagen no se pudo procesar.")
        }
    }

    fun borrar(id: Long) {
        paginas = paginas.filter { it.id != id }
        elegida = elegida.coerceIn(0, max(0, paginas.lastIndex))
        anotar()
        limpiarSueltos()
    }

    fun mover(de: Int, a: Int) {
        if (a !in paginas.indices || de !in paginas.indices) return
        paginas = paginas.toMutableList().apply { add(a, removeAt(de)) }
        elegida = a
        anotar()
    }

    fun filtrarTodas(f: Int) { filtro = f; paginas.filter { it.filtro != f }.forEach { rehacer(it.id) { h -> h.copy(filtro = f) } } }

    fun descartar() { paginas = emptyList(); elegida = 0; repetir = null; filtro = 0; anotar(); limpiarSueltos() }

    private fun limpiarSueltos() {
        val vivos = paginas.map { it.id.toString() }.toSet()
        dir.listFiles()?.filter { it != sesion && it.nameWithoutExtension !in vivos && !(it.name.startsWith("toma-") && System.currentTimeMillis() - it.lastModified() < 600_000) }?.forEach { it.delete() }
    }

    fun guardar(nombre: String, juntar: Boolean) {
        if (guardando || ocupado || paginas.isEmpty()) return
        guardando = true
        app.viewModelScope.launch {
            try {
                val f = withContext(Dispatchers.IO) {
                    val d = app.archivos.nuevo(nombre)
                    if (Nucleo.componer(paginas.map { pagina(it.id).path }.toTypedArray(), juntar, d.nameWithoutExtension, d.path) <= 0) throw java.io.IOException("No se pudo crear el PDF.")
                    app.archivos.avisar(d)
                    Ficha(d.path, d.nameWithoutExtension, paginas = paginas.size)
                }
                descartar()
                app.abrir(f) { app.decir("Guardado en Documentos/LexLeo  ·  ${peso(f.archivo.length())}") }
            } catch (e: Exception) { app.decir(e.message ?: "No se pudo crear el PDF.") } finally { guardando = false }
        }
    }

    companion object {
        /** Abre una imagen de cualquier formato del teléfono, ya derecha, con un lado máximo. */
        fun mapa(f: File, lado: Int): Bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(f)) { d, i, _ ->
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            d.setTargetColorSpace(android.graphics.ColorSpace.get(android.graphics.ColorSpace.Named.SRGB))
            val k = lado / max(i.size.width, i.size.height).toFloat()
            if (k < 1f) d.setTargetSize((i.size.width * k).roundToInt().coerceAtLeast(1), (i.size.height * k).roundToInt().coerceAtLeast(1))
        }

        fun pixeles(f: File, lado: Int): Triple<ByteBuffer, Int, Int> {
            var m = mapa(f, lado)
            if (m.config != Bitmap.Config.ARGB_8888) m = m.copy(Bitmap.Config.ARGB_8888, false)
            // Una imagen con transparencia se ve sobre blanco.
            if (m.hasAlpha()) m = Bitmap.createBitmap(m.width, m.height, Bitmap.Config.ARGB_8888).also { android.graphics.Canvas(it).apply { drawColor(-1); drawBitmap(m, 0f, 0f, null) } }
            val b = ByteBuffer.allocateDirect(m.rowBytes * m.height)
            m.copyPixelsToBuffer(b)
            return Triple(b, m.width, m.height).also { m.recycle() }
        }
    }
}
