package com.bernardofunes.lexleo

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/** Aplicación del Banco Central de Reserva que guarda el certificado en la nube y firma. */
const val FIRMA365 = "com.bit4id.bcr"

private fun Activity.tieneFirma365() = packageManager.getLaunchIntentForPackage(FIRMA365) != null || runCatching { packageManager.getPackageInfo(FIRMA365, 0) }.isSuccess

/** Entrega el PDF a Firma365 por el camino que esa aplicación acepte. */
private fun Activity.mandarAFirmar(app: App, f: Ficha): Boolean {
    val u = app.archivos.compartible(f)
    val base = { a: String -> Intent(a).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION).setPackage(FIRMA365).apply { clipData = ClipData.newRawUri(null, u) } }
    val caminos = listOf(
        base(Intent.ACTION_SEND).setType("application/pdf").putExtra(Intent.EXTRA_STREAM, u),
        base(Intent.ACTION_VIEW).setDataAndType(u, "application/pdf"),
    )
    for (i in caminos) {
        if (packageManager.queryIntentActivities(i, 0).isEmpty()) continue
        if (runCatching { startActivity(i) }.isSuccess) return true
    }
    return false
}

@Composable
fun HojaFirmar(app: App, d: Documento, cerrar: () -> Unit) {
    val act = LocalActivity.current ?: return
    val tiene = remember { act.tieneFirma365() }
    var sinCamino by remember { mutableStateOf(false) }
    Hoja(cerrar) {
        Titulo("Firmar con tu certificado del BCR")
        Column(Modifier.verticalScroll(rememberScrollState())) {
            if (!tiene) {
                Texto("Para firmar desde el teléfono, el BCR usa su aplicación Firma365. Ahí está tu certificado y ahí escribes tu contraseña; LexLeo nunca la ve.", Modifier.padding(6.dp), 13.5.sp, T.suave)
                Spacer(Modifier.height(14.dp))
                Boton("Instalar Firma365", Modifier.fillMaxWidth(), Ic.DOWNLOAD_SIMPLE) {
                    runCatching { act.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$FIRMA365"))) }
                        .onFailure { runCatching { act.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=$FIRMA365"))) } }
                }
            } else {
                Paso("1", "LexLeo le entrega el documento a Firma365.")
                Paso("2", "Ahí ubicas tu firma y escribes tu contraseña.")
                Paso("3", "Al terminar, comparte el documento firmado con LexLeo. Se comprueba y se guarda en su lugar.")
                if (sinCamino) Texto("Firma365 no aceptó el documento directamente. Ábrela y elige el archivo desde ahí: ${d.ficha.archivo.parentFile?.name}/${d.ficha.archivo.name}", Modifier.padding(6.dp), 12.5.sp, T.aviso)
                Spacer(Modifier.height(14.dp))
                Boton(if (sinCamino) "Abrir Firma365" else "Continuar en Firma365", Modifier.fillMaxWidth(), Ic.SIGNATURE) {
                    val enviar = {
                        val f = d.ficha
                        app.ponerEspera(Espera(f.ruta, f.nombre, System.currentTimeMillis()))
                        if (sinCamino) { act.packageManager.getLaunchIntentForPackage(FIRMA365)?.let { act.startActivity(it) }; cerrar() }
                        else if (act.mandarAFirmar(app, f)) cerrar() else sinCamino = true
                    }
                    if (d.cambiado) app.guardar(d) { enviar() } else enviar()
                }
            }
            if (d.firmas.isNotEmpty()) Texto("Este documento ya tiene ${if (d.firmas.size == 1) "una firma" else "${d.firmas.size} firmas"}; la tuya se agrega sin invalidarlas.", Modifier.padding(start = 6.dp, end = 6.dp, top = 12.dp), 12.sp, T.suave)
        }
    }
}

@Composable
private fun Paso(n: String, t: String) = Row(Modifier.padding(horizontal = 6.dp, vertical = 7.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    Box(Modifier.size(28.dp).clip(CircleShape).background(T.alto), Alignment.Center) { Texto(n, tam = 12.5.sp, peso = FontWeight.Medium) }
    Texto(t, Modifier.weight(1f), 13.5.sp)
}

@Composable
fun PreguntaFirmado(app: App) {
    val e = app.espera ?: return
    val abrir = abridor(app)
    Hoja({ app.preguntaFirmado = false }) {
        Titulo("¿Ya firmaste el documento?")
        Texto("“${e.nombre}”. Elige el archivo que guardó Firma365; LexLeo comprobará la firma y lo dejará en su lugar.", Modifier.padding(horizontal = 6.dp), 13.5.sp, T.suave)
        Spacer(Modifier.height(16.dp))
        Boton("Elegir el documento firmado", Modifier.fillMaxWidth(), Ic.SEAL_CHECK) { app.preguntaFirmado = false; abrir() }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            Boton("Todavía no", Modifier.weight(1f), principal = false) { app.preguntaFirmado = false }
            Boton("No lo firmaré", Modifier.weight(1f), principal = false) { app.preguntaFirmado = false; app.ponerEspera(null) }
        }
    }
}

@Composable
fun HojaFirmas(d: Documento, cerrar: () -> Unit) = Hoja(cerrar) {
    Titulo(if (d.firmas.size == 1) "Firma del documento" else "Firmas del documento")
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (d.firmas.isEmpty()) Texto(if (d.analizado) "Este documento no tiene firmas electrónicas." else "Revisando…", Modifier.padding(6.dp), color = T.suave)
        d.firmas.forEachIndexed { i, f ->
            val posterior = i == d.firmas.lastIndex && !f.todo
            val (ic, col, t) = when {
                f.integra == false -> Triple(Ic.X_CIRCLE, T.mal, "El contenido firmado fue alterado")
                f.integra == null -> Triple(Ic.WARNING, T.aviso, "No se pudo comprobar esta firma")
                posterior -> Triple(Ic.WARNING, T.aviso, "Firma íntegra, con cambios agregados después")
                !f.bcr -> Triple(Ic.SEAL_CHECK, T.aviso, "Firma íntegra, de otro emisor")
                f.vigente == false -> Triple(Ic.WARNING, T.aviso, "Certificado fuera de vigencia al firmar")
                else -> Triple(Ic.SEAL_CHECK, T.bien, "Firma válida")
            }
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(T.alto.copy(alpha = .55f)).padding(16.dp), Arrangement.spacedBy(14.dp)) {
                Icono(ic, 28.dp, col)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Texto(f.nombre, tam = 14.5.sp, peso = FontWeight.Medium)
                    if (f.titulo.isNotBlank()) Texto(f.titulo, tam = 12.sp, color = T.suave)
                    Texto(t, tam = 12.5.sp, color = col)
                    f.cuando?.let { Texto("Firmado el $it" + if (f.sello) ", con sello de tiempo" else "", tam = 12.sp, color = T.suave) }
                    Texto(if (f.bcr) "Emitido por el Banco Central de Reserva" else if (f.emisor.isBlank()) "Emisor desconocido" else "Emisor: ${f.emisor}", tam = 12.sp, color = T.suave)
                    f.vigente?.let { Texto(if (it) "Certificado vigente en la fecha de la firma" else "Certificado fuera de vigencia en la fecha de la firma", tam = 12.sp, color = T.suave) }
                    f.pag?.let { Texto("Página ${it + 1}", tam = 12.sp, color = T.suave) }
                }
            }
        }
    }
}

@Composable
fun Celebracion(app: App, d: Documento, modifier: Modifier, ver: () -> Unit) {
    val e = remember { Animatable(0f) }
    LaunchedEffect(Unit) { e.animateTo(1f, spring(.55f, 260f)); delay(2600); e.animateTo(0f, tween(220)); app.recienFirmado = false }
    val bien = d.firmas.isEmpty() || d.firmas.all { it.sana }
    Column(
        modifier.graphicsLayer { scaleX = .8f + .2f * e.value; scaleY = scaleX; alpha = e.value.coerceIn(0f, 1f) }.shadow(26.dp, RoundedCornerShape(30.dp)).tocable("Ver la firma", forma = RoundedCornerShape(30.dp)) { app.recienFirmado = false; ver() }.background(T.panel).padding(horizontal = 34.dp, vertical = 26.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally,
    ) {
        Icono(if (bien) Ic.SEAL_CHECK else Ic.WARNING, 58.dp, if (bien) T.bien else T.aviso)
        Texto("Documento firmado", tam = 16.sp, peso = FontWeight.Medium)
        d.firmas.lastOrNull()?.let { Texto(it.nombre, tam = 12.5.sp, color = T.suave) }
    }
}
