package com.bernardofunes.lexleo

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.provider.Settings
import android.util.Size as Medida
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.*
import androidx.camera.core.resolutionselector.AspectRatioStrategy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.view.PreviewView
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Lo que ve la cámara en este instante. */
private class Vivo {
    var q by mutableStateOf<List<Float>?>(null)
    var avance by mutableFloatStateOf(0f)
    var pista by mutableStateOf("Apunta a la hoja")
    var disparar by mutableIntStateOf(0)
    var ocupada by mutableStateOf(false)
    private var previa: List<Float>? = null
    private var tomada: List<Float>? = null
    private var estable = 0L
    private var ultima = 0L
    private var perdida = 0L
    private var armada = true
    private var desde = 0L

    private fun distancia(a: List<Float>, b: List<Float>) = (0..3).maxOf { hypot(a[it * 2] - b[it * 2], (a[it * 2 + 1] - b[it * 2 + 1]) * 1.33f) }
    private fun area(a: List<Float>) = abs((0..3).map { val j = (it + 1) % 4; a[it * 2] * a[j * 2 + 1] - a[j * 2] * a[it * 2 + 1] }.sum()) / 2

    /** Decide, cuadro a cuadro, qué indicar y cuándo tomar la foto por sí sola. */
    fun ver(n: List<Float>?, seguridad: Float, ahora: Long, auto: Boolean) {
        val dt = (ahora - ultima).coerceIn(0, 300)
        ultima = ahora
        val v = n?.takeIf { seguridad >= .5f }
        if (v == null) {
            perdida += dt
            if (perdida > 350) { q = null; armada = true; tomada = null }
            estable = 0; avance = 0f; previa = null
            pista = if (ocupada) "Guardando…" else "Apunta a la hoja"
            return
        }
        perdida = 0
        val p = previa
        val quieta = p != null && distancia(p, v) < .016f
        previa = v
        // Suaviza el temblor del recuadro sin que se quede atrás.
        val s = q
        q = if (s != null && distancia(s, v) < .05f) v.mapIndexed { i, x -> s[i] + (x - s[i]) * .45f } else v
        tomada?.let { if (distancia(it, v) > .14f) { armada = true; tomada = null } }
        val chica = area(v) < .13f
        estable = if (quieta && !chica && !ocupada) estable + dt else 0
        if (!armada && tomada != null) { avance = 0f; pista = "Lista. Pasa a la siguiente hoja"; return }
        pista = when { ocupada -> "Guardando…"; chica -> "Acércate un poco"; !auto -> "Hoja encontrada"; quieta -> "No te muevas"; else -> "Mantén firme el teléfono" }
        avance = if (auto && armada) (estable / 850f).coerceIn(0f, 1f) else 0f
        if (auto && armada && avance >= 1f && ahora - desde > 1200) { armada = false; tomada = v; desde = ahora; estable = 0; avance = 0f; disparar++ }
    }
    fun tomadaAMano() { tomada = previa ?: q; armada = tomada == null; estable = 0; avance = 0f }
}

@Composable
fun Camara(app: App) {
    val ctx = LocalContext.current
    val act = LocalActivity.current
    val dueno = LocalLifecycleOwner.current
    val toque = LocalHapticFeedback.current
    var permiso by remember { mutableStateOf(ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var negado by remember { mutableStateOf(false) }
    val pedir = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permiso = it; negado = !it }
    val galeria = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(50)) { v ->
        if (v.isNotEmpty()) { app.escaneo.importar(v); app.atras(); app.ir(Pantalla.Revisar) }
    }
    LaunchedEffect(Unit) { if (!permiso) pedir.launch(Manifest.permission.CAMERA) }
    LaunchedEffect(dueno) { dueno.lifecycle.currentStateFlow.collect { if (it == androidx.lifecycle.Lifecycle.State.RESUMED && !permiso) permiso = ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED } }
    DisposableEffect(Unit) {
        val antes = act?.requestedOrientation
        act?.requestedOrientation = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        act?.window?.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { antes?.let { act.requestedOrientation = it }; act?.window?.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); app.escaneo.repetir = null }
    }

    val vivo = remember { Vivo() }
    val hilo = remember { Executors.newSingleThreadExecutor() }
    DisposableEffect(Unit) { onDispose { hilo.shutdown() } }
    val foto = remember {
        ImageCapture.Builder().setCaptureMode(ImageCapture.CAPTURE_MODE_MAXIMIZE_QUALITY).setJpegQuality(93).setResolutionSelector(
            ResolutionSelector.Builder().setAspectRatioStrategy(AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY)
                .setResolutionStrategy(ResolutionStrategy(Medida(4080, 3060), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)).build(),
        ).build()
    }
    val visor = remember { PreviewView(ctx).apply { implementationMode = PreviewView.ImplementationMode.COMPATIBLE; scaleType = PreviewView.ScaleType.FIT_CENTER } }
    var camara by remember { mutableStateOf<Camera?>(null) }
    var luz by remember { mutableStateOf(false) }
    var sinCamara by remember { mutableStateOf(false) }
    val auto by rememberUpdatedState(app.auto)

    // El sentido de la foto sigue al teléfono aunque la pantalla no gire.
    DisposableEffect(Unit) {
        val o = object : android.view.OrientationEventListener(ctx) {
            override fun onOrientationChanged(g: Int) {
                if (g == ORIENTATION_UNKNOWN) return
                foto.targetRotation = when (g) { in 60..120 -> android.view.Surface.ROTATION_270; in 150..210 -> android.view.Surface.ROTATION_180; in 240..300 -> android.view.Surface.ROTATION_90; in 0..30, in 330..360 -> android.view.Surface.ROTATION_0; else -> return }
            }
        }
        o.enable()
        onDispose { o.disable() }
    }

    LaunchedEffect(permiso) {
        if (!permiso) return@LaunchedEffect
        try {
            val prov = ProcessCameraProvider.awaitInstance(ctx)
            val cuatro = ResolutionSelector.Builder().setAspectRatioStrategy(AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY).build()
            val vista = Preview.Builder().setResolutionSelector(cuatro).build().apply { surfaceProvider = visor.surfaceProvider }
            val analisis = ImageAnalysis.Builder().setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888).setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .setResolutionSelector(ResolutionSelector.Builder().setAspectRatioStrategy(AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY).setResolutionStrategy(ResolutionStrategy(Medida(640, 480), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER)).build()).build()
            analisis.setAnalyzer(hilo) { im ->
                val r = runCatching {
                    val p = im.planes[0]
                    val b = if (p.buffer.isDirect) p.buffer else ByteBuffer.allocateDirect(p.buffer.remaining()).put(p.buffer)
                    Nucleo.detectar(b, im.width, im.height, p.rowStride, 384)
                }.getOrNull()
                val g = im.imageInfo.rotationDegrees
                val t = im.imageInfo.timestamp / 1_000_000
                im.close()
                val q = r?.let { v -> (0..3).flatMap { i -> val x = v[i * 2]; val y = v[i * 2 + 1]; when (g) { 90 -> listOf(1 - y, x); 180 -> listOf(1 - x, 1 - y); 270 -> listOf(y, 1 - x); else -> listOf(x, y) } } }
                // La primera esquina debe ser siempre la misma aunque la cámara entregue la imagen girada.
                val o = q?.let { v -> val k = (0..3).minBy { v[it * 2] + v[it * 2 + 1] }; (0..7).map { v[(it + k * 2) % 8] } }
                visor.post { vivo.ver(o, r?.get(8) ?: 0f, t, auto) }
            }
            prov.unbindAll()
            val sel = if (prov.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
            camara = prov.bindToLifecycle(dueno, sel, vista, analisis, foto)
            kotlinx.coroutines.awaitCancellation()
        } catch (e: kotlinx.coroutines.CancellationException) {
            runCatching { ProcessCameraProvider.awaitInstance(ctx).unbindAll() }
            throw e
        } catch (e: Exception) { sinCamara = true }
    }

    val destello = remember { Animatable(0f) }
    val alcance = rememberCoroutineScope()
    fun tomar(aMano: Boolean) {
        if (vivo.ocupada || camara == null) return
        vivo.ocupada = true
        if (aMano) vivo.tomadaAMano()
        toque.performHapticFeedback(HapticFeedbackType.LongPress)
        val q = vivo.q
        val f = app.escaneo.nuevaFoto()
        val repetia = app.escaneo.repetir != null
        foto.takePicture(ImageCapture.OutputFileOptions.Builder(f).build(), ContextCompat.getMainExecutor(ctx), object : ImageCapture.OnImageSavedCallback {
            override fun onImageSaved(r: ImageCapture.OutputFileResults) {
                vivo.ocupada = false
                alcance.launch { destello.snapTo(.75f); destello.animateTo(0f, tween(320)) }
                app.escaneo.agregar(f, q)
                if (repetia) app.atras()
            }
            override fun onError(e: ImageCaptureException) { vivo.ocupada = false; f.delete(); app.decir("La cámara no pudo tomar la foto. Inténtalo de nuevo.") }
        })
    }
    LaunchedEffect(vivo.disparar) { if (vivo.disparar > 0) tomar(false) }

    val hojas = app.escaneo.paginas
    CompositionLocalProvider(LocalPaleta provides Oscuro) {
        Column(Modifier.fillMaxSize().background(T.lectura).safeDrawingPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 6.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                BotonIcono(Ic.X, "Cerrar") { app.atras() }
                if (permiso && !sinCamara) Pastilla(if (app.auto) "Automático" else "Manual", app.auto) { app.ponerAuto(!app.auto) }
                if (camara?.cameraInfo?.hasFlashUnit() == true) BotonIcono(if (luz) Ic.LIGHTNING else Ic.LIGHTNING_SLASH, if (luz) "Apagar la luz" else "Encender la luz", elegido = luz) { luz = !luz; camara?.cameraControl?.enableTorch(luz) }
                else Spacer(Modifier.size(46.dp))
            }
            Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 10.dp), Alignment.Center) {
                if (!permiso || sinCamara) SinCamara(negado, sinCamara, { pedir.launch(Manifest.permission.CAMERA) }) {
                    act?.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${ctx.packageName}")))
                } else Box(Modifier.aspectRatio(3f / 4f).clip(RoundedCornerShape(26.dp)).background(Color.Black)) {
                    AndroidView({ visor }, Modifier.fillMaxSize())
                    Recuadro(vivo)
                    if (destello.value > 0f) Box(Modifier.fillMaxSize().background(Color.White.copy(alpha = destello.value)))
                    Box(Modifier.align(Alignment.BottomCenter).padding(14.dp).clip(CircleShape).background(Color(0xCC06141B)).padding(horizontal = 16.dp, vertical = 8.dp)) { Texto(vivo.pista, tam = 12.5.sp, color = Color(0xFFEFEFEF)) }
                }
            }
            Row(Modifier.fillMaxWidth().height(126.dp).padding(horizontal = 26.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Box(Modifier.size(60.dp).tocable("Elegir de la galería", forma = RoundedCornerShape(18.dp)) { galeria.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }.background(T.panel), Alignment.Center) { Icono(Ic.IMAGES, 26.dp) }
                Obturador(vivo.avance, vivo.ocupada, permiso && camara != null) { tomar(true) }
                Box(Modifier.size(60.dp), Alignment.Center) {
                    val u = hojas.lastOrNull()
                    if (u != null) Box(Modifier.size(60.dp).tocable("Revisar ${hojas.size} ${if (hojas.size == 1) "página" else "páginas"}", forma = RoundedCornerShape(18.dp)) { app.atras(); app.ir(Pantalla.Revisar) }) {
                        Miniatura(app, u, Modifier.size(52.dp).align(Alignment.BottomStart).clip(RoundedCornerShape(15.dp)))
                        Box(Modifier.align(Alignment.TopEnd).defaultMinSize(24.dp, 24.dp).clip(CircleShape).background(T.principal).padding(horizontal = 6.dp), Alignment.Center) {
                            AnimatedContent(hojas.size, label = "n") { Texto("$it", tam = 12.sp, color = T.sobrePrincipal, peso = FontWeight.SemiBold) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SinCamara(negado: Boolean, sin: Boolean, pedir: () -> Unit, ajustes: () -> Unit) = Column(Modifier.padding(28.dp), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
    Icono(Ic.CAMERA, 46.dp, T.suave)
    Texto(if (sin) "Este teléfono no permite usar la cámara ahora. Puedes agregar imágenes desde la galería." else "LexLeo usa la cámara solo para escanear. Las fotos se procesan en tu teléfono. También puedes agregar imágenes desde la galería.", color = T.suave, centrado = true)
    if (!sin) Boton(if (negado) "Abrir los ajustes" else "Permitir la cámara") { if (negado) ajustes() else pedir() }
}

/** Contorno de la hoja que se mueve con ella. */
@Composable
private fun Recuadro(v: Vivo) {
    val q = v.q
    val visible by animateFloatAsState(if (q != null) 1f else 0f, tween(200), label = "recuadro")
    var ultimo by remember { mutableStateOf(q) }
    if (q != null) ultimo = q
    val firme = v.avance > 0f
    val col by animateColorAsState(if (firme) Color(0xFF8FC1A9) else Color(0xFFEFEFEF), tween(200), label = "tono")
    Canvas(Modifier.fillMaxSize()) {
        val a = ultimo ?: return@Canvas
        if (visible <= 0f) return@Canvas
        fun p(i: Int) = Offset(a[(i % 4) * 2] * size.width, a[(i % 4) * 2 + 1] * size.height)
        val c = Path().apply { moveTo(p(0).x, p(0).y); for (i in 1..3) lineTo(p(i).x, p(i).y); close() }
        drawPath(c, col.copy(alpha = .16f * visible))
        drawPath(c, col.copy(alpha = .55f * visible), style = Stroke(1.5.dp.toPx(), join = StrokeJoin.Round))
        // Esquinas marcadas, como en el icono de escanear.
        for (i in 0..3) for (j in listOf(i + 1, i + 3)) { val d = p(j) - p(i); drawLine(col.copy(alpha = visible), p(i), p(i) + d * .13f, 4.dp.toPx(), StrokeCap.Round) }
    }
}

@Composable
private fun Obturador(avance: Float, ocupada: Boolean, activo: Boolean, alTocar: () -> Unit) {
    val a by animateFloatAsState(avance, tween(120), label = "avance")
    val e by animateFloatAsState(if (ocupada) .82f else 1f, spring(.6f, 500f), label = "pulso")
    val p = T
    Box(Modifier.size(82.dp).tocable("Tomar foto", activo, CircleShape, alTocar), Alignment.Center) {
        Canvas(Modifier.fillMaxSize().padding(4.dp)) {
            drawCircle(p.alto, style = Stroke(4.dp.toPx()))
            drawArc(Color(0xFF8FC1A9), -90f, 360f * a, false, style = Stroke(4.dp.toPx(), cap = StrokeCap.Round))
            drawCircle(Color(0xFFEFEFEF), size.minDimension / 2 * .8f * e)
        }
    }
}

@Composable
private fun vistaDe(app: App, h: Hojita, lado: Int): Bitmap? = produceState<Bitmap?>(null, h.id, h.vez, lado) {
    if (h.vez > 0 || h.lista) value = withContext(Dispatchers.IO) { runCatching { Escaneo.mapa(app.escaneo.vista(h.id), lado) }.getOrNull() }
}.value

@Composable
private fun Miniatura(app: App, h: Hojita, modifier: Modifier) {
    val m = vistaDe(app, h, 260)
    Box(modifier.background(if (m == null) T.alto else Color.White), Alignment.Center) {
        if (m != null) Image(m.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = Alignment.TopCenter)
        if (!h.lista && !h.fallo) Girando(20.dp)
        if (h.fallo) Icono(Ic.WARNING, 20.dp, T.aviso)
    }
}

@Composable
fun Revisar(app: App) {
    val e = app.escaneo
    var hoja by remember { mutableStateOf<String?>(null) }
    val galeria = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(50)) { if (it.isNotEmpty()) e.importar(it) }
    val salir = { if (e.paginas.isEmpty()) app.soloInicio() else hoja = "salir" }
    BackHandler { salir() }
    if (e.paginas.isEmpty()) {
        Column(Modifier.fillMaxSize().safeDrawingPadding(), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Girando()
            Boton("Volver", principal = false) { app.soloInicio() }
        }
        return
    }
    val pag = rememberPagerState(e.elegida.coerceIn(0, e.paginas.lastIndex)) { e.paginas.size }
    val alcance = rememberCoroutineScope()
    LaunchedEffect(e.elegida, e.paginas.size) { val n = e.elegida.coerceIn(0, max(0, e.paginas.lastIndex)); if (pag.currentPage != n) pag.animateScrollToPage(n) }
    LaunchedEffect(pag.settledPage) { e.elegida = pag.settledPage }
    val h = e.paginas.getOrNull(pag.currentPage) ?: e.paginas.last()
    var filtros by remember { mutableStateOf(false) }

    Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        Row(Modifier.fillMaxWidth().height(58.dp).padding(start = 4.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            BotonIcono(Ic.ARROW_LEFT, "Volver") { salir() }
            Column(Modifier.weight(1f).padding(start = 6.dp)) {
                Texto("Página ${pag.currentPage + 1} de ${e.paginas.size}", tam = 14.5.sp, peso = FontWeight.Medium)
                Texto(if (e.ocupado) "Mejorando…" else "El PDF pesará ${peso(e.peso + 900L * e.paginas.size)}", tam = 11.5.sp, color = T.suave)
            }
            Box(Modifier.tocable("Guardar PDF", !e.ocupado && !e.guardando, CircleShape) { hoja = "guardar" }.background(T.principal).padding(horizontal = 18.dp, vertical = 10.dp)) { Texto(if (e.guardando) "Guardando…" else "Guardar PDF", tam = 13.5.sp, color = T.sobrePrincipal, peso = FontWeight.Medium) }
        }
        HorizontalPager(pag, Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(horizontal = 30.dp), pageSpacing = 16.dp, key = { e.paginas.getOrNull(it)?.id ?: it.toLong() }) { i ->
            val x = e.paginas.getOrNull(i) ?: return@HorizontalPager
            val m = vistaDe(app, x, 1500)
            Box(Modifier.fillMaxSize().padding(vertical = 10.dp), Alignment.Center) {
                Box(Modifier.aspectRatio((x.ancho / x.alto).coerceIn(.3f, 3f), matchHeightConstraintsFirst = x.alto > x.ancho).shadow(10.dp, RoundedCornerShape(10.dp)).clip(RoundedCornerShape(10.dp)).background(Color.White), Alignment.Center) {
                    Crossfade(m, label = "pagina") { b -> if (b != null) Image(b.asImageBitmap(), "Página ${i + 1}", Modifier.fillMaxSize(), contentScale = ContentScale.Fit) else Box(Modifier.fillMaxSize()) }
                    if (!x.lista && !x.fallo) Box(Modifier.fillMaxSize().background(Color.White.copy(alpha = .55f)), Alignment.Center) { Box(Modifier.clip(RoundedCornerShape(18.dp)).background(T.panel).padding(16.dp)) { Girando() } }
                    if (x.fallo) Texto("Esta imagen no se pudo procesar", Modifier.padding(20.dp), color = Color(0xFFA63D3A), centrado = true)
                }
            }
        }
        Tira(app, pag.currentPage, { alcance.launch { pag.animateScrollToPage(it) } }) { hoja = "agregar" }
        AnimatedVisibility(filtros) {
            Column(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp)) {
                    FILTROS.forEachIndexed { i, n -> Pastilla(n, h.filtro == i) { if (h.filtro != i) e.rehacer(h.id) { it.copy(filtro = i) } } }
                }
                if (e.paginas.any { it.filtro != h.filtro }) Box(Modifier.tocable("Aplicar a todas") { e.filtrarTodas(h.filtro) }.padding(horizontal = 14.dp, vertical = 8.dp)) { Texto("Aplicar a todas las páginas", tam = 12.5.sp, color = T.suave) }
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 6.dp), Arrangement.SpaceEvenly) {
            BotonBarra(Ic.CROP, "Recortar", activo = h.lista) { app.ir(Pantalla.Recorte(h.id)) }
            BotonBarra(Ic.MAGIC_WAND, "Filtro", elegido = filtros) { filtros = !filtros }
            BotonBarra(Ic.ARROW_CLOCKWISE, "Girar", activo = h.lista) { e.rehacer(h.id) { it.copy(giro = (it.giro + 1) % 4) } }
            BotonBarra(Ic.CAMERA, "Repetir") { e.repetir = h.id; app.ir(Pantalla.Camara) }
            BotonBarra(Ic.TRASH, "Borrar") { hoja = "borrar" }
        }
    }
    when (hoja) {
        "agregar" -> Hoja({ hoja = null }) {
            Titulo("Agregar páginas")
            Fila(Ic.CAMERA, "Tomar fotos") { hoja = null; app.ir(Pantalla.Camara) }
            Fila(Ic.IMAGES, "Elegir de la galería") { hoja = null; galeria.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
        }
        "borrar" -> Dialogo("¿Borrar esta página?", { hoja = null }, "Borrar", { hoja = null; e.borrar(h.id); if (e.paginas.isEmpty()) app.soloInicio() }) { Texto("La página ${pag.currentPage + 1} saldrá del escaneo.", color = T.suave) }
        "salir" -> Dialogo("¿Dejar el escaneo para después?", { hoja = null }, "Conservar", { hoja = null; app.soloInicio() }, "Descartar", { hoja = null; e.descartar(); app.soloInicio() }) {
            Texto("Si lo conservas, lo encontrarás en el inicio para continuar.", color = T.suave)
        }
        "guardar" -> GuardarEscaneo(app) { hoja = null }
    }
}

@Composable
private fun GuardarEscaneo(app: App, cerrar: () -> Unit) {
    val e = app.escaneo
    var n by remember { mutableStateOf("Escaneo " + java.time.LocalDateTime.now().format(java.time.format.DateTimeFormatter.ofPattern("dd-MM-yy H.mm"))) }
    var juntar by remember { mutableStateOf(e.paginas.count { it.tarjeta } >= 2) }
    val listo = { if (n.isNotBlank()) { cerrar(); e.guardar(n, juntar) } }
    Dialogo("Guardar PDF", cerrar, "Guardar", listo, activo = n.isNotBlank()) {
        Campo(n, { n = it }, Modifier.semantics { contentDescription = "Nombre" }, "Nombre del documento", alListo = listo)
        if (e.paginas.any { it.tarjeta }) Row(Modifier.fillMaxWidth().tocable("Ambas caras en una hoja") { juntar = !juntar }.padding(vertical = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Texto("Ambas caras en una hoja", tam = 13.5.sp)
                Texto("DUI y tarjetas: dos por hoja carta, ampliadas al 150 %", tam = 11.5.sp, color = T.suave)
            }
            Switch(juntar, null, colors = SwitchDefaults.colors(checkedTrackColor = T.principal, checkedThumbColor = T.sobrePrincipal, uncheckedTrackColor = T.alto, uncheckedThumbColor = T.suave, uncheckedBorderColor = T.borde))
        }
        Texto("${e.paginas.size} ${if (e.paginas.size == 1) "página" else "páginas"}  ·  Documentos/LexLeo", tam = 12.sp, color = T.suave)
    }
}

/** Miniaturas en orden; se mantienen presionadas para cambiarlas de lugar. */
@Composable
private fun Tira(app: App, actual: Int, ir: (Int) -> Unit, agregar: () -> Unit) {
    val e = app.escaneo
    val lista = rememberLazyListState()
    val toque = LocalHapticFeedback.current
    var llevada by remember { mutableStateOf<Long?>(null) }
    var corrida by remember { mutableFloatStateOf(0f) }
    val paso = with(LocalDensity.current) { 62.dp.toPx() }
    LaunchedEffect(actual) { if (llevada == null) lista.animateScrollToItem(max(0, actual - 2)) }
    LazyRow(Modifier.fillMaxWidth().height(80.dp), lista, contentPadding = PaddingValues(horizontal = 18.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        itemsIndexed(e.paginas, key = { _, h -> h.id }) { i, h ->
            val mia = llevada == h.id
            val esc by animateFloatAsState(if (mia) 1.12f else 1f, label = "llevar")
            Box(
                Modifier.zIndex(if (mia) 1f else 0f).then(if (mia) Modifier else Modifier.animateItem()).graphicsLayer { translationX = if (mia) corrida else 0f; scaleX = esc; scaleY = esc }
                    .pointerInput(h.id) {
                        detectDragGesturesAfterLongPress(
                            onDragStart = { llevada = h.id; corrida = 0f; toque.performHapticFeedback(HapticFeedbackType.LongPress) },
                            onDragEnd = { llevada = null; corrida = 0f }, onDragCancel = { llevada = null; corrida = 0f },
                        ) { c, d ->
                            c.consume()
                            corrida += d.x
                            val de = e.paginas.indexOfFirst { it.id == h.id }
                            if (corrida > paso * .55f && de < e.paginas.lastIndex) { e.mover(de, de + 1); corrida -= paso }
                            if (corrida < -paso * .55f && de > 0) { e.mover(de, de - 1); corrida += paso }
                        }
                    }
                    .tocable("Ir a la página ${i + 1}", forma = RoundedCornerShape(12.dp)) { ir(i) }.border(if (i == actual) 2.dp else 1.dp, if (i == actual) T.principal else T.borde, RoundedCornerShape(12.dp)),
            ) { Miniatura(app, h, Modifier.size(52.dp, 66.dp).padding(3.dp).clip(RoundedCornerShape(9.dp))) }
        }
        item { Box(Modifier.size(52.dp, 66.dp).tocable("Agregar páginas", forma = RoundedCornerShape(12.dp), alTocar = agregar).background(T.panel), Alignment.Center) { Icono(Ic.PLUS, 22.dp) } }
    }
}

/** Ajuste manual de las cuatro esquinas, con lupa. */
@Composable
fun Recorte(app: App, id: Long) {
    val e = app.escaneo
    val h = e.paginas.firstOrNull { it.id == id }
    if (h == null) { LaunchedEffect(Unit) { app.atras() }; return }
    val m by produceState<Bitmap?>(null, id) { value = withContext(Dispatchers.IO) { runCatching { Escaneo.mapa(e.foto(id), 1800) }.getOrNull() } }
    var q by remember { mutableStateOf(h.q ?: TODA.toList()) }
    var tam by remember { mutableIntStateOf(h.tamano) }
    var tomada by remember { mutableStateOf<Int?>(null) }
    var caja by remember { mutableStateOf(IntSize.Zero) }
    val alcance = rememberCoroutineScope()
    val den = LocalDensity.current
    val pal = T
    val valido = remember(q) { convexo(q) }

    Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        Row(Modifier.fillMaxWidth().height(58.dp).padding(start = 4.dp, end = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            BotonIcono(Ic.X, "Cancelar") { app.atras() }
            Texto("Ajusta las esquinas", tam = 14.5.sp, peso = FontWeight.Medium)
            Box(Modifier.tocable("Listo", valido, CircleShape) { if (q != h.q || tam != h.tamano) e.rehacer(id) { it.copy(q = q, tamano = tam) }; app.atras() }.background(T.principal).padding(horizontal = 18.dp, vertical = 10.dp)) { Texto("Listo", tam = 13.5.sp, color = T.sobrePrincipal, peso = FontWeight.Medium) }
        }
        Box(Modifier.weight(1f).fillMaxWidth().padding(22.dp), Alignment.Center) {
            val b = m
            if (b == null) Girando() else Box(Modifier.aspectRatio(b.width / b.height.toFloat(), b.height > b.width).onSizeChanged { caja = it }) {
                val im = remember(b) { b.asImageBitmap() }
                Image(im, "Foto original", Modifier.fillMaxSize().clip(RoundedCornerShape(8.dp)), contentScale = ContentScale.FillBounds)
                Canvas(
                    Modifier.fillMaxSize().semantics { contentDescription = "Esquinas de la hoja" }.pointerInput(b) {
                        val r = with(den) { 46.dp.toPx() }
                        awaitEachGesture {
                            val d = awaitFirstDown()
                            // Ocho puntos: las esquinas (0 a 3) y la mitad de cada lado (4 a 7).
                            fun p(i: Int): Offset = if (i < 4) Offset(q[i * 2] * size.width, q[i * 2 + 1] * size.height) else (p(i - 4) + p((i - 3) % 4)) / 2f
                            val i = (0..7).minBy { (p(it) - d.position).getDistance() * if (it < 4) .8f else 1f }
                            if ((p(i) - d.position).getDistance() > r) return@awaitEachGesture
                            tomada = i
                            drag(d.id) { c ->
                                val dx = (c.position.x - c.previousPosition.x) / size.width; val dy = (c.position.y - c.previousPosition.y) / size.height
                                c.consume()
                                val cuales = if (i < 4) listOf(i) else listOf(i - 4, (i - 3) % 4)
                                q = q.mapIndexed { k, v -> if (k / 2 in cuales) (v + if (k % 2 == 0) dx else dy).coerceIn(0f, 1f) else v }
                            }
                            tomada = null
                        }
                    },
                ) {
                    fun p(i: Int): Offset = if (i < 4) Offset(q[i * 2] * size.width, q[i * 2 + 1] * size.height) else (p(i - 4) + p((i - 3) % 4)) / 2f
                    val c = Path().apply { moveTo(p(0).x, p(0).y); for (i in 1..3) lineTo(p(i).x, p(i).y); close() }
                    clipPath(c, ClipOp.Difference) { drawRect(Color(0x99060F14)) }
                    val col = if (valido) Color(0xFFEFEFEF) else pal.mal
                    drawPath(c, Color(0x8806141B), style = Stroke(4.dp.toPx()))
                    drawPath(c, col, style = Stroke(2.dp.toPx()))
                    for (i in 0..7) { val g = if (i < 4) 11.dp.toPx() else 6.dp.toPx(); drawCircle(Color(0xFF11212D), g + 2.dp.toPx(), p(i)); drawCircle(col, g, p(i)); if (i < 4) drawCircle(Color(0xFF11212D), g * .45f, p(i)) }
                }
                tomada?.takeIf { it < 4 }?.let { i ->
                    val px = q[i * 2]; val py = q[i * 2 + 1]
                    val lado = 118.dp
                    // La lupa se aparta del dedo.
                    val izq = px > .5f
                    Canvas(Modifier.align(if (izq) Alignment.TopStart else Alignment.TopEnd).size(lado).shadow(14.dp, CircleShape).clip(CircleShape).background(Color.Black)) {
                        val z = 2.6f
                        val w = caja.width * z; val al = caja.height * z
                        drawImage(im, IntOffset.Zero, IntSize(im.width, im.height), IntOffset((size.width / 2 - px * w).roundToInt(), (size.height / 2 - py * al).roundToInt()), IntSize(w.roundToInt(), al.roundToInt()))
                        fun s(k: Int) = Offset(size.width / 2 + (q[k * 2] - px) * w, size.height / 2 + (q[k * 2 + 1] - py) * al)
                        for (k in listOf((i + 1) % 4, (i + 3) % 4)) drawLine(Color(0xFFEFEFEF), s(i), s(k), 1.5.dp.toPx())
                        drawCircle(Color(0xFFEFEFEF), 3.dp.toPx(), s(i))
                        drawCircle(pal.borde, style = Stroke(3.dp.toPx()))
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), Arrangement.spacedBy(8.dp)) { TAMANOS.forEachIndexed { i, n -> Pastilla(n, tam == i) { tam = i } } }
        Row(Modifier.fillMaxWidth().padding(8.dp), Arrangement.SpaceEvenly) {
            BotonBarra(Ic.FRAME_CORNERS, "Detectar", activo = m != null) {
                alcance.launch {
                    val d = withContext(Dispatchers.Default) { runCatching { val (b, w, a) = Escaneo.pixeles(e.foto(id), 2400); Nucleo.detectar(b, w, a, w * 4, 560) }.getOrNull() }
                    if (d != null && d[8] >= .35f) q = d.take(8) else app.decir("No se distingue el borde de la hoja. Mueve las esquinas con el dedo.")
                }
            }
            BotonBarra(Ic.CORNERS_OUT, "Toda la foto") { q = TODA.toList() }
        }
    }
}

private fun convexo(q: List<Float>): Boolean = (0..3).all { i ->
    val a = (i + 3) % 4; val c = (i + 1) % 4
    val ux = q[c * 2] - q[i * 2]; val uy = q[c * 2 + 1] - q[i * 2 + 1]; val vx = q[a * 2] - q[i * 2]; val vy = q[a * 2 + 1] - q[i * 2 + 1]
    ux * vy - uy * vx > .002f
}
