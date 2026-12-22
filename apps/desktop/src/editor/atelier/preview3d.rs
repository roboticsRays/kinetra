use super::*;

#[derive(PartialEq)]
struct BackdropView {
    frame: extrusion::Frame,
    size: Vec2,
    zoom: f32,
    pan: Vec2,
    pixels_per_point: f32,
    visible: Vec<usize>,
    extras: bool,
}

// Bodies are immutable during a draft. Keep the raster with the draft so it
// cannot survive an edit, undo, or a switch to another document.
pub(in crate::editor) struct Backdrop {
    view: BackdropView,
    pub(super) image: TextureHandle,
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
        let pose = assembly::Pose::from_frame(self.world_frame(doc));
        let [o, u, v] = self
            .spec
            .book
            .as_ref()
            .and_then(|b| b.frame)
            .unwrap_or(BASIS);
        let axis = |p: Pt| pose.dir([p[0] - o[0], p[1] - o[1], 0.]);
        let (u, v) = (axis(u), axis(v));
        // A mirrored instance reverses the viewing direction as well.
        let n = std::array::from_fn(|i| {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            u[j] * v[k] - u[k] * v[j]
        });
        [u, v, n, pose.point([o[0], o[1], self.spec.offset])]
    }
}

fn plane_point([u, v, _, o]: &extrusion::Frame, q: [f64; 3]) -> Pt {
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
        let image =
            crate::view::sketch_model(parts, size, self.frame, origin.into(), self.zoom * scale);
        Backdrop {
            view: self,
            image: ctx.load_texture("sketch-model", image, TextureOptions::LINEAR),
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
            let local = |q| plane_point(&frame, q);
            let overlay = &mut self.sketch_overlay;
            let mut shown = vec![];
            if !doc.sketches.is_empty()
                && (overlay.profiles == doc.sketches || overlay.rebuild(&doc.sketches).is_ok())
            {
                for (i, s) in doc.sketches.iter().enumerate() {
                    shown.push(d.saved != Some(i) && overlay.visible(doc, s.model_id));
                }
            }
            let paths = overlay
                .paths
                .iter()
                .filter(|l| shown.get(l.owner) == Some(&true));
            let mut view = BackdropView {
                frame,
                size: r.size(),
                zoom: d.zoom,
                pan: d.pan,
                visible,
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
            if has_model && let Some(b) = &d.backdrop {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                p.image(b.image.id(), r, uv, WHITE.gamma_multiply(0.72));
            }
            // These are reference strokes only. They never enter snapping, picking or the solver.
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
        for (owner, profile) in profiles.iter().enumerate() {
            let world = |x: f64, y: f64, z: f64| {
                let w = profile.offset + z;
                let [x, y] = profile.book.as_ref().map_or([x, y], |b| b.placed([x, y]));
                assembly::Pose::from_frame(profile.sketch_frame())
                    .point([x, y, w])
                    .map(|q| q as f32)
            };
            let mut draft = Draft::new(profile.clone(), None);
            draft.studio_start();
            let Some(a) = draft.studio else {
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
                            points: vec![world(q.pos.x, q.pos.y, 0.)],
                            guide: false,
                            axis: false,
                            color,
                        });
                    }
                }
            }
        }
        self.paths = paths;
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
            paint.add(Shape::line(l.points.iter().copied().map(screen).collect(),Stroke::new(2.4,BLUE)));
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
                    p.extend(Shape::dashed_line(&pts, Stroke::new(1.3, MUTED), 7., 4.));
                } else {
                    p.add(Shape::line(pts, Stroke::new(2., l.color)));
                }
            }
        }
        Ok(Some(projection))
    }
}
