package com.bernardofunes.lexleo

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.provider.Settings
import android.util.LruCache
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private val miniaturas = LruCache<String, Pair<Bitmap, Int>>(80)

@Composable
private fun miniatura(f: Ficha, ancho: Int): Pair<Bitmap, Int>? {
    val k = "${f.ruta}|${f.archivo.lastModified()}|$ancho"
    return produceState(miniaturas.get(k), k) { if (value == null) value = withContext(HiloPdf) { Documento.miniatura(f.archivo, ancho) }?.also { miniaturas.put(k, it) } }.value
}

@Composable
fun abridor(app: App): () -> Unit {
    val l = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val d = r.data
        if (r.resultCode == Activity.RESULT_OK && d?.data != null) app.abrirUri(d.data!!, d.flags or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
    }
    return {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        runCatching { l.launch(i) }.onFailure { app.decir("Este teléfono no tiene explorador de archivos.") }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Inicio(app: App) {
    var ajustes by remember { mutableStateOf(false) }
    var todos by remember { mutableStateOf(false) }
    var filtro by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf<Ficha?>(null) }
    var previa by remember { mutableStateOf<Ficha?>(null) }
    var lista by remember { mutableStateOf<List<Ficha>?>(null) }
    val abrir = abridor(app)
    val toque = LocalHapticFeedback.current
    var permiso by remember { mutableStateOf(app.archivos.todo) }
    val alVolver = androidx.lifecycle.compose.LocalLifecycleOwner.current
    LaunchedEffect(alVolver) { alVolver.lifecycle.currentStateFlow.collect { if (it == androidx.lifecycle.Lifecycle.State.RESUMED) permiso = app.archivos.todo } }
    LaunchedEffect(todos, permiso, app.archivos.recientes) { if (todos && permiso) lista = withContext(Dispatchers.IO) { app.archivos.todos() } }

    val base = if (todos) lista else app.archivos.recientes
    val docs = base?.let { v -> filtro?.trim()?.takeIf { it.isNotEmpty() }?.let { q -> v.filter { plegar(it.nombre).contains(plegar(q)) } } ?: v }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = WindowInsets.safeDrawing.asPaddingValues().let { PaddingValues(18.dp, it.calculateTopPadding() + 10.dp, 18.dp, it.calculateBottomPadding() + 24.dp) }) {
        item {
            Row(Modifier.fillMaxWidth().padding(start = 4.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Text("LexLeo", fontFamily = LocalLetras.current.elegante, fontWeight = FontWeight.SemiBold, fontStyle = androidx.compose.ui.text.font.FontStyle.Italic, fontSize = 34.sp, color = T.texto)
                BotonIcono(Ic.GEAR_SIX, "Ajustes") { ajustes = true }
            }
            Spacer(Modifier.height(18.dp))
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
                Accion(Ic.SCAN, "Escanear", "Cámara o galería", true, Modifier.weight(1f)) { app.escanear() }
                Accion(Ic.FOLDER_OPEN, "Abrir PDF", "Desde el teléfono", false, Modifier.weight(1f), abrir)
            }
        }
        if (app.escaneo.paginas.isNotEmpty()) item {
            val n = app.escaneo.paginas.size
            Tarjeta(Ic.FILES, "Escaneo sin terminar", if (n == 1) "1 página" else "$n páginas", "Continuar") { app.ir(Pantalla.Revisar) }
        }
        app.espera?.let { e -> item { Tarjeta(Ic.SIGNATURE, "Esperando la firma", e.nombre, "Ya lo firmé", { app.ponerEspera(null) }) { app.preguntaFirmado = true } } }
        (app.version as? Estado.Hay)?.let { h -> item { Tarjeta(Ic.DOWNLOAD_SIMPLE, "LexLeo ${h.v.numero} disponible", peso(h.v.bytes), "Actualizar") { ajustes = true; app.actualizar(h.v) } } }
        item {
            Row(Modifier.fillMaxWidth().padding(top = 28.dp, bottom = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Pastilla("Recientes", !todos) { todos = false }
                Pastilla("Todos los PDF", todos) { todos = true }
                Spacer(Modifier.weight(1f))
                BotonIcono(if (filtro == null) Ic.MAGNIFYING_GLASS else Ic.X, if (filtro == null) "Buscar por nombre" else "Cerrar búsqueda") { filtro = if (filtro == null) "" else null }
            }
            AnimatedVisibility(filtro != null) { Campo(filtro ?: "", { filtro = it }, Modifier.padding(bottom = 8.dp), "Nombre del documento") }
        }
        when {
            todos && !permiso -> item { PermisoArchivos() }
            docs == null -> item { Box(Modifier.fillMaxWidth().padding(40.dp), Alignment.Center) { Girando() } }
            docs.isEmpty() -> item {
                Column(Modifier.fillMaxWidth().padding(vertical = 46.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Icono(Ic.FILE_PDF, 44.dp, T.suave)
                    Texto(if (!filtro.isNullOrBlank()) "Ningún documento con ese nombre" else "Aquí aparecerán tus documentos", color = T.suave)
                }
            }
            else -> items(docs, key = { it.ruta }) { f ->
                Renglon(f, Modifier.animateItem(), { app.abrir(f) }, { toque.performHapticFeedback(HapticFeedbackType.LongPress); previa = f }) { menu = f }
            }
        }
    }
    menu?.let { f -> MenuDoc(app, f, !todos) { menu = null; if (todos) lista = null } }
    previa?.let { f -> Previa(app, f) { previa = null } }
    if (ajustes) Ajustes(app) { ajustes = false }
}

fun plegar(s: String) = java.text.Normalizer.normalize(s, java.text.Normalizer.Form.NFD).replace(Regex("\\p{Mn}+"), "").lowercase()

@Composable
private fun Accion(icono: String, titulo: String, detalle: String, principal: Boolean, modifier: Modifier, alTocar: () -> Unit) {
    val (f, t) = if (principal) T.principal to T.sobrePrincipal else T.panel to T.texto
    Column(modifier.tocable(titulo, forma = RoundedCornerShape(24.dp), alTocar = alTocar).background(f).padding(18.dp)) {
        Icono(icono, 32.dp, t)
        Spacer(Modifier.height(22.dp))
        Texto(titulo, tam = 16.sp, color = t, peso = FontWeight.Medium)
        Texto(detalle, tam = 12.sp, color = t.copy(alpha = .72f))
    }
}

@Composable
private fun Tarjeta(icono: String, titulo: String, detalle: String, accion: String, quitar: (() -> Unit)? = null, alTocar: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(top = 12.dp).clip(RoundedCornerShape(20.dp)).background(T.panel).padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = 8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Icono(icono, 24.dp, T.aviso)
        Column(Modifier.weight(1f)) {
            Texto(titulo, tam = 13.5.sp, peso = FontWeight.Medium, lineas = 1)
            Texto(detalle, tam = 12.sp, color = T.suave, lineas = 1)
        }
        Box(Modifier.tocable(accion, alTocar = alTocar).background(T.alto).padding(horizontal = 14.dp, vertical = 9.dp)) { Texto(accion, tam = 12.5.sp, peso = FontWeight.Medium, lineas = 1) }
        quitar?.let { BotonIcono(Ic.X, "Descartar", tam = 17.dp, color = T.suave, alTocar = it) }
    }
}

@Composable
private fun PermisoArchivos() {
    val act = LocalActivity.current
    Column(Modifier.fillMaxWidth().padding(top = 8.dp).clip(RoundedCornerShape(24.dp)).background(T.panel).padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Texto("Ver todos los PDF del teléfono", tam = 16.sp, peso = FontWeight.Medium)
        Texto("Con este permiso, LexLeo muestra aquí todos tus PDF, guarda los cambios sobre el mismo archivo y encuentra solo los documentos que firmes en Firma365. Nada sale del teléfono.", tam = 13.sp, color = T.suave)
        Boton("Dar permiso", Modifier.fillMaxWidth(), principal = true) {
            val i = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:com.bernardofunes.lexleo"))
            runCatching { act?.startActivity(i) }.onFailure { act?.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)) }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Renglon(f: Ficha, modifier: Modifier, abrir: () -> Unit, sostener: () -> Unit, menu: () -> Unit) {
    val m = miniatura(f, 160)
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).combinedClickable(onClick = abrir, onLongClick = sostener, onLongClickLabel = "Vista previa").padding(start = 6.dp, top = 9.dp, bottom = 9.dp),
        Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
    ) {
        Box(Modifier.size(46.dp, 58.dp).clip(RoundedCornerShape(9.dp)).background(if (m == null) T.panel else Color.White), Alignment.Center) {
            Crossfade(m, label = "miniatura") { x ->
                if (x == null) Box(Modifier.fillMaxSize(), Alignment.Center) { Icono(Ic.FILE_PDF, 22.dp, T.suave) }
                else Image(x.first.asImageBitmap(), null, Modifier.fillMaxSize(), alignment = Alignment.TopCenter, contentScale = ContentScale.Crop)
            }
        }
        Column(Modifier.weight(1f)) {
            Texto(f.nombre, tam = 14.sp, lineas = 2)
            val n = m?.second ?: f.paginas
            Texto(listOfNotNull(fecha(f.cuando), if (n > 0) (if (n == 1) "1 página" else "$n páginas") else null, peso(f.archivo.length())).joinToString("  ·  "), tam = 11.5.sp, color = T.suave, lineas = 1)
        }
        BotonIcono(Ic.DOTS_THREE_VERTICAL, "Opciones de ${f.nombre}", color = T.suave, alTocar = menu)
    }
}

/** Vista previa al mantener presionado: la primera página, grande y con esquinas redondas. */
@Composable
private fun Previa(app: App, f: Ficha, cerrar: () -> Unit) {
    val act = LocalActivity.current
    Dialog(cerrar, DialogProperties(usePlatformDefaultWidth = false)) {
        val e = remember { Animatable(.88f) }
        LaunchedEffect(Unit) { e.animateTo(1f, spring(.72f, 420f)) }
        val m = miniatura(f, 900)
        Box(Modifier.fillMaxSize().clickable(null, null, onClick = cerrar).safeDrawingPadding().padding(26.dp), Alignment.Center) {
            Column(Modifier.widthIn(max = 420.dp).graphicsLayer { scaleX = e.value; scaleY = e.value; alpha = ((e.value - .88f) / .08f).coerceIn(0f, 1f) }.clickable(null, null) {}, horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.weight(1f, false).shadow(24.dp, RoundedCornerShape(24.dp)).clip(RoundedCornerShape(24.dp)).background(Color.White).clickable { cerrar(); app.abrir(f) }) {
                    if (m == null) Box(Modifier.fillMaxWidth().aspectRatio(.77f), Alignment.Center) { Girando() }
                    else Image(m.first.asImageBitmap(), "Primera página de ${f.nombre}", Modifier.fillMaxWidth().aspectRatio(m.first.width / m.first.height.toFloat()), contentScale = ContentScale.Fit)
                }
                Spacer(Modifier.height(14.dp))
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(T.panel).padding(14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    Texto(f.nombre, tam = 14.sp, peso = FontWeight.Medium, lineas = 2, centrado = true)
                    val n = m?.second ?: f.paginas
                    Texto((if (n == 1) "1 página" else "$n páginas") + "  ·  " + peso(f.archivo.length()), tam = 12.sp, color = T.suave)
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Boton("Abrir", Modifier.weight(1f), Ic.FILE_TEXT) { cerrar(); app.abrir(f) }
                        Boton("Compartir", Modifier.weight(1f), Ic.SHARE_NETWORK, principal = false) { cerrar(); act?.compartir(app, f) }
                    }
                }
            }
        }
    }
}

@Composable
private fun MenuDoc(app: App, f: Ficha, reciente: Boolean, cerrar: () -> Unit) {
    val act = LocalActivity.current
    var nombre by remember { mutableStateOf(false) }
    var borrar by remember { mutableStateOf(false) }
    if (nombre) CambiarNombre(f.nombre, cerrar) { app.renombrar(f, it); cerrar() }
    else if (borrar) Dialogo("¿Eliminar este documento?", cerrar, "Eliminar", { if (!app.archivos.eliminar(f)) app.decir("El teléfono no permitió eliminarlo."); cerrar() }) {
        Texto("“${f.nombre}” se borrará del teléfono y no se podrá recuperar desde LexLeo.", color = T.suave)
    } else Hoja(cerrar) {
        Titulo(f.nombre)
        Fila(Ic.FILE_TEXT, "Abrir") { cerrar(); app.abrir(f) }
        Fila(Ic.SHARE_NETWORK, "Compartir") { cerrar(); act?.compartir(app, f) }
        Fila(Ic.PENCIL_SIMPLE, "Cambiar nombre") { nombre = true }
        if (reciente) Fila(Ic.CLOCK, "Quitar de recientes", "El archivo se conserva") { app.archivos.olvidar(f); cerrar() }
        if (!f.prestado) Fila(Ic.TRASH, "Eliminar del teléfono", color = T.mal) { borrar = true }
    }
}

@Composable
fun CambiarNombre(actual: String, cerrar: () -> Unit, titulo: String = "Cambiar nombre", aceptar: String = "Cambiar", listo: (String) -> Unit) {
    var n by remember { mutableStateOf(actual) }
    val bien = n.isNotBlank()
    Dialogo(titulo, cerrar, aceptar, { listo(n) }, activo = bien) { Campo(n, { n = it }, Modifier.semantics { contentDescription = "Nombre" }, "Nombre del documento") { if (bien) listo(n) } }
}

@Composable
private fun Ajustes(app: App, cerrar: () -> Unit) {
    val act = LocalActivity.current
    var licencias by remember { mutableStateOf(false) }
    Hoja(cerrar) {
        if (licencias) {
            Titulo("Licencias")
            Column(Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState())) {
                Texto("LexLeo usa PDFium (BSD-3), lopdf, rsa, image, rayon, fax y jpeg-encoder (MIT o Apache-2.0), AndroidX y CameraX (Apache-2.0), Phosphor Icons (MIT), Poppins y Playfair Display (OFL-1.1).\n\nEl texto completo está en LICENCIAS.txt, en el proyecto de LexLeo en GitHub.", Modifier.padding(6.dp), 13.sp, T.suave)
            }
            return@Hoja
        }
        Titulo("Ajustes")
        Texto("Apariencia", Modifier.padding(start = 6.dp, bottom = 8.dp), 12.5.sp, T.suave)
        Row(Modifier.padding(start = 4.dp), Arrangement.spacedBy(8.dp)) {
            Pastilla("Oscura", !app.claro) { app.ponerClaro(false) }
            Pastilla("Clara", app.claro) { app.ponerClaro(true) }
        }
        Texto("Calidad del escaneo en color", Modifier.padding(start = 6.dp, top = 20.dp, bottom = 8.dp), 12.5.sp, T.suave)
        Row(Modifier.padding(start = 4.dp), Arrangement.spacedBy(8.dp)) {
            Pastilla("Liviana", app.ppp == 150) { app.ponerPpp(150) }
            Pastilla("Normal", app.ppp == 200) { app.ponerPpp(200) }
            Pastilla("Alta", app.ppp == 300) { app.ponerPpp(300) }
        }
        Spacer(Modifier.height(16.dp))
        val e = app.version
        val (det, boton) = when (e) {
            Estado.Quieto -> "Versión ${BuildConfig.VERSION_NAME}" to true
            Estado.Buscando -> "Consultando…" to false
            Estado.AlDia -> "Tienes la versión más reciente (${BuildConfig.VERSION_NAME})" to true
            is Estado.Hay -> "Versión ${e.v.numero} disponible, ${peso(e.v.bytes)}" to true
            is Estado.Bajando -> "Descargando ${(e.parte * 100).toInt()} %" to false
            Estado.Instalando -> "Instalando… LexLeo se cerrará; ábrela de nuevo al terminar" to false
            is Estado.Fallo -> e.motivo to true
        }
        Fila(if (e is Estado.AlDia) Ic.CHECK_CIRCLE else Ic.ARROW_CLOCKWISE, if (e is Estado.Hay) "Descargar e instalar" else "Revisar actualizaciones", det, boton, extra = {
            if (e is Estado.Buscando || e is Estado.Instalando) Girando(20.dp)
        }) { if (e is Estado.Hay) app.actualizar(e.v) else app.revisar() }
        if (e is Estado.Bajando) LinearProgressIndicator({ e.parte }, Modifier.fillMaxWidth().padding(horizontal = 14.dp).height(4.dp).clip(CircleShape), color = T.principal, trackColor = T.alto, drawStopIndicator = {})
        Fila(if (app.archivos.todo) Ic.CHECK_CIRCLE else Ic.FILES, "Acceso a todos los PDF", if (app.archivos.todo) "Permitido" else "Opcional: ver, guardar y encontrar documentos firmados") {
            runCatching { act?.startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:com.bernardofunes.lexleo"))) }
        }
        Fila(Ic.INFO, "Licencias") { licencias = true }
    }
}
