//! Área de lectura: páginas continuas, selección de texto, marcas y colocación de la firma.
use crate::app::{App, COLORES, Colocacion, Herramienta, TextoNuevo, Vista};
use crate::documento::*;
use crate::escritura::{Marca, Tipo, punta};
use crate::geom::R;
use crate::motor::{Orden, PedidoDibujo};
use crate::tema::{ico, *};
use crate::trazos::{self, Peso};
use eframe::egui::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Arrastre {
    Texto,
    Zona { pag: usize, ini: [f32; 2] },
    Lapiz { pag: usize },
    Marca { id: u64, dx: f32, dy: f32 },
    Pagina,
    Firma { asa: Asa, ini: R, p0: [f32; 2] },
    NuevaFirma { pag: usize, ini: [f32; 2] },
    Barra { dy: f32 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asa {
    Mover,
    Esquina(bool, bool),
}

/// Correspondencia entre la pantalla y las páginas durante un cuadro.
struct Mapa {
    area: Rect,
    esc: f32,
    pags: Vec<(usize, Rect)>,
}
impl Mapa {
    fn a_pantalla(&self, pag: usize, p: [f32; 2]) -> Option<Pos2> {
        let r = self.pags.iter().find(|x| x.0 == pag)?.1;
        Some(r.min + vec2(p[0], p[1]) * self.esc)
    }
    fn caja(&self, pag: usize, r: R) -> Option<Rect> {
        Some(Rect::from_two_pos(self.a_pantalla(pag, [r.x0, r.y0])?, self.a_pantalla(pag, [r.x1, r.y1])?))
    }
    /// Página más cercana y posición visual en puntos.
    fn en(&self, p: Pos2) -> Option<(usize, [f32; 2], bool)> {
        let (i, r) = self.pags.iter().min_by(|a, b| a.1.distance_sq_to_pos(p).total_cmp(&b.1.distance_sq_to_pos(p)))?;
        let q = (p - r.min) / self.esc;
        Some((*i, [q.x, q.y], r.contains(p)))
    }
}

pub fn ir_a_hallazgo(d: &mut Documento) {
    if let Some((p, c)) = d.busqueda.hallazgos.get(d.busqueda.actual) {
        let (p, y) = (*p, d.afin(*p).r(c[0]).y0);
        let (v, _) = d.paginas_en(d.zoom_dst);
        d.salto = v.get(p).map(|(py, _)| py + y * PUNTO * d.zoom_dst - 160.0);
    }
}

fn col(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Tamaño de letra en pantalla equivalente a `tam` puntos del PDF con la misma tipografía.
fn letra_en_pantalla(p: &Painter, tam: f32, esc: f32) -> FontId {
    const M: &str = "nominativa";
    let base = p.layout_no_wrap(M.into(), normal(100.0), Color32::BLACK).size().x;
    let real = trazos::ancho(M, 100.0, Peso::Normal);
    normal((tam * esc * real / base).max(1.0))
}

impl App {
    pub fn lector(&mut self, ui: &mut Ui) {
        let t = self.t;
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, t.lectura);
        let Some(i) = self.docs.iter().position(|d| Some(d.id) == self.activo) else { return self.inicio(ui) };
        match self.docs[i].estado.clone() {
            Estado::Cargando => girando(ui, area.center(), 16.0, t.suave),
            Estado::Error(e) => self.centro(ui, ico::WARNING_CIRCLE, "No se pudo abrir", &e),
            Estado::PideClave { error } => self.pedir_clave(ui, i, error),
            Estado::Listo => self.leer(ui, i),
        }
    }

    fn centro(&self, ui: &mut Ui, ic: &str, titulo: &str, texto: &str) {
        let (t, c) = (self.t, ui.max_rect().center());
        let p = ui.painter();
        p.text(c - vec2(0.0, 58.0), Align2::CENTER_CENTER, ic, icono(44.0), t.suave);
        p.text(c - vec2(0.0, 12.0), Align2::CENTER_CENTER, titulo, media(18.0), t.texto);
        p.text(c + vec2(0.0, 16.0), Align2::CENTER_CENTER, texto, normal(13.5), t.suave);
    }

    fn pedir_clave(&mut self, ui: &mut Ui, i: usize, error: bool) {
        let t = self.t;
        self.centro(ui, ico::LOCK_SIMPLE, "Documento con contraseña", if error { "Esa contraseña no abre el documento." } else { "Escríbela para poder leerlo." });
        let c = ui.max_rect().center() + vec2(0.0, 62.0);
        let mut u = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(c, vec2(330.0, 40.0))).layout(Layout::left_to_right(Align::Center)));
        let id = u.scope_id().with(("clave", self.docs[i].id));
        let mut s = u.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        let r = campo(&mut u, &t, &mut s, "Contraseña", 230.0, true);
        u.add_space(8.0);
        let ok = boton(&mut u, &t, "", "Abrir", 0.0, true).clicked() || (r.lost_focus() && u.input(|i| i.key_pressed(Key::Enter)));
        if ok && !s.is_empty() {
            let d = &mut self.docs[i];
            d.clave = Some(std::mem::take(&mut s));
            d.estado = Estado::Cargando;
            let id = d.id;
            self.recargar(u.ctx(), id);
        }
        u.data_mut(|d| d.insert_temp(id, s));
    }

    fn inicio(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let sobre = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let nac = suave(nacer(&ctx, Id::unique("inicio"), 0.6));
        let rec: Vec<_> = self.aj.recientes.iter().take(5).cloned().collect();
        let alto = 250.0 + if rec.is_empty() { 0.0 } else { 46.0 + rec.len() as f32 * 40.0 };
        let mut y = area.center().y - alto / 2.0 + 14.0 * (1.0 - nac);
        let cx = area.center().x;
        let p = ui.painter().clone().with_clip_rect(area);
        let flota = if sobre { 1.06 } else { 1.0 };
        let k = ctx.animate_value_with_time(Id::unique("flota"), flota, 0.2);
        p.image(self.logo.id(), Rect::from_center_size(pos2(cx, y + 60.0), Vec2::splat(116.0 * k)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(nac));
        y += 144.0;
        p.text(pos2(cx, y), Align2::CENTER_CENTER, if sobre { "Suéltalo aquí" } else { "LexLeo" }, elegante(27.0), t.texto.gamma_multiply(nac));
        y += 32.0;
        p.text(pos2(cx, y), Align2::CENTER_CENTER, "Arrastra un PDF a esta ventana o elígelo de tu computadora", normal(13.0), t.suave.gamma_multiply(nac));
        y += 24.0;
        let mut u = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(pos2(cx, y + 20.0), vec2(170.0, 40.0))));
        if boton(&mut u, &t, ico::FOLDER_OPEN, "Abrir PDF", 170.0, true).clicked() {
            self.elegir_archivos(&ctx);
        }
        y += 76.0;
        if !rec.is_empty() {
            let w = 430.0f32.min(area.width() - 40.0);
            p.text(pos2(cx - w / 2.0 + 14.0, y), Align2::LEFT_CENTER, "Recientes", media(11.5), t.suave);
            y += 16.0;
            for (k, r) in rec.iter().enumerate() {
                let fr = Rect::from_min_size(pos2(cx - w / 2.0, y), vec2(w, 38.0));
                y += 40.0;
                let q = ui.interact(fr, Id::unique(("reciente", k)), Sense::click());
                let e = encima(ui, &q, 0.15);
                p.rect_filled(fr, 10.0, t.alto.gamma_multiply(e * 0.6));
                let nom = r.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let carp = r.parent().and_then(|c| c.file_name()).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
                let gc = p.layout_no_wrap(carp, normal(12.0), t.suave);
                let mut j = text::LayoutJob::simple_singleline(nom.clone(), normal(13.5), t.texto);
                j.wrap = text::TextWrapping::truncate_at_width(w - gc.size().x - 48.0);
                let g = p.layout_job(j);
                p.galley(pos2(fr.left() + 14.0, fr.center().y - g.size().y / 2.0), g, t.texto);
                p.galley(pos2(fr.right() - 14.0 - gc.size().x, fr.center().y - gc.size().y / 2.0), gc, t.suave);
                accesible(ui, &q, &nom);
                if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.abrir(&ctx, vec![r.clone()]);
                }
            }
        }
    }

    fn leer(&mut self, ui: &mut Ui, i: usize) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let t = self.t;
        let ppp = ctx.pixels_per_point();
        let ahora = ctx.input(|i| i.time);
        let resp = ui.interact(area, Id::unique(("lectura", self.docs[i].id)), Sense::click_and_drag());
        let puntero = ctx.input(|i| i.pointer.latest_pos()).filter(|p| area.contains(*p) && ctx.layer_id_at(*p).is_none_or(|l| l == ui.layer_id()));

        self.mover(&ctx, i, area, puntero, ahora);
        let d = &self.docs[i];
        let (disp, alto_total) = d.paginas_en(d.zoom);
        let esc = d.escala();
        let red = |v: f32| (v * ppp).round() / ppp;
        let mut pags = vec![];
        for (n, (y, tam)) in disp.iter().enumerate() {
            let y = area.top() + y - d.desp.y;
            if y < area.bottom() + area.height() && y + tam.y > area.top() - area.height() {
                let min = pos2(red(area.center().x - tam.x / 2.0 - d.desp.x), red(y));
                pags.push((n, Rect::from_min_size(min, *tam)));
            }
        }
        let mapa = Mapa { area, esc, pags };
        self.pedir_dibujos(i, &mapa, ppp, ahora, &ctx);

        // Páginas.
        let p = ui.painter().clone().with_clip_rect(area);
        let sombra = epaint::Shadow { offset: [0, 5], blur: 24, spread: 0, color: Color32::from_black_alpha(if self.aj.claro { 38 } else { 110 }) };
        let d = &self.docs[i];
        for (n, r) in &mapa.pags {
            if !r.intersects(area) {
                continue;
            }
            p.add(sombra.as_shape(*r, 4));
            p.rect_filled(*r, 4.0, Color32::WHITE);
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            match d.imagenes.get(n) {
                Some(im) => {
                    let k = suave(nacer(&ctx, Id::unique(("pag", d.id, *n)), 0.18));
                    p.add(epaint::RectShape::filled(*r, 4.0, Color32::WHITE.gamma_multiply(k)).with_texture(im.tex.id(), uv));
                    if let Some(x) = d.detalle.as_ref().filter(|x| x.pag == *n && x.version == d.version && (x.pw as f32 - r.width() * ppp).abs() < 1.5) {
                        let o = r.min + vec2(x.region[0] as f32, x.region[1] as f32) / ppp;
                        p.image(x.tex.id(), Rect::from_min_size(o, vec2(x.region[2] as f32, x.region[3] as f32) / ppp), uv, Color32::WHITE);
                    }
                }
                None => girando(ui, r.intersect(area).center(), 13.0, OSCURO.borde),
            }
        }
        self.pintar_hallazgos(&p, i, &mapa);
        self.pintar_marcas(&p, i, &mapa);
        self.pintar_seleccion(&p, i, &mapa);
        self.interactuar(ui, i, &mapa, &resp, puntero);
        self.pintar_provisional(&p, i, &mapa, puntero);
        self.firma_en_pagina(ui, i, &mapa, &resp, puntero);
        self.texto_en_pagina(ui, i, &mapa);
        self.menu_de_seleccion(ui, i, &mapa, area);
        self.barra_de_desplazamiento(ui, i, area, alto_total);
        self.pastilla(ui, i, area);
        self.buscador(ui, i, area);

        // Estado de trabajo y celebración.
        let d = &self.docs[i];
        if let Some(m) = d.ocupado {
            let k = suave(nacer(&ctx, Id::unique(("ocupado", d.id)), 0.2));
            p.rect_filled(area, 0.0, t.lectura.gamma_multiply(0.72 * k));
            girando(ui, area.center() - vec2(0.0, 24.0), 18.0, t.texto);
            p.text(area.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, m, media(15.0), t.texto);
        } else {
            ctx.data_mut(|x| x.remove_temp::<f64>(Id::unique(("ocupado", d.id))));
        }
        if let Some(c) = d.celebrar {
            let v = (ahora - c) as f32;
            if v < 2.4 {
                let k = suave(v / 0.25) * suave((2.4 - v) / 0.35);
                let c = area.center();
                p.rect_filled(Rect::from_center_size(c, vec2(220.0, 190.0) * (0.92 + 0.08 * k)), 26.0, t.principal.gamma_multiply(0.97 * k));
                palomita(&p, c - vec2(0.0, 24.0), 36.0, (v - 0.12) / 1.1, t.sobre_principal.gamma_multiply(k));
                p.text(c + vec2(0.0, 50.0), Align2::CENTER_CENTER, "Documento firmado", media(14.5), t.sobre_principal.gamma_multiply(k));
                ctx.request_repaint();
            } else {
                self.docs[i].celebrar = None;
            }
        }
    }

    /// Desplazamiento, ampliación y sus animaciones.
    fn mover(&mut self, ctx: &Context, i: usize, area: Rect, puntero: Option<Pos2>, ahora: f64) {
        let modal = self.modal.is_some();
        let texto = ctx.egui_wants_keyboard_input();
        let d = &mut self.docs[i];
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let antes = (d.desp, d.zoom);
        if let (Some(p), false) = (puntero, modal) {
            let (z, s) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
            if (z - 1.0).abs() > 1e-4 {
                d.zoom_dst = (d.zoom_dst * z).clamp(0.25, 6.0);
                d.ancla_zoom = Some(p);
            } else if s != Vec2::ZERO {
                d.desp -= s;
                d.salto = None;
            }
        }
        if !texto && !modal {
            let k = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
            let base = d.salto.unwrap_or(d.desp.y);
            let salto = if k(Key::PageDown) || (k(Key::Space) && !ctx.input(|i| i.modifiers.shift)) {
                Some(base + area.height() * 0.9)
            } else if k(Key::PageUp) || k(Key::Space) {
                Some(base - area.height() * 0.9)
            } else if k(Key::ArrowDown) {
                Some(base + 70.0)
            } else if k(Key::ArrowUp) {
                Some(base - 70.0)
            } else if k(Key::Home) {
                Some(0.0)
            } else if k(Key::End) {
                Some(f32::MAX)
            } else {
                None
            };
            if salto.is_some() {
                d.salto = salto;
            }
        }
        if d.zoom != d.zoom_dst {
            let ancla = d.ancla_zoom.unwrap_or(area.center());
            // Conserva bajo el puntero el mismo punto de la misma página.
            let (v, _) = d.paginas_en(d.zoom);
            let y = d.desp.y + ancla.y - area.top();
            let n = v.iter().rposition(|(py, _)| *py <= y).unwrap_or(0);
            let f = v.get(n).map_or(0.0, |(py, t)| (y - py) / t.y.max(1.0));
            let x = d.desp.x + ancla.x - area.center().x;
            let viejo = d.zoom;
            d.zoom += (d.zoom_dst - d.zoom) * (1.0 - (-dt * 18.0).exp());
            if (d.zoom / d.zoom_dst - 1.0).abs() < 0.004 {
                d.zoom = d.zoom_dst;
            }
            let (v, _) = d.paginas_en(d.zoom);
            if let Some((py, t)) = v.get(n) {
                d.desp.y = py + f * t.y - (ancla.y - area.top());
            }
            d.desp.x = x * d.zoom / viejo - (ancla.x - area.center().x);
            d.salto = None;
            ctx.request_repaint();
        }
        let (_, alto) = d.paginas_en(d.zoom);
        let max_y = (alto - area.height()).max(0.0);
        if let Some(s) = d.salto {
            let s = s.clamp(0.0, max_y);
            d.desp.y += (s - d.desp.y) * (1.0 - (-dt * 14.0).exp());
            if (s - d.desp.y).abs() < 0.6 {
                d.desp.y = s;
                d.salto = None;
            }
            ctx.request_repaint();
        }
        d.desp.y = d.desp.y.clamp(0.0, max_y);
        let sobra = (d.ancho_maximo() * d.escala() + MARGEN * 2.0 - area.width()).max(0.0) / 2.0;
        d.desp.x = d.desp.x.clamp(-sobra, sobra);
        if (d.desp, d.zoom) != antes {
            d.quieto_desde = ahora;
        }
    }

    fn pedir_dibujos(&mut self, i: usize, mapa: &Mapa, ppp: f32, ahora: f64, ctx: &Context) {
        const TOPE: f32 = 14.0e6;
        let d = &mut self.docs[i];
        if d.zoom != d.zoom_dst {
            return;
        }
        let mut v = vec![];
        let mut orden: Vec<_> = mapa.pags.iter().collect();
        // Primero lo visible, luego lo contiguo.
        orden.sort_by_key(|(_, r)| (r.center().y - mapa.area.center().y).abs() as i32);
        for (n, r) in &orden {
            let (w, h) = ((r.width() * ppp).round(), (r.height() * ppp).round());
            let k = (TOPE / (w * h)).sqrt().min(1.0);
            let (pw, ph) = (((w * k) as u32).max(1), ((h * k) as u32).max(1));
            if d.imagenes.get(n).is_none_or(|x| (x.pw, x.ph, x.version) != (pw, ph, d.version)) {
                v.push(PedidoDibujo { doc: d.id, version: d.version, pag: *n, pw, ph, region: None });
            }
        }
        // Con mucha ampliación, la parte visible se dibuja aparte con toda la nitidez.
        let quieto = ahora - d.quieto_desde > 0.12;
        if let Some((n, r)) = orden.first() {
            let (w, h) = ((r.width() * ppp).round(), (r.height() * ppp).round());
            if w * h > TOPE {
                let vis = r.intersect(mapa.area);
                if quieto && vis.is_positive() {
                    let o = ((vis.min - r.min) * ppp).floor();
                    let t = (vis.size() * ppp).ceil();
                    let region = [o.x as u32, o.y as u32, (t.x as u32).min(w as u32 - o.x as u32), (t.y as u32).min(h as u32 - o.y as u32)];
                    if d.detalle.as_ref().is_none_or(|x| (x.pag, x.pw, x.region, x.version) != (*n, w as u32, region, d.version)) {
                        v.push(PedidoDibujo { doc: d.id, version: d.version, pag: *n, pw: w as u32, ph: h as u32, region: Some(region) });
                    }
                } else {
                    ctx.request_repaint_after_secs(0.13);
                }
            } else {
                d.detalle = None;
            }
        }
        self.motor.dibujar(v);
        let cerca: Vec<usize> = mapa.pags.iter().map(|x| x.0).collect();
        let (a, b) = (cerca.first().copied().unwrap_or(0).saturating_sub(3), cerca.last().copied().unwrap_or(0) + 3);
        d.imagenes.retain(|n, _| *n >= a && *n <= b);
        for (n, r) in &mapa.pags {
            if r.intersects(mapa.area) && !d.textos.contains_key(n) && d.textos_pedidos.insert(*n) {
                self.motor.pedir(Orden::Texto { doc: d.id, version: d.version, pag: *n });
            }
        }
    }

    // ───────────── Pintura ─────────────
    fn pintar_hallazgos(&self, p: &Painter, i: usize, m: &Mapa) {
        let d = &self.docs[i];
        if !d.busqueda.abierta {
            return;
        }
        for (k, (pag, cajas)) in d.busqueda.hallazgos.iter().enumerate() {
            let af = d.afin(*pag);
            for c in cajas {
                if let Some(r) = m.caja(*pag, af.r(*c)) {
                    let act = k == d.busqueda.actual;
                    tenir(p, d, m, *pag, r.expand(1.0), if act { Color32::from_rgb(255, 205, 110) } else { Color32::from_rgb(255, 236, 190) });
                    if act {
                        p.rect_stroke(r.expand(2.0), 4.0, Stroke::new(1.5, Color32::from_rgb(196, 128, 20)), StrokeKind::Outside);
                    }
                }
            }
        }
    }

    fn pintar_marca(p: &Painter, d: &Documento, m: &Mapa, x: &Marca) {
        let af = d.afin(x.pag);
        let c = col(x.color);
        let pt = |q: [f32; 2]| m.a_pantalla(x.pag, af.p(q));
        let g = Stroke::new((x.grosor * m.esc).max(1.0), c);
        match &x.tipo {
            Tipo::Resaltado(v) => v.iter().filter_map(|r| m.caja(x.pag, af.r(*r))).for_each(|r| {
                tenir(p, d, m, x.pag, r, c);
            }),
            Tipo::Subrayado(v) | Tipo::Tachado(v) => {
                let f = if matches!(x.tipo, Tipo::Subrayado(_)) { 0.08 } else { 0.42 };
                for r in v {
                    let y = r.y0 + r.h() * f;
                    if let (Some(a), Some(b)) = (pt([r.x0, y]), pt([r.x1, y])) {
                        p.line_segment([a, b], Stroke::new((r.h() * 0.07).max(0.7) * m.esc, c));
                    }
                }
            }
            Tipo::Marco(r) => {
                if let Some(r) = m.caja(x.pag, af.r(*r)) {
                    p.rect_stroke(r, 0.0, g, StrokeKind::Middle);
                }
            }
            Tipo::Flecha(a, b) => {
                let [q, r] = punta(*a, *b, x.grosor);
                if let (Some(a), Some(b), Some(q), Some(r)) = (pt(*a), pt(*b), pt(q), pt(r)) {
                    p.line_segment([a, b], g);
                    p.add(Shape::line(vec![q, b, r], g));
                }
            }
            Tipo::Trazo(v) => {
                p.add(Shape::line(v.iter().filter_map(|q| pt(*q)).collect(), g));
            }
            Tipo::Texto(r, s, tam) => {
                if let Some(r) = m.caja(x.pag, af.r(*r)) {
                    let f = letra_en_pantalla(p, *tam, m.esc);
                    for (k, l) in s.lines().enumerate() {
                        let gal = p.layout_no_wrap(l.into(), f.clone(), c);
                        let base = r.top() + tam * (1.02 + k as f32 * trazos::INTERLINEA) * m.esc;
                        let asc = gal.rows.first().map_or(0.0, |w| w.glyphs.first().map_or(0.0, |g| g.pos.y));
                        p.galley(pos2(r.left() + m.esc, base - asc), gal, c);
                    }
                }
            }
        }
    }

    fn pintar_marcas(&self, p: &Painter, i: usize, m: &Mapa) {
        let d = &self.docs[i];
        for x in &d.marcas {
            Self::pintar_marca(p, d, m, x);
        }
        let caja = d.elegida.and_then(|id| d.marcas.iter().find(|x| x.id == id)).map(|x| (x.pag, x.caja())).or(d.elegida_vieja.and_then(|id| d.existentes.iter().find(|x| x.id == id)).map(|x| (x.pag, x.caja)));
        if let Some(r) = caja.and_then(|(pg, r)| m.caja(pg, d.afin(pg).r(r))) {
            let v = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            p.extend(Shape::dashed_line(&v.map(|q| q + (q - r.center()).normalized() * 4.0), Stroke::new(1.2, OSCURO.borde.lerp_to_gamma(CLARO.suave, 0.5)), 5.0, 4.0));
        }
    }

    fn pintar_seleccion(&self, p: &Painter, i: usize, m: &Mapa) {
        let d = &self.docs[i];
        let c = match self.herr {
            Herramienta::Resaltar => col(COLORES[self.aj.color]).gamma_multiply(0.5),
            _ => Color32::from_rgba_unmultiplied(74, 118, 150, 88),
        };
        for (pag, v) in d.cajas_elegidas() {
            let af = d.afin(pag);
            v.iter().filter_map(|r| m.caja(pag, af.r(*r))).for_each(|r| {
                p.rect_filled(r, 2.0, c);
            });
        }
    }

    fn marca_nueva(&mut self, pag: usize, tipo: Tipo) -> Marca {
        let giro = self.doc().map_or(0, |d| d.afin(pag).giro());
        Marca { id: self.id(), pag, color: COLORES[self.aj.color], grosor: self.grosor, giro, tipo }
    }

    fn pintar_provisional(&mut self, p: &Painter, i: usize, m: &Mapa, puntero: Option<Pos2>) {
        let Some(a) = self.arrastre.clone() else { return };
        let Some((pag, fin)) = (match (&a, puntero) {
            (Arrastre::Zona { pag, ini }, Some(q)) => m.a_pantalla(*pag, [0.0, 0.0]).map(|o| (*pag, [(q - o).x / m.esc, (q - o).y / m.esc])).filter(|f| f.1 != *ini),
            (Arrastre::Lapiz { pag }, _) => Some((*pag, [0.0, 0.0])),
            _ => None,
        }) else { return };
        let inv = self.docs[i].afin(pag).inversa();
        let tipo = match &a {
            Arrastre::Zona { ini, .. } => self.tipo_zona(inv.p(*ini), inv.p(fin)),
            _ if self.trazo.len() > 1 => Some(Tipo::Trazo(self.trazo.clone())),
            _ => None,
        };
        if let Some(t) = tipo {
            let x = self.marca_nueva(pag, t);
            Self::pintar_marca(p, &self.docs[i], m, &x);
        }
    }
    fn tipo_zona(&self, a: [f32; 2], b: [f32; 2]) -> Option<Tipo> {
        let r = R::nuevo(a, b);
        match self.herr {
            Herramienta::Resaltar => Some(Tipo::Resaltado(vec![r])),
            Herramienta::Subrayar => Some(Tipo::Subrayado(vec![R { y1: r.y0 + 10.0, ..r }])),
            Herramienta::Tachar => Some(Tipo::Tachado(vec![r])),
            Herramienta::Marco => Some(Tipo::Marco(r)),
            Herramienta::Flecha => Some(Tipo::Flecha(a, b)),
            _ => None,
        }
    }

    // ───────────── Interacción ─────────────
    fn interactuar(&mut self, ui: &Ui, i: usize, m: &Mapa, resp: &Response, puntero: Option<Pos2>) {
        let ctx = ui.ctx().clone();
        let firma = self.vista == Vista::Firmar && self.colocando.is_some();
        let medio = ctx.input(|i| i.pointer.button_down(PointerButton::Middle));
        if medio && (resp.contains_pointer() || self.arrastre == Some(Arrastre::Pagina)) {
            self.arrastre = Some(Arrastre::Pagina);
            let dl = ctx.input(|i| i.pointer.delta());
            self.docs[i].desp -= dl;
            self.docs[i].salto = None;
            ctx.set_cursor_icon(CursorIcon::Grabbing);
            return;
        } else if self.arrastre == Some(Arrastre::Pagina) {
            self.arrastre = None;
        }
        if firma || self.modal.is_some() || self.docs[i].ocupado.is_some() {
            return;
        }
        let editable = self.docs[i].editable();
        let de_texto = matches!(self.herr, Herramienta::Elegir | Herramienta::Resaltar | Herramienta::Subrayar | Herramienta::Tachar);
        let Some((pag, vis, dentro)) = puntero.or(resp.interact_pointer_pos()).and_then(|p| m.en(p)) else { return };
        let inv = self.docs[i].afin(pag).inversa();
        let q = inv.p(vis);

        // Cursor.
        if resp.hovered() && self.arrastre.is_none() {
            let sobre_marca = self.herr == Herramienta::Elegir && dentro && self.docs[i].marcas.iter().any(|x| x.pag == pag && x.movible() && x.caja().contiene(q));
            let c = match self.herr {
                _ if !dentro => CursorIcon::Default,
                _ if sobre_marca => CursorIcon::Grab,
                Herramienta::Texto | _ if self.herr == Herramienta::Texto || (de_texto && self.docs[i].caracter_en(pag, q, 6.0).is_some()) => CursorIcon::Text,
                Herramienta::Elegir => CursorIcon::Default,
                _ => CursorIcon::Crosshair,
            };
            ctx.set_cursor_icon(c);
        }

        if resp.drag_started_by(PointerButton::Primary)
            && let Some((pag, vis, dentro)) = ctx.input(|i| i.pointer.press_origin()).and_then(|p| m.en(p))
        {
            let q = self.docs[i].afin(pag).inversa().p(vis);
            self.docs[i].menu_seleccion = None;
            let hay = self.docs[i].caracter_en(pag, q, if self.herr == Herramienta::Elegir { 40.0 } else { 8.0 });
            let marca = self.docs[i].marcas.iter().rev().find(|x| x.pag == pag && x.movible() && x.caja().contiene(q)).map(|x| x.id);
            self.arrastre = match (self.herr, hay) {
                _ if !dentro && self.herr != Herramienta::Elegir => None,
                (Herramienta::Elegir, _) if marca.is_some() && editable => {
                    self.docs[i].elegida = marca;
                    Some(Arrastre::Marca { id: marca.unwrap(), dx: 0.0, dy: 0.0 })
                }
                (Herramienta::Elegir, None) => {
                    self.docs[i].seleccion = None;
                    None
                }
                (_, Some(c)) if de_texto && (editable || self.herr == Herramienta::Elegir) => {
                    self.docs[i].seleccion = Some(Seleccion { ancla: (pag, c), cabeza: (pag, c) });
                    Some(Arrastre::Texto)
                }
                (Herramienta::Lapiz, _) if editable => {
                    self.trazo = vec![q];
                    Some(Arrastre::Lapiz { pag })
                }
                (Herramienta::Texto, _) => None,
                _ if editable => Some(Arrastre::Zona { pag, ini: vis }),
                _ => None,
            };
        }
        if resp.dragged_by(PointerButton::Primary) {
            match self.arrastre.clone() {
                Some(Arrastre::Texto) => {
                    if let Some(c) = self.docs[i].caracter_en(pag, q, f32::MAX)
                        && let Some(s) = &mut self.docs[i].seleccion
                    {
                        s.cabeza = (pag, c);
                    }
                    // Avanza solo al llegar al borde.
                    if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                        let v = (p.y - m.area.bottom() + 24.0).max(0.0) - (m.area.top() + 24.0 - p.y).max(0.0);
                        if v != 0.0 {
                            self.docs[i].desp.y += v * 0.35;
                            ctx.request_repaint();
                        }
                    }
                }
                Some(Arrastre::Lapiz { pag: pg }) => {
                    if let Some(p) = puntero.and_then(|p| m.a_pantalla(pg, [0.0, 0.0]).map(|o| (p - o) / m.esc)) {
                        let q = self.docs[i].afin(pg).inversa().p([p.x, p.y]);
                        if self.trazo.last().is_none_or(|u| (u[0] - q[0]).hypot(u[1] - q[1]) > 0.8) {
                            self.trazo.push(q);
                        }
                    }
                }
                Some(Arrastre::Marca { id, dx, dy }) => {
                    let dl = ctx.input(|i| i.pointer.delta()) / m.esc;
                    let (a, b) = (inv.p([0.0, 0.0]), inv.p([dl.x, dl.y]));
                    let (x, y) = (b[0] - a[0], b[1] - a[1]);
                    if let Some(k) = self.docs[i].marcas.iter_mut().find(|k| k.id == id) {
                        k.mover(x, y);
                    }
                    self.arrastre = Some(Arrastre::Marca { id, dx: dx + x, dy: dy + y });
                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                }
                _ => {}
            }
        }
        if resp.drag_stopped() {
            match self.arrastre.take() {
                Some(Arrastre::Texto) => {
                    let cajas = self.docs[i].cajas_elegidas();
                    if self.herr == Herramienta::Elegir {
                        self.docs[i].menu_seleccion = (!cajas.is_empty()).then_some(ctx.input(|i| i.pointer.latest_pos()).unwrap_or(m.area.center()));
                    } else {
                        self.marcar_texto(self.herr);
                    }
                }
                Some(Arrastre::Zona { pag, ini }) => {
                    if let Some(o) = m.a_pantalla(pag, [0.0, 0.0])
                        && let Some(p) = ctx.input(|i| i.pointer.latest_pos())
                    {
                        let f = (p - o) / m.esc;
                        let inv = self.docs[i].afin(pag).inversa();
                        if (f.x - ini[0]).hypot(f.y - ini[1]) > 4.0
                            && let Some(t) = self.tipo_zona(inv.p(ini), inv.p([f.x, f.y]))
                        {
                            let x = self.marca_nueva(pag, t);
                            self.agregar_marcas(vec![x]);
                        }
                    }
                }
                Some(Arrastre::Lapiz { pag }) => {
                    let v = std::mem::take(&mut self.trazo);
                    if v.len() > 1 {
                        let x = self.marca_nueva(pag, Tipo::Trazo(v));
                        self.agregar_marcas(vec![x]);
                    }
                }
                Some(Arrastre::Marca { id, dx, dy }) => self.docs[i].anotar(Accion::Mover { id, dx, dy }),
                _ => {}
            }
        }
        if resp.clicked() || resp.secondary_clicked() {
            let d = &mut self.docs[i];
            d.menu_seleccion = None;
            if self.herr == Herramienta::Texto && dentro && editable {
                if self.texto_nuevo.is_none() {
                    self.texto_nuevo = Some(TextoNuevo { doc: d.id, pag, en: vis, texto: String::new(), enfocar: true });
                }
                return;
            }
            d.seleccion = None;
            d.elegida = d.marcas.iter().rev().find(|x| x.pag == pag && dentro && x.caja().crecer(2.0).contiene(q)).map(|x| x.id);
            d.elegida_vieja = if d.elegida.is_none() && editable { d.existentes.iter().rev().find(|x| x.pag == pag && dentro && x.caja.contiene(q) && !d.quitar.iter().any(|y| y.1 == x.id)).map(|x| x.id) } else { None };
        }
        if resp.double_clicked()
            && self.herr == Herramienta::Elegir
            && let Some(c) = self.docs[i].caracter_en(pag, q, 3.0)
        {
            let (a, b) = self.docs[i].palabra(pag, c);
            self.docs[i].seleccion = Some(Seleccion { ancla: (pag, a), cabeza: (pag, b) });
            self.docs[i].menu_seleccion = resp.interact_pointer_pos();
        }
        // Botón para quitar la marca elegida.
        let d = &self.docs[i];
        let caja = d.elegida.and_then(|id| d.marcas.iter().find(|x| x.id == id)).map(|x| (x.pag, x.caja())).or(d.elegida_vieja.and_then(|id| d.existentes.iter().find(|x| x.id == id)).map(|x| (x.pag, x.caja)));
        if let Some(r) = caja.and_then(|(pg, r)| m.caja(pg, d.afin(pg).r(r)))
            && self.arrastre.is_none()
        {
            let t = self.t;
            let mut quitar = false;
            flotante(&ctx, &t, "quitar", pos2(r.center().x, r.top() - 12.0), m.area, |ui| quitar = boton_icono(ui, &t, ico::TRASH, "Quitar marca (Supr)", 32.0, false).clicked());
            if quitar {
                self.borrar_elegida(&ctx);
            }
        }
    }

    pub fn marcar_texto(&mut self, h: Herramienta) {
        let Some(cajas) = self.doc().map(|d| d.cajas_elegidas()) else { return };
        let v = cajas
            .into_iter()
            .map(|(p, c)| {
                let t = match h {
                    Herramienta::Subrayar => Tipo::Subrayado(c),
                    Herramienta::Tachar => Tipo::Tachado(c),
                    _ => Tipo::Resaltado(c),
                };
                self.marca_nueva(p, t)
            })
            .collect();
        self.agregar_marcas(v);
        if let Some(d) = self.doc_mut() {
            d.seleccion = None;
            d.menu_seleccion = None;
        }
    }

    fn menu_de_seleccion(&mut self, ui: &Ui, i: usize, m: &Mapa, area: Rect) {
        let Some(mut p) = self.docs[i].menu_seleccion else { return };
        // Encima del primer renglón elegido, para no tapar el texto.
        if let Some(r) = self.docs[i].cajas_elegidas().iter().find_map(|(g, c)| m.caja(*g, self.docs[i].afin(*g).r(c[0])).filter(|r| area.contains(r.left_top()))) {
            p = pos2(p.x.clamp(r.left(), r.right().max(r.left())), r.top() + 4.0);
        }
        let (t, ctx, editable) = (self.t, ui.ctx().clone(), self.docs[i].editable());
        let mut que = None;
        flotante(&ctx, &t, "seleccion", p - vec2(0.0, 16.0), area, |ui| {
            for (k, (ic, n)) in [(ico::COPY, "Copiar (Ctrl+C)"), (ico::HIGHLIGHTER, "Resaltar"), (ico::TEXT_UNDERLINE, "Subrayar"), (ico::TEXT_STRIKETHROUGH, "Tachar")].into_iter().enumerate() {
                if (k == 0 || editable) && boton_icono(ui, &t, ic, n, 34.0, false).clicked() {
                    que = Some(k);
                }
            }
        });
        match que {
            Some(0) => {
                ctx.copy_text(self.docs[i].texto_elegido());
                self.docs[i].menu_seleccion = None;
                self.avisar(&ctx, "Texto copiado", ico::COPY, false);
            }
            Some(k) => {
                // Los tonos oscuros taparían el texto al resaltar; los claros no se leen al subrayar.
                let c = self.aj.color;
                self.aj.color = if k == 1 { if c > 3 { 0 } else { c } } else if c < 4 { 4 } else { c };
                self.marcar_texto([Herramienta::Resaltar, Herramienta::Subrayar, Herramienta::Tachar][k - 1]);
                self.aj.color = c;
            }
            None => {}
        }
    }

    fn texto_en_pagina(&mut self, ui: &mut Ui, i: usize, m: &Mapa) {
        let Some(mut x) = self.texto_nuevo.take() else { return };
        if x.doc != self.docs[i].id || self.herr != Herramienta::Texto && x.texto.trim().is_empty() {
            return;
        }
        let Some(o) = m.a_pantalla(x.pag, x.en) else {
            self.texto_nuevo = Some(x);
            return;
        };
        let c = col(COLORES[self.aj.color]);
        let f = letra_en_pantalla(ui.painter(), self.letra, m.esc);
        let w = x.texto.lines().map(|l| trazos::ancho(l, self.letra, Peso::Normal)).fold(60.0, f32::max) * m.esc + 70.0;
        let r = Area::new(Id::unique("texto-nuevo")).order(Order::Middle).fixed_pos(o - vec2(6.0, 4.0)).constrain(false).show(ui.ctx(), |ui| {
            ui.set_clip_rect(m.area);
            let r = ui.add(TextEdit::multiline(&mut x.texto).font(f).text_color(c).desired_rows(1).desired_width(w).hint_text(RichText::new("Escribe aquí").color(CLARO.suave.gamma_multiply(0.6))).frame(Frame::new().fill(Color32::from_white_alpha(225)).corner_radius(4).inner_margin(Margin::symmetric(6, 4)).stroke(Stroke::new(1.2, CLARO.suave))));
            if std::mem::take(&mut x.enfocar) {
                r.request_focus();
            }
            r
        }).inner;
        let (esc, listo) = ui.input(|i| (i.key_pressed(Key::Escape), i.modifiers.command && i.key_pressed(Key::Enter)));
        if esc {
            return;
        }
        if r.lost_focus() || listo || self.herr != Herramienta::Texto {
            let s = x.texto.trim_end().to_string();
            if !s.trim().is_empty() {
                let w = s.lines().map(|l| trazos::ancho(l, self.letra, Peso::Normal)).fold(0.0, f32::max) + 3.0;
                let h = s.lines().count() as f32 * self.letra * trazos::INTERLINEA + self.letra * 0.3;
                let caja = self.docs[i].afin(x.pag).inversa().r(R { x0: x.en[0], y0: x.en[1], x1: x.en[0] + w, y1: x.en[1] + h });
                let k = self.marca_nueva(x.pag, Tipo::Texto(caja, s, self.letra));
                self.agregar_marcas(vec![k]);
                self.herr = Herramienta::Elegir;
            }
            return;
        }
        self.texto_nuevo = Some(x);
    }

    // ───────────── Firma sobre la página ─────────────
    fn firma_en_pagina(&mut self, ui: &Ui, i: usize, m: &Mapa, resp: &Response, puntero: Option<Pos2>) {
        if self.vista != Vista::Firmar || self.docs[i].ocupado.is_some() {
            return;
        }
        let Some(mut c) = self.colocando.clone().filter(|c| c.doc == self.docs[i].id) else { return };
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone().with_clip_rect(m.area);
        let pl = &self.aj.plantillas[self.aj.plantilla];
        let (pw, ph) = (pl.ancho, pl.alto);
        let hojas = self.docs[i].paginas.clone();
        let limite = |pag: usize, r: R| {
            let (w, h) = hojas[pag];
            let (dx, dy) = ((-r.x0).max(0.0) - (r.x1 - w).max(0.0), (-r.y0).max(0.0) - (r.y1 - h).max(0.0));
            R { x0: r.x0 + dx, y0: r.y0 + dy, x1: r.x1 + dx, y1: r.y1 + dy }
        };
        let ppp = ctx.pixels_per_point();
        let en_pag = |pag: usize, q: Pos2| m.a_pantalla(pag, [0.0, 0.0]).map(|o| [(q.x - o.x) / m.esc, (q.y - o.y) / m.esc]);

        match c.puesta {
            None => {
                let ini = ctx.input(|i| i.pointer.press_origin());
                if resp.drag_started_by(PointerButton::Primary)
                    && let Some((pag, v, true)) = ini.and_then(|p| m.en(p))
                {
                    self.arrastre = Some(Arrastre::NuevaFirma { pag, ini: v });
                }
                if let Some((pag, v, true)) = puntero.and_then(|p| m.en(p)) {
                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                    let r = match self.arrastre {
                        Some(Arrastre::NuevaFirma { pag: q, ini }) if q == pag => R::nuevo(ini, v),
                        _ => limite(pag, R { x0: v[0] - pw / 2.0, y0: v[1] - ph / 2.0, x1: v[0] + pw / 2.0, y1: v[1] + ph / 2.0 }),
                    };
                    let suelta = resp.drag_stopped() && matches!(self.arrastre, Some(Arrastre::NuevaFirma { .. }));
                    let grande = r.w() > 40.0 && r.h() > 16.0;
                    if (suelta && grande) || resp.clicked() {
                        c.puesta = Some((pag, r));
                    }
                    if let Some(q) = m.caja(pag, r) {
                        self.pedir_muestra(r.w(), r.h(), m.esc * ppp);
                        self.pintar_muestra(&p, q, 0.6);
                        p.rect_stroke(q, 6.0, Stroke::new(1.2, CLARO.suave), StrokeKind::Outside);
                    }
                }
                if resp.drag_stopped() {
                    self.arrastre = None;
                }
            }
            Some((pag, r)) => {
                let Some(q) = m.caja(pag, r) else {
                    self.colocando = Some(c);
                    return;
                };
                self.pedir_muestra(r.w(), r.h(), m.esc * ppp);
                self.pintar_muestra(&p, q, 1.0);
                p.rect_stroke(q.expand(1.0), 6.0, Stroke::new(1.4, CLARO.suave), StrokeKind::Outside);
                let esquinas = [(false, false), (true, false), (false, true), (true, true)].map(|(x, y)| ((x, y), pos2(if x { q.right() } else { q.left() }, if y { q.bottom() } else { q.top() })));
                for (_, e) in esquinas {
                    p.circle(e, 5.0, Color32::WHITE, Stroke::new(1.6, CLARO.principal));
                }
                let asa = |x: Pos2| esquinas.iter().find(|(_, e)| e.distance(x) < 12.0).map(|(k, _)| Asa::Esquina(k.0, k.1)).or(q.contains(x).then_some(Asa::Mover));
                if let Some(x) = puntero
                    && self.arrastre.is_none()
                {
                    match asa(x) {
                        Some(Asa::Mover) => ctx.set_cursor_icon(CursorIcon::Grab),
                        Some(Asa::Esquina(a, b)) => ctx.set_cursor_icon(if a == b { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw }),
                        None => {}
                    }
                }
                if resp.drag_started_by(PointerButton::Primary)
                    && let Some(o) = ctx.input(|i| i.pointer.press_origin())
                    && let (Some(a), Some(p0)) = (asa(o), en_pag(pag, o))
                {
                    self.arrastre = Some(Arrastre::Firma { asa: a, ini: r, p0 });
                }
                if let (Some(Arrastre::Firma { asa, ini, p0 }), Some(x)) = (self.arrastre.clone(), ctx.input(|i| i.pointer.latest_pos())) {
                    match asa {
                        Asa::Mover => {
                            // Al arrastrarla sobre otra página, pasa a esa página.
                            if let Some((np, v, _)) = m.en(x) {
                                let (gx, gy) = (p0[0] - ini.x0, p0[1] - ini.y0);
                                c.puesta = Some((np, limite(np, R { x0: v[0] - gx, y0: v[1] - gy, x1: v[0] - gx + ini.w(), y1: v[1] - gy + ini.h() })));
                            }
                            ctx.set_cursor_icon(CursorIcon::Grabbing);
                        }
                        Asa::Esquina(dx, dy) => {
                            if let Some(v) = en_pag(pag, x) {
                                let mut n = ini;
                                if dx { n.x1 = v[0].max(ini.x0 + 40.0) } else { n.x0 = v[0].min(ini.x1 - 40.0) }
                                // Mantiene la proporción; con Mayús se estira libremente.
                                if ctx.input(|i| i.modifiers.shift) {
                                    if dy { n.y1 = v[1].max(ini.y0 + 14.0) } else { n.y0 = v[1].min(ini.y1 - 14.0) }
                                } else {
                                    let h = n.w() * ini.h() / ini.w();
                                    if dy { n.y1 = n.y0 + h } else { n.y0 = n.y1 - h }
                                }
                                let (w, h) = self.docs[i].paginas[pag];
                                if n.x0 >= 0.0 && n.y0 >= 0.0 && n.x1 <= w && n.y1 <= h {
                                    c.puesta = Some((pag, n));
                                }
                            }
                        }
                    }
                }
                if resp.drag_stopped() {
                    self.arrastre = None;
                }
                // Un clic en otro lugar la lleva ahí.
                if resp.clicked()
                    && let Some((np, v, true)) = puntero.and_then(|x| m.en(x))
                    && !q.contains(puntero.unwrap())
                {
                    c.puesta = Some((np, limite(np, R { x0: v[0] - r.w() / 2.0, y0: v[1] - r.h() / 2.0, x1: v[0] + r.w() / 2.0, y1: v[1] + r.h() / 2.0 })));
                }
            }
        }
        self.colocando = Some(c);
    }

    pub fn pintar_muestra(&self, p: &Painter, q: Rect, a: f32) {
        if let Some(t) = &self.muestra {
            p.image(t.id(), q, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(a));
        }
    }

    pub fn empezar_firma(&mut self, ctx: &Context) {
        if let Some(d) = self.doc().filter(|d| d.editable()) {
            let id = d.id;
            self.herr = Herramienta::Elegir;
            self.texto_nuevo = None;
            self.ir_vista(ctx, Vista::Firmar);
            self.colocando = Some(Colocacion { doc: id, puesta: None });
            self.buscar_certificados(ctx);
        }
    }

    // ───────────── Controles flotantes ─────────────
    fn barra_de_desplazamiento(&mut self, ui: &Ui, i: usize, area: Rect, alto: f32) {
        if alto <= area.height() + 1.0 {
            return;
        }
        let (t, ctx) = (self.t, ui.ctx().clone());
        let carril = Rect::from_min_max(pos2(area.right() - 14.0, area.top() + 4.0), area.right_bottom() - vec2(0.0, 4.0));
        let q = ui.interact(carril, Id::unique("carril"), Sense::click_and_drag());
        let h = (area.height() / alto * carril.height()).max(36.0);
        let rec = alto - area.height();
        let d = &mut self.docs[i];
        let y = carril.top() + d.desp.y / rec * (carril.height() - h);
        if q.is_pointer_button_down_on()
            && let Some(p) = q.interact_pointer_pos()
        {
            let dy = match self.arrastre {
                Some(Arrastre::Barra { dy }) => dy,
                _ => {
                    let dy = if p.y >= y && p.y <= y + h { p.y - y } else { h / 2.0 };
                    self.arrastre = Some(Arrastre::Barra { dy });
                    dy
                }
            };
            d.desp.y = ((p.y - dy - carril.top()) / (carril.height() - h)).clamp(0.0, 1.0) * rec;
            d.salto = None;
        } else if matches!(self.arrastre, Some(Arrastre::Barra { .. })) {
            self.arrastre = None;
        }
        let e = suave(ctx.animate_bool_with_time(q.id.with("e"), q.hovered() || q.dragged(), 0.15));
        let w = 4.0 + 4.0 * e;
        ui.painter().rect_filled(Rect::from_min_size(pos2(carril.right() - w - 3.0, y), vec2(w, h)), w / 2.0, t.suave.gamma_multiply(0.45 + 0.35 * e));
    }

    /// Página actual y total, con flechas para avanzar.
    fn pastilla(&mut self, ui: &mut Ui, i: usize, area: Rect) {
        let (t, n) = (self.t, self.docs[i].paginas.len());
        let act = self.docs[i].pagina_actual(area.height());
        let r = Rect::from_center_size(pos2(area.center().x, area.bottom() - 30.0), vec2(150.0, 36.0));
        ui.painter().add(epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(r, 18));
        ui.painter().rect_filled(r, 18.0, t.panel);
        ui.interact(r, Id::unique("pastilla"), Sense::click());
        let mut u = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(5.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
        let mut ir = None;
        if u.add_enabled_ui(act > 0, |u| boton_icono(u, &t, ico::CARET_LEFT, "Página anterior", 28.0, false).clicked()).inner {
            ir = Some(act.saturating_sub(1));
        }
        let id = Id::unique(("pagina", self.docs[i].id));
        let mut s = u.data(|d| d.get_temp::<String>(id)).unwrap_or((act + 1).to_string());
        let wt = 84.0;
        u.allocate_ui_with_layout(vec2(wt, 28.0), Layout::left_to_right(Align::Center), |u| {
            u.set_width(wt);
            let total = format!(" / {n}");
            let g = u.painter().layout_no_wrap(total.clone(), normal(12.5), t.suave).size().x;
            let ancho = wt / 2.0 - g / 2.0 + 14.0;
            let q = u.add(TextEdit::singleline(&mut s).id(id.with("campo")).font(media(12.5)).desired_width(ancho).align(Align2::RIGHT_CENTER).frame(Frame::NONE).char_limit(5));
            if q.changed() {
                u.data_mut(|d| d.insert_temp(id, s.clone()));
            }
            if q.lost_focus() {
                if u.input(|i| i.key_pressed(Key::Enter)) {
                    ir = s.trim().parse::<usize>().ok().map(|x| x.clamp(1, n) - 1);
                }
                u.data_mut(|d| d.remove_temp::<String>(id));
            }
            u.label(RichText::new(total).font(normal(12.5)).color(t.suave));
        });
        if u.add_enabled_ui(act + 1 < n, |u| boton_icono(u, &t, ico::CARET_RIGHT, "Página siguiente", 28.0, false).clicked()).inner {
            ir = Some(act + 1);
        }
        if let Some(p) = ir {
            self.docs[i].ir_a(p, 0.0);
        }
        // Mostrar u ocultar el panel derecho.
        let r = Rect::from_min_size(pos2(area.right() - 54.0, area.top() + 10.0), Vec2::splat(34.0));
        ui.painter().add(epaint::Shadow { offset: [0, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(60) }.as_shape(r, 10));
        ui.painter().rect_filled(r, 10.0, t.panel);
        let mut u = ui.new_child(UiBuilder::new().max_rect(r));
        if boton_icono(&mut u, &t, ico::SIDEBAR_SIMPLE, if self.panel_abierto { "Ocultar opciones" } else { "Mostrar opciones" }, 34.0, false).clicked() {
            self.panel_abierto = !self.panel_abierto;
        }
    }

    fn buscador(&mut self, ui: &mut Ui, i: usize, area: Rect) {
        let (t, ctx) = (self.t, ui.ctx().clone());
        let k = suave(ctx.animate_bool_with_time(Id::unique(("buscador", self.docs[i].id)), self.docs[i].busqueda.abierta, 0.2));
        if k <= 0.0 {
            return;
        }
        let w = 420.0f32.min(area.width() - 130.0);
        let r = Rect::from_min_size(pos2(area.center().x - w / 2.0, area.top() + 12.0 - 60.0 * (1.0 - k)), vec2(w, 46.0));
        ui.painter().add(epaint::Shadow { offset: [0, 5], blur: 20, spread: 0, color: Color32::from_black_alpha(80) }.as_shape(r, 14));
        ui.painter().rect_filled(r, 14.0, t.panel);
        ui.interact(r, Id::unique("buscador"), Sense::click());
        let turno = self.id();
        let d = &mut self.docs[i];
        let mut u = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(14.0, 6.0))).layout(Layout::left_to_right(Align::Center)));
        u.label(RichText::new(ico::MAGNIFYING_GLASS).font(icono(17.0)).color(t.suave));
        u.add_space(8.0);
        let q = u.add(TextEdit::singleline(&mut d.busqueda.texto).font(normal(13.5)).hint_text(RichText::new("Buscar en el documento").color(t.suave)).desired_width(w - 220.0).frame(Frame::NONE));
        if std::mem::take(&mut d.busqueda.enfocar) {
            q.request_focus();
        }
        if q.changed() {
            d.busqueda.turno = turno;
            d.busqueda.hallazgos.clear();
            d.busqueda.actual = 0;
            d.busqueda.buscando = !d.busqueda.texto.trim().is_empty();
            self.motor.pedir(Orden::Buscar { doc: d.id, turno, que: d.busqueda.texto.clone() });
        }
        let n = d.busqueda.hallazgos.len();
        let mut paso = 0i32;
        if q.lost_focus() && u.input(|i| i.key_pressed(Key::Enter)) {
            paso = if u.input(|i| i.modifiers.shift) { -1 } else { 1 };
            q.request_focus();
        }
        u.with_layout(Layout::right_to_left(Align::Center), |u| {
            if boton_icono(u, &t, ico::X, "Cerrar (Esc)", 28.0, false).clicked() || (q.has_focus() && u.input(|i| i.key_pressed(Key::Escape))) {
                d.busqueda.abierta = false;
            }
            u.add_enabled_ui(n > 0, |u| {
                if boton_icono(u, &t, ico::CARET_DOWN, "Siguiente (Enter)", 28.0, false).clicked() {
                    paso = 1;
                }
                if boton_icono(u, &t, ico::CARET_UP, "Anterior (Mayús+Enter)", 28.0, false).clicked() {
                    paso = -1;
                }
            });
            u.add_space(4.0);
            let s = if d.busqueda.texto.trim().is_empty() { String::new() } else if n == 0 { if d.busqueda.buscando { "Buscando…".into() } else { "Sin resultados".into() } } else { format!("{} de {n}", d.busqueda.actual + 1) };
            u.label(RichText::new(s).font(normal(12.0)).color(t.suave));
        });
        if paso != 0 && n > 0 {
            d.busqueda.actual = (d.busqueda.actual as i32 + paso).rem_euclid(n as i32) as usize;
            ir_a_hallazgo(d);
        }
    }
}

/// Tiñe una zona de la página como un resaltador: el texto conserva su negro.
fn tenir(p: &Painter, d: &Documento, m: &Mapa, pag: usize, r: Rect, c: Color32) {
    match (d.imagenes.get(&pag), m.pags.iter().find(|q| q.0 == pag)) {
        (Some(im), Some((_, h))) => {
            let r = r.intersect(*h);
            let uv = |q: Pos2| pos2((q.x - h.left()) / h.width(), (q.y - h.top()) / h.height());
            p.image(im.tex.id(), r, Rect::from_min_max(uv(r.min), uv(r.max)), c);
        }
        _ => {
            p.rect_filled(r, 1.0, c.gamma_multiply(0.45));
        }
    }
}

/// Barra pequeña que aparece junto a la selección.
pub fn flotante(ctx: &Context, t: &Tema, id: &str, p: Pos2, area: Rect, f: impl FnOnce(&mut Ui)) {
    Area::new(Id::unique(id)).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(p).constrain_to(area.shrink(8.0)).show(ctx, |ui| {
        Frame::new().fill(t.panel).corner_radius(12).inner_margin(4).shadow(epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(90) }).show(ui, |ui| ui.horizontal(f));
    });
}
