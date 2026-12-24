//! Selection of visible solid and sketch geometry in sketch coordinates.
use super::*;
mod geometry;
mod linked;
use geometry::Curve;
use std::collections::BTreeSet;

pub(super) const LINK_LABEL: &str = "Связь с исходной геометрией";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Pick {
    Face(usize, u32),
    Edge(usize),
    Sketch(usize, usize),
}

// Keep the solved contours from the overlay. Replaying a source sketch on
// each click is expensive, and projected crossings need not be real joints.
#[derive(Default)]
pub(super) struct Sketch {
    pub scene: Scene,
    pub wires: std::collections::BTreeMap<String, Vec<[f64; 3]>>,
}

impl Sketch {
    pub fn polygon(points: &[Pt]) -> Self {
        let mut sketch = Self::default();
        for (i, &p) in points.iter().enumerate() {
            sketch.scene.lines.push(Trace {
                id: i.to_string(),
                path: vec![p, points[(i + 1) % points.len()]],
                infinite: false,
                axis: false,
                projected: false,
                ink: None,
                guide: false,
            });
        }
        sketch
    }
}

// Local sketch origin and both basis vectors projected into the target.
struct PlaneMap {
    model_id: u64,
    origin: Pt,
    u: Pt,
    v: Pt,
}
impl PlaneMap {
    fn new(profile: &Profile, target: &extrusion::Frame) -> Self {
        let [u, v, _, o] = preview3d::canvas_frame(
            profile.sketch_frame(),
            profile.book.as_ref().and_then(|b| b.frame),
            profile.offset,
        );
        let [a, b, n, _] = *target;
        let vector = |q| preview3d::plane_point(&[a, b, n, [0.; 3]], q);
        Self {
            model_id: profile.model_id,
            origin: preview3d::plane_point(target, o),
            u: vector(u),
            v: vector(v),
        }
    }
    fn project(&self, [x, y]: Pt) -> Pt {
        std::array::from_fn(|i| self.origin[i] + self.u[i] * x + self.v[i] * y)
    }
    fn local(&self, p: Pt) -> Option<Pt> {
        let [x, y] = [p[0] - self.origin[0], p[1] - self.origin[1]];
        let det = self.u[0] * self.v[1] - self.u[1] * self.v[0];
        (det.abs() > 1e-10).then(|| {
            [
                (x * self.v[1] - y * self.v[0]) / det,
                (y * self.u[0] - x * self.u[1]) / det,
            ]
        })
    }
}

struct Edge {
    source: usize,
    source_id: u64,
    index: usize,
    count: usize,
    faces: Vec<u32>,
}

#[derive(Default)]
pub(super) struct Picker {
    visible: Vec<usize>,
    edges: Vec<Edge>,
    sketches: Rc<Vec<Sketch>>,
    shown: Vec<bool>,
    planes: Vec<PlaneMap>,
    // Paths after the solid edges in Studio2::projections.
    sketch_edges: Vec<Pick>,
    last: Option<(Pick, Pos2)>,
    selected: BTreeSet<Pick>,
    touched: bool,
    link_bodies: bool,
    pub hover: Option<Pick>,
}

pub(super) fn primitive(path: &[Pt], guide: bool) -> Option<Op> {
    geometry::primitive(path, guide)
}

pub(super) fn face_paths(face: &Support) -> Vec<Vec<Pt>> {
    geometry::curves(face.edges.iter().cloned().map(|path| Curve {
        path,
        faces: vec![face.id],
    }))
    .into_iter()
    .map(|c| c.path)
    .collect()
}

fn curves(part: &Part, frame: &extrusion::Frame, previous_count: Option<usize>) -> Vec<Curve> {
    let mesh = &part.mesh;
    if mesh.display_only_edges {
        return Vec::new();
    }
    geometry::body_curves(
        mesh.edges
            .iter()
            .enumerate()
            .filter(|(i, _)| mesh.seams.get(*i) != Some(&true))
            .map(|(i, line)| Curve {
                path: line
                    .iter()
                    .map(|q| preview3d::plane_point(frame, [q.x, q.y, q.z]))
                    .collect(),
                faces: mesh.edge_faces.get(i).cloned().unwrap_or_default(),
            }),
        Some(&part.spec),
        previous_count,
    )
}

pub(super) fn linked_paths(
    doc: &Document,
    source: usize,
    frame: &extrusion::Frame,
    previous_count: Option<usize>,
) -> Result<Vec<Vec<Pt>>> {
    let part = doc.parts.get(source).ok_or("Не найден источник проекции")?;
    Ok(curves(part, frame, previous_count)
        .into_iter()
        .map(|c| c.path)
        .collect())
}

impl Picker {
    pub fn faces(&self) -> BTreeSet<(usize, u32)> {
        self.selected
            .iter()
            .chain(self.hover.iter())
            .filter_map(|&pick| match pick {
                Pick::Face(i, f) => Some((i, f)),
                _ => None,
            })
            .collect()
    }
    fn contains(&self, pick: Pick, index: usize) -> bool {
        match pick {
            Pick::Edge(i) => i == index,
            Pick::Sketch(..) => {
                index >= self.edges.len() && self.sketch_edges[index - self.edges.len()] == pick
            }
            Pick::Face(i, f) => self
                .edges
                .get(index)
                .is_some_and(|e| e.source == i && e.faces.contains(&f)),
        }
    }
    fn chosen(&self, i: usize) -> bool {
        self.selected.iter().any(|&p| self.contains(p, i))
    }
    fn reset(&mut self) {
        self.selected.clear();
        self.last = None;
        self.touched = true;
    }
    pub fn pick(&mut self, additive: bool, double: bool, mouse: Pos2, at: Pt) {
        let repeat = double
            && self
                .last
                .take()
                .is_some_and(|(p, pos)| Some(p) == self.hover && mouse.distance(pos) <= 6.);
        if !additive {
            self.reset();
        }
        self.last = self.hover.map(|p| (p, mouse));
        if let Some(p) = self.hover {
            self.touched = true;
            if repeat && let Pick::Sketch(owner, line) = p {
                let scene = &self.sketches[owner].scene;
                let seed = &scene.lines[line];
                let q = self.planes[owner].local(at).unwrap_or(seed.path[0]);
                let ring = scene
                    .contour(&seed.id, q)
                    .into_iter()
                    .collect::<BTreeSet<_>>();
                self.selected.extend(self.sketch_edges.iter().copied().filter(|pick| {
                    matches!(*pick, Pick::Sketch(s,i) if s == owner && ring.contains(&scene.lines[i].id))
                }));
                return;
            }
            if !self.selected.insert(p) {
                self.selected.remove(&p);
            }
        }
    }
    pub fn hover_sketch(&mut self, paths: &[Vec<Pt>], mouse: Option<Pt>, tol: f64) {
        self.hover = mouse.and_then(|p| {
            self.sketch_edges
                .iter()
                .copied()
                .zip(&paths[self.edges.len()..])
                .map(|(pick, path)| (pick, nearest(path, p)))
                .filter(|&(_, d)| d <= tol)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(pick, _)| pick)
        });
    }
    // A hit on the foreground face wins over edges belonging to a body
    // behind it. Around a silhouette use neighbouring pixels as well.
    pub fn update(
        &mut self,
        paths: &[Vec<Pt>],
        p: Pt,
        tol: f64,
        face: Option<(usize, u32)>,
        nearby: &BTreeSet<(usize, u32)>,
    ) {
        let near = paths
            .iter()
            .take(self.edges.len())
            .enumerate()
            .filter(|(i, _)| {
                let e = &self.edges[*i];
                e.faces.iter().any(|&f| nearby.contains(&(e.source, f)))
            })
            .map(|(i, line)| (i, nearest(line, p)))
            .filter(|&(_, d)| d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        self.hover = near.map(|(i, _)| Pick::Edge(i)).or_else(|| {
            let (i, f) = face?;
            let pick = Pick::Face(i, f);
            (0..self.edges.len())
                .any(|j| self.contains(pick, j))
                .then_some(pick)
        });
    }
    pub fn stroke(&self, i: usize) -> Option<Stroke> {
        if self.chosen(i) {
            Some(Stroke::new(3., Color32::from_rgb(0, 116, 238)))
        } else if self.hover.is_some_and(|p| self.contains(p, i)) {
            Some(Stroke::new(2.6, Color32::from_rgb(0, 163, 221)))
        } else {
            None
        }
    }
}

impl Studio2 {
    pub(super) fn prepare_projection(
        &mut self,
        doc: &Document,
        frame: &extrusion::Frame,
        visible: &[usize],
        sketches: &Rc<Vec<Sketch>>,
        shown: &[bool],
        link_bodies: bool,
    ) {
        if self.tool != "@project"
            || self.projection_picker.as_ref().is_some_and(|p| {
                p.visible == visible && p.shown == shown && Rc::ptr_eq(&p.sketches, sketches)
            })
        {
            return;
        }
        let previous = self.projection_picker.take();
        self.reset_projection_preview();
        let mut picker = Picker {
            link_bodies,
            visible: visible.to_vec(),
            sketches: Rc::clone(sketches),
            shown: shown.to_vec(),
            planes: doc
                .sketches
                .iter()
                .map(|s| PlaneMap::new(s, frame))
                .collect(),
            ..Default::default()
        };
        for &source in visible {
            let part = &doc.parts[source];
            let curves = curves(part, frame, None);
            let count = curves.len();
            for (index, c) in curves.into_iter().enumerate() {
                picker.edges.push(Edge {
                    source,
                    source_id: part.spec.model_id,
                    index,
                    count,
                    faces: c.faces,
                });
                self.projections.push(c.path);
            }
        }
        for (owner, source) in sketches.iter().enumerate() {
            if shown.get(owner) != Some(&true) {
                continue;
            }
            for (line, trace) in source.scene.lines.iter().enumerate() {
                let mut path = if let Some(wire) = source.wires.get(&trace.id) {
                    wire.iter()
                        .map(|&q| preview3d::plane_point(frame, q))
                        .collect()
                } else {
                    trace
                        .path
                        .iter()
                        .map(|&q| picker.planes[owner].project(q))
                        .collect()
                };
                if linked::reduce_edge(&mut path) {
                    picker.sketch_edges.push(Pick::Sketch(owner, line));
                    self.projections.push(path);
                }
            }
        }
        if let Some(old) = previous {
            picker.touched = old.touched;
            picker.selected = old
                .selected
                .into_iter()
                .filter(|pick| match pick {
                    Pick::Sketch(i, _) => {
                        Rc::ptr_eq(&old.sketches, sketches) && shown.get(*i) == Some(&true)
                    }
                    Pick::Edge(_) => old.visible == visible,
                    Pick::Face(i, _) => visible.contains(i),
                })
                .collect();
        }
        if self.projections.is_empty() {
            self.report = "Нет видимых рёбер для проекции".into();
        }
        self.projection_picker = Some(picker);
    }

    pub(super) fn projection_panel(&mut self, ui: &mut Ui, b: &mut Book) {
        ui.label("Клик — грань или ребро. Двойной клик по ребру эскиза — замкнутый контур. Ctrl добавляет или снимает выделение.");
        let Some(picker) = &mut self.projection_picker else {
            return;
        };
        let count = picker.selected.len();
        let faces = picker
            .selected
            .iter()
            .filter(|p| matches!(p, Pick::Face(..)))
            .count();
        ui.horizontal(|ui| {
            ui.label(format!("Граней {faces}   Рёбер {}", count - faces));
            if ui.add_enabled(count > 0, Button::new("Сбросить")).clicked() {
                picker.reset();
            }
        });
        let can_link =
            !picker.sketch_edges.is_empty() || picker.link_bodies && !picker.edges.is_empty();
        ui.add_enabled(can_link, Checkbox::new(&mut self.associative, LINK_LABEL))
            .on_hover_text("Обновлять проекцию после правки исходного эскиза или тела. Снимите флажок для независимой копии.");
        if !picker.link_bodies && !picker.edges.is_empty() {
            ui.small("На грани тела связь доступна только с другими эскизами.");
        }
        workbench::line_types(ui, self, b, 34.);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(count > 0, Button::new("ОК")).clicked() {
                self.confirm_projection(b);
            } else if ui.button("Отмена").clicked() {
                self.choose("@select");
            }
        });
        if !self.projections.is_empty() && ui.button("Проецировать все").clicked() {
            self.commit_picks(b, true);
        }
    }

    pub(super) fn commit_picks(&mut self, b: &mut Book, all: bool) {
        let Some(picker) = &self.projection_picker else {
            return;
        };
        let all = all || !picker.touched;
        let mut ops = vec![];
        let mut links = vec![];
        for (i, e) in picker.edges.iter().enumerate() {
            if !all && !picker.chosen(i) {
                continue;
            }
            let op = Self::project_op(&self.projections[i], self.guide);
            if self.associative
                && picker.link_bodies
                && b.links.iter().any(|l| {
                    l.sketch_curve.is_none()
                        && l.source == e.source
                        && l.level.is_none()
                        && (l.source_id == 0 || l.source_id == e.source_id)
                        && ((l.model_edge && !l.frozen && l.count == e.count && l.edge == e.index)
                            || b.ops.get(l.op) == Some(&op))
                })
            {
                continue;
            }
            if self.associative && picker.link_bodies {
                links.push(Link {
                    sketch_curve: None,
                    source_id: e.source_id,
                    source: e.source,
                    edge: e.index,
                    count: e.count,
                    op: b.ops.len() + ops.len(),
                    model_edge: true,
                    level: None,
                    frozen: false,
                });
            }
            ops.push(op);
        }
        for (i, pick) in picker.sketch_edges.iter().enumerate() {
            if all || picker.selected.contains(pick) {
                let path = &self.projections[picker.edges.len() + i];
                let op = if self.associative {
                    linked::operation(path, self.guide)
                } else {
                    Self::project_op(path, self.guide)
                };
                if self.associative
                    && let Pick::Sketch(owner, line) = *pick
                {
                    let id = picker.planes[owner].model_id;
                    if id == 0 {
                        self.report = "Сначала сохраните исходный эскиз или отключите связь".into();
                        return;
                    }
                    let lines = &picker.sketches[owner].scene.lines;
                    let curve = &lines[line].id;
                    if b.links.iter().any(|l| {
                        l.source_id == id
                            && l.sketch_curve.as_ref() == Some(curve)
                            && (!l.frozen || b.ops.get(l.op) == Some(&op))
                    }) {
                        continue;
                    }
                    links.push(Link {
                        sketch_curve: Some(curve.clone()),
                        source_id: id,
                        source: owner,
                        edge: line,
                        count: lines.len(),
                        op: b.ops.len() + ops.len(),
                        model_edge: false,
                        level: None,
                        frozen: false,
                    });
                }
                ops.push(op);
            }
        }
        if ops.is_empty() {
            self.report = if !all && picker.selected.is_empty() {
                "Выберите грань или ребро"
            } else {
                "Выбранные рёбра уже спроецированы"
            }
            .into();
            return;
        }
        if let Err(e) = self.run(b, ops) {
            self.report = e.to_string();
            return;
        }
        if !links.is_empty() {
            b.links.extend(links);
            self.mark_projections(b);
            self.cache = Some(b.clone());
        }
        self.choose("@select");
    }
}

impl Document {
    pub(in crate::editor) fn repair_projection(&mut self,id:u64,step:u64,index:usize,part:&Part,edge:usize)->Result<()> {
        let update=|b:&mut Book,plane:extrusion::Frame,offset:f64|->Result<()>{
            let frame=preview3d::canvas_frame(plane,b.frame,offset);
            let link=b.links.get_mut(index).ok_or("Проекция удалена")?;
            if !link.model_edge || link.frozen || self.parts.get(link.source).is_none_or(|p|p.spec.model_id!=part.spec.model_id){
                return Err("Источник проекции изменился".into())
            }
            let op=b.ops.get_mut(link.op).ok_or("Элемент эскиза удалён")?;
            let paths=linked_paths(self,link.source,&frame,None)?;
            let projected:Vec<_>=part.mesh.edges.get(edge).ok_or("Ребро не найдено")?.iter()
                .map(|q|preview3d::plane_point(&frame,[q.x,q.y,q.z])).collect();
            let wanted=primitive(&projected,op.1["construction"]==true).ok_or("Ребро не проецируется на эскиз")?;
            if wanted.0!=op.0{return Err("Выберите ребро того же типа, чтобы сохранить размеры эскиза".into())}
            let (j,replacement)=references::match_edge(&wanted,&paths,paths.len())?;
            link.edge=j;
            link.count=paths.len();
            link.source_id=part.spec.model_id;
            *op=replacement;
            Ok(())
        };
        if let Some(i)=self.sketches.iter().position(|p|p.model_id==id) {
            let mut s=self.sketches[i].clone();
            let plane=s.component.pose.compose(assembly::Pose::from_frame(s.sketch_frame())).frame();
            update(s.book.as_mut().ok_or("Нет эскиза")?,plane,s.offset)?;
            self.sketches[i]=s;
        }else{
            let i=self.row_id(id).ok_or("Тело эскиза удалено")?;
            let mut s=self.parts[i].spec.clone();
            if step==0 {
                let plane=s.component.pose.compose(assembly::Pose::from_frame(s.sketch_frame())).frame();
                update(s.book.as_mut().ok_or("Нет эскиза")?,plane,s.offset)?;
            }else{
                let f=s.features.iter_mut().find(|f| f.id==step).ok_or("Шаг удалён")?;
                update(f.book.as_mut().ok_or("Нет эскиза операции")?,f.frame,0.)?;
            }
            self.parts[i]=Rc::new(self.parts[i].with_local_geometry(s)?);
        }
        Ok(())
    }
}
