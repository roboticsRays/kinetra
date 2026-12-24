use super::*;

const X: Color32 = Color32::from_rgb(251, 77, 97);
const Y: Color32 = Color32::from_rgb(0, 169, 132);
const Z: Color32 = Color32::from_rgb(42, 99, 249);
const NORMAL: [&str; 3] = ["Сверху", "Спереди", "Справа"];

// Keep the renderer's frontmost face IDs only while choosing a support.
// The same pixels drive hover and click, including occlusion and section cuts.
#[derive(Default)]
pub(in crate::editor) struct FacePicker {
    hits: Vec<(u32, u32)>,
    candidate: Option<Candidate>,
}

struct Candidate {
    pixel: (u32, u32),
    support: Option<Support>,
    highlight: Option<TextureHandle>,
}

impl FacePicker {
    pub(in crate::editor) fn set_hits(&mut self, hits: Vec<(u32, u32)>) {
        self.hits = hits;
        self.candidate = None;
    }
}

// Use the very same patches and non-overlapping labels that were painted.
// Near an edge, prefer the outlined plane to any patch behind that edge.
fn plane_at(planes: &[viewport::PlanePatch], p: Pos2) -> Option<&viewport::PlanePatch> {
    let mut inside = None;
    let mut edge = None;
    let mut best = 5.;
    for plane in planes {
        if plane.label.is_some_and(|r| r.contains(p)) {
            return Some(plane);
        }
        let q = &plane.corners;
        // Perspective can turn a rectangular patch into a trapezoid.
        // Interior points lie strictly on the same side of all four edges.
        let mut sides = 0;
        for i in 0..4 {
            let a = q[i];
            let ab = q[(i + 1) % 4] - a;
            let cross = ab.x * (p.y - a.y) - ab.y * (p.x - a.x);
            sides += (cross > 0.) as i32 - (cross < 0.) as i32;
            let t = ((p - a).dot(ab) / ab.length_sq().max(1e-8)).clamp(0., 1.);
            let distance = p.distance(a + t * ab);
            if distance <= best {
                best = distance;
                edge = Some(plane);
            }
        }
        if sides == 4 || sides == -4 {
            inside = Some(plane);
        }
    }
    edge.or(inside)
}

impl Editor {
    pub(in crate::editor) fn pick_sketch_support(
        &mut self,
        res: &Response,
        painter: &Painter,
        size: Option<[usize; 2]>,
        fitting: bool,
        projection: Option<crate::view::Projection>,
        planes: &[viewport::PlanePatch],
    ) {
        let r = res.rect;
        let pos = res.hover_pos().filter(|_| !res.dragged() && !fitting);
        let datum = pos.filter(|_| !res.ctx.input(|i| i.modifiers.alt))
            .and_then(|p| plane_at(planes, p));
        let pixel = pos.and_then(|p| {
            let size = size?;
            let [x, y] = std::array::from_fn(|i| {
                (((p[i] - r.min[i]) / r.size()[i] * size[i] as f32) as usize).min(size[i] - 1)
            });
            self.sk_ui.face_picker.hits.get(y * size[0] + x).copied()
        });
        let surface = pixel.filter(|&(part, _)| part != u32::MAX);
        // The small origin planes never intercept a click on a body.
        if !self.sk_ui.hide_axes {
            let proj = projection.or_else(|| self.scene_projection(r)).unwrap_or_else(||
                crate::view::Projection::new(self.camera, r.size().into(), [-40.; 3], [40.; 3]));
            let [x, y, _] = proj.point([0.; 3]);
            let origin = r.min + vec2(x, y);
            let extent =
                r.width().min(r.height()).clamp(200., 650.) * 0.095 * self.nav.plane_scale();
            let [u, v, w] = self
                .camera
                .project_axes()
                .map(|[a, b, _]| vec2(a, b) * extent);
            for (i, (a, b)) in [(u, v), (u, w), (v, w)].into_iter().enumerate() {
                if self.sk_ui.hide_plane[i] || (a.x * b.y - a.y * b.x).abs() < 1. {
                    continue;
                }
                let quad = [origin, origin + a, origin + a + b, origin + b];
                let over = datum.is_none() && surface.is_none()
                    && pos.is_some_and(|p| workspace::in_quad(p, &quad));
                let color = if over {
                    painter.colors().accent
                } else {
                    Color32::from_rgb(207, 145, 39)
                };
                painter.add(Shape::convex_polygon(
                    quad.to_vec(),
                    color.gamma_multiply(if over { 0.28 } else { 0.12 }),
                    Stroke::new(1., color.gamma_multiply(0.8)),
                ));
                if over {
                    self.plane = i;
                    res.clone()
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(PLANES[i]);
                    if res.clicked() {
                        self.select_plane(i);
                        return;
                    }
                }
            }
        }
        if let Some(plane) = datum {
            painter.add(Shape::convex_polygon(
                plane.corners.to_vec(),
                Color32::from_rgba_unmultiplied(22, 126, 255, 48),
                Stroke::new(2., painter.colors().accent),
            ));
            if let Some(label) = plane.label {
                painter.rect_stroke(label, 3., Stroke::new(1.5, painter.colors().accent), StrokeKind::Outside);
            }
            res.clone()
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "Эскиз на плоскости «{}»\nAlt · выбрать под плоскостью", plane.name
                ));
            if res.clicked() {
                self.start_plane_sketch(&plane.name);
            }
            return;
        }
        let (Some(pixel @ (part, id)), Some(size)) = (surface, size) else {
            return;
        };
        let Some(body) = (0..self.doc.parts.len())
            .filter(|&i| self.in_scene(i))
            .nth(part as usize)
        else {
            return;
        };
        let picker = &mut self.sk_ui.face_picker;
        if picker.candidate.as_ref().is_none_or(|c| c.pixel != pixel) {
            let support = Support::pick(self.doc.parts[body].local(), id).ok();
            let highlight = support.as_ref().map(|_| {
                let mut image = ColorImage::new(size, Color32::TRANSPARENT);
                let tint = Color32::from_rgba_unmultiplied(22, 126, 255, 104);
                for (p, &hit) in image.pixels.iter_mut().zip(&picker.hits) {
                    if hit == pixel {
                        *p = tint;
                    }
                }
                res.ctx
                    .load_texture("sketch-face", image, TextureOptions::LINEAR)
            });
            picker.candidate = Some(Candidate {
                pixel,
                support,
                highlight,
            });
        }
        let Some(candidate) = &mut picker.candidate else {
            return;
        };
        let Some(highlight) = &candidate.highlight else {
            res.clone()
                .on_hover_cursor(CursorIcon::NotAllowed)
                .on_hover_text("Для эскиза нужна плоская грань тела");
            return;
        };
        painter.image(
            highlight.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            WHITE,
        );
        res.clone().on_hover_cursor(CursorIcon::PointingHand);
        if res.clicked() {
            self.doc.selected = Some(body);
            self.face = candidate.support.take();
            self.texture = None;
            self.create_sketch();
            self.sk_ui.projects = false;
            self.sk_ui.close();
        }
    }

    pub(super) fn named_view(&mut self, name: &str) {
        use std::f32::consts::FRAC_PI_2 as Q;
        let (i, yaw, tilt) = match name {
            "Спереди" => (0, 0., Q),
            "Справа" => (3, -Q, Q),
            "Сверху" => (4, 0., 0.),
            _ => (6, -Q / 2., (1_f32 / 3_f32.sqrt()).acos()),
        };
        if let Some(d) = &mut self.draft {
            if d.on_face.is_none() && d.spec.mount.is_none() && NORMAL[d.spec.plane] == name {
                self.sk_command("$normal");
            } else if let Some(a) = self.pen_mut() {
                a.forms.orbit = true;
                a.forms.zoom = 1.;
                a.forms.rotation = [yaw as f64, (Q - tilt) as f64];
            }
        } else {
            self.standard_view(i, yaw, tilt);
        }
    }
    pub(super) fn design_canvas(&mut self, ui: &mut Ui) {
        let r = ui.available_rect_before_wrap();
        if self.picking_plane {
            self.plane_scene(ui, r);
            return;
        }
        let Some(d) = self.draft.as_ref() else { return };
        let plane = d.spec.plane;
        let mounted = d.on_face.is_some() || d.spec.mount.is_some();
        let title = if mounted { d.support_label() } else { NORMAL[plane] };
        let labels = d.axis_labels();
        self.draft_canvas(
            ui,
            self.sk_ui.pan,
            self.sk_ui.hide_sketch,
            self.sk_ui.hide_axes || (!mounted && self.sk_ui.hide_plane[plane]),
        );
        if let Some(a) = self.pen_mut() {
            a.orbit(ui);
        }
        if r.width() < 160. || r.height() < 115. {
            return;
        }
        let at = r.min + vec2(16., 15.);
        let home = Rect::from_min_size(at, vec2(34., 32.));
        let normal = Rect::from_min_size(at + vec2(40., 0.), vec2(88., 32.));
        outline(ui, home, 6., ui.colors().panel, ui.colors().line);
        if image_button(ui, home, "House", "Показать весь эскиз", false, true).clicked()
        {
            self.sk_command("$fit");
        }
        let res = hit(ui, normal, "normal-view", true);
        outline(
            ui,
            normal,
            6.,
            if res.hovered() { ui.colors().wash } else { ui.colors().panel },
            ui.colors().line,
        );
        left(
            ui,
            normal.left_center() + vec2(10., 0.),
            title,
            13.,
            false,
            ui.colors().ink,
        );
        chev(ui, normal.right_center() - vec2(15., 0.), false, ui.colors().ink);
        if res.clicked() {
            self.sk_ui.toggle("normal", normal.left_bottom());
        }
        if r.width() > 310. {
            let c = r.right_top() + vec2(-65., 66.);
            let p = ui.painter();
            let origin = c + vec2(-32., 32.);
            p.line_segment([origin, origin + vec2(70., 0.)], Stroke::new(1.3, X));
            p.line_segment([origin, origin - vec2(0., 70.)], Stroke::new(1.3, Y));
            p.circle_filled(origin, 3., Z);
            center(ui, origin + vec2(69., 9.), labels.0, 12., false, X);
            center(ui, origin + vec2(-2., -70.), labels.1, 12., false, Y);
            let rect = centered(c, 58.);
            let res = hit(ui, rect, "view-face", true).on_hover_text("Вид по нормали");
            outline(ui, rect, 4., ui.colors().panel, Color32::from_rgb(134, 165, 212));
            outline(
                ui,
                rect.shrink(4.),
                2.,
                if res.hovered() {
                    ui.colors().active
                } else {
                    ui.colors().pair(Color32::from_rgb(228, 239, 255), ui.colors().active)
                },
                Color32::from_rgb(152, 182, 222),
            );
            center(ui, c, &title.to_uppercase(), 9., true, ui.colors().ink);
            if res.clicked() {
                self.sk_command("$normal");
            }
        }
        let h = if r.height() > 360. { 38. } else { 27. };
        let rail = box_at(
            r.right() - 61.,
            r.bottom() - h * 5. - 34.,
            45.,
            h * 5. + 14.,
        );
        outline(ui, rail, 9., ui.colors().panel, ui.colors().line);
        for (i, (g, name)) in [
            ("Orbit", "Орбита"),
            ("Hand", "Панорама"),
            ("ZoomIn", "Приблизить"),
            ("ZoomOut", "Отдалить"),
            ("Scan", "Вписать"),
        ]
        .into_iter()
        .enumerate()
        {
            let c = rail.center_top()
                + vec2(0., 4. + (i as f32 + 0.5) * h + if i >= 2 { 6. } else { 0. });
            if i == 2 {
                ui.painter().hline(
                    (c.x - 13.)..=(c.x + 13.),
                    c.y - h * 0.5 - 3.,
                    Stroke::new(1., ui.colors().line),
                );
            }
            let on =
                i == 1 && self.sk_ui.pan || i == 0 && self.pen().is_some_and(|a| a.forms.orbit);
            if image_button(ui, centered(c, h - 1.), g, name, on, true).clicked() {
                match i {
                    0 => self.sk_command("$orbit"),
                    1 => self.sk_ui.pan ^= true,
                    2 | 3 => {
                        if let Some(d) = &mut self.draft {
                            let old = d.zoom;
                            d.zoom = (d.zoom * if i == 2 { 1.25 } else { 0.8 }).clamp(0.001, 150.);
                            d.pan *= d.zoom / old;
                        }
                    }
                    _ => self.sk_command("$fit"),
                }
            }
        }
        if self.shell.hide_left
            && image_button(
                ui,
                centered(r.left_top() + vec2(22., 69.), 30.),
                "PanelLeft",
                "Дерево модели",
                false,
                true,
            )
            .clicked()
        {
            self.shell.hide_left = false;
        }
        if self.shell.hide_right
            && image_button(
                ui,
                centered(r.right_top() + vec2(-21., 16.), 30.),
                "PanelRight",
                "Палитра эскиза",
                false,
                true,
            )
            .clicked()
        {
            self.shell.hide_right = false;
        }
    }
    fn plane_scene(&mut self, ui: &mut Ui, r: Rect) {
        if !self.doc.parts.is_empty() || !self.doc.no_extra_geometry()
            || self.doc.datum_planes().next().is_some()
        {
            self.scene(ui);
            if self.picking_plane {
                self.plane_shortcuts(ui, r, None);
            }
            return;
        }
        let (_, res) = ui.allocate_exact_size(r.size(), Sense::click_and_drag());
        self.nav.scene_frame = Some((r, ui.ctx().pixels_per_point()));
        self.navigate_scene(ui, &res, r);
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 0., ui.colors().canvas);
        let cam = self.camera;
        let c = r.center() - vec2(0., r.height() * 0.07)
            + Vec2::from(cam.pan) * r.width().min(r.height());
        let scale = (r.width() * 0.194).min(r.height() * 0.296)
            * cam.zoom.clamp(0.2, 3.)
            * self.nav.plane_scale();
        let [x, y, z] = cam
            .project_axes()
            .map(|[a, b, _]| vec2(a, b * 0.94) * scale);
        let u = x / scale * 36. * cam.zoom.clamp(0.55, 2.);
        let v = y / scale * 36. * cam.zoom.clamp(0.55, 2.);
        if self.nav.grid && (u.x * v.y - v.x * u.y).abs() > 15. {
            for (a, b) in [(u, v), (v, u)] {
                let line = a.normalized() * r.size().length() * 2.;
                for i in -120..=120 {
                    let p = c + b * i as f32;
                    painter.line_segment(
                        [p - line, p + line],
                        Stroke::new(
                            1.,
                            if i % 5 == 0 {
                                ui.colors().major
                            } else {
                                ui.colors().grid
                            },
                        ),
                    );
                }
            }
        }
        let groups = [(x, y), (x, z), (y, z)];
        let tags = [
            c + (x + y) * 0.70,
            c - x * 0.62 + z * 0.65,
            c + y * 0.62 + z * 0.65,
        ];
        let planes = groups.map(|(a, b)| [c - a - b, c + a - b, c + a + b, c - a + b]);
        let visible = |i: usize| !self.sk_ui.hide_plane[i] && !self.sk_ui.hide_axes;
        let hover = res.hover_pos().and_then(|p| {
            (0..3)
                .filter(|&i| {
                    visible(i)
                        && ((tags[i] - p).length() < 20. || workspace::in_quad(p, &planes[i]))
                })
                .min_by(|&i, &j| p.distance(tags[i]).total_cmp(&p.distance(tags[j])))
        });
        if let Some(i) = hover {
            self.plane = i;
            res.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        let pick = hover.filter(|_| res.clicked());
        if !self.sk_ui.hide_axes {
            for (a, col) in [(x, X), (-y, Y), (z, Z)] {
                let line = a.normalized() * r.size().length() * 2.;
                painter.line_segment(
                    [c - line, c + line],
                    Stroke::new(1., col.gamma_multiply(0.7)),
                );
            }
        }
        for i in 0..3 {
            if !visible(i) {
                continue;
            }
            let on = i == self.plane;
            let col = if on {
                ui.colors().accent
            } else {
                Color32::from_rgb(228, 137, 19)
            };
            let fill = if on {
                Color32::from_rgba_premultiplied(19, 52, 84, 86)
            } else {
                Color32::from_rgba_premultiplied(67, 50, 16, 68)
            };
            painter.add(Shape::convex_polygon(
                planes[i].to_vec(),
                fill,
                Stroke::new(if on { 2. } else { 1.25 }, col),
            ));
        }
        if !self.sk_ui.hide_axes {
            for (a, col, t) in [(x, X, "X"), (-y, Y, "Y"), (z, Z, "Z")] {
                let tip = c + a * 1.72;
                painter.line_segment([c, tip], Stroke::new(1.45, col));
                painter.arrow(
                    tip - a.normalized() * 40.,
                    a.normalized() * 40.,
                    Stroke::new(2.5, col),
                );
                painter.text(
                    tip + a.normalized() * 14.,
                    Align2::CENTER_CENTER,
                    t,
                    font(ui, 17., true),
                    col,
                );
            }
            painter.circle(c, 7., ui.colors().panel, Stroke::new(2., ui.colors().ink));
            painter.circle_filled(c, 3., ui.colors().ink);
        }
        for i in 0..3 {
            if visible(i) {
                painter.text(
                    tags[i],
                    Align2::CENTER_CENTER,
                    PLANES[i],
                    font(ui, if scale > 140. { 24. } else { 17. }, true),
                    if i == self.plane {
                        ui.colors().accent
                    } else {
                        ui.colors().warning
                    },
                );
            }
        }
        self.plane_shortcuts(ui, r, pick);
    }

    fn plane_shortcuts(&mut self, ui: &mut Ui, r: Rect, mut pick: Option<usize>) {
        self.camera_controls(ui, r);
        self.navigation_bar(ui, r);
        if r.width() < 235. {
            return;
        }
        let bar = Rect::from_center_size(
            r.center_bottom() - vec2(0., 46.),
            vec2(r.width().min(309.), 45.),
        );
        let msg =
            Rect::from_center_size(bar.center() - vec2(0., 63.), vec2(r.width().min(364.), 45.));
        if r.width() > 375. && r.height() > 300. {
            outline(ui, msg, 7., ui.colors().panel, ui.colors().line);
            glyph(
                ui,
                "MousePointer2",
                msg.left_center() + vec2(25., 0.),
                16.,
                true,
            );
            ui.interact(msg, ui.id().with("plane-hint"), Sense::click());
            center(
                ui,
                msg.center(),
                "Выберите плоскость или плоскую грань",
                13.,
                false,
                ui.colors().ink,
            );
            let esc = centered(msg.right_center() - vec2(28., 0.), 24.);
            outline(ui, esc, 4., ui.colors().wash, ui.colors().line);
            center(ui, esc.center(), "Esc", 11., false, ui.colors().muted);
            if hit(ui, esc, "cancel-plane", true).clicked() {
                self.cancel_model_tool();
                self.message.clear();
                return;
            }
        }
        outline(ui, bar, 8., ui.colors().panel, ui.colors().line);
        for (i, t) in NORMAL.into_iter().enumerate() {
            let w = (bar.width() - 10.) / 3.;
            let tile = box_at(bar.left() + 5. + w * i as f32, bar.top() + 5., w, 35.);
            let res = hit(ui, tile, ("choose-plane", i), true);
            if self.plane == i || res.hovered() {
                ui.painter().rect_filled(tile, 6., ui.colors().active);
            }
            center(
                ui,
                tile.center(),
                &format!("{}  {t}", PLANES[i]),
                if w < 90. { 11. } else { 13. },
                false,
                if i == self.plane { ui.colors().accent } else { ui.colors().ink },
            );
            if res.clicked() {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.select_plane(i);
        }
    }
}
