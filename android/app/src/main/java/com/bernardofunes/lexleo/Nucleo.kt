package com.bernardofunes.lexleo

import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer

/** El núcleo en Rust, el mismo que usa LexLeo en Windows. */
object Nucleo {
    init {
        System.loadLibrary("pdfium")
        System.loadLibrary("lexleo")
    }

    @JvmStatic external fun abrir(ruta: String, clave: String?): String?
    @JvmStatic external fun cerrar(id: Long)
    @JvmStatic external fun dibujar(id: Long, pag: Int, pw: Int, ph: Int, x: Int, y: Int, w: Int, h: Int, destino: ByteBuffer): FloatArray?
    @JvmStatic external fun cursor(id: Long, pag: Int, x: Float, y: Float, margen: Float): Int
    @JvmStatic external fun palabra(id: Long, pag: Int, i: Int): IntArray?
    @JvmStatic external fun cajas(id: Long, pag: Int, a: Int, b: Int): FloatArray?
    @JvmStatic external fun copiar(id: Long, pag: Int, a: Int, b: Int): String?
    @JvmStatic external fun buscar(id: Long, pag: Int, que: String): String?
    @JvmStatic external fun analizar(id: Long): String?
    /** `null` si se guardó; si no, el motivo. */
    @JvmStatic external fun guardar(id: Long, marcas: String, quitar: String, destino: String): String?
    @JvmStatic external fun sinMarcas(id: Long, quitar: String): String?
    @JvmStatic external fun comparar(original: String, recibido: String): String?
    @JvmStatic external fun detectar(rgba: ByteBuffer, w: Int, h: Int, paso: Int, lado: Int): FloatArray?
    @JvmStatic external fun procesar(rgba: ByteBuffer, w: Int, h: Int, paso: Int, esquinas: FloatArray, filtro: Int, giro: Int, tamano: Int, ppp: Int, salida: String, vista: String): String?
    @JvmStatic external fun componer(paginas: Array<String>, juntar: Boolean, titulo: String, destino: String): Long
}

/** Rectángulo; en espacio PDF la altura crece hacia arriba. */
data class Caja(val x0: Float, val y0: Float, val x1: Float, val y1: Float) {
    val w get() = x1 - x0
    val h get() = y1 - y0
    fun crecer(d: Float) = Caja(x0 - d, y0 - d, x1 + d, y1 + d)
    fun contiene(x: Float, y: Float) = x in x0..x1 && y in y0..y1
    fun unir(o: Caja) = Caja(minOf(x0, o.x0), minOf(y0, o.y0), maxOf(x1, o.x1), maxOf(y1, o.y1))

    companion object {
        fun de(ax: Float, ay: Float, bx: Float, by: Float) = Caja(minOf(ax, bx), minOf(ay, by), maxOf(ax, bx), maxOf(ay, by))
        fun lista(v: FloatArray) = (0 until v.size / 4).map { Caja(v[it * 4], v[it * 4 + 1], v[it * 4 + 2], v[it * 4 + 3]) }
    }
}

/** x' = a·x + c·y + e, y' = b·x + d·y + f: del espacio PDF a la página como se ve. */
class Afin(private val m: FloatArray) {
    fun x(px: Float, py: Float) = m[0] * px + m[2] * py + m[4]
    fun y(px: Float, py: Float) = m[1] * px + m[3] * py + m[5]
    fun caja(r: Caja) = Caja.de(x(r.x0, r.y0), y(r.x0, r.y0), x(r.x1, r.y1), y(r.x1, r.y1))
    val inversa: Afin by lazy {
        val det = (m[0] * m[3] - m[1] * m[2]).let { if (kotlin.math.abs(it) < 1e-9f) 1f else it }
        val a = m[3] / det; val b = -m[1] / det; val c = -m[2] / det; val d = m[0] / det
        Afin(floatArrayOf(a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])))
    }
    val giro: Int
        get() = if (kotlin.math.abs(m[0]) > kotlin.math.abs(m[1])) (if (m[0] > 0) 0 else 180) else if (m[1] > 0) 90 else 270
}

/** Marca aún sin guardar, en espacio PDF. `n` lleva cajas (de a cuatro) o puntos (de a dos). */
data class Marca(
    val id: Long, val pag: Int, val color: Int, val grosor: Float, val giro: Int, val tipo: String,
    val n: List<Float>, val texto: String = "", val tam: Float = 0f,
) {
    val movible get() = tipo !in listOf("resaltado", "subrayado", "tachado")
    val caja: Caja by lazy {
        when (tipo) {
            "flecha", "trazo" -> {
                val xs = n.filterIndexed { i, _ -> i % 2 == 0 }
                val ys = n.filterIndexed { i, _ -> i % 2 == 1 }
                Caja(xs.min(), ys.min(), xs.max(), ys.max()).crecer(grosor + 1f)
            }
            else -> Caja.lista(n.toFloatArray()).reduce { a, b -> a.unir(b) }
        }
    }
    fun mover(dx: Float, dy: Float) = copy(n = n.mapIndexed { i, v -> v + if (i % 2 == 0) dx else dy })
    fun json() = JSONObject().put("id", id).put("pag", pag).put("color", color).put("grosor", grosor.toDouble()).put("giro", giro)
        .put("tipo", tipo).put("texto", texto).put("tam", tam.toDouble()).put("n", JSONArray(n.map { it.toDouble() }))
}

/** Marca que el documento ya traía guardada. */
data class Vieja(val pag: Int, val a: Int, val b: Int, val caja: Caja)

data class Firma(
    val nombre: String, val titulo: String, val emisor: String, val cuando: String?, val integra: Boolean?, val bcr: Boolean,
    val vigente: Boolean?, val todo: Boolean, val pag: Int?, val sello: Boolean,
) {
    /** El contenido no cambió y el certificado estaba vigente, sea quien sea el emisor. */
    val sana get() = integra == true && vigente != false
    val bien get() = sana && bcr
}

fun JSONObject.texto(k: String): String? = if (isNull(k)) null else optString(k)
fun JSONObject.logico(k: String): Boolean? = if (isNull(k)) null else optBoolean(k)
fun JSONArray.objetos() = (0 until length()).map { getJSONObject(it) }

fun leerFirmas(j: JSONObject) = (j.optJSONArray("firmas") ?: JSONArray()).objetos().map {
    Firma(
        it.optString("nombre"), it.optString("titulo"), it.optString("emisor"), it.texto("cuando"), it.logico("integra"), it.optBoolean("bcr"),
        it.logico("vigente"), it.optBoolean("todo"), if (it.isNull("pag")) null else it.optInt("pag"), it.optBoolean("sello"),
    )
}

fun leerViejas(j: JSONObject) = (j.optJSONArray("viejas") ?: JSONArray()).objetos().map {
    val c = it.getJSONArray("caja")
    Vieja(it.getInt("pag"), it.getInt("a"), it.getInt("b"), Caja(c.getDouble(0).toFloat(), c.getDouble(1).toFloat(), c.getDouble(2).toFloat(), c.getDouble(3).toFloat()))
}
