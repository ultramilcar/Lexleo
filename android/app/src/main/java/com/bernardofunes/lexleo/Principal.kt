package com.bernardofunes.lexleo

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.graphics.Color as ColorA
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.animation.*
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.IntentCompat
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

class LexLeo : Application()

sealed interface Pantalla {
    data object Inicio : Pantalla
    data object Lector : Pantalla
    data object Camara : Pantalla
    data object Revisar : Pantalla
    data class Recorte(val pagina: Long) : Pantalla
}

/** Documento que está esperando volver firmado de Firma365. */
data class Espera(val ruta: String, val nombre: String, val desde: Long)

class App(ctx: Application) : AndroidViewModel(ctx) {
    val archivos = Archivos(ctx)
    private val pref = ctx.getSharedPreferences("lexleo", 0)
    var claro by mutableStateOf(pref.getBoolean("claro", false)); private set
    var auto by mutableStateOf(pref.getBoolean("auto", true)); private set
    var ppp by mutableIntStateOf(pref.getInt("ppp", 200)); private set
    /** Color de líneas y texto, y aparte el del resaltador: uno oscuro taparía las letras. */
    var color by mutableIntStateOf(pref.getInt("color", 4)); private set
    var resalte by mutableIntStateOf(pref.getInt("resalte", 0)); private set
    fun ponerClaro(v: Boolean) { claro = v; pref.edit().putBoolean("claro", v).apply() }
    fun ponerAuto(v: Boolean) { auto = v; pref.edit().putBoolean("auto", v).apply() }
    fun ponerPpp(v: Int) { ppp = v; pref.edit().putInt("ppp", v).apply() }
    fun colorDe(u: Util) = if (u == Util.Resaltar || u == Util.Ver) resalte else color
    fun ponerColor(u: Util, v: Int) { if (u == Util.Resaltar || u == Util.Ver) { resalte = v; pref.edit().putInt("resalte", v).apply() } else { color = v; pref.edit().putInt("color", v).apply() } }
    /** Cierto solo la primera vez que se pregunta por esa clave. */
    fun primera(k: String): Boolean = !pref.getBoolean("visto-$k", false).also { if (!it) pref.edit().putBoolean("visto-$k", true).apply() }

    val pila = mutableStateListOf<Pantalla>(Pantalla.Inicio)
    val pantalla get() = pila.last()
    fun ir(p: Pantalla) { if (pila.last() != p) pila.add(p) }
    fun atras() { if (pila.size > 1) pila.removeAt(pila.lastIndex) }
    fun soloInicio() { while (pila.size > 1) pila.removeAt(pila.lastIndex) }

    var doc by mutableStateOf<Documento?>(null); private set
    var abriendo by mutableStateOf(false); private set
    var pideClave by mutableStateOf<Pair<Ficha, Boolean>?>(null)
    val escaneo = Escaneo(this)

    // ───────────── Mensajes ─────────────
    class Aviso(val texto: String, val accion: String?, val alTocar: () -> Unit)
    var aviso by mutableStateOf<Aviso?>(null)
    fun decir(t: String, accion: String? = null, alTocar: () -> Unit = {}) { aviso = Aviso(t, accion, alTocar) }

    // ───────────── Abrir ─────────────
    fun abrir(f: Ficha, clave: String? = null, luego: (Documento) -> Unit = {}) {
        if (abriendo) return
        abriendo = true
        viewModelScope.launch {
            try {
                val d = Documento.abrir(f, clave)
                doc?.let { v -> launch(HiloPdf) { v.cerrar() } }
                doc = d
                pideClave = null
                archivos.recordar(f.copy(paginas = d.paginas.size))
                soloInicio()
                ir(Pantalla.Lector)
                launch { d.analizar() }
                luego(d)
            } catch (e: Documento.Companion.ConClave) {
                pideClave = f to e.mala
            } catch (e: Exception) {
                decir(e.message ?: "No se pudo abrir el documento.")
            } finally { abriendo = false }
        }
    }

    fun cerrarDoc() {
        doc?.let { v -> viewModelScope.launch(HiloPdf) { v.cerrar() } }
        doc = null
    }

    fun abrirUri(u: Uri, banderas: Int) {
        viewModelScope.launch {
            try {
                val f = withContext(Dispatchers.IO) { archivos.recibir(u, banderas) }
                // ¿Es el documento que se mandó a firmar?
                val e = espera
                if (e != null && f.ruta != e.ruta && recibirFirmado(f.archivo)) return@launch
                abrir(f)
            } catch (e: Exception) { decir(e.message ?: "No se pudo leer el archivo.") }
        }
    }

    fun recibir(i: Intent) {
        when (i.action) {
            "com.bernardofunes.lexleo.ESCANEAR" -> escanear()
            Intent.ACTION_VIEW, Intent.ACTION_EDIT -> i.data?.let { abrirUri(it, i.flags) }
            Intent.ACTION_SEND -> IntentCompat.getParcelableExtra(i, Intent.EXTRA_STREAM, Uri::class.java)?.let {
                val tipo = i.type ?: getApplication<Application>().contentResolver.getType(it) ?: ""
                if (tipo.startsWith("image/")) importar(listOf(it)) else abrirUri(it, i.flags)
            }
            Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(i, Intent.EXTRA_STREAM, Uri::class.java)?.let { importar(it) }
        }
    }

    // ───────────── Escáner ─────────────
    fun escanear() { soloInicio(); if (escaneo.paginas.isNotEmpty()) ir(Pantalla.Revisar); ir(Pantalla.Camara) }
    fun importar(v: List<Uri>) {
        if (v.isEmpty()) return
        if (pantalla !is Pantalla.Revisar) { soloInicio(); ir(Pantalla.Revisar) }
        escaneo.importar(v)
    }

    // ───────────── Guardar ─────────────
    private val paso get() = File(getApplication<Application>().cacheDir, "paso-${System.nanoTime()}.pdf")

    private suspend fun terminado(d: Documento): File = withContext(HiloPdf) {
        val t = paso
        Nucleo.guardar(d.id, d.marcasJson(), d.quitarJson(), t.path)?.let { throw java.io.IOException(it) }
        t
    }

    private suspend fun recargar(d: Documento, f: Ficha) {
        val (id, p) = withContext(HiloPdf) { Documento.leerApertura(JSONObject(Nucleo.abrir(f.ruta, d.clave) ?: "{}")) }
        d.ficha = f
        d.limpiarCambios()
        d.bytes = f.archivo.length()
        withContext(HiloPdf) { }
        d.mostrar(id, p)
        d.analizar()
    }

    fun guardar(d: Documento, copia: String? = null, luego: () -> Unit = {}) {
        if (d.ocupado != null) return
        d.ocupado = "Guardando…"
        viewModelScope.launch {
            try {
                val t = terminado(d)
                val antes = d.ficha
                val f = withContext(Dispatchers.IO) { (if (copia == null) archivos.poner(antes, t) else archivos.copia(antes, t, copia)).also { t.delete() } }
                archivos.recordar(f.copy(paginas = d.paginas.size))
                recargar(d, f)
                decir(if (copia != null) "Copia guardada: ${f.nombre}" else if (antes.prestado) "Guardado en Documentos/LexLeo" else "Guardado")
                luego()
            } catch (e: Exception) { decir(e.message ?: "No se pudo guardar.") } finally { d.ocupado = null }
        }
    }

    /** Al quitar una marca que ya estaba en el archivo hay que volver a dibujar sin ella. */
    fun redibujar(d: Documento) {
        viewModelScope.launch {
            val r = withContext(HiloPdf) { runCatching { Documento.leerApertura(JSONObject(if (d.quitar.isEmpty()) Nucleo.abrir(d.ficha.ruta, d.clave) ?: "{}" else Nucleo.sinMarcas(d.id, d.quitarJson()) ?: "{}")) } }
            r.onSuccess { (id, p) -> d.mostrar(id, p) }.onFailure { d.deshacer(); decir("No se pudo quitar esa marca.") }
        }
    }

    fun renombrar(f: Ficha, n: String) {
        viewModelScope.launch {
            try {
                val r = withContext(Dispatchers.IO) { archivos.renombrar(f, n) }
                doc?.let { if (it.ficha.ruta == f.ruta) it.ficha = r }
                espera?.let { if (it.ruta == f.ruta) ponerEspera(it.copy(ruta = r.ruta, nombre = r.nombre)) }
            } catch (e: Exception) { decir(e.message ?: "No se pudo cambiar el nombre.") }
        }
    }

    // ───────────── Firma con Firma365 ─────────────
    var espera by mutableStateOf(pref.getString("espera", null)?.let { runCatching { JSONObject(it) }.getOrNull() }?.let { Espera(it.getString("ruta"), it.getString("nombre"), it.getLong("desde")) }); private set
    var preguntaFirmado by mutableStateOf(false)
    var recienFirmado by mutableStateOf(false)
    fun ponerEspera(e: Espera?) {
        espera = e
        pref.edit().putString("espera", e?.let { JSONObject().put("ruta", it.ruta).put("nombre", it.nombre).put("desde", it.desde).toString() }).apply()
    }

    /** Si el archivo es la continuación firmada del que se envió, lo guarda en su lugar y lo abre. */
    suspend fun recibirFirmado(a: File): Boolean {
        val e = espera ?: return false
        val origen = File(e.ruta)
        if (!origen.exists()) { ponerEspera(null); return false }
        val r = JSONObject(withContext(HiloPdf) { Nucleo.comparar(e.ruta, a.path) } ?: "{}")
        if (!r.optBoolean("continua") || r.optInt("firmas") <= r.optInt("antes")) return false
        val ficha = archivos.recientes.firstOrNull { it.ruta == e.ruta } ?: Ficha(e.ruta, e.nombre)
        val f = withContext(Dispatchers.IO) { archivos.poner(ficha, a) }
        ponerEspera(null)
        preguntaFirmado = false
        abrir(f) { recienFirmado = true }
        return true
    }

    /** Con permiso para ver los archivos, LexLeo encuentra solo el documento firmado. */
    fun volver() {
        val e = espera ?: return
        if (System.currentTimeMillis() - e.desde < 4000) return
        viewModelScope.launch {
            if (archivos.todo) {
                val v = withContext(Dispatchers.IO) { val n = File(e.ruta).length(); archivos.todos().filter { it.cuando >= e.desde && it.ruta != e.ruta && it.archivo.length() > n }.take(12) }
                for (f in v) if (recibirFirmado(f.archivo)) return@launch
            }
            preguntaFirmado = true
        }
    }

    // ───────────── Actualizaciones ─────────────
    var version by mutableStateOf<Estado>(Estado.Quieto)
    fun revisar(callado: Boolean = false) {
        if (version is Estado.Buscando || version is Estado.Bajando) return
        if (!callado) version = Estado.Buscando
        viewModelScope.launch {
            version = withContext(Dispatchers.IO) { runCatching { Actualizar.buscar() } }.fold(
                { v -> pref.edit().putLong("revisado", System.currentTimeMillis()).apply(); v?.let { Estado.Hay(it) } ?: if (callado) Estado.Quieto else Estado.AlDia },
                { e -> android.util.Log.w("LexLeo", "actualizaciones", e); if (callado) Estado.Quieto else Estado.Fallo(if (e.message?.startsWith("GitHub") == true) "${e.message} Inténtalo más tarde." else "No se pudo consultar. Revisa la conexión a internet.") },
            )
        }
    }
    fun actualizar(v: Version) {
        version = Estado.Bajando(v, 0f)
        viewModelScope.launch {
            try {
                val f = withContext(Dispatchers.IO) { Actualizar.bajar(getApplication(), v) { version = Estado.Bajando(v, it) } }
                version = Estado.Instalando
                withContext(Dispatchers.IO) { Actualizar.instalar(getApplication(), f) }
            } catch (e: Exception) { version = Estado.Fallo(e.message ?: "No se pudo descargar.") }
        }
    }
    init {
        Instalado.aviso = { viewModelScope.launch { version = it } }
        if (System.currentTimeMillis() - pref.getLong("revisado", 0) > 20 * 3_600_000L) revisar(callado = true)
    }
}

class Principal : ComponentActivity() {
    private val app: App by viewModels()

    override fun onCreate(e: Bundle?) {
        installSplashScreen()
        super.onCreate(e)
        if (e == null) intent?.let { app.recibir(it) }
        setContent {
            val claro = app.claro && app.pantalla !is Pantalla.Camara
            LaunchedEffect(claro) {
                val s = if (claro) SystemBarStyle.light(ColorA.TRANSPARENT, ColorA.TRANSPARENT) else SystemBarStyle.dark(ColorA.TRANSPARENT)
                enableEdgeToEdge(s, s)
                if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
            }
            Tema(app.claro) { Todo(app) }
        }
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        setIntent(i)
        app.recibir(i)
    }

    override fun onResume() {
        super.onResume()
        app.archivos.refrescar()
        app.volver()
    }
}

@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun Todo(app: App) {
    Box(Modifier.fillMaxSize().background(T.lectura).semantics { testTagsAsResourceId = true }) {
        BackHandler(app.pila.size > 1) { app.atras() }
        AnimatedContent(
            app.pantalla,
            transitionSpec = {
                val entra = app.pila.size >= 2 && targetState != Pantalla.Inicio
                (fadeIn(tween(220, 40)) + scaleIn(tween(260), if (entra) .96f else 1.03f)) togetherWith fadeOut(tween(140))
            },
            contentKey = { it::class }, label = "pantalla",
        ) { p ->
            when (p) {
                Pantalla.Inicio -> Inicio(app)
                Pantalla.Lector -> app.doc?.let { Lector(app, it) } ?: LaunchedEffect(Unit) { app.soloInicio() }
                Pantalla.Camara -> Camara(app)
                Pantalla.Revisar -> Revisar(app)
                is Pantalla.Recorte -> Recorte(app, p.pagina)
            }
        }
        if (app.abriendo) Box(Modifier.align(Alignment.Center).clip(RoundedCornerShape(22.dp)).background(T.panel).padding(22.dp)) { Girando(30.dp) }
        app.pideClave?.let { (f, mala) -> PedirClave(app, f, mala) }
        if (app.preguntaFirmado) PreguntaFirmado(app)
        AvisoAbajo(app, Modifier.align(Alignment.BottomCenter))
    }
}

@Composable
private fun PedirClave(app: App, f: Ficha, mala: Boolean) {
    var c by remember { mutableStateOf("") }
    val abrir = { if (c.isNotEmpty()) app.abrir(f, c) }
    Dialogo("Documento protegido", { app.pideClave = null }, "Abrir", { abrir() }, activo = c.isNotEmpty()) {
        Texto(if (mala) "Esa contraseña no es correcta. Inténtalo de nuevo." else "“${f.nombre}” necesita su contraseña para abrirse.", color = if (mala) T.mal else T.suave)
        Campo(c, { c = it }, pista = "Contraseña", clave = true) { abrir() }
    }
}

@Composable
private fun AvisoAbajo(app: App, modifier: Modifier) {
    val a = app.aviso
    LaunchedEffect(a) { if (a != null) { delay(if (a.accion != null) 6500 else 3600); if (app.aviso === a) app.aviso = null } }
    var ultimo by remember { mutableStateOf(a) }
    if (a != null) ultimo = a
    AnimatedVisibility(a != null, modifier.windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 18.dp).padding(bottom = 92.dp), enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut() + slideOutVertically { it / 2 }) {
        ultimo?.let { u ->
            Row(
                Modifier.clip(RoundedCornerShape(18.dp)).background(T.principal).padding(start = 18.dp, end = if (u.accion != null) 6.dp else 18.dp, top = 4.dp, bottom = 4.dp).heightIn(min = 44.dp).semantics { liveRegion = LiveRegionMode.Polite },
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
            ) {
                Texto(u.texto, Modifier.weight(1f, false).padding(vertical = 6.dp), 13.5.sp, T.sobrePrincipal)
                u.accion?.let { x -> Box(Modifier.tocable(x) { app.aviso = null; u.alTocar() }.padding(horizontal = 14.dp, vertical = 10.dp)) { Texto(x, tam = 13.5.sp, color = T.sobrePrincipal, peso = androidx.compose.ui.text.font.FontWeight.SemiBold) } }
            }
        }
    }
}

fun Activity.compartir(app: App, f: Ficha) {
    runCatching {
        val u = app.archivos.compartible(f)
        startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("application/pdf").putExtra(Intent.EXTRA_STREAM, u).putExtra(Intent.EXTRA_SUBJECT, f.nombre).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).apply { clipData = android.content.ClipData.newRawUri(null, u) }, null))
    }.onFailure { app.decir("No se pudo compartir el documento.") }
}
