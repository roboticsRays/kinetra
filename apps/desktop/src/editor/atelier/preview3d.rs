use super::*;

#[derive(PartialEq)]
struct BackdropView {
    frame: extrusion::Frame,
    size: Vec2,
    zoom: f32,
    pan: Vec2,
    pixels_per_point: f32,
    visible: Vec<usize>,
    picking: bool,
    extras: bool,
}

// Bodies are immutable during a draft. Keep the raster with the draft so it
// cannot survive an edit, undo, or a switch to another document.
pub(in crate::editor) struct Backdrop {
    view: BackdropView,
    pub(super) image: TextureHandle,
    hits: Vec<(u32, u32)>,
    highlighted: std::collections::BTreeSet<(usize, u32)>,
    mask: Option<TextureHandle>,
}

impl Draft {
    pub(in crate::editor) fn support_label(&self) -> &'static str {
        if self.support_name.is_some() {
            "Опора"
        } else if self.on_face.is_some() || self.spec.mount.is_some() {
            "Грань"
        } else {
            PLANES[self.spec.plane]
        }
    }

    pub(in crate::editor) fn axis_labels(&self) -> (&'static str, &'static str) {
        if self.on_face.is_some() || self.spec.mount.is_some() {
            ("U", "V")
        } else {
            [("X", "Y"), ("X", "Z"), ("Y", "Z")][self.spec.plane]
        }
    }

    // Saving a face sketch and drawing its surroundings must use the same pose.
    pub(super) fn world_frame(&self, doc: &Document) -> extrusion::Frame {
        let frame = self
            .on_face
            .as_ref()
            .map_or_else(|| self.spec.sketch_frame(), |fd| fd.support.frame);
        if let Some(i) = self.index {
            doc.parts[i]
                .spec
                .component
                .pose
                .compose(assembly::Pose::from_frame(frame))
                .frame()
        } else {
            frame
        }
    }

    fn canvas_frame(&self, doc: &Document) -> extrusion::Frame {
        canvas_frame(
            self.world_frame(doc),
            self.spec.book.as_ref().and_then(|b| b.frame),
            self.spec.offset,
        )
    }
}

pub(super) fn canvas_frame(
    frame: extrusion::Frame,
    basis: Option<[Pt; 3]>,
    offset: f64,
) -> extrusion::Frame {
    let pose = assembly::Pose::from_frame(frame);
    let [o, u, v] = basis.unwrap_or(BASIS);
    let axis = |p: Pt| pose.dir([p[0] - o[0], p[1] - o[1], 0.]);
    let (u, v) = (axis(u), axis(v));
    // A mirrored instance reverses the viewing direction as well.
    let n = std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        u[j] * v[k] - u[k] * v[j]
    });
    [u, v, n, pose.point([o[0], o[1], offset])]
}

pub(super) fn plane_point([u, v, _, o]: &extrusion::Frame, q: [f64; 3]) -> Pt {
    [u, v].map(|a| (0..3).map(|k| a[k] * (q[k] - o[k])).sum())
}

impl BackdropView {
    fn fit(&mut self, parts: &[(&Mesh, bool)], paths: impl Iterator<Item = [f32; 3]>) {
        let mut bounds = Rect::NOTHING;
        let vertices = parts
            .iter()
            .flat_map(|(m, _)| &m.positions)
            .map(|q| [q.x, q.y, q.z]);
        for q in vertices.chain(paths.map(|q| q.map(f64::from))) {
            let [x, y] = plane_point(&self.frame, q);
            bounds.extend_with(pos2(x as f32, -y as f32));
        }
        if bounds.is_finite() {
            let scale = (self.size - vec2(150., 140.)).max(vec2(40., 40.))
                / bounds.size().max(vec2(1., 1.));
            self.zoom = scale.x.min(scale.y).clamp(0.001, 100.);
            self.pan = -bounds.center().to_vec2() * self.zoom;
        }
    }

    fn render(self, ctx: &Context, parts: &[(&Mesh, bool)]) -> Backdrop {
        let scale = self
            .pixels_per_point
            .clamp(1., 2.)
            .min(2560. / self.size.max_elem());
        let size = [self.size.x, self.size.y].map(|s| (s * scale).ceil().max(3.) as usize);
        let origin = (self.size * 0.5 + self.pan) * scale;
        let (image, hits) =
            crate::view::sketch_model(parts, size, self.frame, origin.into(), self.zoom * scale);
        Backdrop {
            hits: if self.picking { hits } else { Vec::new() },
            highlighted: Default::default(),
            mask: None,
            view: self,
            image: ctx.load_texture("sketch-model", image, TextureOptions::LINEAR),
        }
    }
}

impl Backdrop {
    fn preview_projection(&mut self, paint: &Painter, r: Rect, a: &mut Studio2) {
        let Some(picker) = &mut a.projection_picker else { return };
        let [w, h] = self.image.size();
        let visible = &self.view.visible;
        let face = |(i, f): (u32, u32)| visible.get(i as usize).map(|&s| (s, f));
        if picker.hover.is_none()
            && let Some(mouse) = paint.ctx().pointer_hover_pos().filter(|p| r.contains(*p)) {
            let factor = vec2(w as f32, h as f32) / r.size();
            let pixel = (mouse - r.min) * factor;
            let x = (pixel.x as usize).min(w - 1);
            let y = (pixel.y as usize).min(h - 1);
            let radius = (factor.max_elem() * 7.).ceil() as usize;
            let mut nearby = std::collections::BTreeSet::new();
            for j in y.saturating_sub(radius)..=(y + radius).min(h - 1) {
                for i in x.saturating_sub(radius)..=(x + radius).min(w - 1) {
                    if let Some(f) = face(self.hits[j * w + i]) {
                        nearby.insert(f);
                    }
                }
            }
            let p = (mouse - r.center() - self.view.pan) / self.view.zoom;
            picker.update(&a.projections, [p.x as f64, -p.y as f64],
                6. / self.view.zoom as f64, face(self.hits[y*w+x]), &nearby);
        }
        let faces = picker.faces();
        if faces != self.highlighted {
            self.mask = (!faces.is_empty()).then(|| {
                let mut image = ColorImage::new([w,h], Color32::TRANSPARENT);
                for (pixel,&hit) in image.pixels.iter_mut().zip(&self.hits) {
                    if face(hit).is_some_and(|id| faces.contains(&id)) {
                        *pixel = Color32::from_rgba_unmultiplied(0,142,255,72);
                    }
                }
                paint.ctx().load_texture("project-face",image,TextureOptions::LINEAR)
            });
            self.highlighted = faces;
        }
        if let Some(mask) = &self.mask {
            paint.image(mask.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.,1.)), WHITE);
        }
    }
}

impl Editor {
    pub(in crate::editor) fn draft_canvas(
        &mut self,
        ui: &mut Ui,
        pan: bool,
        hide: bool,
        hide_axes: bool,
    ) {
        let visible = (0..self.doc.parts.len())
            .filter(|&i| self.in_scene(i))
            .collect::<Vec<_>>();
        let doc = &self.doc;
        let extras = !self.solo && !doc.no_extra_geometry() && doc.views.modules.ready(ui.ctx());
        let Some(d) = &mut self.draft else { return };
        d.sketch_surface(ui, pan, hide, hide_axes, |d, p, r, initial| {
            let frame = d.canvas_frame(doc);
            let picking = d.studio.as_ref().is_some_and(|a| a.tool == "@project");
            let local = |q| plane_point(&frame, q);
            let overlay = &mut self.sketch_overlay;
            let mut shown = vec![];
            if !doc.sketches.is_empty()
                && (overlay.profiles == doc.sketches || overlay.rebuild(&doc.sketches).is_ok())
            {
                for (i, s) in doc.sketches.iter().enumerate() {
                    shown.push(d.saved != Some(i) && d.sketch_visibility.get(&s.model_id)
                        .copied().unwrap_or_else(|| overlay.visible(doc, s.model_id)));
                }
            }
            let paths = overlay
                .paths
                .iter()
                .filter(|l| shown.get(l.owner) == Some(&true));
            if picking && let Some(a) = &mut d.studio {
                a.prepare_projection(doc, &frame, &visible, &overlay.sources, &shown,
                    d.on_face.is_none() && d.index.is_none());
            }
            let mut view = BackdropView {
                frame,
                size: r.size(),
                zoom: d.zoom,
                pan: d.pan,
                visible,
                picking,
                extras,
                pixels_per_point: p.ctx().pixels_per_point(),
            };
            let fit = initial && d.studio.as_ref().is_some_and(|s| s.scene.lines.is_empty());
            let has_model = !view.visible.is_empty() || extras;
            if fit || (has_model && d.backdrop.as_ref().is_none_or(|b| b.view != view)) {
                let mut parts = view
                    .visible
                    .iter()
                    .map(|&i| (&doc.parts[i].mesh, false))
                    .collect::<Vec<_>>();
                let devices;
                if extras {
                    devices = doc.views.modules.meshes(None);
                    parts.extend(devices.iter().map(|(mesh, _, _)| (mesh, false)));
                    parts.extend(
                        doc.visible_stls()
                            .flat_map(|s| s.display())
                            .map(|m| (m, false)),
                    );
                }
                if fit {
                    view.fit(&parts, paths.clone().flat_map(|l| l.points.iter().copied()));
                    d.zoom = view.zoom;
                    d.pan = view.pan;
                }
                if has_model {
                    d.backdrop = Some(view.render(p.ctx(), &parts));
                }
            }
            if picking && let Some(a) = &mut d.studio
                && let Some(picker) = &mut a.projection_picker {
                    let mouse = p.ctx().pointer_hover_pos().filter(|q| r.contains(*q)).map(|q| {
                        let point = (q - r.center() - d.pan) / d.zoom;
                        [point.x as f64, -point.y as f64]
                    });
                    picker.hover_sketch(&a.projections, mouse, 6. / d.zoom as f64);
            }
            if has_model && let Some(b) = &mut d.backdrop {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                p.image(b.image.id(), r, uv, WHITE.gamma_multiply(0.72));
                if picking && let Some(a) = &mut d.studio {
                    b.preview_projection(p, r, a);
                }
            }
            // Reference strokes are selectable only while projecting.
            let ink = Color32::from_rgb(112, 132, 145);
            for path in paths {
                let pts = path
                    .points
                    .iter()
                    .map(|q| d.screen(r.center(), local(q.map(f64::from))))
                    .collect::<Vec<_>>();
                if pts.len() == 1 {
                    p.circle_filled(pts[0], 1.7, ink);
                } else if pts.len() > 1 {
                    if path.guide || path.axis {
                        display::auxiliary(p, &pts, path.axis, false, ink);
                    } else {
                        p.add(Shape::line(pts, Stroke::new(1.3, ink)));
                    }
                }
            }
        });
        d.sync_studio();
    }
}

struct Path3 {
    owner: usize,
    curve: String,
    points: Vec<[f32; 3]>,
    guide: bool,
    axis: bool,
    color: Color32,
}
#[derive(Default)]
pub(in crate::editor) struct SketchOverlay {
    overrides: std::collections::BTreeMap<u64, bool>,
    profiles: Vec<Profile>,
    paths: Vec<Path3>,
    sources: Rc<Vec<projection::Sketch>>,
}
impl SketchOverlay {
    pub(in crate::editor) fn visible(&self, doc: &Document, id: u64) -> bool {
        doc.views.tree.shown.get(&format!("sketch-{id}")).or_else(||self.overrides.get(&id)).copied().unwrap_or_else(|| {
            !doc.parts.iter().any(|part| {
                let p = &part.spec;
                (p.pull.is_some() && p.shared == Some(id))
                    || p.features
                        .iter()
                        .take(p.active_counts().map_or(0, |v| v.0))
                        .any(|f| f.pull.as_ref().and_then(|v| v.source) == Some(id))
            })
        })
    }
    pub(in crate::editor) fn show(&mut self, id: u64, visible: bool) {
        self.overrides.insert(id, visible);
    }
    fn rebuild(&mut self, profiles: &[Profile]) -> Result<()> {
        let mut paths = Vec::new();
        let mut sources = Vec::with_capacity(profiles.len());
        for (owner, profile) in profiles.iter().enumerate() {
            let exact = |x: f64, y: f64, z: f64| {
                let w = profile.offset + z;
                let [x, y] = profile.book.as_ref().map_or([x, y], |b| b.placed([x, y]));
                assembly::Pose::from_frame(profile.sketch_frame())
                    .point([x, y, w])
            };
            let world = |x,y,z| exact(x,y,z).map(|q| q as f32);
            let mut draft = Draft::new(profile.clone(), None);
            draft.studio_start();
            let Some(a) = draft.studio else {
                sources.push(projection::Sketch::polygon(&profile.points));
                let mut points: Vec<_> = profile
                    .points
                    .iter()
                    .map(|q| world(q[0], q[1], 0.))
                    .collect();
                if let Some(first) = points.first().copied() {
                    points.push(first)
                }
                paths.push(Path3 {
                    owner,
                    curve: String::new(),
                    points,
                    guide: false,
                    axis: false,
                    color: BLUE,
                });
                continue;
            };
            let s = a
                .session
                .as_ref()
                .ok_or("Не удалось загрузить эскиз для показа")?;
            let state = s.model.state();
            let sk = &state
                .sketch(s.active_sketch.ok_or("Нет эскиза")?)
                .ok_or("Нет данных")?
                .sketch;
            let color = a
                .scene
                .view
                .color
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(BLUE);
            for l in &a.scene.lines {
                let points = if let Some(w) = sk.wires.iter().find(|w| w.id == l.id) {
                    w.pts.iter().map(|q| world(q.x, q.y, q.z)).collect()
                } else {
                    l.path.iter().map(|q| world(q[0], q[1], 0.)).collect()
                };
                paths.push(Path3 {
                    owner,
                    curve: l.id.clone(),
                    points,
                    guide: l.guide,
                    axis: l.axis,
                    color,
                });
            }
            if !a.scene.view.hide_points {
                for q in &sk.points {
                    if q.id != "origin" && !a.scene.hidden.contains(&q.id) {
                        paths.push(Path3 {
                            owner,
                            curve: String::new(),
                            points: vec![world(q.pos.x, q.pos.y, 0.)],
                            guide: false,
                            axis: false,
                            color,
                        });
                    }
                }
            }
            sources.push(projection::Sketch {
                wires: sk.wires.iter().map(|w| (w.id.clone(),
                    w.pts.iter().map(|q| exact(q.x,q.y,q.z)).collect())).collect(),
                scene: Scene {
                    lines: a.scene.lines,
                    profiles: a.scene.profiles,
                    ..Default::default()
                },
            });
        }
        self.paths = paths;
        self.sources = Rc::new(sources);
        self.profiles = profiles.to_vec();
        Ok(())
    }
}
impl Editor {
    pub(in crate::editor) fn paint_sketches(
        &mut self,
        p: &Painter,
        r: Rect,
    ) -> Option<crate::view::Projection> {
        let only = if self.solo && !self.has_neighbors() {
            self.doc.selected
        } else {
            None
        };
        match self
            .sketch_overlay
            .paint(&self.doc, self.camera, only, p, r)
        {
            Ok(proj) => proj,
            Err(e) => {
                self.message = e.to_string();
                None
            }
        }
    }
}
fn bounds<'a>(lines: impl Iterator<Item = &'a Path3>) -> Option<([f32; 3], [f32; 3])> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for q in lines.flat_map(|l| &l.points) {
        for i in 0..3 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    }
    lo[0].is_finite().then_some((lo, hi))
}
impl SketchOverlay {
    pub(in crate::editor) fn visible_bounds(&mut self, doc: &Document) -> Option<([f32; 3], [f32; 3])> {
        if self.profiles != doc.sketches {
            self.rebuild(&doc.sketches).ok()?;
        }
        let visible = doc.sketches.iter().map(|s| self.visible(doc, s.model_id)).collect::<Vec<_>>();
        bounds(self.paths.iter().filter(|l| visible[l.owner]))
    }
    pub(in crate::editor) fn pattern_curves<'a>(&'a self, doc: &'a Document)
        -> impl Iterator<Item=(u64, &'a str, &'a [[f32;3]], bool)> + 'a
    {
        self.paths.iter().filter_map(move |line| {
            let s = doc.sketches.get(line.owner)?;
            (line.points.len() > 1 && self.visible(doc, s.model_id))
                .then_some((s.model_id, line.curve.as_str(), line.points.as_slice(), s.book.is_none()))
        })
    }
    // Test the same paths the user sees, even when the scene has no solids.
    pub(in crate::editor) fn construction_paths<'a>(&'a self,doc:&'a Document)->impl Iterator<Item=(&'a [[f32;3]],bool)>+'a{
        self.paths.iter().filter(move |l|doc.sketches.get(l.owner).is_some_and(|s|self.visible(doc,s.model_id))).map(move |l|(l.points.as_slice(),doc.sketches[l.owner].book.is_none()))
    }
    pub(in crate::editor) fn hit_profile(&self,doc:&Document,proj:crate::view::Projection,paint:&Painter,r:Rect,pos:Pos2)->Option<usize>{
        let mut nearest=None;
        let mut best=8.;
        let mut crossings=vec![[false; 2];doc.sketches.len()];
        let screen=|pt|{
            let [x,y,_]=proj.point(pt);
            r.min+vec2(x,y)
        };
        let visible=||self.paths.iter().filter(|l|!l.guide&&!l.axis&&doc.sketches.get(l.owner).is_some_and(|s|self.visible(doc,s.model_id)));
        for l in visible(){
            for pair in l.points.windows(2){
                let a=screen(pair[0]);let b=screen(pair[1]);
                let v=b-a;
                let d=pos.distance(a+v*((pos-a).dot(v)/v.length_sq().max(1e-10)).clamp(0.,1.));
                if d<best{nearest=Some(l.owner);best=d;}
                if (a.y>pos.y)!=(b.y>pos.y) {
                    let right=a.x+(pos.y-a.y)*v.x/v.y>pos.x;
                    crossings[l.owner][usize::from(right)]^=true;
                }
            }
        }
        let selected=nearest.or_else(||crossings.iter().rposition(|v|*v==[true,true]))?;
        for l in visible().filter(|l|l.owner==selected&&l.points.len()>1){
            paint.add(Shape::line(l.points.iter().copied().map(screen).collect(),Stroke::new(2.4,paint.colors().accent)));
        }
        Some(selected)
    }
    pub(in crate::editor) fn paint(
        &mut self,
        doc: &Document,
        camera: Camera,
        only: Option<usize>,
        p: &Painter,
        r: Rect,
    ) -> Result<Option<crate::view::Projection>> {
        if doc.sketches.is_empty() {
            return Ok(None);
        }
        if self.profiles != doc.sketches
            && let Err(e) = self.rebuild(&doc.sketches)
        {
            return Err(e);
        }
        let visible = doc
            .sketches
            .iter()
            .map(|s| self.visible(doc, s.model_id))
            .collect::<Vec<_>>();
        let lines = self.paths.iter().filter(|l| visible[l.owner]);
        if !visible.contains(&true) {
            return Ok(None);
        }
        let projection = if doc.parts.is_empty() {
            let Some((lo, hi)) = bounds(lines.clone()) else { return Ok(None) };
            crate::view::Projection::new(camera, r.size().into(), lo, hi)
        } else {
            let Some(projection) = doc.body_projection(r, camera, only) else {
                return Ok(None);
            };
            projection
        };
        for l in lines {
            let pts: Vec<_> = l
                .points
                .iter()
                .map(|q| {
                    let [x, y, _] = projection.point(*q);
                    r.min + vec2(x, y)
                })
                .collect();
            if pts.len() == 1 {
                p.circle_filled(pts[0], 2.5, l.color);
            } else if pts.len() > 1 {
                if l.axis {
                    display::draw_axis(p, &pts, Color32::from_rgb(151, 65, 41));
                } else if l.guide {
                    p.extend(Shape::dashed_line(&pts, Stroke::new(1.3, p.colors().muted), 7., 4.));
                } else {
                    p.add(Shape::line(pts, Stroke::new(2., l.color)));
                }
            }
        }
        Ok(Some(projection))
    }
}

// Reuse the sketch renderer’s projection and curve IDs even when the sketch
// is hidden, the file has just opened, or the document is exported headlessly.
impl Profile {
    pub(in crate::editor) fn pattern_curves(&self) -> Result<Vec<(String, Vec<[f32;3]>)>> {
        let mut overlay = SketchOverlay::default();
        overlay.rebuild(std::slice::from_ref(self))?;
        Ok(overlay.paths.into_iter().filter(|l| l.points.len() > 1)
            .map(|l| (l.curve, l.points)).collect())
    }
}
