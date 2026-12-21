use super::*;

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
