//! Colores, letras y controles propios de LexLeo.
use eframe::egui::*;

pub static POPPINS_LIGERA: &[u8] = include_bytes!("../recursos/letras/Poppins_300Light.ttf");
pub static POPPINS: &[u8] = include_bytes!("../recursos/letras/Poppins_400Regular.ttf");
pub static POPPINS_MEDIA: &[u8] = include_bytes!("../recursos/letras/Poppins_500Medium.ttf");
pub static POPPINS_FUERTE: &[u8] = include_bytes!("../recursos/letras/Poppins_600SemiBold.ttf");
static ELEGANTE: &[u8] = include_bytes!("../recursos/letras/PlayfairDisplay_600SemiBold_Italic.ttf");

pub use egui_phosphor::light as ico;

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Tema {
    pub lectura: Color32,
    pub barra: Color32,
    pub panel: Color32,
    pub alto: Color32,
    pub borde: Color32,
    pub texto: Color32,
    pub suave: Color32,
    pub principal: Color32,
    pub sobre_principal: Color32,
    pub bien: Color32,
    pub aviso: Color32,
    pub mal: Color32,
}
pub const OSCURO: Tema = Tema {
    lectura: c(0x06141B),
    barra: c(0x06141B),
    panel: c(0x11212D),
    alto: c(0x253745),
    borde: c(0x253745),
    texto: c(0xCCD0CF),
    suave: c(0x9BA8AB),
    principal: c(0xCCD0CF),
    sobre_principal: c(0x06141B),
    bien: c(0x8FC1A9),
    aviso: c(0xD9BE8A),
    mal: c(0xDE9A97),
};
pub const CLARO: Tema = Tema {
    lectura: c(0xCCD0CF),
    barra: c(0xCCD0CF),
    panel: c(0xEFEFEF),
    alto: c(0xDCE0E0),
    borde: c(0xCCD0CF),
    texto: c(0x06141B),
    suave: c(0x4A5C6A),
    principal: c(0x11212D),
    sobre_principal: c(0xEFEFEF),
    bien: c(0x2F7A5B),
    aviso: c(0x8A6116),
    mal: c(0xA63D3A),
};
impl Tema {
    pub fn mezcla(t: f32) -> Tema {
        if t <= 0.0 {
            return OSCURO;
        } else if t >= 1.0 {
            return CLARO;
        }
        let (a, b) = (OSCURO, CLARO);
        let m = |x: Color32, y: Color32| x.lerp_to_gamma(y, t);
        Tema {
            lectura: m(a.lectura, b.lectura),
            barra: m(a.barra, b.barra),
            panel: m(a.panel, b.panel),
            alto: m(a.alto, b.alto),
            borde: m(a.borde, b.borde),
            texto: m(a.texto, b.texto),
            suave: m(a.suave, b.suave),
            principal: m(a.principal, b.principal),
            sobre_principal: m(a.sobre_principal, b.sobre_principal),
            bien: m(a.bien, b.bien),
            aviso: m(a.aviso, b.aviso),
            mal: m(a.mal, b.mal),
        }
    }
    pub fn aplicar(&self, ctx: &Context, claro: bool) {
        let mut v = if claro { Visuals::light() } else { Visuals::dark() };
        v.panel_fill = self.panel;
        v.window_fill = self.panel;
        v.extreme_bg_color = self.alto;
        v.override_text_color = Some(self.texto);
        v.selection.bg_fill = self.suave.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, self.texto);
        v.text_cursor.stroke = Stroke::new(1.5, self.texto);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(8);
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0, self.texto);
            w.expansion = 0.0;
        }
        // El aspecto lo decide LexLeo, no el tema claro u oscuro de Windows.
        ctx.set_theme(Theme::Dark);
        ctx.set_visuals_of(Theme::Dark, v.clone());
        ctx.set_visuals_of(Theme::Light, v);
    }
}

pub fn fam(n: &str) -> FontFamily {
    FontFamily::Name(n.into())
}
pub fn normal(t: f32) -> FontId {
    FontId::proportional(t)
}
pub fn media(t: f32) -> FontId {
    FontId::new(t, fam("media"))
}
pub fn ligera(t: f32) -> FontId {
    FontId::new(t, fam("ligera"))
}
pub fn elegante(t: f32) -> FontId {
    FontId::new(t, fam("elegante"))
}
pub fn icono(t: f32) -> FontId {
    FontId::new(t, fam("iconos"))
}

pub fn preparar(ctx: &Context) {
    let mut f = FontDefinitions::empty();
    for (n, b) in [("normal", POPPINS), ("ligera", POPPINS_LIGERA), ("media", POPPINS_MEDIA), ("elegante", ELEGANTE)] {
        f.font_data.insert(n.into(), std::sync::Arc::new(FontData::from_static(b)));
        f.families.insert(fam(n), vec![n.into()]);
    }
    f.font_data.insert("iconos".into(), std::sync::Arc::new(FontData::from_static(egui_phosphor::Variant::Light.font_bytes())));
    f.families.insert(fam("iconos"), vec!["iconos".into(), "normal".into()]);
    f.families.insert(FontFamily::Proportional, vec!["normal".into()]);
    f.families.insert(FontFamily::Monospace, vec!["normal".into()]);
    ctx.set_fonts(f);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(0.0, 0.0);
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.45;
        s.animation_time = 0.16;
        s.spacing.scroll = style::ScrollStyle { bar_width: 6.0, floating_width: 3.0, ..style::ScrollStyle::floating() };
        for (k, t) in [(TextStyle::Body, 13.5), (TextStyle::Button, 13.5), (TextStyle::Small, 11.5), (TextStyle::Heading, 21.0), (TextStyle::Monospace, 13.0)] {
            s.text_styles.insert(k, normal(t));
        }
    });
}

/// Avance de 0 a 1 desde la primera vez que se ve algo.
pub fn nacer(ctx: &Context, id: Id, dura: f32) -> f32 {
    let ahora = ctx.input(|i| i.time);
    let t0 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || ahora));
    let k = ((ahora - t0) as f32 / dura).min(1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    k
}

/// Suaviza el inicio y el final de una animación.
pub fn suave(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn encima(ui: &Ui, r: &Response, tiempo: f32) -> f32 {
    suave(ui.ctx().animate_bool_with_time(r.id.with("sobre"), r.hovered() || r.has_focus(), tiempo))
}

fn foco(ui: &Ui, r: &Response, rect: Rect, t: &Tema, radio: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.shrink(1.0), radio, Stroke::new(1.5, t.suave), StrokeKind::Inside);
    }
}

/// Fila a todo el ancho: texto a la izquierda, icono a la derecha.
pub fn fila(ui: &mut Ui, t: &Tema, texto: &str, detalle: &str, icon: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let e = encima(ui, &r, 0.18);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, t.alto.gamma_multiply(e * 0.7));
    foco(ui, &r, rect, t, 0.0);
    let x = rect.left() + 24.0 + 3.0 * e;
    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, texto, normal(13.5), t.texto);
    p.text(pos2(rect.right() - 33.0, rect.center().y), Align2::CENTER_CENTER, icon, icono(18.0), t.suave.lerp_to_gamma(t.texto, e));
    if !detalle.is_empty() {
        p.text(pos2(rect.right() - 54.0, rect.center().y), Align2::RIGHT_CENTER, detalle, normal(12.0), t.suave);
    }
    accesible(ui, &r, texto);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn accesible(ui: &Ui, r: &Response, texto: &str) {
    let on = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(Role::Button, on, texto));
}

pub fn separador(ui: &mut Ui, t: &Tema) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.borde);
}

/// Botón cuadrado de solo icono.
pub fn boton_icono(ui: &mut Ui, t: &Tema, icon: &str, ayuda: &str, lado: f32, activo: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(lado), Sense::click());
    let e = encima(ui, &r, 0.14);
    let a = suave(ui.ctx().animate_bool_with_time(r.id.with("activo"), activo, 0.2));
    let on = ui.is_enabled();
    let p = ui.painter();
    let rad = lado * 0.28;
    p.rect_filled(rect, rad, t.alto.gamma_multiply(e * (1.0 - a)));
    if a > 0.0 {
        p.rect_filled(Rect::from_center_size(rect.center(), rect.size() * (0.75 + 0.25 * a)), rad, t.principal.gamma_multiply(a));
    }
    foco(ui, &r, rect, t, rad);
    let k = if r.is_pointer_button_down_on() { 0.92 } else { 1.0 };
    let col = t.suave.lerp_to_gamma(t.texto, e).lerp_to_gamma(t.sobre_principal, a);
    p.text(rect.center(), Align2::CENTER_CENTER, icon, icono((lado * 0.54).round() * k), if on { col } else { col.gamma_multiply(0.35) });
    accesible(ui, &r, ayuda);
    r.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| ayuda_flotante(ui, ayuda))
}
pub fn ayuda_flotante(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).font(normal(12.0)));
}

/// Botón con texto. `lleno` usa el color principal.
pub fn boton(ui: &mut Ui, t: &Tema, icon: &str, texto: &str, ancho: f32, lleno: bool) -> Response {
    let f = media(13.5);
    let g = ui.painter().layout_no_wrap(texto.into(), f, Color32::PLACEHOLDER);
    let ex = if icon.is_empty() { 0.0 } else { 26.0 };
    let w = if ancho > 0.0 { ancho } else { g.size().x + ex + 32.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
    pintar_boton(ui, t, &r, rect, CornerRadius::same(10), lleno);
    let on = ui.is_enabled();
    let col = if lleno { t.sobre_principal } else { t.texto };
    let col = if on { col } else { col.gamma_multiply(0.45) };
    let x = rect.center().x - (g.size().x + ex) / 2.0;
    if !icon.is_empty() {
        ui.painter().text(pos2(x + 8.0, rect.center().y), Align2::CENTER_CENTER, icon, icono(18.0), col);
    }
    ui.painter().galley(pos2(x + ex, rect.center().y - g.size().y / 2.0), g, col);
    accesible(ui, &r, texto);
    r.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn pintar_boton(ui: &Ui, t: &Tema, r: &Response, rect: Rect, radio: CornerRadius, lleno: bool) {
    let e = encima(ui, r, 0.16);
    let on = ui.is_enabled();
    let base = if lleno { t.principal } else { t.alto };
    let otro = if lleno { t.principal.lerp_to_gamma(t.suave, 0.35) } else { t.alto.lerp_to_gamma(t.suave, 0.28) };
    let mut col = base.lerp_to_gamma(otro, e);
    if !on {
        col = t.alto.gamma_multiply(0.7);
    }
    ui.painter().rect_filled(rect, radio, col);
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radio, Stroke::new(1.5, t.suave), StrokeKind::Outside);
    }
}

pub fn interruptor(ui: &mut Ui, t: &Tema, on: &mut bool, nombre: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let a = suave(ui.ctx().animate_bool_with_time(r.id.with("on"), *on, 0.2));
    let p = ui.painter();
    p.rect_filled(rect, 11.0, t.alto.lerp_to_gamma(t.suave, 0.25).lerp_to_gamma(t.principal, a));
    p.circle_filled(pos2(rect.left() + 11.0 + 18.0 * a, rect.center().y), 7.5, t.panel.lerp_to_gamma(t.sobre_principal, a));
    foco(ui, &r, rect.expand(2.0), t, 13.0);
    let v = *on;
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, v, nombre));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Fila de ajuste con interruptor.
pub fn fila_interruptor(ui: &mut Ui, t: &Tema, texto: &str, nota: &str, on: &mut bool) -> bool {
    let mut cambio = false;
    if nota.is_empty() {
        renglon(ui, 30.0, |ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(texto).font(normal(13.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(24.0);
                cambio = interruptor(ui, t, on, texto).changed();
            });
        });
        return cambio;
    }
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let w = ui.available_width() - 24.0 - 52.0;
        ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.label(RichText::new(texto).font(normal(13.5)));
            if !nota.is_empty() {
                ui.label(RichText::new(nota).font(normal(11.5)).color(t.suave));
            }
        });
        ui.add_space(12.0);
        cambio = interruptor(ui, t, on, texto).changed();
    });
    cambio
}

/// Renglón de altura fija con todo centrado verticalmente.
pub fn renglon(ui: &mut Ui, alto: f32, f: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, alto), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(vec2(w, alto));
        f(ui);
    });
}

pub fn titulo_seccion(ui: &mut Ui, t: &Tema, s: &str) {
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new(s).font(media(11.5)).color(t.suave));
    });
}
pub fn nota(ui: &mut Ui, s: &str, col: Color32) {
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let w = ui.available_width() - 24.0;
        ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.add(Label::new(RichText::new(s).font(normal(12.0)).color(col)).wrap());
        });
    });
}

/// Campo de texto con el estilo de la aplicación.
pub fn campo(ui: &mut Ui, t: &Tema, v: &mut String, pista: &str, ancho: f32, clave: bool) -> Response {
    let r = ui.add(
        TextEdit::singleline(v)
            .hint_text(RichText::new(pista).color(t.suave.gamma_multiply(0.8)))
            .font(normal(13.5))
            .password(clave)
            .desired_width(ancho)
            .frame(Frame::new().fill(t.alto).corner_radius(9).inner_margin(Margin::symmetric(12, 9))),
    );
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 9.0, Stroke::new(1.2, t.suave), StrokeKind::Inside);
    }
    r
}

pub fn girando(ui: &Ui, centro: Pos2, radio: f32, col: Color32) {
    let t = ui.input(|i| i.time) as f32;
    let n = 28;
    let ini = t * 5.0;
    let largo = 1.6 + 1.1 * (t * 2.2).sin();
    let v: Vec<Pos2> = (0..=n).map(|i| centro + radio * Vec2::angled(ini + largo * i as f32 / n as f32 * 1.4)).collect();
    ui.painter().add(Shape::line(v, Stroke::new(2.0, col)));
    ui.ctx().request_repaint();
}

/// Marca de verificación que se dibuja sola.
pub fn palomita(p: &Painter, centro: Pos2, radio: f32, avance: f32, col: Color32) {
    let a = suave(avance * 1.6);
    let v: Vec<Pos2> = (0..=40).map(|i| centro + radio * Vec2::angled(-1.57 + a * std::f32::consts::TAU * i as f32 / 40.0)).collect();
    p.add(Shape::line(v, Stroke::new(2.0, col)));
    let b = suave((avance - 0.45) * 2.2);
    if b > 0.0 {
        let q = [vec2(-0.42, 0.04), vec2(-0.12, 0.34), vec2(0.44, -0.30)].map(|q| centro + q * radio);
        let (l1, l2) = (q[0].distance(q[1]), q[1].distance(q[2]));
        let d = b * (l1 + l2);
        let mut v = vec![q[0], q[0].lerp(q[1], (d / l1).min(1.0))];
        if d > l1 {
            v.push(q[1].lerp(q[2], (d - l1) / l2));
        }
        p.add(Shape::line(v, Stroke::new(2.2, col)));
    }
}
