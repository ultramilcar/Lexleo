package com.bernardofunes.lexleo

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest

/**
 * Un documento conocido. `ruta` es el archivo con el que se trabaja.
 * - Archivo del teléfono: `ruta` es el propio archivo.
 * - `uri`: el original vive en otra aplicación que permite escribir; `ruta` es una copia de trabajo.
 * - `prestado`: llegó de otra aplicación sin permiso de cambio; al guardar pasa a Documentos/LexLeo.
 */
data class Ficha(val ruta: String, val nombre: String, val uri: String? = null, val prestado: Boolean = false, val cuando: Long = System.currentTimeMillis(), val paginas: Int = 0) {
    val archivo get() = File(ruta)
    fun json() = JSONObject().put("ruta", ruta).put("nombre", nombre).put("uri", uri ?: JSONObject.NULL).put("prestado", prestado).put("cuando", cuando).put("paginas", paginas)

    companion object {
        fun de(j: JSONObject) = Ficha(j.getString("ruta"), j.getString("nombre"), j.texto("uri"), j.optBoolean("prestado"), j.optLong("cuando"), j.optInt("paginas"))
    }
}

class Archivos(private val ctx: Context) {
    val carpeta: File get() = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS), "LexLeo")
    private val recibidos = File(ctx.filesDir, "recibidos").apply { mkdirs() }
    private val lista = File(ctx.filesDir, "recientes.json")

    var recientes by mutableStateOf(leer())
        private set

    private fun leer(): List<Ficha> = runCatching { JSONArray(lista.readText()).objetos().map(Ficha::de).filter { it.archivo.exists() } }.getOrDefault(emptyList())

    private fun anotar(v: List<Ficha>) {
        recientes = v.take(60)
        runCatching { lista.writeText(JSONArray(recientes.map { it.json() }).toString()) }
        // Las copias que ya nadie menciona se borran solas.
        val vivos = recientes.map { it.ruta }.toSet()
        recibidos.listFiles()?.flatMap { d -> d.listFiles()?.toList() ?: listOf(d) }?.filter { it.path !in vivos && System.currentTimeMillis() - it.lastModified() > 86_400_000 }?.forEach { it.delete(); it.parentFile?.takeIf { p -> p != recibidos }?.delete() }
    }

    fun recordar(f: Ficha) = anotar(listOf(f.copy(cuando = System.currentTimeMillis())) + recientes.filter { it.ruta != f.ruta })
    fun reemplazar(vieja: Ficha, nueva: Ficha) = anotar(recientes.filter { it.ruta != nueva.ruta || it.ruta == vieja.ruta }.map { if (it.ruta == vieja.ruta) nueva.copy(cuando = it.cuando) else it })
    fun olvidar(f: Ficha) = anotar(recientes.filter { it.ruta != f.ruta })
    fun refrescar() { recientes = recientes.filter { it.archivo.exists() } }

    /** Permiso opcional para ver y guardar cualquier PDF del teléfono. */
    val todo: Boolean get() = Environment.isExternalStorageManager()

    fun todos(): List<Ficha> {
        if (!todo) return emptyList()
        val raiz = Environment.getExternalStorageDirectory()
        return raiz.walkTopDown().onEnter { !it.name.startsWith(".") && it.path != "$raiz/Android/data" && it.path != "$raiz/Android/obb" }
            .filter { it.isFile && it.extension.equals("pdf", true) && it.length() > 0 }.take(5000)
            .map { Ficha(it.path, it.nameWithoutExtension, cuando = it.lastModified()) }.sortedByDescending { it.cuando }.toList()
    }

    // ───────────── Entrada ─────────────

    fun nombreDe(uri: Uri): String {
        val n = runCatching { ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } }.getOrNull()
        return (n ?: uri.lastPathSegment?.substringAfterLast('/') ?: "Documento").replace(Regex("\\.pdf$", RegexOption.IGNORE_CASE), "").ifBlank { "Documento" }
    }

    /** Ruta real de un archivo compartido por otra aplicación, si está al alcance. */
    private fun rutaReal(uri: Uri): File? {
        if (uri.scheme == ContentResolver.SCHEME_FILE) return uri.path?.let(::File)?.takeIf { runCatching { java.io.RandomAccessFile(it, "rw").close() }.isSuccess }
        val f = runCatching {
            if (uri.authority == "com.android.externalstorage.documents") {
                val (vol, resto) = DocumentsContract.getDocumentId(uri).split(":", limit = 2)
                if (vol == "primary") File(Environment.getExternalStorageDirectory(), resto) else File("/storage/$vol/$resto")
            } else {
                ctx.contentResolver.query(uri, arrayOf("_data"), null, null, null)?.use { if (it.moveToFirst()) it.getString(0)?.let(::File) else null }
            }
        }.getOrNull() ?: return null
        val propio = f.path.startsWith(ctx.filesDir.path) || f.path.startsWith(ctx.cacheDir.path)
        // La única prueba fiable es abrirlo de verdad para lectura y escritura.
        return f.takeIf { !propio && it.length() > 0 && runCatching { java.io.RandomAccessFile(it, "rw").close() }.isSuccess }
    }

    fun recibir(uri: Uri, banderas: Int = 0): Ficha {
        rutaReal(uri)?.let { return Ficha(it.path, it.nameWithoutExtension) }
        val r = ctx.contentResolver
        val escribe = Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        val persiste = banderas and Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION != 0 && banderas and escribe != 0 &&
            runCatching { r.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or escribe) }.isSuccess
        val nombre = nombreDe(uri)
        // Cada origen tiene su propia carpeta: abrir dos veces lo mismo no lo duplica.
        val marca = MessageDigest.getInstance("SHA-1").digest(uri.toString().toByteArray()).take(8).joinToString("") { "%02x".format(it) }
        val destino = File(File(recibidos, marca).apply { mkdirs() }, "documento.pdf")
        (r.openInputStream(uri) ?: throw IOException("La otra aplicación no entregó el archivo.")).use { e -> destino.outputStream().use { e.copyTo(it) } }
        if (destino.length() == 0L) throw IOException("El archivo llegó vacío.")
        return Ficha(destino.path, nombre, if (persiste) uri.toString() else null, prestado = !persiste)
    }

    // ───────────── Salida ─────────────

    fun limpio(n: String) = n.replace(Regex("[\\\\/:*?\"<>|\\x00-\\x1f]"), " ").replace(Regex("\\s+"), " ").trim().trimEnd('.').take(120).ifBlank { "Documento" }

    fun libre(dir: File, nombre: String): File {
        val n = limpio(nombre)
        var f = File(dir, "$n.pdf")
        var i = 2
        while (f.exists()) f = File(dir, "$n (${i++}).pdf")
        return f
    }

    fun nuevo(nombre: String): File = libre(carpeta.apply { if (!exists() && !mkdirs()) throw IOException("No se pudo crear la carpeta Documentos/LexLeo.") }, nombre)

    fun avisar(vararg f: File) = MediaScannerConnection.scanFile(ctx, f.map { it.path }.toTypedArray(), null, null)

    /** Lleva `contenido` (un archivo ya terminado) al lugar que corresponde. Devuelve la ficha resultante. */
    fun poner(f: Ficha, contenido: File): Ficha {
        when {
            f.uri != null -> {
                contenido.copyTo(f.archivo, true)
                val s = ctx.contentResolver.openOutputStream(Uri.parse(f.uri), "wt") ?: throw IOException("El lugar original no aceptó el cambio.")
                s.use { o -> contenido.inputStream().use { it.copyTo(o) } }
                return f
            }
            f.prestado -> {
                val d = nuevo(f.nombre)
                contenido.copyTo(d, true)
                avisar(d)
                return Ficha(d.path, d.nameWithoutExtension, paginas = f.paginas).also { reemplazar(f, it) }
            }
            else -> {
                reemplazarArchivo(contenido, f.archivo)
                avisar(f.archivo)
                return f
            }
        }
    }

    /** Escribe al lado y cambia de nombre: un corte a medias nunca daña el archivo. */
    private fun reemplazarArchivo(de: File, a: File) {
        val tmp = File(a.parentFile, ".${a.name}.lexleo")
        val bien = runCatching {
            tmp.outputStream().use { o -> de.inputStream().use { it.copyTo(o) }; o.fd.sync() }
            tmp.renameTo(a)
        }.getOrDefault(false)
        if (!bien) {
            tmp.delete()
            de.copyTo(a, true)
        }
    }

    fun copia(f: Ficha, contenido: File, nombre: String): Ficha {
        val dir = f.archivo.parentFile.takeIf { !f.prestado && f.uri == null && it?.canWrite() == true }
        val d = if (dir != null) runCatching { libre(dir, nombre).also { contenido.copyTo(it) } }.getOrNull() else null
        val r = d ?: nuevo(nombre).also { contenido.copyTo(it, true) }
        avisar(r)
        return Ficha(r.path, r.nameWithoutExtension, paginas = f.paginas)
    }

    /** Cambia el nombre sin cerrar el documento. */
    fun renombrar(f: Ficha, nombre: String): Ficha {
        val n = limpio(nombre)
        if (n == f.nombre) return f
        val r = when {
            f.uri != null -> {
                val u = DocumentsContract.renameDocument(ctx.contentResolver, Uri.parse(f.uri), "$n.pdf") ?: throw IOException("Ese lugar no permite cambiar el nombre.")
                f.copy(nombre = nombreDe(u), uri = u.toString())
            }
            f.prestado -> f.copy(nombre = n)
            else -> {
                val d = File(f.archivo.parentFile, "$n.pdf")
                // En el teléfono, cambiar solo mayúsculas apunta al mismo archivo.
                if (d.exists() && !d.name.equals(f.archivo.name, true)) throw IOException("Ya existe un archivo con ese nombre.")
                if (!f.archivo.renameTo(d)) throw IOException("El teléfono no permitió cambiar el nombre de este archivo.")
                avisar(f.archivo, d)
                f.copy(ruta = d.path, nombre = n)
            }
        }
        reemplazar(f, r)
        return r
    }

    fun eliminar(f: Ficha): Boolean {
        val bien = if (f.uri != null) runCatching { DocumentsContract.deleteDocument(ctx.contentResolver, Uri.parse(f.uri)) }.getOrDefault(false) else f.archivo.delete()
        if (bien) {
            f.archivo.delete()
            avisar(f.archivo)
            olvidar(f)
        }
        return bien
    }

    /** Dirección temporal para que otra aplicación lea el documento, con su nombre visible. */
    fun compartible(f: Ficha): Uri {
        val a = if (f.archivo.nameWithoutExtension == f.nombre) f.archivo else {
            val d = File(ctx.cacheDir, "compartir").apply { mkdirs() }
            d.listFiles()?.filter { System.currentTimeMillis() - it.lastModified() > 86_400_000 }?.forEach { it.delete() }
            f.archivo.copyTo(File(d, "${limpio(f.nombre)}.pdf"), true)
        }
        return FileProvider.getUriForFile(ctx, "com.bernardofunes.lexleo.archivos", a)
    }
}

fun peso(b: Long): String = when {
    b < 1024 -> "$b B"
    b < 1024 * 1024 -> "${b / 1024} KB"
    else -> String.format(java.util.Locale.US, "%.1f MB", b / 1048576.0)
}

fun fecha(ms: Long): String {
    val es = java.util.Locale.forLanguageTag("es")
    val hoy = java.time.LocalDate.now()
    val d = java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.systemDefault())
    return when (d.toLocalDate()) {
        hoy -> "Hoy, " + d.format(java.time.format.DateTimeFormatter.ofPattern("H:mm", es))
        hoy.minusDays(1) -> "Ayer, " + d.format(java.time.format.DateTimeFormatter.ofPattern("H:mm", es))
        else -> d.format(java.time.format.DateTimeFormatter.ofPattern(if (d.year == hoy.year) "d MMM" else "d MMM yyyy", es))
    }
}
