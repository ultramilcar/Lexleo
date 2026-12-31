package com.bernardofunes.lexleo

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import org.json.JSONArray
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** Actualizaciones publicadas en GitHub con la etiqueta `android-vX.Y.Z`. */
class Version(val numero: String, val notas: String, val enlace: String, val bytes: Long, val huella: String)

sealed interface Estado {
    data object Quieto : Estado
    data object Buscando : Estado
    data object AlDia : Estado
    data class Hay(val v: Version) : Estado
    data class Bajando(val v: Version, val parte: Float) : Estado
    data object Instalando : Estado
    data class Fallo(val motivo: String) : Estado
}

object Actualizar {
    private const val LISTA = "https://api.github.com/repos/ultramilcar/Lexleo/releases?per_page=30"

    private fun partes(v: String) = v.split(".").map { it.toIntOrNull() ?: 0 }.let { it + List(maxOf(0, 3 - it.size)) { 0 } }
    fun mayor(a: String, b: String): Boolean {
        val (x, y) = partes(a) to partes(b)
        return (0..2).firstOrNull { x[it] != y[it] }?.let { x[it] > y[it] } ?: false
    }

    fun elegir(json: String, actual: String): Version? = JSONArray(json).objetos()
        .filter { !it.optBoolean("draft") && !it.optBoolean("prerelease") && it.optString("tag_name").startsWith("android-v") }
        .mapNotNull { r ->
            val a = r.getJSONArray("assets").objetos().firstOrNull { it.optString("name").endsWith(".apk") } ?: return@mapNotNull null
            val h = a.texto("digest")?.removePrefix("sha256:") ?: return@mapNotNull null
            Version(r.getString("tag_name").removePrefix("android-v"), r.optString("body").trim(), a.getString("browser_download_url"), a.optLong("size"), h)
        }
        .filter { mayor(it.numero, actual) }
        .maxWithOrNull { a, b -> if (mayor(a.numero, b.numero)) 1 else if (mayor(b.numero, a.numero)) -1 else 0 }

    fun buscar(): Version? {
        val c = URL(LISTA).openConnection() as HttpURLConnection
        c.connectTimeout = 12_000; c.readTimeout = 12_000
        c.setRequestProperty("Accept", "application/vnd.github+json")
        c.setRequestProperty("User-Agent", "LexLeo")
        try {
            if (c.responseCode != 200) throw IOException("GitHub respondió ${c.responseCode}.")
            return elegir(c.inputStream.bufferedReader().readText(), BuildConfig.VERSION_NAME)
        } finally { c.disconnect() }
    }

    fun bajar(ctx: Context, v: Version, avance: (Float) -> Unit): File {
        val f = File(File(ctx.cacheDir, "nueva").apply { deleteRecursively(); mkdirs() }, "LexLeo.apk")
        val c = URL(v.enlace).openConnection() as HttpURLConnection
        c.connectTimeout = 15_000; c.readTimeout = 30_000
        val md = MessageDigest.getInstance("SHA-256")
        try {
            c.inputStream.use { e ->
                f.outputStream().use { s ->
                    val b = ByteArray(1 shl 16)
                    var t = 0L
                    while (true) {
                        val n = e.read(b)
                        if (n < 0) break
                        s.write(b, 0, n); md.update(b, 0, n); t += n
                        if (v.bytes > 0) avance((t.toFloat() / v.bytes).coerceIn(0f, 1f))
                    }
                }
            }
        } finally { c.disconnect() }
        val h = md.digest().joinToString("") { "%02x".format(it) }
        if (!h.equals(v.huella, true)) { f.delete(); throw IOException("La descarga llegó incompleta o alterada; no se instaló.") }
        return f
    }

    /** Android comprueba que la firma sea la misma de la versión instalada. */
    fun instalar(ctx: Context, apk: File) {
        val pi = ctx.packageManager.packageInstaller
        val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(ctx.packageName)
            setSize(apk.length())
            if (android.os.Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = pi.createSession(p)
        pi.openSession(id).use { s ->
            s.openWrite("lexleo", 0, apk.length()).use { o -> apk.inputStream().use { it.copyTo(o) }; s.fsync(o) }
            val i = Intent(ctx, Instalado::class.java)
            s.commit(PendingIntent.getBroadcast(ctx, id, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE).intentSender)
        }
    }
}

/** Respuesta del instalador de Android: pide confirmación o informa el resultado. */
class Instalado : BroadcastReceiver() {
    override fun onReceive(ctx: Context, i: Intent) {
        when (val e = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val c = i.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
                ctx.startActivity(c.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            PackageInstaller.STATUS_SUCCESS -> aviso(Estado.AlDia)
            PackageInstaller.STATUS_FAILURE_ABORTED -> aviso(Estado.Quieto)
            else -> aviso(Estado.Fallo("Android no instaló la actualización (código $e)."))
        }
    }

    companion object {
        var aviso: (Estado) -> Unit = {}
    }
}
