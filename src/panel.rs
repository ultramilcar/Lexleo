//! Panel derecho: todas las opciones del documento.
use crate::actualizar::VERSION;
use crate::app::{App, COLORES, EstadoVersion, Herramienta, Vista};
use crate::documento::Estado;
use crate::sistema;
use crate::tema::{ico, *};
use eframe::egui::*;

const PIE: f32 = 68.0;

/// Lugar del botón fijo del pie, alineado con las tarjetas.
fn pie(r: Rect) -> Rect {
    Rect::from_min_max(pos2(r.left() + IZQ, r.bottom() - 58.0), pos2(r.right() - DER, r.bottom() - 12.0))
}

fn tamano(n: usize) -> String {
    let k = n as f32 / 1024.0;
    if k < 1000.0 { format!("{k:.0} KB") } else { format!("{:.1} MB", k / 1024.0) }
}

pub fn encabezado(ui: &mut Ui, t: &Tema, titulo: &str) -> bool {
    ui.add_space(8.0);
    let mut volver = false;
    ui.horizontal(|ui| {
        ui.add_space(IZQ);
        volver = boton_icono(ui, t, ico::ARROW_LEFT, "Volver", 34.0, false).clicked();
        ui.add_space(6.0);
        ui.label(RichText::new(titulo).font(fuerte(18.0)));
    });
    ui.add_space(12.0);
    volver
}

impl App {
    pub fn panel(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let ctx = ui.ctx().clone();
        // La vista nueva entra deslizándose desde el lado que corresponde.
        let v = (ctx.input(|i| i.time) - self.vista_previa.1) as f32 / 0.26;
        let k = if self.vista_previa.1 < 0.0 { 1.0 } else { suave(v) };
        if k < 1.0 {
            ctx.request_repaint();
        }
        let signo = if self.vista.nivel() >= self.vista_previa.0.nivel() { 1.0 } else { -1.0 };
        let mut u = ui.new_child(UiBuilder::new().id_salt(format!("{:?}", self.vista)).max_rect(r.translate(vec2(46.0 * (1.0 - k) * signo, 0.0))));
        u.set_opacity(k);
        let ui = &mut u;
        match self.vista {
            Vista::Principal => self.principal(ui),
            Vista::Firmar => self.vista_firmar(ui),
            Vista::Plantilla => self.vista_plantilla(ui),
            Vista::Firmas => self.vista_firmas(ui),
            Vista::Ajustes => self.vista_ajustes(ui),
        }
    }

    /// Contenido con desplazamiento y, si se pide, un pie fijo.
    pub fn cuerpo(&mut self, ui: &mut Ui, pie: f32, f: impl FnOnce(&mut Self, &mut Ui)) {
        let r = ui.available_rect_before_wrap();
        let r = Rect::from_min_max(r.min, pos2(r.right(), ui.max_rect().bottom() - pie));
        let mut u = ui.new_child(UiBuilder::new().max_rect(r));
        ScrollArea::vertical().auto_shrink([false, false]).show(&mut u, |ui| {
            f(self, ui);
            ui.add_space(16.0);
        });
    }

    fn principal(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let hay = self.doc().is_some_and(|d| d.estado == Estado::Listo);
        if !hay {
            return self.principal_vacio(ui);
        }
        let todo = ui.max_rect();
        self.cuerpo(ui, PIE, |s, ui| {
            tarjeta(ui, &t, |ui| s.titulo(ui));
            s.fila_firma(ui);
            tarjeta(ui, &t, |ui| {
                ui.add_space(8.0);
                s.fila_tamano(ui);
                s.fila_modo(ui);
                ui.add_space(8.0);
            });
            tarjeta(ui, &t, |ui| s.herramientas(ui));
            let (n, listo) = s.doc().map_or((0, false), |d| (d.firmas.len(), d.analizado));
            if n > 0 {
                tarjeta(ui, &t, |ui| {
                    if fila(ui, &t, "Firmas del documento", &if listo { n.to_string() } else { "…".into() }, ico::SEAL_CHECK).clicked() {
                        s.ir_vista(&ctx, Vista::Firmas);
                    }
                });
            }
            // Acciones sueltas, en mosaico.
            let r = ui.available_rect_before_wrap();
            let (w, h) = ((r.width() - IZQ - DER - HUECO) / 2.0, 74.0);
            let en = |c: f32, f: f32| Rect::from_min_size(r.min + vec2(IZQ + c * (w + HUECO), f * (h + HUECO)), vec2(w, h));
            if mosaico(ui, &t, en(0.0, 0.0), ico::MAGNIFYING_GLASS, "Buscar", "").clicked()
                && let Some(d) = s.doc_mut()
            {
                d.busqueda.abierta = true;
                d.busqueda.enfocar = true;
            }
            if mosaico(ui, &t, en(1.0, 0.0), ico::PRINTER, "Imprimir", "").clicked() {
                s.imprimir(&ctx);
            }
            if mosaico(ui, &t, en(0.0, 1.0), ico::FOLDER_OPEN, "Ver en carpeta", "").clicked()
                && let Some(d) = s.doc()
            {
                sistema::mostrar_en_carpeta(&d.ruta);
            }
            s.mosaico_ajustes(ui, en(1.0, 1.0));
            ui.advance_cursor_after_rect(Rect::from_min_max(r.min, pos2(r.right(), en(1.0, 1.0).bottom())));
        });
        self.pie_guardar(ui, Rect::from_min_max(pos2(todo.left(), todo.bottom() - PIE), todo.max));
    }

    fn principal_vacio(&mut self, ui: &mut Ui) {
        let t = self.t;
        let nombre = self.doc().map(|d| d.nombre());
        tarjeta(ui, &t, |ui| {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(DENTRO);
                ui.add(Label::new(RichText::new(nombre.as_deref().unwrap_or("Sin documento")).font(fuerte(20.0))).truncate());
            });
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.add_space(DENTRO);
                ui.label(RichText::new(if nombre.is_some() { "abriendo" } else { "abre uno para empezar" }).font(elegante(14.5)).color(t.suave));
            });
            ui.add_space(18.0);
        });
        self.tarjeta_certificado(ui, false);
        tarjeta(ui, &t, |ui| {
            ui.add_space(8.0);
            self.fila_modo(ui);
            ui.add_space(8.0);
        });
        let r = ui.available_rect_before_wrap();
        self.mosaico_ajustes(ui, Rect::from_min_size(r.min + vec2(IZQ, 0.0), vec2((r.width() - IZQ - DER - HUECO) / 2.0, 74.0)));
    }

    fn mosaico_ajustes(&mut self, ui: &mut Ui, r: Rect) {
        let hay = matches!(self.version, EstadoVersion::Hay(_));
        if mosaico(ui, &self.t.clone(), r, ico::GEAR_SIX, "Ajustes", if hay { "versión nueva disponible" } else { "" }).clicked() {
            let c = ui.ctx().clone();
            self.ir_vista(&c, Vista::Ajustes);
            self.predeterminado = sistema::es_predeterminado();
        }
    }

    /// Tamaño de lectura.
    fn fila_tamano(&mut self, ui: &mut Ui) {
        let t = self.t;
        renglon(ui, 36.0, |ui| {
            ui.add_space(DENTRO);
            ui.label(RichText::new("Tamaño").font(normal(13.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(DENTRO - 8.0);
                if boton_icono(ui, &t, ico::PLUS, "Ampliar (Ctrl y +)", 32.0, false).clicked() {
                    self.ampliar(1);
                }
                let z = self.doc().map_or(1.0, |d| d.zoom_dst);
                let id = Id::unique("porcentaje");
                let mut v = ui.data(|d| d.get_temp::<String>(id)).unwrap_or(format!("{:.0} %", z * 100.0));
                let q = ui.add(TextEdit::singleline(&mut v).font(media(13.0)).desired_width(52.0).align(Align2::CENTER_CENTER).frame(Frame::NONE).char_limit(6));
                if q.gained_focus() || q.changed() {
                    ui.data_mut(|d| d.insert_temp(id, v.clone()));
                }
                if q.lost_focus() {
                    ui.data_mut(|d| d.remove_temp::<String>(id));
                    if let Ok(n) = v.trim().trim_end_matches('%').trim().parse::<f32>() {
                        self.poner_zoom(n / 100.0);
                    }
                }
                if boton_icono(ui, &t, ico::MINUS, "Reducir (Ctrl y -)", 32.0, false).clicked() {
                    self.ampliar(-1);
                }
            });
        });
    }

    fn fila_modo(&mut self, ui: &mut Ui) {
        let t = self.t;
        renglon(ui, 36.0, |ui| {
            ui.add_space(DENTRO);
            ui.label(RichText::new(if self.aj.claro { "Modo claro" } else { "Modo oscuro" }).font(normal(13.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(DENTRO - 4.0);
                // Sol y luna: el astro activo se desliza y gira al cambiar.
                let (r, q) = ui.allocate_exact_size(vec2(68.0, 32.0), Sense::click());
                let k = suave(ui.ctx().animate_bool_with_time(q.id.with("k"), self.aj.claro, 0.35));
                let e = encima(ui, &q, 0.15);
                let p = ui.painter();
                p.rect_filled(r, 16.0, t.alto.lerp_to_gamma(t.suave, 0.2 * e));
                let c = pos2(r.left() + 18.0 + 32.0 * k, r.center().y);
                p.circle_filled(c, 13.0, t.principal);
                p.text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, ico::MOON, icono(16.0), t.sobre_principal.lerp_to_gamma(t.suave, k));
                p.text(pos2(r.right() - 18.0, r.center().y), Align2::CENTER_CENTER, ico::SUN, icono(16.0), t.suave.lerp_to_gamma(t.sobre_principal, k));
                accesible(ui, &q, "Cambiar entre modo oscuro y claro");
                if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.aj.claro = !self.aj.claro;
                }
            });
        });
    }

    fn titulo(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let Some(d) = self.doc() else { return };
        let (id, nombre, n) = (d.id, d.nombre(), d.paginas.len());
        let estado = if d.con_cambios() { "Cambios sin guardar" } else if d.protegido { "Protegido, solo lectura" } else if d.firmado() { "Firmado" } else { "Documento" };
        let meta = format!("{n} {} · {}", if n == 1 { "página" } else { "páginas" }, tamano(d.datos.len()));
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(DENTRO);
            ui.label(RichText::new(estado).font(media(11.5)).color(t.suave));
        });
        ui.add_space(4.0);
        // A la derecha queda el lápiz para cambiar el nombre.
        let w = ui.available_width() - DENTRO - 50.0;
        if let Some((rid, mut s, enfocar)) = self.renombrando.take().filter(|r| r.0 == id) {
            let mut listo = None;
            ui.horizontal(|ui| {
                ui.add_space(DENTRO - 8.0);
                let q = ui.add(TextEdit::multiline(&mut s).font(fuerte(18.0)).desired_rows(1).desired_width(w + 32.0).return_key(None).frame(Frame::new().fill(t.alto).stroke(Stroke::new(1.0, t.borde)).corner_radius(10).inner_margin(Margin::symmetric(7, 5))));
                s.retain(|c| c != '\n');
                if enfocar {
                    q.request_focus();
                    if let Some(mut e) = TextEdit::load_state(ui.ctx(), q.id) {
                        e.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(s.chars().count()))));
                        TextEdit::store_state(ui.ctx(), q.id, e);
                    }
                }
                let (ent, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
                if esc {
                    listo = Some(false);
                } else if ent || q.lost_focus() {
                    listo = Some(true);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(DENTRO);
                ui.label(RichText::new("Enter para cambiarlo, Esc para dejarlo").font(normal(11.0)).color(t.suave));
            });
            match listo {
                Some(true) => self.renombrar(&ctx, rid, &s),
                Some(false) => {}
                None => self.renombrando = Some((rid, s, false)),
            }
        } else {
            let mut j = text::LayoutJob::simple(nombre.clone(), fuerte(20.0), t.texto, w);
            j.wrap.max_rows = 4;
            j.wrap.break_anywhere = nombre.split_whitespace().any(|p| p.len() > 20);
            let g = ui.painter().layout_job(j);
            let (r, q) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::click());
            let e = encima(ui, &q, 0.15);
            ui.painter().galley(r.min + vec2(DENTRO, 0.0), g, t.texto);
            let c = Rect::from_center_size(pos2(r.right() - DENTRO - 8.0, r.top() + 14.0), Vec2::splat(32.0));
            ui.painter().rect_filled(c, 10.0, t.alto.gamma_multiply(e));
            ui.painter().text(c.center(), Align2::CENTER_CENTER, ico::PENCIL_SIMPLE, icono(18.0), t.suave.lerp_to_gamma(t.texto, e));
            accesible(ui, &q, "Cambiar el nombre del archivo");
            if q.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| ayuda_flotante(ui, "Cambiar nombre (F2)")).clicked() {
                self.empezar_renombrar();
            }
        }
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.add_space(DENTRO);
            ui.label(RichText::new(meta).font(elegante(14.5)).color(t.suave));
        });
        ui.add_space(16.0);
    }

    /// La acción más importante, siempre a la mano.
    fn fila_firma(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let on = self.doc().is_some_and(|d| d.editable());
        let (nota, col) = self.situacion();
        let (r, q) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0 + HUECO), if on { Sense::click() } else { Sense::hover() });
        let c = Rect::from_min_max(r.min + vec2(IZQ, 0.0), r.max - vec2(DER, HUECO));
        let e = if on { encima(ui, &q, 0.2) } else { 0.0 };
        let p = ui.painter();
        p.rect_filled(c, RADIO, if on { t.principal.lerp_to_gamma(t.suave, 0.22 * e) } else { t.panel });
        let tx = if on { t.sobre_principal } else { t.suave };
        p.text(c.left_bottom() + vec2(DENTRO, -41.0), Align2::LEFT_CENTER, "Firmar documento", fuerte(16.0), tx);
        // La rúbrica del icono se traza al pasar el cursor.
        rubrica(p, c.right_top() + vec2(-35.0, 28.0), 28.0, if e > 0.0 { e } else { 1.0 }, tx);
        if self.doc().is_some_and(|d| d.protegido) {
            p.text(c.left_bottom() + vec2(DENTRO, -20.0), Align2::LEFT_CENTER, "El documento está protegido", normal(11.5), tx);
        } else {
            let punto = if on { if self.aj.claro { OSCURO } else { CLARO } } else { t };
            let k = match col { 0 => punto.bien, 1 => punto.aviso, _ => punto.mal };
            p.circle_filled(c.left_bottom() + vec2(DENTRO + 3.5, -19.5), 3.5, k);
            p.text(c.left_bottom() + vec2(DENTRO + 13.0, -20.0), Align2::LEFT_CENTER, nota, normal(11.5), tx.gamma_multiply(0.85));
        }
        accesible(ui, &q, "Firmar documento");
        if on && q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.empezar_firma(&ctx);
        }
    }

    /// Texto breve sobre el certificado: 0 bien, 1 atención, 2 problema.
    fn situacion(&self) -> (String, u8) {
        match self.certificado() {
            None if self.buscando_certs => ("Buscando tu certificado…".into(), 1),
            None => ("Falta iniciar sesión en UKC".into(), 1),
            Some(c) if !c.vigente() => ("Tu certificado venció".into(), 2),
            Some(c) => {
                let dias = (c.cert.hasta - chrono::Utc::now()).num_days();
                if dias <= 30 { (format!("Certificado vence en {dias} días"), 1) } else { ("Certificado listo".into(), 0) }
            }
        }
    }

    fn herramientas(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let on = self.doc().is_some_and(|d| d.editable());
        let (des, reh) = self.doc().map_or((false, false), |d| (!d.hechas.is_empty(), !d.deshechas.is_empty()));
        ui.add_space(10.0);
        renglon(ui, 36.0, |ui| {
            ui.add_space(DENTRO);
            ui.label(RichText::new("Marcas").font(fuerte(13.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(DENTRO - 8.0);
                if ui.add_enabled_ui(on && reh, |ui| boton_icono(ui, &t, ico::ARROW_CLOCKWISE, "Rehacer (Ctrl+Y)", 30.0, false).clicked()).inner {
                    self.deshacer(&ctx, true);
                }
                if ui.add_enabled_ui(on && des, |ui| boton_icono(ui, &t, ico::ARROW_COUNTER_CLOCKWISE, "Deshacer (Ctrl+Z)", 30.0, false).clicked()).inner {
                    self.deshacer(&ctx, false);
                }
            });
        });
        ui.add_space(6.0);
        ui.add_enabled_ui(on, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(DENTRO - 8.0);
                for (h, ic, n) in [
                    (Herramienta::Resaltar, ico::HIGHLIGHTER, "Resaltar"),
                    (Herramienta::Subrayar, ico::TEXT_UNDERLINE, "Subrayar"),
                    (Herramienta::Tachar, ico::TEXT_STRIKETHROUGH, "Tachar"),
                    (Herramienta::Marco, ico::RECTANGLE, "Marco"),
                    (Herramienta::Flecha, ico::ARROW_UP_RIGHT, "Flecha"),
                    (Herramienta::Lapiz, ico::SCRIBBLE, "Trazo libre"),
                    (Herramienta::Texto, ico::TEXT_T, "Escribir texto"),
                ] {
                    if boton_icono(ui, &t, ic, n, 35.0, self.herr == h).clicked() {
                        // Si ya hay texto seleccionado, se marca de inmediato.
                        let sel = self.doc().is_some_and(|d| !d.rango().is_empty());
                        if sel && matches!(h, Herramienta::Resaltar | Herramienta::Subrayar | Herramienta::Tachar) {
                            self.marcar_texto(h);
                        } else {
                            self.herr = if self.herr == h { Herramienta::Elegir } else { h };
                            if h != Herramienta::Resaltar && self.aj.color < 4 {
                                self.aj.color = 4;
                            } else if h == Herramienta::Resaltar && self.aj.color >= 4 {
                                self.aj.color = 0;
                            }
                        }
                    }
                    ui.add_space(2.0);
                }
            });
        });
        // Colores y grosor aparecen solo cuando hay una herramienta activa.
        let k = suave(ctx.animate_bool_with_time(Id::unique("colores"), self.herr != Herramienta::Elegir, 0.22));
        if k > 0.0 {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0 * k), Sense::hover());
            let mut u = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(r.min, vec2(r.width(), 44.0))).layout(Layout::left_to_right(Align::Center)));
            u.set_clip_rect(r.intersect(ui.clip_rect()));
            u.set_opacity(k);
            u.add_space(DENTRO);
            for (i, c) in COLORES.iter().enumerate() {
                let (r, q) = u.allocate_exact_size(vec2(27.0, 30.0), Sense::click());
                let a = suave(ctx.animate_bool_with_time(q.id.with("c"), self.aj.color == i, 0.18));
                let c = Color32::from_rgb(c[0], c[1], c[2]);
                let o = pos2(r.left() + 10.0, r.center().y);
                u.painter().circle_filled(o, 7.5, c);
                u.painter().circle_stroke(o, 7.5, Stroke::new(1.0, t.suave.gamma_multiply(0.6)));
                u.painter().circle_stroke(o, 7.5 + 3.5 * a, Stroke::new(1.6 * a, t.texto));
                accesible(&u, &q, ["Amarillo", "Verde", "Celeste", "Rosado", "Rojo", "Casi negro"][i]);
                if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.aj.color = i;
                }
            }
            let v = match self.herr {
                Herramienta::Marco | Herramienta::Flecha | Herramienta::Lapiz => Some((&mut self.grosor, 0.6, 0.8, 6.0)),
                Herramienta::Texto => Some((&mut self.letra, 1.0, 7.0, 36.0)),
                _ => None,
            };
            if let Some((v, paso, a, b)) = v {
                u.with_layout(Layout::right_to_left(Align::Center), |u| {
                    u.add_space(18.0);
                    if boton_icono(u, &t, ico::PLUS, "Más grande", 26.0, false).clicked() {
                        *v = (*v + paso).min(b);
                    }
                    if boton_icono(u, &t, ico::MINUS, "Más pequeño", 26.0, false).clicked() {
                        *v = (*v - paso).max(a);
                    }
                });
            }
        }
        ui.add_space(10.0);
    }

    fn pie_guardar(&mut self, ui: &mut Ui, r: Rect) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let Some(d) = self.doc() else { return };
        let (cambios, edit, firmado) = (d.con_cambios(), d.estado == Estado::Listo && d.ocupado.is_none(), d.firmado());
        let texto = if firmado && cambios { "Guardar como copia" } else if cambios { "Guardar" } else { "Guardado" };
        let q = dividido(ui, &t, "guardar", pie(r), if cambios { ico::FLOPPY_DISK } else { ico::CHECK }, texto, cambios && edit, edit, cambios, self.menu_guardar);
        if q.0 {
            self.guardar(&ctx);
        }
        if q.1 {
            self.menu_guardar = !self.menu_guardar;
        }
        if menu_sobre(&ctx, &t, "menu-guardar", &mut self.menu_guardar, r, q.1, ico::COPY, "Guardar como copia") {
            self.guardar_copia(&ctx);
        }
    }

    // ───────────── Firmar ─────────────
    pub fn tarjeta_certificado(&mut self, ui: &mut Ui, elegir: bool) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        tarjeta(ui, &t, |ui| self.datos_certificado(ui, elegir, &ctx));
    }

    fn datos_certificado(&mut self, ui: &mut Ui, elegir: bool, ctx: &Context) {
        let t = self.t;
        ui.add_space(16.0);
        titulo_seccion(ui, &t, "Tu firma electrónica");
        ui.add_space(8.0);
        match self.certificado().cloned() {
            Some(c) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(DENTRO);
                    let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    let ok = c.vigente();
                    let col = if ok { t.bien } else { t.mal };
                    ui.painter().circle_filled(r.center(), 17.0, col.gamma_multiply(0.16));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, if ok { ico::SEAL_CHECK } else { ico::SEAL_WARNING }, icono(20.0), col);
                    ui.add_space(12.0);
                    let w = ui.available_width() - 20.0;
                    ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(w);
                        ui.add(Label::new(RichText::new(&c.cert.nombre).font(media(12.5))).wrap());
                        let q = [crate::firma::apariencia::capital(&c.cert.titulo), if c.bcr { "Banco Central de Reserva".into() } else { c.cert.emisor_nombre.clone() }];
                        ui.add(Label::new(RichText::new(q.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ")).font(normal(11.5)).color(t.suave)).wrap());
                        let f = c.cert.hasta.with_timezone(&chrono::Local).format("%d/%m/%Y");
                        ui.label(RichText::new(if ok { format!("Vigente hasta el {f}") } else { format!("Venció el {f}") }).font(normal(11.5)).color(if ok { t.suave } else { t.mal }));
                    });
                });
                if elegir && self.certs.len() > 1 {
                    ui.add_space(10.0);
                    let act = c.huella.clone();
                    ui.horizontal(|ui| {
                        ui.add_space(DENTRO);
                        if boton(ui, &t, ico::USER_SWITCH, "Usar otro certificado", 0.0, false).clicked() {
                            let i = self.certs.iter().position(|x| x.huella == act).unwrap_or(0);
                            self.aj.certificado = Some(self.certs[(i + 1) % self.certs.len()].huella.clone());
                        }
                    });
                }
            }
            None if self.buscando_certs => {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                girando(ui, r.left_center() + vec2(38.0, 0.0), 9.0, t.suave);
                ui.painter().text(r.left_center() + vec2(62.0, 0.0), Align2::LEFT_CENTER, "Buscando tu certificado…", normal(12.5), t.suave);
            }
            None => {
                let (txt, abrir) = match (&self.ukc.acceso, self.ukc.abierto) {
                    (_, true) => ("UKC está abierto, pero no muestra ningún certificado. Inicia sesión en UKC con tu usuario y contraseña.", self.ukc.acceso.clone()),
                    (Some(a), false) => ("UKC está cerrado. Ábrelo e inicia sesión para que LexLeo encuentre tu certificado.", Some(a.clone())),
                    (None, false) => ("No se encontró UKC en esta computadora. Es el programa que el BCR indica para usar tu firma; instálalo e inicia sesión.", None),
                };
                nota(ui, txt, t.texto);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add_space(DENTRO);
                    if let Some(a) = abrir
                        && boton(ui, &t, "", "Abrir UKC", 0.0, true).clicked()
                    {
                        sistema::abrir(a);
                    }
                    ui.add_space(8.0);
                    if boton(ui, &t, ico::ARROWS_CLOCKWISE, "Volver a buscar", 0.0, false).clicked() {
                        self.buscar_certificados(ctx);
                    }
                });
            }
        }
        ui.add_space(16.0);
    }

    fn vista_firmar(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        let ocupado = self.doc().is_some_and(|d| d.ocupado.is_some());
        // Mientras falta el certificado, se busca de nuevo cada pocos segundos.
        let ahora = ctx.input(|i| i.time);
        if self.certs.is_empty() {
            if ahora - self.certs_en > 3.0 {
                self.buscar_certificados(&ctx);
            }
            ctx.request_repaint_after_secs(1.0);
        }
        let todo = ui.max_rect();
        if encabezado(ui, &t, "Firmar") && !ocupado {
            return self.ir_vista(&ctx, Vista::Principal);
        }
        let puesta = self.colocando.as_ref().is_some_and(|c| c.puesta.is_some());
        let listo = puesta && !ocupado && self.certificado().is_some_and(|c| c.vigente());
        self.cuerpo(ui, PIE, |s, ui| {
            s.tarjeta_certificado(ui, true);
            tarjeta(ui, &t, |ui| {
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Apariencia");
                ui.add_space(10.0);
                s.plantillas(ui);
                ui.add_space(12.0);
                // Vista de la firma tal como quedará.
                if s.colocando.as_ref().is_none_or(|c| c.puesta.is_none()) {
                    let p = &s.aj.plantillas[s.aj.plantilla];
                    let (w, h) = (p.ancho, p.alto);
                    s.pedir_muestra(w, h, 2.4 * ctx.pixels_per_point());
                }
                let rel = s.muestra.as_ref().map_or(0.34, |m| m.resolution_vec2().y / m.resolution_vec2().x);
                let w = ui.available_width() - 2.0 * DENTRO;
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), (w - 20.0) * rel + 20.0), Sense::hover());
                let c = Rect::from_center_size(r.center(), vec2(w, r.height()));
                ui.painter().rect(c, 10.0, OSCURO.texto, Stroke::new(1.0, t.borde), StrokeKind::Outside);
                s.pintar_muestra(ui.painter(), c.shrink(10.0), 1.0);
                let p = &s.aj.plantillas[s.aj.plantilla];
                if p.rubrica.is_none() && p.sello.is_none() {
                    ui.add_space(12.0);
                    nota(ui, "Todavía no has puesto tu rúbrica ni tu sello. Agrégalos en “Editar apariencia”.", t.aviso);
                }
                ui.add_space(8.0);
                if fila(ui, &t, "Editar apariencia", "", ico::SLIDERS_HORIZONTAL).clicked() {
                    s.ir_vista(&ctx, Vista::Plantilla);
                }
                ui.add_space(4.0);
            });
            let paso = if ocupado {
                "UKC te pedirá tu contraseña en su propia ventana. LexLeo no la ve ni la guarda."
            } else if puesta {
                "Arrastra la firma para moverla y usa sus esquinas para cambiar el tamaño. Con Mayús se estira libremente."
            } else {
                "Haz clic en la página donde va tu firma, o arrastra para dibujar el recuadro."
            };
            ui.add_space(4.0);
            nota(ui, paso, t.suave);
            if s.doc().is_some_and(|d| d.con_cambios()) {
                ui.add_space(8.0);
                nota(ui, "Las marcas que agregaste se guardarán junto con la firma.", t.suave);
            }
        });
        let r = Rect::from_min_max(pos2(todo.left(), todo.bottom() - PIE), todo.max);
        let q = dividido(ui, &t, "firmar", pie(r), ico::SIGNATURE, "Firmar y guardar", listo, listo, listo, self.menu_firmar);
        if q.0 {
            self.firmar(&ctx, false);
        }
        if q.1 {
            self.menu_firmar = !self.menu_firmar;
        }
        if menu_sobre(&ctx, &t, "menu-firmar", &mut self.menu_firmar, r, q.1, ico::COPY, "Firmar y guardar como copia") {
            self.firmar(&ctx, true);
        }
    }

    pub fn plantillas(&mut self, ui: &mut Ui) {
        let t = self.t;
        ui.horizontal(|ui| {
            ui.add_space(DENTRO);
            let w = ui.available_width() - DENTRO;
            ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let mut elegir = None;
                for (i, p) in self.aj.plantillas.iter().enumerate() {
                    let g = ui.painter().layout_no_wrap(p.nombre.clone(), normal(12.5), Color32::PLACEHOLDER);
                    let (r, q) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 32.0), Sense::click());
                    let a = suave(ui.ctx().animate_bool_with_time(q.id.with("a"), i == self.aj.plantilla, 0.2));
                    let e = encima(ui, &q, 0.15);
                    ui.painter().rect_filled(r, 16.0, t.alto.lerp_to_gamma(t.suave, 0.25 * e).lerp_to_gamma(t.principal, a));
                    ui.painter().galley(r.center() - g.size() / 2.0, g, t.texto.lerp_to_gamma(t.sobre_principal, a));
                    accesible(ui, &q, &p.nombre);
                    if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        elegir = Some(i);
                    }
                }
                if let Some(i) = elegir {
                    self.aj.plantilla = i;
                    self.elemento = None;
                }
            });
        });
    }

    // ───────────── Firmas del documento ─────────────
    fn vista_firmas(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        if encabezado(ui, &t, "Firmas del documento") {
            return self.ir_vista(&ctx, Vista::Principal);
        }
        let Some((firmas, analizado)) = self.doc().map(|d| (d.firmas.clone(), d.analizado)) else { return };
        let mut ir = None;
        self.cuerpo(ui, 0.0, |_, ui| {
            if firmas.is_empty() {
                ui.add_space(20.0);
                nota(ui, if analizado { "Este documento no tiene firmas electrónicas." } else { "Revisando…" }, t.suave);
            }
            let ultimo = firmas.len().saturating_sub(1);
            for (i, f) in firmas.iter().enumerate() {
                let posterior = i == ultimo && !f.cubre_todo;
                let (ic, col, est) = match f.integra {
                    Some(false) => (ico::SEAL_WARNING, t.mal, "El contenido firmado fue alterado"),
                    None => (ico::SEAL_QUESTION, t.aviso, "No se pudo comprobar esta firma"),
                    Some(true) if posterior => (ico::SEAL_WARNING, t.aviso, "Firma íntegra, con cambios agregados después"),
                    Some(true) if !f.del_bcr => (ico::SEAL_CHECK, t.aviso, "Firma íntegra, de otro emisor"),
                    Some(true) => (ico::SEAL_CHECK, t.bien, "Firma válida"),
                };
                tarjeta(ui, &t, |ui| {
                    ui.add_space(18.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(DENTRO);
                        let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 17.0, col.gamma_multiply(0.16));
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, ic, icono(20.0), col);
                        ui.add_space(12.0);
                        let w = ui.available_width() - 20.0;
                        ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                            ui.set_width(w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add(Label::new(RichText::new(&f.nombre).font(media(13.0))).wrap());
                            ui.add(Label::new(RichText::new(est).font(normal(12.0)).color(col)).wrap());
                            ui.add_space(4.0);
                            let mut d = vec![];
                            if !f.titulo.is_empty() {
                                d.push(f.titulo.clone());
                            }
                            if let Some(c) = &f.cuando {
                                d.push(format!("Firmado el {c}"));
                            }
                            d.push(if f.del_bcr { "Emitido por el Banco Central de Reserva".into() } else if f.emisor.is_empty() { "Emisor desconocido".into() } else { format!("Emisor: {}", f.emisor) });
                            match f.vigente {
                                Some(true) => d.push("Certificado vigente en la fecha de la firma".into()),
                                Some(false) => d.push("Certificado fuera de vigencia en la fecha de la firma".into()),
                                None => {}
                            }
                            d.push(if f.con_sello_de_tiempo { "Con sello de tiempo".into() } else { "La hora proviene de la computadora del firmante".into() });
                            for l in d {
                                ui.add(Label::new(RichText::new(l).font(normal(11.5)).color(t.suave)).wrap());
                            }
                        });
                    });
                    ui.add_space(12.0);
                    if let Some(p) = f.pag
                        && fila(ui, &t, "Ir a la firma", &format!("Página {}", p + 1), ico::ARROW_RIGHT).clicked()
                    {
                        ir = Some(p);
                    }
                    ui.add_space(4.0);
                });
            }
            if !firmas.is_empty() {
                ui.add_space(4.0);
                nota(ui, "LexLeo comprueba que el contenido no haya cambiado y quién emitió el certificado. No consulta si el certificado fue revocado; para eso está el validador del BCR.", t.suave);
                ui.add_space(12.0);
                tarjeta(ui, &t, |ui| {
                    if fila(ui, &t, "Abrir validador del BCR", "", ico::ARROW_SQUARE_OUT).clicked() {
                        sistema::abrir("https://e.bcr.gob.sv:8443/es");
                    }
                });
            }
        });
        if let Some(p) = ir
            && let Some(d) = self.doc_mut()
        {
            d.ir_a(p, 0.0);
        }
    }

    // ───────────── Ajustes ─────────────
    fn vista_ajustes(&mut self, ui: &mut Ui) {
        let t = self.t;
        let ctx = ui.ctx().clone();
        if encabezado(ui, &t, "Ajustes") {
            return self.ir_vista(&ctx, Vista::Principal);
        }
        self.cuerpo(ui, 0.0, |s, ui| {
            tarjeta(ui, &t, |ui| {
                // Versión.
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Actualizaciones");
                ui.add_space(8.0);
                let mut accion = 0;
                let (txt, bot) = match &s.version {
                    EstadoVersion::Nada => (format!("Versión instalada: {VERSION}"), Some((ico::ARROWS_CLOCKWISE, "Revisar actualizaciones", false))),
                    EstadoVersion::Buscando => ("Revisando…".into(), None),
                    EstadoVersion::AlDia => (format!("Tienes la versión más reciente: {VERSION}"), Some((ico::ARROWS_CLOCKWISE, "Revisar de nuevo", false))),
                    EstadoVersion::Hay(n) => (format!("Versión {} disponible. Tienes la {VERSION}.", n.version), Some((ico::DOWNLOAD_SIMPLE, "Actualizar ahora", true))),
                    EstadoVersion::Bajando(n) => (format!("Descargando la versión {}… LexLeo se cerrará y volverá a abrirse solo.", n.version), None),
                    EstadoVersion::Error(e) => (e.clone(), Some((ico::ARROWS_CLOCKWISE, "Intentar de nuevo", false))),
                };
                nota(ui, &txt, t.texto);
                if let EstadoVersion::Hay(n) = &s.version
                    && !n.notas.trim().is_empty()
                {
                    ui.add_space(6.0);
                    nota(ui, n.notas.trim(), t.suave);
                }
                ui.add_space(10.0);
                match bot {
                    Some((ic, tx, lleno)) => {
                        ui.horizontal(|ui| {
                            ui.add_space(DENTRO);
                            if boton(ui, &t, ic, tx, 0.0, lleno).clicked() {
                                accion = if lleno { 2 } else { 1 };
                            }
                        });
                    }
                    None => {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                        girando(ui, r.left_center() + vec2(36.0, 0.0), 10.0, t.suave);
                    }
                }
                match accion {
                    1 => s.revisar_version(&ctx, true),
                    2 => s.instalar_version(&ctx),
                    _ => {}
                }
                ui.add_space(14.0);
                fila_interruptor(ui, &t, "Revisar al abrir LexLeo", "", &mut s.aj.buscar_versiones);
                ui.add_space(16.0);
            });
            tarjeta(ui, &t, |ui| {
                // Lector predeterminado.
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Lector predeterminado");
                ui.add_space(8.0);
                if s.predeterminado {
                    nota(ui, "LexLeo abre tus PDF.", t.texto);
                } else {
                    nota(ui, "Windows pide que lo confirmes tú: en la ventana que se abre, elige LexLeo para .pdf.", t.texto);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add_space(DENTRO);
                        if boton(ui, &t, "", "Usar LexLeo para los PDF", 0.0, true).clicked() {
                            sistema::elegir_predeterminado();
                        }
                    });
                }
                ui.add_space(16.0);
            });
            tarjeta(ui, &t, |ui| {
                // Previsualización.
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Previsualización");
                ui.add_space(8.0);
                if fila_interruptor(ui, &t, "Al dejar el cursor sobre un PDF", "En carpetas y en el escritorio. Con la rueda del ratón pasas de página.", &mut s.aj.previa) {
                    s.aj.guardar();
                    sistema::configurar_previa(s.aj.previa);
                }
                if s.aj.previa {
                    ui.add_space(12.0);
                    renglon(ui, 36.0, |ui| {
                        ui.add_space(DENTRO);
                        ui.label(RichText::new("Tiempo de espera").font(normal(13.5)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(DENTRO - 8.0);
                            if boton_icono(ui, &t, ico::PLUS, "Más tiempo", 30.0, false).clicked() {
                                s.aj.espera_ms = (s.aj.espera_ms + 100).min(3000);
                            }
                            let (r, _) = ui.allocate_exact_size(vec2(50.0, 30.0), Sense::hover());
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{:.1} s", s.aj.espera_ms as f32 / 1000.0).replace('.', ","), media(13.0), t.texto);
                            if boton_icono(ui, &t, ico::MINUS, "Menos tiempo", 30.0, false).clicked() {
                                s.aj.espera_ms = s.aj.espera_ms.saturating_sub(100).max(300);
                            }
                        });
                    });
                }
                ui.add_space(16.0);
            });
            tarjeta(ui, &t, |ui| {
                // Lectura.
                ui.add_space(16.0);
                titulo_seccion(ui, &t, "Lectura");
                ui.add_space(4.0);
                renglon(ui, 36.0, |ui| {
                    ui.add_space(DENTRO);
                    ui.label(RichText::new("Tamaño al abrir").font(normal(13.5)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(DENTRO - 8.0);
                        if boton_icono(ui, &t, ico::PLUS, "Más grande", 30.0, false).clicked() {
                            s.aj.zoom = ((s.aj.zoom * 10.0).round() / 10.0 + 0.1).min(2.0);
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(50.0, 30.0), Sense::hover());
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{:.0} %", s.aj.zoom * 100.0), media(13.0), t.texto);
                        if boton_icono(ui, &t, ico::MINUS, "Más pequeño", 30.0, false).clicked() {
                            s.aj.zoom = ((s.aj.zoom * 10.0).round() / 10.0 - 0.1).max(0.5);
                        }
                    });
                });
                ui.add_space(12.0);
            });
            s.tarjeta_certificado(ui, true);
            tarjeta(ui, &t, |ui| {
                if fila(ui, &t, "Editar apariencia de la firma", "", ico::SLIDERS_HORIZONTAL).clicked() {
                    s.ir_vista(&ctx, Vista::Plantilla);
                }
            });
        });
    }
}

/// Botón con una flecha al lado que despliega otra opción. Devuelve (botón, flecha).
#[allow(clippy::too_many_arguments)]
fn dividido(ui: &mut Ui, t: &Tema, id: &str, r: Rect, ic: &str, texto: &str, on: bool, flecha_on: bool, lleno: bool, abierto: bool) -> (bool, bool) {
    let w = 46.0;
    let a = Rect::from_min_max(r.min, pos2(r.right() - w - 2.0, r.bottom()));
    let b = Rect::from_min_max(pos2(r.right() - w, r.top()), r.max);
    let (m, z) = (12, 5);
    let mut res = (false, false);
    for (k, rr, cr, act) in [(0, a, CornerRadius { nw: m, sw: m, ne: z, se: z }, on), (1, b, CornerRadius { nw: z, sw: z, ne: m, se: m }, flecha_on)] {
        let mut u = ui.new_child(UiBuilder::new().max_rect(rr));
        if !act {
            u.disable();
        }
        let q = u.interact(rr, Id::unique((id, k)), Sense::click());
        pintar_boton(&u, t, &q, rr, cr, lleno);
        let col = if lleno { t.sobre_principal } else { t.texto };
        let col = if act { col } else { t.suave };
        if k == 0 {
            let g = u.painter().layout_no_wrap(texto.into(), media(13.5), col);
            let x = rr.center().x - (g.size().x + 26.0) / 2.0;
            u.painter().text(pos2(x + 8.0, rr.center().y), Align2::CENTER_CENTER, ic, icono(18.0), col);
            u.painter().galley(pos2(x + 26.0, rr.center().y - g.size().y / 2.0), g, col);
            accesible(&u, &q, texto);
        } else {
            // La flecha gira al abrir el menú.
            let g = suave(u.ctx().animate_bool_with_time(q.id.with("giro"), abierto, 0.2)) * std::f32::consts::PI;
            let c = rr.center();
            let v = [vec2(-5.0, 2.5), vec2(0.0, -2.5), vec2(5.0, 2.5)].map(|p| c + emath::Rot2::from_angle(g) * p);
            u.painter().add(Shape::line(v.to_vec(), Stroke::new(1.6, col)));
            accesible(&u, &q, "Más opciones de guardado");
        }
        let q = q.on_hover_cursor(CursorIcon::PointingHand);
        if act && q.clicked() {
            if k == 0 { res.0 = true } else { res.1 = true }
        }
    }
    res
}

#[allow(clippy::too_many_arguments)]
fn menu_sobre(ctx: &Context, t: &Tema, id: &str, abierto: &mut bool, pie: Rect, recien: bool, ic: &str, texto: &str) -> bool {
    let k = suave(ctx.animate_bool_with_time(Id::unique((id, "k")), *abierto, 0.18));
    if k <= 0.0 {
        return false;
    }
    let mut ok = false;
    let w = pie.width() - IZQ - DER;
    let r = Area::new(Id::unique(id)).order(Order::Foreground).pivot(Align2::RIGHT_BOTTOM).fixed_pos(pos2(pie.right() - DER, pie.top() + 4.0 + 8.0 * (1.0 - k))).show(ctx, |ui| {
        ui.set_opacity(k);
        Frame::new().fill(t.alto).corner_radius(12).inner_margin(5).stroke(Stroke::new(1.0, t.borde)).show(ui, |ui| {
            let (r, q) = ui.allocate_exact_size(vec2(w - 12.0, 42.0), Sense::click());
            let e = encima(ui, &q, 0.14);
            ui.painter().rect_filled(r, 9.0, t.suave.gamma_multiply(0.25 * e));
            ui.painter().text(r.left_center() + vec2(22.0, 0.0), Align2::CENTER_CENTER, ic, icono(18.0), t.texto);
            ui.painter().text(r.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, texto, normal(13.5), t.texto);
            accesible(ui, &q, texto);
            ok = q.on_hover_cursor(CursorIcon::PointingHand).clicked();
        });
    });
    let fuera = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.response.rect.contains(p)));
    if ok || (fuera && !recien && !ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| pie.contains(p)))) {
        *abierto = false;
    }
    ok && k > 0.5
}

/// Trazo de rúbrica que se dibuja progresivamente.
fn rubrica(p: &Painter, c: Pos2, l: f32, k: f32, col: Color32) {
    let base = [(-1.0, 0.25), (-0.7, -0.55), (-0.45, -0.75), (-0.42, -0.2), (-0.62, 0.55), (-0.3, 0.1), (-0.05, -0.25), (0.0, 0.2), (0.22, -0.15), (0.3, 0.22), (0.55, 0.02), (1.0, -0.05)];
    let q: Vec<Pos2> = base.iter().map(|(x, y)| c + vec2(*x, *y) * l * 0.5).collect();
    // Curva suave que pasa por los puntos.
    let mut v = vec![];
    for i in 0..q.len() - 1 {
        let (a, b, d, e) = (q[i.saturating_sub(1)], q[i], q[i + 1], q[(i + 2).min(q.len() - 1)]);
        for s in 0..8 {
            let t = s as f32 / 8.0;
            let f = |a: f32, b: f32, d: f32, e: f32| 0.5 * (2.0 * b + (d - a) * t + (2.0 * a - 5.0 * b + 4.0 * d - e) * t * t + (3.0 * b - a - 3.0 * d + e) * t * t * t);
            v.push(pos2(f(a.x, b.x, d.x, e.x), f(a.y, b.y, d.y, e.y)));
        }
    }
    v.push(*q.last().unwrap());
    v.truncate(((v.len() as f32 * k) as usize).max(2));
    p.add(Shape::line(v, Stroke::new(1.7, col)));
}
