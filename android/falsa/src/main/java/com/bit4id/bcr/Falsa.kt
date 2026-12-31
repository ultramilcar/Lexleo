package com.bit4id.bcr

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Environment
import android.widget.TextView
import java.io.File

/** Recibe el PDF y lo deja en Descargas; la prueba lo firma desde la computadora. */
class Falsa : Activity() {
    override fun onCreate(e: Bundle?) {
        super.onCreate(e)
        @Suppress("DEPRECATION")
        val u = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
        val t = TextView(this).apply { textSize = 20f; setPadding(60, 300, 60, 0) }
        setContentView(t)
        if (u == null) { t.text = "Sin documento"; return }
        val f = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "recibido.pdf")
        contentResolver.openInputStream(u)!!.use { i -> f.outputStream().use { i.copyTo(it) } }
        t.text = "Recibido: ${f.length()}"
    }
}
