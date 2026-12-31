package com.bernardofunes.lexleo

import android.graphics.Bitmap
import androidx.compose.runtime.*
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer

/** PDFium trabaja en un solo hilo; todo lo pesado del documento pasa por aquí. */
@OptIn(ExperimentalCoroutinesApi::class)
val HiloPdf: CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)

class Imagen(val mapa: Bitmap, val version: Int)
class Detalle(val mapa: Bitmap, val version: Int, val pw: Int, val x: Int, val y: Int)
data class Seleccion(val pag: Int, val a: Int, val b: Int)
data class Hallazgo(val pag: Int, val cajas: List<Caja>)

enum class Util { Ver, Resaltar, Subrayar, Tachar, Lapiz, Flecha, Marco, Texto, Mover, Borrar }

private sealed interface Paso {
    class Agregar(val v: List<Marca>) : Paso
    class Borrar(val m: Marca) : Paso
    class Cambiar(val antes: Marca, val despues: Marca) : Paso
    class Quitar(val v: Vieja) : Paso
}

/** Documento abierto en el lector. */
class Documento(ficha: Ficha, val id0: Long, paginas: List<Size>, val clave: String?) {
    var ficha by mutableStateOf(ficha)
    var paginas by mutableStateOf(paginas)
    /** Identificador en el núcleo; cambia al guardar o al quitar una marca que ya estaba. */
    var id by mutableLongStateOf(id0)
    var version by mutableIntStateOf(0)
    var bytes by mutableLongStateOf(ficha.archivo.length())

    // Vista: todo se mide en píxeles con acercamiento 1, que es el ancho de la pantalla.
    var vista by mutableStateOf(IntSize.Zero)
    var zoom by mutableFloatStateOf(1f)
    var desp by mutableStateOf(Offset.Zero)
    var margen = 0f
    var arriba by mutableFloatStateOf(0f)
    var abajo by mutableFloatStateOf(0f)
    val base: Float get() = if (vista.width == 0) 1f else (vista.width - 2 * margen) / paginas.maxOf { it.width }
    private var _pos: Pair<List<Any>, FloatArray>? = null
    /** Altura a la que empieza cada página, y al final la altura total. */
    val pos: FloatArray
        get() {
            val k = listOf<Any>(paginas, vista.width, margen)
            _pos?.takeIf { it.first == k }?.let { return it.second }
            val v = FloatArray(paginas.size + 1)
            var y = margen
            paginas.forEachIndexed { i, p -> v[i] = y; y += p.height * base + margen * 1.2f }
            v[paginas.size] = y
            return v.also { _pos = k to it }
        }

    val imagenes: SnapshotStateMap<Int, Imagen> = mutableStateMapOf()
    var detalles by mutableStateOf<Map<Int, Detalle>>(emptyMap())
    val afines = HashMap<Int, Afin>()

    // Contenido
    var editable by mutableStateOf(true)
    var motivo by mutableStateOf("")
    var viejas by mutableStateOf<List<Vieja>>(emptyList())
    var firmas by mutableStateOf<List<Firma>>(emptyList())
    var analizado by mutableStateOf(false)

    // Marcas
    var util by mutableStateOf(Util.Ver)
    var marcas by mutableStateOf<List<Marca>>(emptyList())
    var quitar by mutableStateOf<List<Vieja>>(emptyList())
    private val hechos = mutableStateListOf<Paso>()
    private val deshechos = mutableStateListOf<Paso>()
    val puedeDeshacer get() = hechos.isNotEmpty()
    val puedeRehacer get() = deshechos.isNotEmpty()
    val cambiado get() = marcas.isNotEmpty() || quitar.isNotEmpty()
    var elegida by mutableStateOf<Long?>(null)
    private var sig = 1L

    var seleccion by mutableStateOf<Seleccion?>(null)
    var cajasSel by mutableStateOf<List<Caja>>(emptyList())

    // Búsqueda
    var hallazgos by mutableStateOf<List<Hallazgo>>(emptyList())
    var actual by mutableIntStateOf(0)
    var ocupado by mutableStateOf<String?>(null)

    fun escala() = base * zoom
    fun ancho(i: Int) = paginas[i].width * escala()
    fun izquierda(i: Int): Float = (vista.width * zoom - ancho(i)) / 2f - desp.x
    fun techo(i: Int): Float = pos[i] * zoom - desp.y + arriba
    fun caja(i: Int): Rect = Rect(Offset(izquierda(i), techo(i)), Size(ancho(i), paginas[i].height * escala()))
    /** Punto de la página (como se ve, en puntos) a la pantalla. */
    fun aPantalla(i: Int, x: Float, y: Float) = Offset(izquierda(i) + x * escala(), techo(i) + y * escala())
    fun paginaEn(p: Offset): Int = visibles().minByOrNull { val r = caja(it); maxOf(r.top - p.y, p.y - r.bottom, 0f) } ?: 0
    fun enPagina(i: Int, p: Offset) = Offset((p.x - izquierda(i)) / escala(), (p.y - techo(i)) / escala())
    fun visibles(): IntRange {
        if (vista.height == 0) return 0..0
        val a = (0 until paginas.size).firstOrNull { techo(it) + paginas[it].height * escala() > 0 } ?: (paginas.size - 1)
        val b = (a until paginas.size).lastOrNull { techo(it) < vista.height } ?: a
        return a..b
    }
    val actualPagina: Int get() = visibles().maxByOrNull { val r = caja(it); minOf(r.bottom, vista.height.toFloat()) - maxOf(r.top, 0f) } ?: 0

    fun limites(z: Float = zoom): Rect {
        val alto = pos[paginas.size] * z + arriba + abajo
        return Rect(0f, 0f, maxOf(0f, vista.width * (z - 1f)), maxOf(0f, alto - vista.height))
    }
    fun mover(d: Offset): Offset {
        val l = limites()
        val n = Offset((desp.x + d.x).coerceIn(l.left, l.right), (desp.y + d.y).coerceIn(l.top, l.bottom))
        val r = n - desp
        desp = n
        return r
    }
    fun acercar(z: Float, centro: Offset) {
        val nz = z.coerceIn(1f, 8f)
        val k = nz / zoom
        val c = Offset(centro.x, centro.y - arriba)
        val d = Offset((desp.x + c.x) * k - c.x, (desp.y + c.y) * k - c.y)
        zoom = nz
        desp = Offset.Zero
        mover(d)
    }
    fun irA(pag: Int, y: Float = 0f) = Offset(desp.x, (pos[pag] + y * base) * zoom - vista.height * .25f).let { val l = limites(); Offset(it.x.coerceIn(l.left, l.right), it.y.coerceIn(l.top, l.bottom)) }

    fun afin(i: Int): Afin = afines[i] ?: Afin(floatArrayOf(1f, 0f, 0f, -1f, 0f, paginas[i].height))
    /** De la pantalla al espacio PDF. */
    fun aPdf(i: Int, p: Offset): Offset {
        val v = enPagina(i, p)
        val a = afin(i).inversa
        return Offset(a.x(v.x, v.y), a.y(v.x, v.y))
    }

    // ───────────── Historial ─────────────
    fun nuevoId() = sig++
    private fun hacer(p: Paso) { aplicar(p); hechos.add(p); deshechos.clear() }
    fun agregar(v: List<Marca>) { if (v.isNotEmpty()) hacer(Paso.Agregar(v)) }
    fun borrar(m: Marca) { elegida = null; hacer(Paso.Borrar(m)) }
    fun retirar(v: Vieja) = hacer(Paso.Quitar(v))
    fun cambiada(antes: Marca, despues: Marca) { if (antes != despues) { hechos.add(Paso.Cambiar(antes, despues)); deshechos.clear() } }
    private fun aplicar(p: Paso) {
        when (p) {
            is Paso.Agregar -> marcas = marcas + p.v
            is Paso.Borrar -> marcas = marcas.filter { it.id != p.m.id }
            is Paso.Cambiar -> marcas = marcas.map { if (it.id == p.antes.id) p.despues else it }
            is Paso.Quitar -> quitar = quitar + p.v
        }
    }
    fun deshacer() {
        val p = hechos.removeLastOrNull() ?: return
        elegida = null
        when (p) {
            is Paso.Agregar -> marcas = marcas.filter { m -> p.v.none { it.id == m.id } }
            is Paso.Borrar -> marcas = marcas + p.m
            is Paso.Cambiar -> marcas = marcas.map { if (it.id == p.antes.id) p.antes else it }
            is Paso.Quitar -> quitar = quitar - p.v
        }
        deshechos.add(p)
    }
    fun rehacer() { deshechos.removeLastOrNull()?.let { aplicar(it); hechos.add(it) } }
    fun limpiarCambios() { marcas = emptyList(); quitar = emptyList(); hechos.clear(); deshechos.clear(); elegida = null; seleccion = null; cajasSel = emptyList() }

    fun marcasJson() = JSONArray(marcas.map { it.json() }).toString()
    fun quitarJson() = JSONArray(quitar.map { JSONArray(listOf(it.pag, it.a, it.b)) }).toString()

    suspend fun analizar() {
        val i = id
        val j = JSONObject(withContext(HiloPdf) { Nucleo.analizar(i) } ?: "{}")
        editable = j.optBoolean("editable", false)
        motivo = j.optString("motivo")
        viejas = leerViejas(j)
        firmas = leerFirmas(j)
        analizado = true
    }

    /** Cambia lo que muestra el lector sin mover la vista. */
    fun mostrar(nuevo: Long, pags: List<Size>?) {
        val viejo = id
        id = nuevo
        pags?.let { if (it != paginas) paginas = it }
        version++
        if (viejo != nuevo) Thread { Nucleo.cerrar(viejo) }.start()
    }

    fun cerrar() = Nucleo.cerrar(id)

    companion object {
        class ConClave(val mala: Boolean) : Exception()

        fun leerApertura(j: JSONObject): Pair<Long, List<Size>> {
            j.texto("error")?.let { if (it == "clave" || it == "clave-mala") throw ConClave(it == "clave-mala") else throw java.io.IOException(it) }
            val p = j.getJSONArray("paginas")
            val v = (0 until p.length()).map { val a = p.getJSONArray(it); Size(a.getDouble(0).toFloat().coerceAtLeast(1f), a.getDouble(1).toFloat().coerceAtLeast(1f)) }
            if (v.isEmpty()) throw java.io.IOException("El documento no tiene páginas.")
            return j.getLong("id") to v
        }

        suspend fun abrir(f: Ficha, clave: String? = null): Documento {
            val (id, p) = withContext(HiloPdf) { leerApertura(JSONObject(Nucleo.abrir(f.ruta, clave) ?: throw java.io.IOException("No se pudo abrir el documento."))) }
            return Documento(f, id, p, clave)
        }

        /** Dibuja una región a un mapa de bits; `null` si la página no se pudo leer. */
        fun dibujar(id: Long, pag: Int, pw: Int, ph: Int, x: Int, y: Int, w: Int, h: Int, afin: (Afin) -> Unit = {}): Bitmap? {
            if (w <= 0 || h <= 0) return null
            val b = ByteBuffer.allocateDirect(w * h * 4)
            val a = Nucleo.dibujar(id, pag, pw, ph, x, y, w, h, b) ?: return null
            afin(Afin(a))
            return Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(b); setHasAlpha(false) }
        }

        /** Primera página, para las listas. */
        fun miniatura(f: File, ancho: Int): Pair<Bitmap, Int>? = runCatching {
            val (id, p) = leerApertura(JSONObject(Nucleo.abrir(f.path, null) ?: return null))
            try {
                val alto = (ancho * p[0].height / p[0].width).toInt().coerceIn(1, ancho * 3)
                dibujar(id, 0, ancho, alto, 0, 0, ancho, alto)?.let { it to p.size }
            } finally { Nucleo.cerrar(id) }
        }.getOrNull()
    }
}
