//! Editor de la apariencia de la firma: cada elemento se mueve, se agranda o se oculta.
use crate::app::{App, Vista};
use crate::firma::apariencia::{Alineado, Clase, Plantilla};
use crate::geom::R;
use crate::panel::encabezado;
use crate::tema::{ico, *};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq, Default)]
enum Que {
    Elemento(usize, Option<(bool, bool)>),
    #[default]
    Tarjeta,
}

impl App {
    pub fn editor(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, t.lectura);
        let k = self.aj.plantilla;
        let (w, h) = (self.aj.plantillas[k].ancho, self.aj.plantillas[k].alto);
        let esc = ((area.width() - 120.0) / w).min((area.height() - 220.0) / h).clamp(0.8, 3.2);
        let c = Rect::from_center_size(area.center() - vec2(0.0, 10.0), vec2(w, h) * esc);
        self.pedir_muestra(w, h, esc * ctx.pixels_per_point());

        let p = ui.painter().clone();
        p.text(pos2(area.center().x, c.top() - 58.0), Align2::CENTER_CENTER, "Así se verá tu firma", fuerte(19.0), t.texto);
        p.text(pos2(area.center().x, c.top() - 34.0), Align2::CENTER_CENTER, "Arrastra cada elemento y usa sus esquinas para cambiar el tamaño", normal(12.5), t.suave);
        p.rect_filled(c.expand(10.0), 14.0, Color32::WHITE);
        self.pintar_muestra(&p, c, 1.0);

        let q = ui.interact(area, Id::unique("editor"), Sense::click_and_drag());
        let id = Id::unique("editor-arrastre");
        let caja = |r: R| Rect::from_min_max(pos2(c.left() + r.x0 * c.width(), c.top() + r.y0 * c.height()), pos2(c.left() + r.x1 * c.width(), c.top() + r.y1 * c.height()));
        let pt = ctx.input(|i| i.pointer.latest_pos()).filter(|x| area.contains(*x));
        let asa = c.right_bottom() + vec2(10.0, 10.0);
        let pl = &self.aj.plantillas[k];
        let en = |x: Pos2| -> Option<Que> {
            if x.distance(asa) < 14.0 {
                return Some(Que::Tarjeta);
            }
            if let Some(i) = self.elemento.filter(|i| pl.elementos.get(*i).is_some_and(|e| e.visible)) {
                let r = caja(pl.elementos[i].caja);
                for (a, b) in [(false, false), (true, false), (false, true), (true, true)] {
                    if pos2(if a { r.right() } else { r.left() }, if b { r.bottom() } else { r.top() }).distance(x) < 10.0 {
                        return Some(Que::Elemento(i, Some((a, b))));
                    }
                }
                if r.contains(x) {
                    return Some(Que::Elemento(i, None));
                }
            }
            // Los textos van primero: suelen quedar encima de la imagen.
            (0..pl.elementos.len()).rev().filter(|i| pl.elementos[*i].visible && caja(pl.elementos[*i].caja).contains(x)).min_by(|a, b| {
                let s = |i: usize| caja(pl.elementos[i].caja).area();
                s(*a).total_cmp(&s(*b))
            }).map(|i| Que::Elemento(i, None))
        };
        let sobre = pt.and_then(en);
        let act = ctx.data(|d| d.get_temp::<(Que, R, Pos2, f32, f32)>(id));
        match act.map(|a| a.0).or(sobre) {
            Some(Que::Elemento(_, None)) => ctx.set_cursor_icon(if act.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab }),
            Some(Que::Elemento(_, Some((a, b)))) => ctx.set_cursor_icon(if a == b { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw }),
            Some(Que::Tarjeta) => ctx.set_cursor_icon(CursorIcon::ResizeNwSe),
            None => {}
        }
        if q.drag_started()
            && let Some(o) = ctx.input(|i| i.pointer.press_origin())
            && let Some(x) = en(o)
        {
            let r = if let Que::Elemento(i, _) = x { pl.elementos[i].caja } else { R::default() };
            if let Que::Elemento(i, _) = x {
                self.elemento = Some(i);
            }
            ctx.data_mut(|d| d.insert_temp(id, (x, r, o, w, h)));
        }
        if q.clicked() {
            self.elemento = match sobre { Some(Que::Elemento(i, _)) => Some(i), _ => None };
        }
        if let (Some((x, ini, o, w0, h0)), Some(a)) = (act, ctx.input(|i| i.pointer.latest_pos())) {
            let pl = &mut self.aj.plantillas[k];
            let (dx, dy) = ((a.x - o.x) / c.width(), (a.y - o.y) / c.height());
            match x {
                Que::Elemento(i, None) => {
                    let (dx, dy) = (dx.clamp(-ini.x0, 1.0 - ini.x1), dy.clamp(-ini.y0, 1.0 - ini.y1));
                    pl.elementos[i].caja = R { x0: ini.x0 + dx, y0: ini.y0 + dy, x1: ini.x1 + dx, y1: ini.y1 + dy };
                }
                Que::Elemento(i, Some((dr, ab))) => {
                    let mut r = ini;
                    if dr { r.x1 = (ini.x1 + dx).clamp(ini.x0 + 0.05, 1.0) } else { r.x0 = (ini.x0 + dx).clamp(0.0, ini.x1 - 0.05) }
                    if ab { r.y1 = (ini.y1 + dy).clamp(ini.y0 + 0.06, 1.0) } else { r.y0 = (ini.y0 + dy).clamp(0.0, ini.y1 - 0.06) }
                    pl.elementos[i].caja = r;
                }
                Que::Tarjeta => {
                    pl.ancho = (w0 + (a.x - o.x) * 2.0 / esc).clamp(80.0, 420.0);
                    pl.alto = (h0 + (a.y - o.y) * 2.0 / esc).clamp(30.0, 220.0);
                }
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            ctx.data_mut(|d| d.remove_temp::<(Que, R, Pos2, f32, f32)>(id));
        }

        // Guías.
        let pl = &self.aj.plantillas[k];
        for (i, e) in pl.elementos.iter().enumerate().filter(|(_, e)| e.visible) {
            let r = caja(e.caja);
            let vacia = match e.clase { Clase::Rubrica => pl.rubrica.is_none(), Clase::Sello => pl.sello.is_none(), _ => false };
            if vacia {
                let v = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                p.extend(Shape::dashed_line(&v, Stroke::new(1.0, CLARO.suave.gamma_multiply(0.6)), 5.0, 4.0));
                p.text(if e.clase == Clase::Sello { r.center_bottom() - vec2(0.0, 12.0) } else { r.center_top() + vec2(0.0, 14.0) }, Align2::CENTER_CENTER, format!("Falta tu {}", e.titulo.to_lowercase()), normal(11.5), CLARO.suave);
            }
            if self.elemento == Some(i) {
                p.rect_stroke(r, 3.0, Stroke::new(1.4, CLARO.suave), StrokeKind::Outside);
                for x in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                    p.circle(x, 4.5, Color32::WHITE, Stroke::new(1.5, CLARO.principal));
                }
            } else if matches!(sobre, Some(Que::Elemento(j, _)) if j == i) && act.is_none() {
                p.rect_stroke(r, 3.0, Stroke::new(1.0, CLARO.suave.gamma_multiply(0.7)), StrokeKind::Outside);
            }
        }
        p.circle(asa, 7.0, t.principal, Stroke::new(2.0, t.lectura));
        p.text(pos2(area.center().x, c.bottom() + 36.0), Align2::CENTER_CENTER, format!("{:.0} × {:.0} mm sobre la hoja", w * 0.3528, h * 0.3528), normal(12.0), t.suave);
    }

    pub fn vista_plantilla(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        if encabezado(ui, &t, "Apariencia de la firma") {
            let v = if self.colocando.is_some() { Vista::Firmar } else { Vista::Ajustes };
            return self.ir_vista(&ctx, v);
        }
        self.cuerpo(ui, 0.0, |s, ui| {
            tarjeta(ui, &t, |ui| {
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Plantillas");
                ui.add_space(10.0);
                s.plantillas(ui);
                ui.add_space(10.0);
                let k = s.aj.plantilla;
                ui.horizontal(|ui| {
                    ui.add_space(DENTRO);
                    let w = ui.available_width() - DENTRO - 90.0;
                    campo(ui, &t, &mut s.aj.plantillas[k].nombre, "Nombre", w, false);
                    ui.add_space(4.0);
                    if boton_icono(ui, &t, ico::COPY_SIMPLE, "Duplicar plantilla", 34.0, false).clicked() {
                        let n = Plantilla { nombre: format!("{} 2", s.aj.plantillas[k].nombre), ..s.aj.plantillas[k].clone() };
                        s.aj.plantillas.push(n);
                        s.aj.plantilla = s.aj.plantillas.len() - 1;
                        s.elemento = None;
                    }
                    let varias = s.aj.plantillas.len() > 1;
                    if ui.add_enabled_ui(varias, |ui| boton_icono(ui, &t, ico::TRASH, "Eliminar plantilla", 34.0, false).clicked()).inner {
                        s.aj.plantillas.remove(k);
                        s.aj.plantilla = k.min(s.aj.plantillas.len() - 1);
                        s.elemento = None;
                    }
                });
                ui.add_space(16.0);
            });
            let k = s.aj.plantilla;
            tarjeta(ui, &t, |ui| {
                ui.add_space(5.0);
                for i in 0..s.aj.plantillas[k].elementos.len() {
                    s.fila_elemento(ui, k, i);
                }
                ui.add_space(5.0);
            });
            tarjeta(ui, &t, |ui| {
                ui.add_space(12.0);
                fila_interruptor(ui, &t, "Borde fino", "", &mut s.aj.plantillas[k].borde);
                ui.add_space(6.0);
                if fila(ui, &t, "Restablecer esta plantilla", "", ico::ARROW_COUNTER_CLOCKWISE).clicked() {
                    let v = &mut s.aj.plantillas[k];
                    *v = Plantilla { nombre: v.nombre.clone(), rubrica: v.rubrica.clone(), sello: v.sello.clone(), ..Default::default() };
                    s.elemento = None;
                }
                ui.add_space(4.0);
            });
        });
    }

    fn fila_elemento(&mut self, ui: &mut Ui, k: usize, i: usize) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let act = self.elemento == Some(i);
        let e = self.aj.plantillas[k].elementos[i].clone();
        let (r, q) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
        let s = encima(ui, &q, 0.15);
        let cr = if act { CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 } } else { CornerRadius::same(10) };
        ui.painter().rect_filled(r.shrink2(vec2(5.0, 0.0)), cr, t.alto.gamma_multiply(if act { 1.0 } else { s }));
        let col = if e.visible { t.texto } else { t.suave };
        let ic = match e.clase { Clase::Rubrica => ico::SIGNATURE, Clase::Sello => ico::STAMP, Clase::Texto => ico::TEXT_T };
        ui.painter().text(r.left_center() + vec2(DENTRO + 8.0, 0.0), Align2::CENTER_CENTER, ic, icono(18.0), t.suave);
        ui.painter().text(r.left_center() + vec2(DENTRO + 28.0, 0.0), Align2::LEFT_CENTER, &e.titulo, normal(13.5), col);
        accesible(ui, &q, &e.titulo);
        let mut u = ui.new_child(UiBuilder::new().max_rect(Rect::from_center_size(r.right_center() - vec2(DENTRO + 8.0, 0.0), Vec2::splat(32.0))));
        if boton_icono(&mut u, &t, if e.visible { ico::EYE } else { ico::EYE_SLASH }, if e.visible { "Ocultar" } else { "Mostrar" }, 32.0, false).clicked() {
            self.aj.plantillas[k].elementos[i].visible = !e.visible;
        }
        if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.elemento = if act { None } else { Some(i) };
        }
        if !act {
            return;
        }
        let ini = ui.cursor().top();
        let fondo = ui.painter().add(Shape::Noop);
        ui.add_space(8.0);
        match e.clase {
            Clase::Texto => {
                let x = &mut self.aj.plantillas[k].elementos[i];
                ui.horizontal(|ui| {
                    ui.add_space(DENTRO);
                    let w = ui.available_width() - DENTRO;
                    ui.scope(|ui| {
                        let r = ui.add(TextEdit::singleline(&mut x.texto).font(normal(13.0)).desired_width(w).frame(Frame::new().fill(t.panel).corner_radius(9).inner_margin(Margin::symmetric(12, 8))));
                        r.on_hover_ui(|ui| ayuda_flotante(ui, "Entre llaves van los datos automáticos: {nombre}, {calidad}, {fecha} y {hora}"));
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(DENTRO);
                    if boton_icono(ui, &t, ico::TEXT_B, "Negrita", 32.0, x.fuerte).clicked() {
                        x.fuerte = !x.fuerte;
                    }
                    ui.add_space(12.0);
                    for (a, ic, n) in [(Alineado::Izquierda, ico::TEXT_ALIGN_LEFT, "A la izquierda"), (Alineado::Centro, ico::TEXT_ALIGN_CENTER, "Al centro"), (Alineado::Derecha, ico::TEXT_ALIGN_RIGHT, "A la derecha")] {
                        if boton_icono(ui, &t, ic, n, 32.0, x.alineado == a).clicked() {
                            x.alineado = a;
                        }
                        ui.add_space(2.0);
                    }
                });
            }
            c => {
                let hay = if c == Clase::Rubrica { self.aj.plantillas[k].rubrica.is_some() } else { self.aj.plantillas[k].sello.is_some() };
                ui.horizontal(|ui| {
                    ui.add_space(DENTRO);
                    if boton(ui, &t, ico::IMAGE, if hay { "Cambiar imagen" } else { "Elegir imagen" }, 0.0, !hay).clicked() {
                        self.elegir_imagen(&ctx, c);
                    }
                    if hay {
                        ui.add_space(6.0);
                        if boton_icono(ui, &t, ico::TRASH, "Quitar imagen", 36.0, false).clicked() {
                            let p = &mut self.aj.plantillas[k];
                            *(if c == Clase::Rubrica { &mut p.rubrica } else { &mut p.sello }) = None;
                        }
                    }
                });
                ui.add_space(10.0);
                fila_interruptor(ui, &t, "Quitar el fondo blanco", "Al elegir la imagen", &mut self.quitar_fondo);
            }
        }
        ui.add_space(14.0);
        let r = Rect::from_min_max(pos2(ui.max_rect().left() + 5.0, ini), pos2(ui.max_rect().right() - 5.0, ui.cursor().top()));
        ui.painter().set(fondo, epaint::RectShape::filled(r, CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 }, t.alto));
    }
}
