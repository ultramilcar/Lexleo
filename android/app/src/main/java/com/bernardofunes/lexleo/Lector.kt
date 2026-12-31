package com.bernardofunes.lexleo

import android.content.ClipData
import android.content.Context
import android.graphics.Paint
import android.graphics.Typeface
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.animation.splineBasedDecay
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import org.json.JSONArray
import kotlin.math.*

private const val INTERLINEA = 1.28f

private data class Pedido(val version: Int, val desde: Int, val hasta: Int, val ancho: Int, val zoom: Float, val x: Int, val y: Int, val quieto: Boolean)

@Composable
fun Lector(app: App, d: Documento) {
    val act = LocalActivity.current
    val den = LocalDensity.current
    val ctx = LocalContext.current
    val toque = LocalHapticFeedback.current
    val alcance = rememberCoroutineScope()
    val letra = remember { Typeface.createFromAsset(ctx.assets, "Poppins_400Regular.ttf") }
    var barras by remember { mutableStateOf(true) }
    var moviendo by remember { mutableStateOf(false) }
    var hoja by remember { mutableStateOf<String?>(null) }
    var buscando by remember { mutableStateOf(false) }
    var trazo by remember { mutableStateOf<Pair<Int, List<Offset>>?>(null) }
    var escribir by remember { mutableStateOf<Pair<Int, Offset>?>(null) }
    val salir = {
        when {
            buscando -> { buscando = false; d.hallazgos = emptyList() }
            d.seleccion != null -> { d.seleccion = null; d.cajasSel = emptyList() }
            d.util != Util.Ver -> { d.util = Util.Ver; d.elegida = null }
            d.cambiado -> hoja = "salir"
            else -> { app.atras(); app.cerrarDoc() }
        }
    }
    BackHandler { salir() }
    LaunchedEffect(d) { d.margen = with(den) { 12.dp.toPx() } }
    LaunchedEffect(d.seleccion, d.id) {
        val s = d.seleccion
        d.cajasSel = if (s == null) emptyList() else withContext(HiloPdf) { Nucleo.cajas(d.id, s.pag, min(s.a, s.b), max(s.a, s.b)) }?.let(Caja::lista) ?: emptyList()
    }

    // ───────────── Dibujo de páginas ─────────────
    LaunchedEffect(d) {
        snapshotFlow {
            val v = d.visibles()
            Pedido(d.version, v.first, v.last, d.vista.width, (d.zoom * 100).roundToInt() / 100f, d.desp.x.toInt() / 8, d.desp.y.toInt() / 8, !moviendo)
        }.distinctUntilChanged().collectLatest { p ->
            if (p.ancho == 0) return@collectLatest
            val cerca = (max(0, p.desde - 1)..min(d.paginas.lastIndex, p.hasta + 2))
            d.imagenes.keys.filter { it !in max(0, p.desde - 3)..p.hasta + 4 }.forEach { d.imagenes.remove(it) }
            val orden = (p.desde..p.hasta).toList() + cerca.filter { it !in p.desde..p.hasta }
            for (i in orden) {
                val im = d.imagenes[i]
                if (im != null && im.version == p.version) continue
                val t = d.paginas[i]
                val w = (t.width * d.base).roundToInt().coerceIn(1, 2600)
                val h = (t.height * d.base).roundToInt().coerceIn(1, 5200)
                val id = d.id
                withContext(HiloPdf) { Documento.dibujar(id, i, w, h, 0, 0, w, h) { a -> d.afines[i] = a } }?.let { if (id == d.id) d.imagenes[i] = Imagen(it, p.version) }
            }
            if (p.zoom < 1.12f) { d.detalles = emptyMap(); return@collectLatest }
            if (!p.quieto) return@collectLatest
            delay(130)
            val nuevos = HashMap<Int, Detalle>()
            for (i in d.visibles()) {
                val r = d.caja(i)
                val pw = r.width.roundToInt(); val ph = r.height.roundToInt()
                val x0 = max(0f, -r.left).toInt(); val y0 = max(0f, -r.top).toInt()
                val x1 = min(r.width, d.vista.width - r.left).toInt(); val y1 = min(r.height, d.vista.height - r.top).toInt()
                val id = d.id
                withContext(HiloPdf) { Documento.dibujar(id, i, pw, ph, x0, y0, x1 - x0, y1 - y0) }?.let { nuevos[i] = Detalle(it, p.version, pw, x0, y0) }
            }
            d.detalles = nuevos
        }
    }

    // ───────────── Gestos ─────────────
    val inercia = remember { mutableStateOf<Job?>(null) }
    val decaimiento = splineBasedDecay<Float>(den)
    fun lanzar(v: Velocity) {
        inercia.value = alcance.launch {
            moviendo = true
            try {
                val a = AnimationState(0f, v.y)
                val b = AnimationState(0f, v.x)
                var ya = 0f; var xa = 0f
                val j = launch { b.animateDecay(decaimiento) { d.mover(Offset(-(value - xa), 0f)); xa = value } }
                a.animateDecay(decaimiento) { val r = d.mover(Offset(0f, -(value - ya))); ya = value; if (r.y == 0f && abs(velocity) > 1) cancelAnimation() }
                j.join()
            } finally { moviendo = false }
        }
    }
    fun animarA(z: Float, centro: Offset) {
        inercia.value?.cancel()
        inercia.value = alcance.launch {
            moviendo = true
            try { animate(d.zoom, z, animationSpec = tween(260, easing = FastOutSlowInEasing)) { v, _ -> d.acercar(v, centro) } } finally { moviendo = false }
        }
    }
    fun irAnimado(destino: Offset) {
        inercia.value?.cancel()
        inercia.value = alcance.launch {
            moviendo = true
            val de = d.desp
            try { animate(0f, 1f, animationSpec = tween(320, easing = FastOutSlowInEasing)) { t, _ -> d.desp = Offset(de.x + (destino.x - de.x) * t, de.y + (destino.y - de.y) * t) } } finally { moviendo = false }
        }
    }
    val color = Color(0xFF000000 or COLORES[app.colorDe(d.util)].toLong())
    fun nueva(pag: Int, tipo: String, n: List<Float>, grosor: Float = 1.8f, texto: String = "", tam: Float = 0f) =
        Marca(d.nuevoId(), pag, COLORES[if (tipo == "resaltado") app.resalte else app.color], grosor, d.afin(pag).giro, tipo, n, texto, tam)

    fun marcarSeleccion(tipo: String) {
        val s = d.seleccion ?: return
        if (d.cajasSel.isNotEmpty()) d.agregar(listOf(nueva(s.pag, tipo, d.cajasSel.flatMap { listOf(it.x0, it.y0, it.x1, it.y1) })))
        d.seleccion = null
    }

    fun terminarTrazo() {
        val (pag, p) = trazo ?: return
        trazo = null
        if (p.size < 2) return
        val a = p.first(); val b = p.last()
        val lejos = with(den) { (d.aPantalla(pag, 0f, 0f) - d.aPantalla(pag, a.x - b.x, a.y - b.y)).getDistance() > 9.dp.toPx() }
        val inv = d.afin(pag).inversa
        fun q(o: Offset) = listOf(inv.x(o.x, o.y), inv.y(o.x, o.y))
        val caja = Caja.de(a.x, a.y, b.x, b.y).let { inv.caja(it) }
        when (d.util) {
            Util.Lapiz -> d.agregar(listOf(nueva(pag, "trazo", suavizar(p).flatMap(::q), 1.8f)))
            Util.Flecha -> if (lejos) d.agregar(listOf(nueva(pag, "flecha", q(a) + q(b), 1.8f)))
            Util.Marco -> if (lejos) d.agregar(listOf(nueva(pag, "marco", listOf(caja.x0, caja.y0, caja.x1, caja.y1), 1.8f)))
            Util.Resaltar, Util.Subrayar, Util.Tachar -> {
                val tipo = when (d.util) { Util.Resaltar -> "resaltado"; Util.Subrayar -> "subrayado"; else -> "tachado" }
                alcance.launch {
                    val v = withContext(HiloPdf) {
                        val pa = q(a); val pb = q(b)
                        val i = Nucleo.cursor(d.id, pag, pa[0], pa[1], 26f); val j = Nucleo.cursor(d.id, pag, pb[0], pb[1], 60f)
                        if (i >= 0 && j >= 0 && i != j) Nucleo.cajas(d.id, pag, min(i, j), max(i, j)) else null
                    }
                    // En un escaneo no hay texto que seguir: se marca la zona trazada.
                    if (v != null && v.isNotEmpty()) d.agregar(listOf(nueva(pag, tipo, v.toList())))
                    else if (lejos) {
                        val z = if (abs(a.y - b.y) < 8f) inv.caja(Caja.de(a.x, min(a.y, b.y) - 6f, b.x, max(a.y, b.y) + 6f)) else caja
                        d.agregar(listOf(nueva(pag, tipo, listOf(z.x0, z.y0, z.x1, z.y1))))
                    }
                }
            }
            else -> {}
        }
    }
    fun marcaEn(pag: Int, p: Offset): Marca? { val t = 7f; return d.marcas.lastOrNull { it.pag == pag && it.caja.crecer(t).contiene(p.x, p.y) } }

    val tirador = with(den) { 11.dp.toPx() }
    fun puntas(): Pair<Offset, Offset>? {
        val s = d.seleccion ?: return null
        if (d.cajasSel.isEmpty()) return null
        val af = d.afin(s.pag)
        val a = af.caja(d.cajasSel.first()); val b = af.caja(d.cajasSel.last())
        return d.aPantalla(s.pag, a.x0, a.y1) to d.aPantalla(s.pag, b.x1, b.y1)
    }

    val gestos = Modifier.pointerInput(d) {
        awaitEachGesture {
            val uno = awaitFirstDown(requireUnconsumed = false)
            inercia.value?.cancel()
            val vel = VelocityTracker()
            vel.addPosition(uno.uptimeMillis, uno.position)
            val util = d.util
            val inicio = uno.position
            val pag = d.paginaEn(inicio)
            // ¿Se tomó uno de los extremos de la selección?
            val extremo = puntas()?.let { (a, b) ->
                val r = tirador * 2.6f
                val pa = a + Offset(-tirador * .6f, tirador); val pb = b + Offset(tirador * .6f, tirador)
                if ((inicio - pb).getDistance() < r) 1 else if ((inicio - pa).getDistance() < r) 0 else null
            }
            if (extremo != null) {
                val s0 = d.seleccion!!
                val fijo = if (extremo == 1) min(s0.a, s0.b) else max(s0.a, s0.b)
                drag(uno.id) { c ->
                    c.consume()
                    val p = d.aPdf(s0.pag, c.position - Offset(0f, tirador * 2.4f))
                    alcance.launch {
                        val i = withContext(HiloPdf) { Nucleo.cursor(d.id, s0.pag, p.x, p.y, 400f) }
                        if (i >= 0 && i != fijo && d.seleccion != null) d.seleccion = Seleccion(s0.pag, fijo, i)
                    }
                }
                return@awaitEachGesture
            }
            val dibuja = util in listOf(Util.Resaltar, Util.Subrayar, Util.Tachar, Util.Lapiz, Util.Flecha, Util.Marco)
            val tomada = if (util == Util.Mover) d.aPdf(pag, inicio).let { marcaEn(pag, it) }?.takeIf { it.movible } else null
            if (tomada != null) d.elegida = tomada.id
            if (dibuja) trazo = pag to listOf(d.enPagina(pag, inicio))
            var arrastra = false
            var varios = false
            var ultimaMov = uno.uptimeMillis
            val limite = viewConfiguration.touchSlop
            val largo = viewConfiguration.longPressTimeoutMillis
            var largoHecho = false
            var original = tomada
            while (true) {
                val espera = if (!arrastra && !varios && !dibuja && tomada == null && util == Util.Ver && !largoHecho) max(1L, largo - (ultimaMov - uno.uptimeMillis)) else null
                val ev = if (espera != null) withTimeoutOrNull(espera) { awaitPointerEvent() } else awaitPointerEvent()
                if (ev == null) {
                    largoHecho = true
                    val p = d.aPdf(pag, inicio)
                    toque.performHapticFeedback(HapticFeedbackType.LongPress)
                    alcance.launch {
                        val r = withContext(HiloPdf) { Nucleo.cursor(d.id, pag, p.x, p.y, 36f).takeIf { it >= 0 }?.let { Nucleo.palabra(d.id, pag, it) } }
                        if (r != null) d.seleccion = Seleccion(pag, r[0], r[1])
                    }
                    continue
                }
                val abajo = ev.changes.filter { it.pressed }
                if (abajo.isEmpty()) {
                    val c = ev.changes.first()
                    if (varios) { moviendo = false; break }
                    if (dibuja) { trazo = trazo?.let { t -> t.first to t.second + c.historical.map { h -> d.enPagina(pag, h.position) } + d.enPagina(pag, c.position) }; terminarTrazo(); break }
                    if (tomada != null && arrastra) { d.marcas.firstOrNull { it.id == tomada.id }?.let { d.cambiada(original!!, it) }; break }
                    if (arrastra) { val v = vel.calculateVelocity(); moviendo = false; if (hypot(v.x, v.y) > 80) lanzar(v); break }
                    if (largoHecho) break
                    // Toque simple o doble.
                    val p = d.aPdf(pag, c.position)
                    when (util) {
                        Util.Texto -> escribir = pag to d.enPagina(pag, c.position)
                        Util.Borrar -> marcaEn(pag, p)?.let { d.borrar(it) } ?: d.viejas.lastOrNull { it.pag == pag && it !in d.quitar && it.caja.crecer(5f).contiene(p.x, p.y) }?.let { d.retirar(it); app.redibujar(d) }
                        Util.Mover -> if (tomada == null) d.elegida = null
                        else -> {
                            val otro = withTimeoutOrNull(230) { awaitFirstDown(requireUnconsumed = false) }
                            if (otro != null) {
                                val fin = withTimeoutOrNull(260) { waitForUpOrCancellation() }
                                if (fin != null) animarA(if (d.zoom > 1.05f) 1f else 2.4f, otro.position)
                            } else if (d.seleccion != null) d.seleccion = null else barras = !barras
                        }
                    }
                    break
                }
                if (abajo.size >= 2) {
                    varios = true
                    trazo = null
                    moviendo = true
                    val z = ev.calculateZoom(); val pan = ev.calculatePan(); val c = ev.calculateCentroid(useCurrent = false)
                    if (c != Offset.Unspecified) { if (z != 1f) d.acercar(d.zoom * z, c); d.mover(-pan) }
                    ev.changes.forEach { it.consume() }
                    continue
                }
                val c = abajo.first()
                ultimaMov = c.uptimeMillis
                if (varios) { d.mover(-c.positionChange()); c.consume(); continue }
                vel.addPosition(c.uptimeMillis, c.position)
                if (dibuja) { trazo = trazo?.let { it.first to it.second + c.historical.map { h -> d.enPagina(pag, h.position) } + d.enPagina(pag, c.position) }; c.consume(); continue }
                if (largoHecho) { c.consume(); continue }
                if (!arrastra && (c.position - inicio).getDistance() > limite) arrastra = true
                if (arrastra) {
                    if (tomada != null) {
                        val a = d.aPdf(pag, c.previousPosition); val b = d.aPdf(pag, c.position)
                        d.marcas = d.marcas.map { if (it.id == tomada.id) it.mover(b.x - a.x, b.y - a.y) else it }
                    } else { moviendo = true; d.mover(-c.positionChange()) }
                    c.consume()
                }
            }
        }
    }

    // ───────────── Pantalla ─────────────
    val pal = T
    val margenes = WindowInsets.safeDrawing.asPaddingValues()
    LaunchedEffect(margenes, den) { with(den) { d.arriba = (margenes.calculateTopPadding() + 58.dp).toPx(); d.abajo = (margenes.calculateBottomPadding() + 84.dp).toPx() } }
    Box(Modifier.fillMaxSize().background(T.lectura)) {
        Canvas(
            Modifier.fillMaxSize().clipToBounds().semantics { contentDescription = "Página ${d.actualPagina + 1} de ${d.paginas.size}" }
                .onSizeChanged { val p = d.actualPagina; val antes = d.vista; d.vista = it; if (antes.width != 0 && antes.width != it.width) { d.imagenes.clear(); d.detalles = emptyMap(); d.desp = Offset.Zero; d.desp = d.irA(p) } }
                .then(gestos),
        ) {
            if (d.vista.width == 0) return@Canvas
            for (i in d.visibles()) {
                val r = d.caja(i)
                drawRect(Color.White, r.topLeft, r.size)
                d.imagenes[i]?.let { drawImage(it.mapa.asImageBitmap(), IntOffset.Zero, IntSize(it.mapa.width, it.mapa.height), IntOffset(r.left.roundToInt(), r.top.roundToInt()), IntSize(r.width.roundToInt(), r.height.roundToInt()), filterQuality = FilterQuality.Medium) }
                d.detalles[i]?.takeIf { it.version == d.version }?.let { q ->
                    val k = r.width / q.pw
                    drawImage(q.mapa.asImageBitmap(), IntOffset.Zero, IntSize(q.mapa.width, q.mapa.height), IntOffset((r.left + q.x * k).roundToInt(), (r.top + q.y * k).roundToInt()), IntSize((q.mapa.width * k).roundToInt(), (q.mapa.height * k).roundToInt()), filterQuality = FilterQuality.Medium)
                }
                clipRect(r.left, r.top, r.right, r.bottom) {
                    d.hallazgos.forEachIndexed { n, h -> if (h.pag == i) h.cajas.forEach { c -> val a = d.afin(i).caja(c); val o = d.aPantalla(i, a.x0, a.y0); val f = d.aPantalla(i, a.x1, a.y1); drawRect(Color(if (n == d.actual) 0xFFE8A33D else 0xFFF3DB8E), o, Size(f.x - o.x, f.y - o.y), blendMode = BlendMode.Multiply) } }
                    d.marcas.forEach { if (it.pag == i) pintar(d, it, letra) }
                    d.elegida?.let { e -> d.marcas.firstOrNull { it.id == e && it.pag == i }?.let { m -> val a = d.afin(i).caja(m.caja.crecer(3f)); val o = d.aPantalla(i, a.x0, a.y0); val f = d.aPantalla(i, a.x1, a.y1); drawRoundRect(Color(0xFF34383F), o, Size(f.x - o.x, f.y - o.y), CornerRadius(8f), Stroke(3f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(14f, 9f)))) } }
                    trazo?.let { (p, v) -> if (p == i && v.size > 1) provisional(d, p, v, color) }
                }
            }
            d.seleccion?.let { s ->
                d.cajasSel.forEach { c -> val a = d.afin(s.pag).caja(c); val o = d.aPantalla(s.pag, a.x0, a.y0); val f = d.aPantalla(s.pag, a.x1, a.y1); drawRect(Color(0xFFC6CAD1), o, Size(f.x - o.x, f.y - o.y), blendMode = BlendMode.Multiply) }
                puntas()?.let { (a, b) ->
                    val tinta = Color(0xFF34383F)
                    for ((p, lado) in listOf(a to -1f, b to 1f)) {
                        val c = p + Offset(lado * tirador, tirador)
                        drawCircle(tinta, tirador, c)
                        drawRect(tinta, Offset(min(p.x, c.x), p.y), Size(tirador, tirador))
                    }
                }
            }
        }

        MenuSeleccion(app, d, puntas(), ::marcarSeleccion)

        // Barra superior
        AnimatedVisibility(barras || buscando, Modifier.align(Alignment.TopCenter), enter = fadeIn() + slideInVertically { -it / 2 }, exit = fadeOut() + slideOutVertically { -it / 2 }) {
            Box(Modifier.fillMaxWidth().background(T.lectura).linea(T.borde, abajo = true).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
                if (buscando) Buscador(d, { buscando = false; d.hallazgos = emptyList() }) { irAnimado(it) }
                else Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    BotonIcono(Ic.ARROW_LEFT, "Volver") { salir() }
                    Column(Modifier.weight(1f).tocable("Cambiar nombre") { hoja = "nombre" }.padding(horizontal = 8.dp, vertical = 4.dp)) {
                        Texto(d.ficha.nombre, tam = 15.sp, peso = FontWeight.SemiBold, lineas = 1)
                        val firma = when { d.firmas.isEmpty() -> ""; d.firmas.all { it.sana } && d.firmas.last().todo -> "  ·  Firmado"; else -> "  ·  Revisa la firma" }
                        Texto("${d.actualPagina + 1} de ${d.paginas.size}$firma", tam = 11.sp, color = if (firma.endsWith("firma")) T.aviso else T.suave, lineas = 1)
                    }
                    AnimatedVisibility(d.cambiado, enter = fadeIn() + expandHorizontally(), exit = fadeOut() + shrinkHorizontally()) {
                        Row(Modifier.padding(end = 4.dp).clip(RoundedCornerShape(12.dp)).background(T.principal), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.tocable("Guardar", d.ocupado == null, RoundedCornerShape(12.dp)) { app.guardar(d) }.padding(start = 16.dp, end = 10.dp, top = 9.dp, bottom = 9.dp)) { Texto(if (d.ocupado != null) "…" else "Guardar", tam = 13.sp, color = T.sobrePrincipal, peso = FontWeight.Medium) }
                            Box(Modifier.size(1.dp, 18.dp).background(T.sobrePrincipal.copy(alpha = .25f)))
                            Box(Modifier.tocable("Guardar como copia", d.ocupado == null, RoundedCornerShape(12.dp)) { hoja = "copia" }.padding(start = 8.dp, end = 12.dp, top = 9.dp, bottom = 9.dp)) { Icono(Ic.CARET_DOWN, 16.dp, T.sobrePrincipal) }
                        }
                    }
                    if (!d.cambiado) BotonIcono(Ic.MAGNIFYING_GLASS, "Buscar en el documento") { buscando = true; d.util = Util.Ver }
                    BotonIcono(Ic.DOTS_THREE_VERTICAL, "Más opciones") { hoja = "mas" }
                }
            }
        }

        // Barra inferior
        AnimatedVisibility((barras || d.util != Util.Ver) && !buscando, Modifier.align(Alignment.BottomCenter), enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut() + slideOutVertically { it / 2 }) {
            Box(Modifier.fillMaxWidth().background(T.lectura).linea(T.borde, abajo = false).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))) {
                AnimatedContent(d.util != Util.Ver, label = "barra", transitionSpec = { fadeIn(tween(180)) togetherWith fadeOut(tween(120)) using SizeTransform(clip = false) }) { marcando ->
                    if (marcando) BarraMarcas(app, d) else Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 8.dp), Arrangement.SpaceEvenly) {
                        BotonBarra(Ic.SIGNATURE, "Firmar") { hoja = "firmar" }
                        BotonBarra(Ic.HIGHLIGHTER, "Marcar") { if (d.editable) d.util = Util.Resaltar else app.decir(d.motivo.ifEmpty { "Este documento no admite marcas." }) }
                        BotonBarra(Ic.SHARE_NETWORK, "Compartir") { if (d.cambiado) app.guardar(d) { act?.compartir(app, d.ficha) } else act?.compartir(app, d.ficha) }
                        if (d.firmas.isNotEmpty()) BotonBarra(Ic.SEAL_CHECK, "Firmas") { hoja = "firmas" }
                        else BotonBarra(Ic.PRINTER, "Imprimir") { act?.let { imprimir(it, d) } }
                    }
                }
            }
        }
        if (app.recienFirmado) Celebracion(app, d, Modifier.align(Alignment.Center)) { hoja = "firmas" }
    }

    escribir?.let { (pag, en) ->
        EscribirTexto(app, { escribir = null }) { s, tam ->
            val p = Paint().apply { typeface = letra; textSize = 100f }
            val ls = s.lines()
            val w = ls.maxOf { p.measureText(it) } * tam / 100f + 3f
            val h = ls.size * tam * INTERLINEA + tam * .3f
            val x = en.x.coerceAtMost(max(4f, d.paginas[pag].width - w - 4f)); val y = (en.y - tam * .6f).coerceIn(2f, max(2f, d.paginas[pag].height - h - 2f))
            val c = d.afin(pag).inversa.caja(Caja(x, y, x + w, y + h))
            val m = nueva(pag, "texto", listOf(c.x0, c.y0, c.x1, c.y1), 1f, s, tam)
            d.agregar(listOf(m))
            d.elegida = m.id
            d.util = Util.Mover
            escribir = null
        }
    }
    when (hoja) {
        "nombre" -> CambiarNombre(d.ficha.nombre, { hoja = null }) { app.renombrar(d.ficha, it); hoja = null }
        "copia" -> CambiarNombre(d.ficha.nombre + " (copia)", { hoja = null }, "Guardar como copia", "Guardar") { app.guardar(d, it); hoja = null }
        "salir" -> Dialogo("¿Guardar los cambios?", { hoja = null }, "Guardar", { hoja = null; app.guardar(d) { app.atras(); app.cerrarDoc() } }, "No guardar", { hoja = null; app.atras(); app.cerrarDoc() }) {
            Texto("Hay marcas nuevas en “${d.ficha.nombre}”.", color = T.suave)
        }
        "firmar" -> HojaFirmar(app, d) { hoja = null }
        "firmas" -> HojaFirmas(d) { hoja = null }
        "mas" -> Hoja({ hoja = null }) {
            Titulo(d.ficha.nombre)
            Texto("${d.paginas.size} ${if (d.paginas.size == 1) "página" else "páginas"}  ·  ${peso(d.bytes)}" + (if (d.ficha.uri == null && !d.ficha.prestado) "  ·  ${d.ficha.archivo.parentFile?.name}" else ""), Modifier.padding(start = 6.dp, bottom = 8.dp), 12.sp, T.suave)
            Fila(Ic.PENCIL_SIMPLE, "Cambiar nombre") { hoja = "nombre" }
            Fila(Ic.COPY, "Guardar como copia") { hoja = "copia" }
            Fila(Ic.PRINTER, "Imprimir") { hoja = null; act?.let { imprimir(it, d) } }
            if (d.firmas.isNotEmpty()) Fila(Ic.SEAL_CHECK, "Firmas del documento", "${d.firmas.size}") { hoja = "firmas" }
            Fila(if (app.claro) Ic.MOON else Ic.SUN, if (app.claro) "Usar apariencia oscura" else "Usar apariencia clara") { app.ponerClaro(!app.claro) }
        }
    }
}

/** Línea fina en el borde de una barra; sustituye a las sombras. */
private fun Modifier.linea(c: Color, abajo: Boolean) = drawBehind { val y = if (abajo) size.height - .5.dp.toPx() else .5.dp.toPx(); drawLine(c, Offset(0f, y), Offset(size.width, y), 1.dp.toPx()) }

/** Quita puntos redundantes para que el lápiz quede fluido y el archivo no crezca. */
private fun suavizar(p: List<Offset>): List<Offset> {
    val v = ArrayList<Offset>()
    for (o in p) if (v.isEmpty() || (o - v.last()).getDistance() > .9f) v.add(o)
    if (v.size < 3) return p
    return v.mapIndexed { i, o -> if (i == 0 || i == v.lastIndex) o else Offset((v[i - 1].x + 2 * o.x + v[i + 1].x) / 4, (v[i - 1].y + 2 * o.y + v[i + 1].y) / 4) }
}

private fun DrawScope.pintar(d: Documento, m: Marca, letra: Typeface) {
    val col = Color(0xFF000000 or m.color.toLong())
    val af = d.afin(m.pag)
    val e = d.escala()
    fun p(i: Int) = d.aPantalla(m.pag, af.x(m.n[i * 2], m.n[i * 2 + 1]), af.y(m.n[i * 2], m.n[i * 2 + 1]))
    fun caja(c: Caja): Rect { val a = af.caja(c); return Rect(d.aPantalla(m.pag, a.x0, a.y0), d.aPantalla(m.pag, a.x1, a.y1)) }
    val grosor = Stroke(m.grosor * e, cap = StrokeCap.Round, join = StrokeJoin.Round)
    when (m.tipo) {
        "resaltado" -> Caja.lista(m.n.toFloatArray()).forEach { val r = caja(it); drawRect(col, r.topLeft, r.size, blendMode = BlendMode.Multiply) }
        "subrayado", "tachado" -> Caja.lista(m.n.toFloatArray()).forEach {
            val r = caja(it)
            val y = r.bottom - r.height * if (m.tipo == "subrayado") .08f else .42f
            drawLine(col, Offset(r.left, y), Offset(r.right, y), max(r.height * .07f, .7f * e))
        }
        "marco" -> { val r = caja(m.caja); drawRect(col, r.topLeft, r.size, style = Stroke(m.grosor * e)) }
        "flecha" -> flecha(p(0), p(1), col, m.grosor * e)
        "trazo" -> drawPath(Path().apply { for (i in 0 until m.n.size / 2) p(i).let { if (i == 0) moveTo(it.x, it.y) else lineTo(it.x, it.y) } }, col, style = grosor)
        "texto" -> {
            val r = caja(m.caja)
            val t = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = letra; textSize = m.tam * e; color = col.toArgb() }
            drawIntoCanvas { c -> m.texto.lines().forEachIndexed { i, l -> c.nativeCanvas.drawText(l, r.left + e, r.top + m.tam * e * (1.02f + i * INTERLINEA), t) } }
        }
    }
}

private fun DrawScope.flecha(a: Offset, b: Offset, c: Color, g: Float) {
    val ang = atan2(b.y - a.y, b.x - a.x)
    val l = g * 4f + g * 1.7f
    drawLine(c, a, b, g, StrokeCap.Round)
    for (s in listOf(2.65f, -2.65f)) drawLine(c, b, b + Offset(cos(ang + s) * l, sin(ang + s) * l), g, StrokeCap.Round)
}

private fun DrawScope.provisional(d: Documento, pag: Int, v: List<Offset>, c: Color) {
    val q = v.map { d.aPantalla(pag, it.x, it.y) }
    val a = q.first(); val b = q.last()
    val g = 1.8f * d.escala()
    val r = Rect(min(a.x, b.x), min(a.y, b.y), max(a.x, b.x), max(a.y, b.y))
    when (d.util) {
        Util.Lapiz -> drawPath(Path().apply { q.forEachIndexed { i, o -> if (i == 0) moveTo(o.x, o.y) else lineTo(o.x, o.y) } }, c, style = Stroke(g, cap = StrokeCap.Round, join = StrokeJoin.Round))
        Util.Flecha -> flecha(a, b, c, g)
        Util.Marco -> drawRect(c, r.topLeft, r.size, style = Stroke(g))
        else -> { val k = if (r.height < 12f * d.escala()) 6f * d.escala() else 0f; drawRect(c.copy(alpha = .55f), Offset(r.left, r.top - k), Size(r.width, r.height + 2 * k), blendMode = BlendMode.Multiply) }
    }
}

@Composable
private fun BoxScope.MenuSeleccion(app: App, d: Documento, puntas: Pair<Offset, Offset>?, marcar: (String) -> Unit) {
    val s = d.seleccion
    val (a, b) = puntas ?: return
    if (s == null) return
    val ctx = LocalContext.current
    val alcance = rememberCoroutineScope()
    val den = LocalDensity.current
    val arriba = d.cajasSel.firstOrNull()?.let { d.aPantalla(s.pag, 0f, d.afin(s.pag).caja(it).y0).y } ?: a.y
    val alto = with(den) { 54.dp.toPx() }
    val y = if (arriba - alto * 1.3f > d.arriba) arriba - alto * 1.3f else min(b.y + with(den) { 34.dp.toPx() }, d.vista.height - d.abajo - alto)
    Row(Modifier.align(Alignment.TopCenter).offset { IntOffset(0, y.roundToInt()) }.plana(forma = RoundedCornerShape(RADIO), borde = true).padding(horizontal = 6.dp, vertical = 2.dp)) {
        BotonIcono(Ic.COPY, "Copiar") {
            alcance.launch {
                val t = withContext(HiloPdf) { Nucleo.copiar(d.id, s.pag, min(s.a, s.b), max(s.a, s.b)) } ?: ""
                (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(ClipData.newPlainText("LexLeo", t))
                d.seleccion = null
                if (android.os.Build.VERSION.SDK_INT < 33) app.decir("Copiado")
            }
        }
        if (d.editable) {
            BotonIcono(Ic.HIGHLIGHTER, "Resaltar") { marcar("resaltado") }
            BotonIcono(Ic.TEXT_UNDERLINE, "Subrayar") { marcar("subrayado") }
            BotonIcono(Ic.TEXT_STRIKETHROUGH, "Tachar") { marcar("tachado") }
        }
    }
}

@Composable
private fun BarraMarcas(app: App, d: Documento) {
    LaunchedEffect(Unit) { if (app.primera("marcas")) app.decir("Con un dedo marcas. Con dos dedos mueves y acercas la página.") }
    Column(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 6.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                val cual = app.colorDe(d.util)
                COLORES.take(if (d.util == Util.Resaltar) 4 else 6).forEachIndexed { i, c ->
                    val e by animateDpAsState(if (i == cual) 25.dp else 19.dp, spring(.6f, 500f), label = "color")
                    Box(Modifier.size(36.dp).tocable("Color ${listOf("amarillo", "verde", "tinta", "rosado", "rojo", "oscuro")[i]}", forma = CircleShape) { app.ponerColor(d.util, i) }, Alignment.Center) {
                        Box(Modifier.size(e).clip(CircleShape).background(Color(0xFF000000 or c.toLong())).border(if (i == cual) 2.dp else 1.dp, if (i == cual) T.texto else T.borde, CircleShape))
                    }
                }
            }
            Row {
                BotonIcono(Ic.ARROW_COUNTER_CLOCKWISE, "Deshacer", activo = d.puedeDeshacer, tam = 20.dp) { val n = d.quitar.size; d.deshacer(); if (d.quitar.size != n) app.redibujar(d) }
                BotonIcono(Ic.ARROW_CLOCKWISE, "Rehacer", activo = d.puedeRehacer, tam = 20.dp) { val n = d.quitar.size; d.rehacer(); if (d.quitar.size != n) app.redibujar(d) }
                BotonIcono(Ic.CHECK, "Terminar de marcar", tam = 22.dp) { d.util = Util.Ver; d.elegida = null }
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
            for ((u, i, n) in listOf(
                Triple(Util.Resaltar, Ic.HIGHLIGHTER, "Resaltar"), Triple(Util.Subrayar, Ic.TEXT_UNDERLINE, "Subrayar"), Triple(Util.Tachar, Ic.TEXT_STRIKETHROUGH, "Tachar"),
                Triple(Util.Lapiz, Ic.PENCIL_LINE, "Lápiz"), Triple(Util.Texto, Ic.TEXT_T, "Texto"), Triple(Util.Flecha, Ic.ARROW_UP_RIGHT, "Flecha"),
                Triple(Util.Marco, Ic.RECTANGLE, "Marco"), Triple(Util.Mover, Ic.HAND, "Mover"), Triple(Util.Borrar, Ic.ERASER, "Borrar"),
            )) Herramienta(i, n, d.util == u, Modifier.weight(1f)) { d.util = u; d.elegida = null; d.seleccion = null }
        }
    }
}

/** Las nueve herramientas caben a lo ancho; el nombre aparece en la elegida. */
@Composable
private fun Herramienta(i: String, nombre: String, elegida: Boolean, modifier: Modifier, alTocar: () -> Unit) {
    val f by animateColorAsState(if (elegida) T.alto else T.alto.copy(alpha = 0f), tween(180), label = "fondo")
    val a by animateFloatAsState(if (elegida) 1f else 0f, tween(180), label = "nombre")
    Column(modifier.height(56.dp).tocable(nombre, alTocar = alTocar).background(f), Arrangement.Center, Alignment.CenterHorizontally) {
        Icono(i, 23.dp, if (elegida) T.principal else T.texto, Modifier.graphicsLayer { translationY = 7.dp.toPx() * (1f - a) })
        androidx.compose.material3.Text(nombre, Modifier.graphicsLayer { alpha = a }.wrapContentWidth(unbounded = true).clearAndSetSemantics {}, color = T.texto, fontSize = 9.5.sp, lineHeight = 14.sp, maxLines = 1, softWrap = false)
    }
}

@Composable
private fun EscribirTexto(app: App, cerrar: () -> Unit, listo: (String, Float) -> Unit) {
    var s by remember { mutableStateOf("") }
    var tam by remember { mutableFloatStateOf(12f) }
    Dialogo("Texto sobre la página", cerrar, "Poner", { listo(s.trimEnd(), tam) }, activo = s.isNotBlank()) {
        Campo(s, { s = it }, pista = "Escribe aquí", unaLinea = false)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for ((n, t) in listOf("Pequeño" to 9f, "Normal" to 12f, "Grande" to 18f)) Pastilla(n, tam == t) { tam = t } }
    }
}

@Composable
private fun Buscador(d: Documento, cerrar: () -> Unit, ir: (Offset) -> Unit) {
    var q by remember { mutableStateOf("") }
    var trabajando by remember { mutableStateOf(false) }
    val foco = remember { androidx.compose.ui.focus.FocusRequester() }
    LaunchedEffect(Unit) { foco.requestFocus() }
    fun llevar(n: Int) {
        if (d.hallazgos.isEmpty()) return
        d.actual = (n + d.hallazgos.size) % d.hallazgos.size
        val h = d.hallazgos[d.actual]
        ir(d.irA(h.pag, d.afin(h.pag).caja(h.cajas.firstOrNull() ?: return).y0))
    }
    LaunchedEffect(q) {
        d.hallazgos = emptyList(); d.actual = 0
        if (q.isBlank()) return@LaunchedEffect
        delay(280)
        trabajando = true
        val desde = d.actualPagina
        var primero = true
        for (k in d.paginas.indices) {
            val v = withContext(HiloPdf) { Nucleo.buscar(d.id, k, q) } ?: "[]"
            val a = JSONArray(v)
            if (a.length() == 0) continue
            val nuevos = (0 until a.length()).map { i -> val c = a.getJSONArray(i); Hallazgo(k, Caja.lista(FloatArray(c.length()) { c.getDouble(it).toFloat() })) }
            // La transformación de la página hace falta para ubicar el hallazgo aunque aún no se haya dibujado.
            if (d.afines[k] == null) withContext(HiloPdf) { Documento.dibujar(d.id, k, 8, 8, 0, 0, 8, 8) { af -> d.afines[k] = af } }
            d.hallazgos = d.hallazgos + nuevos
            if (primero && k >= desde) { primero = false; llevar(d.hallazgos.size - nuevos.size) }
        }
        if (primero && d.hallazgos.isNotEmpty()) llevar(0)
        trabajando = false
    }
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        BotonIcono(Ic.X, "Cerrar búsqueda", alTocar = cerrar)
        Box(Modifier.weight(1f).padding(horizontal = 6.dp), Alignment.CenterStart) {
            if (q.isEmpty()) Texto("Buscar en el documento", tam = 15.sp, color = T.suave)
            androidx.compose.foundation.text.BasicTextField(
                q, { q = it }, Modifier.fillMaxWidth().focusRequester(foco).semantics { contentDescription = "Buscar en el documento" }, singleLine = true,
                textStyle = androidx.compose.ui.text.TextStyle(fontFamily = LocalLetras.current.normal, fontSize = 15.sp, color = T.texto), cursorBrush = SolidColor(T.texto),
            )
        }
        if (q.isNotBlank()) Texto(if (d.hallazgos.isEmpty()) (if (trabajando) "…" else "Sin resultados") else "${d.actual + 1}/${d.hallazgos.size}", tam = 12.sp, color = T.suave)
        BotonIcono(Ic.CARET_UP, "Anterior", activo = d.hallazgos.isNotEmpty(), tam = 18.dp) { llevar(d.actual - 1) }
        BotonIcono(Ic.CARET_DOWN, "Siguiente", activo = d.hallazgos.isNotEmpty(), tam = 18.dp) { llevar(d.actual + 1) }
    }
}

private fun imprimir(act: android.app.Activity, d: Documento) {
    val f = d.ficha
    (act.getSystemService(Context.PRINT_SERVICE) as PrintManager).print(f.nombre, object : PrintDocumentAdapter() {
        override fun onLayout(a: PrintAttributes?, b: PrintAttributes, c: CancellationSignal?, r: LayoutResultCallback, e: android.os.Bundle?) {
            if (c?.isCanceled == true) return r.onLayoutCancelled()
            r.onLayoutFinished(PrintDocumentInfo.Builder("${f.nombre}.pdf").setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).setPageCount(d.paginas.size).build(), a != b)
        }
        override fun onWrite(p: Array<PageRange>, s: ParcelFileDescriptor, c: CancellationSignal?, r: WriteResultCallback) {
            try {
                f.archivo.inputStream().use { e -> java.io.FileOutputStream(s.fileDescriptor).use { e.copyTo(it) } }
                r.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
            } catch (e: Exception) { r.onWriteFailed(e.message) }
        }
    }, null)
}
