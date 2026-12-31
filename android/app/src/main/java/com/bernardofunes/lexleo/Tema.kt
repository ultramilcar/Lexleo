package com.bernardofunes.lexleo

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** La paleta de LexLeo en sus dos versiones. */
class Paleta(
    val lectura: Color, val panel: Color, val alto: Color, val borde: Color, val texto: Color, val suave: Color,
    val principal: Color, val sobrePrincipal: Color, val bien: Color, val aviso: Color, val mal: Color, val claro: Boolean,
)

private fun c(h: Long) = Color(0xFF000000 or h)
val Oscuro = Paleta(c(0x06141B), c(0x11212D), c(0x253745), c(0x253745), c(0xCCD0CF), c(0x9BA8AB), c(0xCCD0CF), c(0x06141B), c(0x8FC1A9), c(0xD9BE8A), c(0xDE9A97), false)
val Claro = Paleta(c(0xCCD0CF), c(0xEFEFEF), c(0xDCE0E0), c(0xCCD0CF), c(0x06141B), c(0x4A5C6A), c(0x11212D), c(0xEFEFEF), c(0x2F7A5B), c(0x8A6116), c(0xA63D3A), true)

/** Colores para marcar: los mismos de la versión para Windows. */
val COLORES = listOf(0xFFE066, 0x9EE0A0, 0x8CC8F5, 0xF6AAC8, 0xD6403C, 0x11212D)

val LocalPaleta = staticCompositionLocalOf { Oscuro }
val T: Paleta @Composable @ReadOnlyComposable get() = LocalPaleta.current

class Letras(val normal: FontFamily, val elegante: FontFamily, val iconos: FontFamily)
val LocalLetras = staticCompositionLocalOf<Letras> { error("sin letras") }

@Composable
fun Tema(claro: Boolean, contenido: @Composable () -> Unit) {
    val ctx = LocalContext.current
    val letras = remember {
        val a = ctx.assets
        Letras(
            FontFamily(
                Font("Poppins_300Light.ttf", a, FontWeight.Light), Font("Poppins_400Regular.ttf", a, FontWeight.Normal),
                Font("Poppins_500Medium.ttf", a, FontWeight.Medium), Font("Poppins_600SemiBold.ttf", a, FontWeight.SemiBold),
            ),
            FontFamily(Font("PlayfairDisplay_600SemiBold_Italic.ttf", a, FontWeight.SemiBold, FontStyle.Italic)),
            FontFamily(Font("iconos.ttf", a)),
        )
    }
    val p = if (claro) Claro else Oscuro
    val base = if (claro) lightColorScheme() else darkColorScheme()
    val esquema = base.copy(
        primary = p.principal, onPrimary = p.sobrePrincipal, primaryContainer = p.alto, onPrimaryContainer = p.texto,
        secondary = p.suave, onSecondary = p.panel, secondaryContainer = p.alto, onSecondaryContainer = p.texto,
        background = p.lectura, onBackground = p.texto, surface = p.panel, onSurface = p.texto, surfaceVariant = p.alto, onSurfaceVariant = p.suave,
        surfaceContainer = p.panel, surfaceContainerLow = p.panel, surfaceContainerHigh = p.panel, surfaceContainerHighest = p.alto, surfaceContainerLowest = p.panel,
        outline = p.suave, outlineVariant = p.borde, error = p.mal, surfaceTint = Color.Transparent, scrim = Color.Black,
    )
    CompositionLocalProvider(LocalPaleta provides p, LocalLetras provides letras) {
        val t = Typography()
        val n = letras.normal
        MaterialTheme(
            colorScheme = esquema,
            typography = Typography(
                displayLarge = t.displayLarge.copy(fontFamily = n), headlineSmall = t.headlineSmall.copy(fontFamily = n, fontSize = 19.sp, fontWeight = FontWeight.Medium),
                titleLarge = t.titleLarge.copy(fontFamily = n), titleMedium = t.titleMedium.copy(fontFamily = n), titleSmall = t.titleSmall.copy(fontFamily = n),
                bodyLarge = t.bodyLarge.copy(fontFamily = n, fontSize = 15.sp), bodyMedium = t.bodyMedium.copy(fontFamily = n), bodySmall = t.bodySmall.copy(fontFamily = n),
                labelLarge = t.labelLarge.copy(fontFamily = n), labelMedium = t.labelMedium.copy(fontFamily = n), labelSmall = t.labelSmall.copy(fontFamily = n),
            ),
        ) {
            CompositionLocalProvider(LocalContentColor provides p.texto, LocalTextStyle provides TextStyle(fontFamily = n, fontSize = 14.sp, color = p.texto), content = contenido)
        }
    }
}

@Composable
fun Texto(t: String, modifier: Modifier = Modifier, tam: TextUnit = 14.sp, color: Color = T.texto, peso: FontWeight = FontWeight.Normal, lineas: Int = Int.MAX_VALUE, centrado: Boolean = false) =
    Text(
        t, modifier, color = color, fontSize = tam, lineHeight = tam * 1.45f, fontWeight = peso, maxLines = lineas, overflow = TextOverflow.Ellipsis,
        textAlign = if (centrado) androidx.compose.ui.text.style.TextAlign.Center else null,
    )

@Composable
fun Icono(i: String, tam: Dp = 22.dp, color: Color = T.texto, modifier: Modifier = Modifier) {
    val s = with(androidx.compose.ui.platform.LocalDensity.current) { tam.toSp() }
    Box(modifier.size(tam).clearAndSetSemantics {}, Alignment.Center) {
        Text(i, fontFamily = LocalLetras.current.iconos, fontSize = s, lineHeight = s, color = color, softWrap = false, overflow = TextOverflow.Visible)
    }
}

/** Se hunde apenas al tocarlo: la animación que comparten todos los botones. */
@Composable
fun Modifier.tocable(nombre: String, activo: Boolean = true, forma: androidx.compose.ui.graphics.Shape = RoundedCornerShape(14.dp), alTocar: () -> Unit): Modifier {
    val f = remember { MutableInteractionSource() }
    val hundido by f.collectIsPressedAsState()
    val e by animateFloatAsState(if (hundido) .95f else 1f, tween(130), label = "hundir")
    return this
        .graphicsLayer { scaleX = e; scaleY = e; alpha = if (activo) 1f else .38f }
        .clip(forma)
        .clickable(f, ripple(color = T.suave), enabled = activo, role = Role.Button, onClick = alTocar)
        .semantics { contentDescription = nombre }
}

@Composable
fun BotonIcono(i: String, nombre: String, modifier: Modifier = Modifier, activo: Boolean = true, elegido: Boolean = false, color: Color = T.texto, tam: Dp = 22.dp, alTocar: () -> Unit) {
    val fondo by animateColorAsState(if (elegido) T.alto else T.alto.copy(alpha = 0f), tween(180), label = "fondo")
    Box(modifier.size(46.dp).tocable(nombre, activo, CircleShape, alTocar).background(fondo), Alignment.Center) { Icono(i, tam, color) }
}

/** Icono con su nombre debajo, para las barras inferiores. */
@Composable
fun BotonBarra(i: String, nombre: String, modifier: Modifier = Modifier, activo: Boolean = true, elegido: Boolean = false, alTocar: () -> Unit) {
    val col by animateColorAsState(if (elegido) T.principal else T.suave, tween(180), label = "color")
    val fondo by animateColorAsState(if (elegido) T.alto else T.alto.copy(alpha = 0f), tween(180), label = "fondo")
    Column(
        modifier.tocable(nombre, activo, alTocar = alTocar).background(fondo).padding(horizontal = 4.dp, vertical = 8.dp).widthIn(min = 52.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Icono(i, 23.dp, if (elegido) T.principal else T.texto)
        Text(nombre, fontSize = 11.sp, lineHeight = 14.sp, color = col, maxLines = 1, modifier = Modifier.clearAndSetSemantics {})
    }
}

@Composable
fun Boton(texto: String, modifier: Modifier = Modifier, icono: String? = null, principal: Boolean = true, activo: Boolean = true, alTocar: () -> Unit) {
    val (f, t) = if (principal) T.principal to T.sobrePrincipal else T.alto to T.texto
    Row(
        modifier.heightIn(min = 50.dp).tocable(texto, activo, RoundedCornerShape(16.dp), alTocar).background(f).padding(horizontal = 20.dp, vertical = 10.dp),
        Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        icono?.let { Icono(it, 20.dp, t) }
        Text(texto, color = t, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, modifier = Modifier.clearAndSetSemantics {})
    }
}

/** Fila de menú: icono, texto y un detalle opcional. */
@Composable
fun Fila(icono: String, texto: String, detalle: String? = null, activo: Boolean = true, color: Color = T.texto, extra: (@Composable () -> Unit)? = null, alTocar: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().tocable(texto, activo, alTocar = alTocar).padding(horizontal = 14.dp, vertical = 13.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        Icono(icono, 23.dp, color)
        Column(Modifier.weight(1f)) {
            Texto(texto, tam = 14.5.sp, color = color)
            detalle?.let { Texto(it, tam = 12.sp, color = T.suave) }
        }
        extra?.invoke()
    }
}

/** Pastilla que se elige entre varias. */
@Composable
fun Pastilla(texto: String, elegida: Boolean, modifier: Modifier = Modifier, alTocar: () -> Unit) {
    val f by animateColorAsState(if (elegida) T.principal else T.alto, tween(180), label = "pastilla")
    val c by animateColorAsState(if (elegida) T.sobrePrincipal else T.texto, tween(180), label = "letra")
    Box(modifier.tocable(texto, forma = CircleShape, alTocar = alTocar).background(f).padding(horizontal = 15.dp, vertical = 8.dp), Alignment.Center) {
        Text(texto, color = c, fontSize = 12.5.sp, lineHeight = 17.sp, maxLines = 1, modifier = Modifier.clearAndSetSemantics {})
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Hoja(cerrar: () -> Unit, contenido: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(
        cerrar, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = T.panel, contentColor = T.texto,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp), tonalElevation = 0.dp,
        dragHandle = { Box(Modifier.padding(top = 12.dp, bottom = 6.dp).size(38.dp, 4.dp).clip(CircleShape).background(T.borde)) },
    ) {
        CompositionLocalProvider(LocalTextStyle provides TextStyle(fontFamily = LocalLetras.current.normal, fontSize = 14.sp, color = T.texto)) {
            Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 20.dp), content = contenido)
        }
    }
}

@Composable
fun Titulo(t: String, modifier: Modifier = Modifier) = Texto(t, modifier.padding(start = 6.dp, top = 4.dp, bottom = 10.dp), 18.sp, peso = FontWeight.Medium)

@Composable
fun Campo(valor: String, cambiar: (String) -> Unit, modifier: Modifier = Modifier, pista: String = "", unaLinea: Boolean = true, clave: Boolean = false, alListo: () -> Unit = {}) {
    OutlinedTextField(
        valor, cambiar, modifier.fillMaxWidth(), singleLine = unaLinea, shape = RoundedCornerShape(14.dp),
        textStyle = LocalTextStyle.current.copy(fontSize = 15.sp, color = T.texto),
        placeholder = { if (pista.isNotEmpty()) Texto(pista, color = T.suave) },
        visualTransformation = if (clave) androidx.compose.ui.text.input.PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None,
        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
            capitalization = if (clave) androidx.compose.ui.text.input.KeyboardCapitalization.None else androidx.compose.ui.text.input.KeyboardCapitalization.Sentences,
            keyboardType = if (clave) androidx.compose.ui.text.input.KeyboardType.Password else androidx.compose.ui.text.input.KeyboardType.Text,
            imeAction = if (unaLinea) androidx.compose.ui.text.input.ImeAction.Done else androidx.compose.ui.text.input.ImeAction.Default,
        ),
        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { alListo() }),
        colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = T.suave, unfocusedBorderColor = T.borde, cursorColor = T.texto,
            focusedContainerColor = T.panel, unfocusedContainerColor = T.panel,
        ),
    )
}

/** Diálogo con el estilo de la aplicación. */
@Composable
fun Dialogo(titulo: String, cerrar: () -> Unit, aceptar: String, alAceptar: () -> Unit, otro: String? = null, alOtro: () -> Unit = {}, activo: Boolean = true, contenido: @Composable ColumnScope.() -> Unit) {
    AlertDialog(
        cerrar, containerColor = T.panel, shape = RoundedCornerShape(26.dp), tonalElevation = 0.dp,
        title = { Texto(titulo, tam = 18.sp, peso = FontWeight.Medium) },
        text = { Column(verticalArrangement = Arrangement.spacedBy(12.dp), content = contenido) },
        confirmButton = { TextButton(alAceptar, enabled = activo) { Text(aceptar, color = if (activo) T.texto else T.suave, fontWeight = FontWeight.SemiBold) } },
        dismissButton = {
            Row {
                // Con tres salidas, cancelar es tocar fuera o volver: así las otras dos quedan en una línea.
                if (otro != null) TextButton(alOtro) { Text(otro, color = T.suave) } else TextButton(cerrar) { Text("Cancelar", color = T.suave) }
            }
        },
    )
}

@Composable
fun Girando(tam: Dp = 26.dp) = CircularProgressIndicator(Modifier.size(tam), color = T.suave, trackColor = T.alto, strokeWidth = 2.5.dp)
