//! Extrusion is a model operation. A sketch supplies persistent region references,
//! while each feature owns its depth, start plane, direction and termination.
use super::*;
use assembly::Pose;
use std::collections::{BTreeMap, BTreeSet};
use solidcraft_engine::{geom::Seg2Geom, sketch};

type V3 = [f64; 3];
pub(super) type Frame = [V3; 4];
const XY: Frame = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]];
fn dot(a: V3, b: V3) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
fn minus(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn point(f: Frame, x: f64, y: f64, z: f64) -> V3 {
    std::array::from_fn(|i| f[3][i] + f[0][i] * x + f[1][i] * y + f[2][i] * z)
}
impl Profile {
    pub(super) fn sketch_frame(&self) -> Frame {
        self.mount.unwrap_or(match self.plane {
            1 => [XY[0], XY[2], [0., -1., 0.], XY[3]],
            2 => [XY[1], XY[2], XY[0], XY[3]],
            _ => XY,
        })
    }
}
#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
enum Direction {
    #[default]
    One,
    Two,
    Symmetric,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Body,
    Component,
    Join,
    Cut,
}
impl Mode {
    fn boolean(self) -> bool {
        matches!(self, Self::Join | Self::Cut)
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Limit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<face::PlaneAnchor>,
    body: u64,
    face: u32,
    // Plane in the coordinates of the sketch. Includes the original pick, so an
    // inserted component remains reproducible without the source document.
    level: f64,
    normal: V3,
}
impl Limit {
    fn read(body: u64, face: u32, mesh: &Mesh, frame: Frame) -> Result<Self> {
        let support = Support::pick(mesh, face).map_err(|_| "Выберите плоскую грань объекта")?;
        let n = support.frame[2];
        let normal = [dot(n, frame[0]), dot(n, frame[1]), dot(n, frame[2])];
        if normal[2].abs() < 1e-7 {
            return Err("Грань параллельна направлению выдавливания".into());
        }
        let level = dot(n, minus(support.frame[3], frame[3])) / normal[2];
        Ok(Self {
            anchor: None,
            body,
            face,
            level,
            normal,
        })
    }
    fn height(&self, q: Pt) -> f64 {
        self.level - (q[0] * self.normal[0] + q[1] * self.normal[1]) / self.normal[2]
    }
    fn refresh(&mut self, local: &Mesh, mesh: &Mesh, frame: Frame) -> Result<()> {
        let id = match &self.anchor {
            Some(key) => key
                .resolve(local)
                .map_err(|e| format!("Грань ограничения B{} · {e}", self.body))?,
            None => self.face,
        };
        let mut next = Self::read(self.body, id, mesh, frame)?;
        // Legacy files only stored an ordinal and a normal. Without an
        // original witness, never guess which parallel face was intended.
        if self.anchor.is_none() && dot(next.normal, self.normal) < 0.99999 {
            return Err("Целевая грань изменилась. Выберите её заново".into());
        }
        next.anchor = self.anchor.clone();
        *self = next;
        Ok(())
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Params {
    pub source: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) revolution: Option<revolution::Revolution>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_frame: Option<Frame>,
    // One edit command may own a local pocket on several independent bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cut_group: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joined: Vec<model3::Operand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    join_pose: Option<Pose>,
    direction: Direction,
    reverse: bool,
    pub(super) start: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(super) taper: f64,
    distance: [f64; 2],
    limits: [Option<Limit>; 2],
    beyond: [f64; 2],
}
fn is_zero(v: &f64) -> bool {
    *v == 0.
}
impl Default for Params {
    fn default() -> Self {
        Self {
            source: None,
            revolution: None,
            source_frame: None,
            cut_group: None,
            joined: Vec::new(),
            join_pose: None,
            direction: Direction::One,
            reverse: false,
            start: 0.,
            taper: 0.,
            distance: [10., 5.],
            limits: [None, None],
            beyond: [0.; 2],
        }
    }
}
impl Params {
    pub(super) fn configuration_length(&self) -> Option<f64> {
        (self.revolution.is_none() && self.limits[0].is_none()).then_some(self.distance[0])
    }
    pub(super) fn set_configuration_length(&mut self, length: f64) -> Result<()> {
        if self.configuration_length().is_none() || !length.is_finite() || length <= 0. {
            return Err("Проверьте длину выдавливания и ограничение по грани".into());
        }
        self.distance[0] = length;
        Ok(())
    }
    fn sides(&self) -> usize {
        if self.direction == Direction::Two {
            2
        } else {
            1
        }
    }
    fn sign(&self, i: usize) -> f64 {
        if self.reverse ^ (i == 1) { -1. } else { 1. }
    }
    // Distances in saved features stay positive. Only a single free end can
    // cross the start plane. Both dimension editors use the same signed value.
    fn displayed_distance(&self, i: usize) -> f64 {
        if self.direction == Direction::One {
            self.sign(0) * self.distance[0]
        } else {
            self.distance[i]
        }
    }
    fn set_distance(&mut self, i: usize, value: f64) {
        if self.direction == Direction::One {
            if value != 0. {
                self.reverse = value < 0.;
            }
            self.distance[0] = value.abs();
        } else {
            self.distance[i] = value.max(0.001);
        }
    }
    fn end(&self, i: usize, xy: Pt) -> f64 {
        let sign = self.sign(i);
        if let Some(l) = &self.limits[i] {
            l.height(xy) + sign * self.beyond[i]
        } else {
            self.start + sign * self.distance[i]
        }
    }
    fn span(&self, xy: Pt) -> Result<(f64, f64)> {
        if self.direction == Direction::Symmetric {
            if !self.distance[0].is_finite() || self.distance[0] < 0.001 || self.limits[0].is_some()
            {
                return Err("Укажите общую толщину от 0,001 мм".into());
            }
            return Ok((self.start - self.distance[0] / 2., self.distance[0]));
        }
        if self.direction == Direction::One && self.limits[0].is_none() && self.distance[0] == 0. {
            return Err("Потяните стрелку в любую сторону или введите расстояние".into());
        }
        let first = self.end(0, xy);
        let second = if self.direction == Direction::Two {
            self.end(1, xy)
        } else {
            self.start
        };
        for i in 0..self.sides() {
            let length = (self.end(i, xy) - self.start) * self.sign(i);
            if !length.is_finite() || length < 0.001 {
                return Err(format!(
                    "Сторона {} · проверьте длину, отступ и направление до грани",
                    i + 1
                )
                .into());
            }
        }
        Ok((second, first - second))
    }
    fn tilted(&self) -> bool {
        self.limits
            .iter()
            .flatten()
            .any(|l| l.normal[2].abs() < 1. - 1e-9)
    }
    // A tilted stop needs an enclosing prism. Trim it against the actual plane
    // after extrusion, preserving arcs, holes and the exact boundary in STEP.
    fn interval(&self, b: Option<&atelier::Book>) -> Result<(f64, f64)> {
        if let Some(turn) = &self.revolution {
            turn.validate()?;
            // This sweep has no linear start or extent.
            return Ok((0., 1.));
        }
        if !self.tilted() {
            return self.span([0.; 2]);
        }
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        let b = b.ok_or("Для наклонной грани требуется контур эскиза")?;
        let ps = b.pull_regions()?;
        for i in b.picked_regions(&ps)? {
            for seg in &ps[i].region.outer.segs {
                let bounds = seg.bounds();
                for x in [bounds.min.x, bounds.max.x] {
                    for y in [bounds.min.y, bounds.max.y] {
                        let (z, h) = self.span(b.placed([x, y]))?;
                        low = low.min(z.min(z + h));
                        high = high.max(z.max(z + h));
                    }
                }
            }
        }
        Ok((low, high - low))
    }
    fn trim(
        &self,
        mut body: solidarcad_step::Body,
        mut volume: f64,
        frame: Frame,
    ) -> Result<(solidarcad_step::Body, f64)> {
        for (i, l) in self.limits.iter().enumerate() {
            let Some(l) = l else { continue };
            if l.normal[2].abs() >= 1. - 1e-9 {
                continue;
            }
            let origin = point(frame, 0., 0., l.level + self.sign(i) * self.beyond[i]);
            let factor = l.normal[2].signum() * self.sign(i);
            let normal = std::array::from_fn(|j| {
                factor * (0..3).map(|k| l.normal[k] * frame[k][j]).sum::<f64>()
            });
            (body, volume) = solidarcad_step::trim_to_plane(body, origin, normal)?;
        }
        Ok((body, volume))
    }
    fn update(&mut self, doc: &Document, frame: Frame, owner: u64) -> Result<()> {
        for (side, limit) in self.limits.iter_mut().enumerate() {
            let Some(link)=limit else {continue};
            if link.body == 0 || link.body == owner {
                continue;
            }
            let part = doc
                .parts
                .iter()
                .find(|p| p.spec.model_id == link.body)
                .ok_or("Объект ограничения удалён")?;
            link.refresh(part.local(), &part.mesh, frame).map_err(|e| binding::mark(binding::Slot::Limit(side, link.body),e))?;
        }
        Ok(())
    }
    fn freeze(&mut self) {
        self.source = None;
        self.source_frame = None;
        self.cut_group = None;
        self.detach_join();
        for l in self.limits.iter_mut().flatten() {
            l.body = 0;
            l.anchor = None;
        }
    }
}
impl Profile {
    pub(super) fn cut_groups(&self) -> impl Iterator<Item = u64> + '_ {
        self.features.iter().filter_map(|f| f.pull.as_ref()?.cut_group)
    }
    pub(super) fn anchored_limits(&self) -> bool {
        self.pull
            .iter()
            .chain(self.features.iter().filter_map(|f| f.pull.as_ref()))
            .flat_map(|p| p.limits.iter().flatten())
            .any(|l| l.anchor.is_some())
    }
    pub(super) fn has_draft_angle(&self) -> bool {
        self.pull
            .iter()
            .chain(self.features.iter().filter_map(|f| f.pull.as_ref()))
            .any(|p| p.taper != 0.)
    }
    pub(super) fn uses_limit(&self, id: u64) -> bool {
        if self.combine_tools().chain(self.join_sources()).any(|t| t == id) {
            return true;
        }
        id != 0
            && self
                .pull
                .iter()
                .chain(self.features.iter().filter_map(|f| f.pull.as_ref()))
                .flat_map(|p| p.limits.iter().flatten())
                .any(|l| l.body == id)
    }
    pub(super) fn remap_owner(&mut self, id: u64) {
        for p in self.features.iter_mut().filter_map(|op| op.pull.as_mut()) {
            p.cut_group = None;
            p.detach_join();
            for link in p.limits.iter_mut().flatten() {
                if link.body != 0 && link.body == self.model_id {
                    link.body = id
                }
            }
        }
    }
    pub(super) fn freeze_pulls(&mut self) {
        let _ = self.sync_combine(None);
        if let Some(p) = &mut self.pull {
            p.freeze();
        }
        for f in &mut self.features {
            if let Some(p) = &mut f.pull {
                p.freeze();
            }
        }
    }
    pub(super) fn limits_ready(&self, doc: &Document, done: &[bool]) -> Result<bool> {
        for id in self.combine_tools().chain(self.join_sources()) {
            let index = doc
                .parts
                .iter()
                .position(|p| p.spec.model_id == id)
                .ok_or("Нет связанного инструмента")?;
            if !done[index] {
                return Ok(false);
            }
        }
        for p in self
            .pull
            .iter()
            .chain(self.features.iter().filter_map(|f| f.pull.as_ref()))
        {
            for l in p.limits.iter().flatten() {
                if l.body == 0 || l.body == self.model_id {
                    continue;
                }
                let i = doc
                    .parts
                    .iter()
                    .position(|b| b.spec.model_id == l.body)
                    .ok_or("Не найден объект ограничения")?;
                if !done[i] {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    pub(super) fn sync_pulls(&mut self, doc: &Document) -> Result<()> {
        self.sync_combine(Some(doc))?;
        let pose = self.component.pose;
        let world = pose.compose(Pose::from_frame(self.sketch_frame())).frame();
        if let Some(p) = &mut self.pull {
            if let Err(err)=p.update(doc, world, self.model_id) {
                return Err(binding::stage(err,self,0,"Выдавливание"));
            }
        }
        let n = self.active_counts()?.0;
        for (slot, op) in self.features[..n].iter_mut().enumerate() {
            let Some(p) = &mut op.pull else { continue };
            if !self.suppressed.contains(&slot) {
                p.sync_join(doc, pose)?;
            }
            if let Some(id) = p.source {
                let source = doc
                    .sketches
                    .iter()
                    .find(|s| s.model_id == id)
                    .ok_or("Не найден эскиз операции")?;
                let mut spec = Profile {
                    book: op.book.clone(),
                    ..Default::default()
                };
                spec.inherit(source)?;
                let new_frame = spec.sketch_frame();
                if let Some(previous) = p.source_frame
                    && previous != new_frame
                {
                    op.frame = Pose::from_frame(op.frame)
                        .compose(Pose::from_frame(new_frame).relative(Pose::from_frame(previous)))
                        .frame();
                }
                p.source_frame = Some(new_frame);
                op.book = spec.book;
            }
            if let Err(err)=p.update(
                doc,
                pose.compose(Pose::from_frame(op.frame)).frame(),
                self.model_id,
            ) {
                let id=op.id;
                return Err(binding::stage(err,self,id,"Выдавливание"));
            }
        }
        Ok(())
    }
    pub(super) fn resolve_pull_values(&mut self) -> Result<()> {
        if let Some(p) = &mut self.pull {
            if let Some(b) = &self.book {
                b.resolve_lengths(&mut p.distance[0], &mut p.start)?;
            }
            (self.offset, self.depth) = p.interval(self.book.as_ref())?;
        }
        for f in &mut self.features {
            if let Some(p) = &mut f.pull {
                if let Some(b) = &f.book {
                    b.resolve_lengths(&mut p.distance[0], &mut p.start)?;
                }
                if !p
                    .limits
                    .iter()
                    .flatten()
                    .any(|l| l.body != 0 && l.body == self.model_id)
                {
                    f.depth = p.interval(f.book.as_ref())?.1.abs();
                }
            }
        }
        Ok(())
    }
    pub(super) fn trim_base(
        &self,
        body: solidarcad_step::Body,
        volume: f64,
    ) -> Result<(solidarcad_step::Body, f64)> {
        if let Some(p) = &self.pull {
            p.trim(body, volume, self.sketch_frame())
        } else {
            Ok((body, volume))
        }
    }
}
impl Feature {
    // A cut may end on the part it modifies. Re-read that face immediately
    // before the cut, while the downstream topology is still absent.
    pub(super) fn update_local_stop(&mut self, owner: u64, mesh: &Mesh) -> Result<()> {
        let Some(p) = &mut self.pull else {
            return Ok(());
        };
        let mut changed = false;
        for (side, limit) in p.limits.iter_mut().enumerate() {
            let Some(link)=limit else {continue};
            if owner != 0 && link.body == owner {
                link.refresh(mesh, mesh, self.frame).map_err(|e| binding::mark(binding::Slot::Limit(side,owner),e))?;
                changed = true;
            }
        }
        if changed {
            self.depth = p.interval(self.book.as_ref())?.1.abs();
        }
        Ok(())
    }
    pub(super) fn pull_tool(&self) -> Result<(solidarcad_step::Body, f64)> {
        let p = self.pull.as_ref().ok_or("Нет параметров операции")?;
        let (offset, depth) = p.interval(self.book.as_ref())?;
        let (tool, volume) = if let Some(b) = &self.book {
            b.extrude_with_params("XY", offset, depth, Some(p))?
        } else {
            solidarcad_step::extrude(
                "XY",
                &self.profile().outline(),
                self.tool == Tool::Circle,
                offset,
                depth,
            )?
        };
        p.trim(tool, volume, XY)
    }
}

#[derive(Clone, PartialEq)]
struct Input {
    selected: Vec<usize>,
    mode: Mode,
    automatic: bool,
    params: Params,
    target: Option<usize>,
    excluded: BTreeSet<u64>,
    excluded_join: BTreeSet<u64>,
    name: String,
    expressions: [String; 2],
    linked: bool,
    to: [bool; 2],
}
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Axis,
    Contours,
    Target,
    End(usize),
}
pub(super) struct Command {
    sketch: Option<usize>,
    // Live indices only. Persist the boundary instead of a self-reference.
    face_ids: Vec<(usize, u32)>,
    faces_only: bool,
    pick_message: String,
    edit: Option<(usize, Option<usize>)>,
    edited_slots: BTreeMap<usize, usize>,
    targets: Vec<usize>,
    source: Profile,
    frame: Frame,
    profiles: Vec<sketch::Profile>,
    paths: Vec<Vec<Vec<Pt>>>,
    input: Input,
    initial: Input,
    offset_enabled: bool,
    show_preview: bool,
    folded: [bool; 3],
    grip: Option<scene::Grip>,
    spin: revolution::Interaction,
    #[cfg(test)]
    pub(super) handle_positions: [Option<Pos2>; 2],
    pick: Pick,
    delay: PreviewDelay,
    previous: Option<Input>,
    pub(super) missing: Option<binding::Failure>,
    preview: Option<Document>,
    error: String,
    render: Option<(Camera, [usize; 2], bool, TextureHandle)>,
    bounds: ([f32; 3], [f32; 3]),
}
pub(in crate::editor) fn raw_profile(mut source: Profile) -> Result<Profile> {
    if source.book.is_none() {
        let mut d = Draft::new(source, None);
        d.upgrade()?;
        source = d.spec;
    }
    Ok(source)
}
impl Command {
    pub(super) fn source_index(&self) -> Option<usize> {
        self.sketch
    }
    pub(super) fn status(&self, include_area: bool) -> String {
        let n = self.input.selected.len();
        let area: f64 = self
            .input
            .selected
            .iter()
            .map(|&i| self.profiles[i].area)
            .sum();
        if n == 0 {
            if self.is_revolve() {
                "Выберите контур".into()
            } else {
                "Выберите контур или плоскую грань".into()
            }
        } else if !include_area {
            format!("Профили · {n}")
        } else {
            format!("Профили · {n}     {area:.2} мм²").replace('.', ",")
        }
    }
    fn new(
        doc: &Document,
        index: Option<usize>,
        edit: Option<(usize, Option<usize>)>,
    ) -> Result<Self> {
        let mut params = Params::default();
        let mut mode = Mode::Body;
        let mut name = format!("Компонент {}", doc.parts.len() + 1);
        let mut target = doc.selected;
        let mut sketch = index;
        let mut pose = Pose::default();
        let mut linked = true;
        let mut source = if let Some((i, slot)) = edit {
            let spec = &doc.parts[i].spec;
            pose = spec.component.pose;
            target = Some(i);
            let mut s = if let Some(j) = slot {
                let op = &spec.features[j];
                mode = if op.cut { Mode::Cut } else { Mode::Join };
                params = op
                    .pull
                    .clone()
                    .ok_or("Операция привязана к исходной грани")?;
                let mut src = op.profile();
                src.mount = Some(op.frame);
                src.shared = params.source;
                src
            } else {
                params = spec.pull.clone().unwrap_or_else(|| Params {
                    start: spec.offset,
                    distance: [spec.depth.abs(), 5.],
                    reverse: spec.depth < 0.,
                    ..Default::default()
                });
                if !spec.component.group.is_empty() {
                    mode = Mode::Component;
                    name = spec.component.group.clone();
                }
                spec.clone()
            };
            sketch = s
                .shared
                .and_then(|id| doc.sketches.iter().position(|v| v.model_id == id));
            linked = sketch.is_some();
            s.features.clear();
            s.details.clear();
            s.suppressed.clear();
            s
        } else if let Some(k) = index {
            doc.sketches.get(k).ok_or("Не найден эскиз")?.clone()
        } else if doc
            .parts
            .iter()
            .enumerate()
            .any(|(i, _)| !doc.hidden.contains(&i))
        {
            linked = false;
            Profile {
                tool: Tool::Poly,
                book: Some(Default::default()),
                ..Default::default()
            }
        } else {
            return Err("Создайте замкнутый контур или выберите плоскую грань тела".into());
        };
        source = raw_profile(source)?;
        let b = source
            .book
            .as_ref()
            .ok_or("Эскиз не содержит замкнутых областей")?;
        let profiles = if index.is_none() && edit.is_none() {
            vec![]
        } else {
            b.pull_regions()?
        };
        let frame = pose
            .compose(Pose::from_frame(source.sketch_frame()))
            .frame();
        let selected = if edit.is_some() {
            b.picked_regions(&profiles).unwrap_or_default()
        } else {
            vec![]
        };
        let expressions = [b.depth_expr.clone(), b.offset_expr.clone()];
        let paths = Self::profile_paths(b, &profiles);
        let to = std::array::from_fn(|i| params.limits[i].is_some());
        let bounds = scene::bounds(doc, &paths, frame);
        let mut edited_slots = BTreeMap::new();
        if let Some((i, Some(slot))) = edit {
            edited_slots.insert(i, slot);
            if let Some(group) = params.cut_group {
                for (j, part) in doc.finished_parts() {
                    if j != i
                        && let Some(k) = part.spec.features.iter().position(|f| {
                            f.cut && f.pull.as_ref().and_then(|p| p.cut_group) == Some(group)
                        })
                    {
                        edited_slots.insert(j, k);
                    }
                }
            }
        }
        let input = Input {
            excluded: BTreeSet::new(),
            excluded_join: BTreeSet::new(),
            selected,
            mode,
            automatic: edit.is_none() || mode.boolean(),
            params,
            target,
            name,
            expressions,
            linked,
            to,
        };
        Ok(Self {
            sketch,
            faces_only: sketch.is_none() && edit.is_none(),
            face_ids: vec![],
            pick_message: String::new(),
            source,
            profiles,
            frame,
            paths,
            edit,
            edited_slots,
            targets: vec![],
            pick: Pick::Contours,
            bounds,
            offset_enabled: input.params.start != 0. || !input.expressions[1].trim().is_empty(),
            initial: input.clone(),
            input,
            show_preview: true,
            folded: [false; 3],
            grip: None,
            spin: Default::default(),
            #[cfg(test)]
            handle_positions: [None; 2],
            error: String::new(),
            delay: PreviewDelay::default(),
            previous: None,
            missing: None,
            preview: None,
            render: None,
        })
    }
    fn profile_paths(b: &atelier::Book, profiles: &[sketch::Profile]) -> Vec<Vec<Vec<Pt>>> {
        profiles
            .iter()
            .map(|p| {
                std::iter::once(&p.region.outer)
                    .chain(&p.region.holes)
                    .map(|ring| {
                        ring.segs
                            .iter()
                            .flat_map(|edge| edge.polyline(0.035))
                            .map(|q| b.placed([q.x, q.y]))
                            .collect()
                    })
                    .collect()
            })
            .collect()
    }
    fn toggle(&mut self, i: usize) {
        if let Some(k) = self.input.selected.iter().position(|&id| id == i) {
            self.input.selected.remove(k);
        } else {
            self.input.selected.push(i);
        }
        self.after_contours();
    }
    fn operation(&mut self, doc: &Document) -> Result<Document> {
        self.targets.clear();
        let data = &self.input;
        let mut p = data.params.clone();
        let mut source = self.source.clone();
        let b = source.book.as_mut().ok_or("Пустой эскиз")?;
        b.set_regions(&self.profiles, &data.selected)?;
        b.depth_expr = data.expressions[0].trim().to_owned();
        b.offset_expr = data.expressions[1].trim().to_owned();
        for i in 0..2 {
            if i >= p.sides() || !data.to[i] || p.direction == Direction::Symmetric {
                p.limits[i] = None;
            } else if p.limits[i].is_none() {
                return Err(format!("Выберите грань для стороны {}", i + 1).into());
            }
        }
        if data.automatic || data.mode.boolean() {
            source.seed(&doc.variables);
            self.resolve_result(doc, &source, &p)?;
        }
        let data = &self.input;
        let source_id = if data.linked {
            self.sketch.map(|i| doc.sketches[i].model_id)
        } else {
            None
        };
        if data.mode.boolean() {
            p.source = source_id;
            p.source_frame = self
                .sketch
                .filter(|_| data.linked)
                .map(|k| doc.sketches[k].sketch_frame());
            return self.apply_features(doc, source, p);
        }
        let mut out = doc.clone();
        let (mut spec, index) = {
            let (mut base, i) = if let Some((i, _)) = self.edit {
                let mut base = doc.parts[i].spec.clone();
                base.book = source.book;
                base.rules.clear();
                base.points.clear();
                base.tool = Tool::Poly;
                (base, i)
            } else {
                if doc.parts.len() >= 100 {
                    return Err("Предел проекта — 100 тел".into());
                }
                source.component = project::Component::default();
                source.model_id = doc.next_id();
                (source, doc.parts.len())
            };
            base.shared = source_id;
            if p.limits
                .iter()
                .flatten()
                .any(|l| l.body != 0 && l.body == base.model_id)
            {
                return Err("Нельзя ограничить основание гранью самого создаваемого тела".into());
            }
            base.pull = Some(p);
            if data.mode == Mode::Component {
                let name = data.name.trim();
                if name.is_empty() {
                    return Err("Укажите имя компонента".into());
                }
                if doc
                    .parts
                    .iter()
                    .enumerate()
                    .any(|(j, q)| i != j && q.spec.component.group == name)
                {
                    return Err("Компонент с таким именем уже есть".into());
                }
                base.component.name = name.to_owned();
                base.component.group = name.to_owned();
            } else if self.edit.is_some() && base.component.name == base.component.group {
                base.component.group.clear();
            }
            (base, i)
        };
        spec.seed(&out.variables);
        out.hidden.retain(|v| *v != index);
        out.selected = Some(index);
        if index == out.parts.len() {
            out.parts.push(Rc::new(spec.make()?));
            out.solve()?;
        } else {
            out.edit_profile(index,spec)?;
        }
        Ok(out)
    }
    fn refresh_interactive(&mut self, doc: &Document, ctx: &Context) {
        let dirty = self.previous.as_ref() != Some(&self.input);
        if self.delay.defer(ctx, dirty && self.dragging()) {
            self.error.clear();
            return;
        }
        self.refresh(doc);
    }
    fn refresh(&mut self, doc: &Document) {
        if self.previous.as_ref() == Some(&self.input) {
            return;
        }
        self.render = None;
        self.preview = None;
        self.missing = None;
        self.error.clear();
        if self.input.selected.is_empty() || self.needs_axis() {
            self.targets.clear();
            if self.input.automatic && self.edit.is_none() {
                self.input.mode = Mode::Body;
                self.input.target = doc.selected;
            }
            self.previous = Some(self.input.clone());
            return;
        }
        let result = self.operation(doc);
        // Detection can change both mode and target. Cache the resolved input.
        self.previous = Some(self.input.clone());
        match result {
            Ok(next) => {
                self.preview = Some(next);
            }
            Err(e) => { self.missing=binding::failure(&*e); self.error = e.to_string(); },
        }
    }
    #[cfg(test)]
    fn face_pick(&mut self, doc: &Document, index: usize, id: u32, side: usize) -> Result<()> {
        self.face_pick_at(doc, index, id, side, None)
    }
    fn face_pick_at(
        &mut self,
        doc: &Document,
        index: usize,
        id: u32,
        side: usize,
        at: Option<V3>,
    ) -> Result<()> {
        let part = &doc.parts[index];
        let mut limit = Limit::read(part.spec.model_id, id, &part.mesh, self.frame)?;
        let local = at.map(|q| Pose::default().relative(part.spec.component.pose).point(q));
        limit.anchor = Some(face::PlaneAnchor::capture_at(part.local(), id, local)?);
        if self.input.params.direction == Direction::One {
            self.input.params.reverse = limit.level < self.input.params.start;
        }
        self.input.params.limits[side] = Some(limit);
        self.input.to[side] = true;
        self.pick = Pick::Contours;
        Ok(())
    }
}
impl Editor {
    pub(super) fn cancel_model_tool(&mut self) {
        self.nav.optics = None;
        self.model_tool = None;
        self.sk_ui.face_picker = Default::default();
        self.picking_plane = false;
        self.pull = None;
    }
    pub(super) fn choose_plane(&mut self) {
        if !self.begin_edit() { return; }
        self.cancel_model_tool();
        self.face = None;
        self.nav.hit = None;
        self.texture = None;
        self.controls = Default::default();
        self.assembly.clear();
        self.shell.mode = WorkspaceMode::Model;
        self.shell.hide_right = false;
        let empty = self.doc.parts.is_empty() && self.doc.no_extra_geometry()
            && self.doc.datum_planes().next().is_none();
        if empty {
            self.camera = Camera::default();
        }
        self.picking_plane = true;
        self.sk_ui.start_planes(empty);
        self.last_action = Some("create_sketch");
        self.message = "Выберите основную или вспомогательную плоскость либо плоскую грань · Esc для отмены".into();
    }
    pub(super) fn plane_panel(&mut self, ui: &mut Ui) {
        title(ui, "Плоскость эскиза");
        for (i, label) in ["XY   ·   Сверху", "XZ   ·   Спереди", "YZ   ·   Справа"]
            .iter()
            .enumerate()
        {
            if ui
                .add_sized([ui.available_width(), 34.], Button::new(*label))
                .clicked()
            {
                self.plane = i;
                self.create_sketch();
                return;
            }
        }
        let planes: Vec<_> = self.doc.datum_planes().map(|(name, _)| name.to_owned()).collect();
        if !planes.is_empty() {
            ui.separator();
            ui.strong("Вспомогательные плоскости");
            for name in planes {
                if ui.add_sized([ui.available_width(), 31.], Button::new(&name)).clicked() {
                    self.start_plane_sketch(&name);
                    return;
                }
            }
        }
        if ui.button("Отмена").clicked() {
            self.cancel_model_tool();
            self.message.clear();
        }
    }
    pub(super) fn begin_cut(&mut self) {
        if self.pull.as_ref().is_none_or(|c| c.edit.is_some() || c.is_revolve()) {
            self.begin_pull(None);
        }
        if let Some(c) = &mut self.pull {
            if c.source.mount.is_some()
                && c.input.params.direction == Direction::One
                && !c.input.to[0]
            {
                c.input.params.reverse = true;
            }
            c.input.automatic = false;
            c.input.mode = Mode::Cut;
            c.pick = Pick::Contours;
        }
    }
    pub(in crate::editor) fn begin_board(&mut self){
        self.begin_pull(None);
        if let Some(cmd)=&mut self.pull{
            cmd.input.automatic = false;
            cmd.input.params.distance[0]=1.6;
            cmd.input.expressions[0].clear();
            cmd.input.name="Печатная плата".into();
            cmd.initial=cmd.input.clone();
        }
    }
    pub(super) fn begin_pull(&mut self, edit: Option<(usize, Option<usize>)>) {
        if !self.begin_edit() { return; }
        self.cancel_model_tool();
        let index = self
            .last_sketch
            .and_then(|id| self.doc.sketches.iter().position(|s| s.model_id == id))
            .or_else(|| self.doc.sketches.len().checked_sub(1));
        let hit = self.current_hit().filter(|_| edit.is_none());
        let index = if hit.is_some() {
            None
        } else if edit.is_none()
            && self
                .doc
                .parts
                .iter()
                .enumerate()
                .any(|(i, _)| !self.doc.hidden.contains(&i))
        {
            // A hidden profile must not intercept clicks on a solid built from it.
            let visible = |i: usize| {
                self.sketch_overlay
                    .visible(&self.doc, self.doc.sketches[i].model_id)
            };
            index
                .filter(|&i| visible(i))
                .or_else(|| (0..self.doc.sketches.len()).rev().find(|&i| visible(i)))
        } else {
            index
        };
        self.open_pull(index, edit);
        if let Some(hit) = hit
            && let Some(cmd) = &mut self.pull
        {
            if let Err(err) = cmd.select_face(&self.doc, hit.body, hit.id) {
                self.message = err.to_string();
            }
        }
    }
    pub(super) fn begin_revolve(&mut self, index: usize) {
        if !self.begin_edit() { return; }
        self.cancel_model_tool();
        self.open_pull(Some(index), None);
        if let Some(cmd) = &mut self.pull {
            cmd.input.params.revolution = Some(Default::default());
            cmd.input.expressions = Default::default();
            cmd.initial = cmd.input.clone();
            self.last_action = Some("revolve");
        }
    }
    pub(super) fn switch_pull_sketch(&mut self, index: usize) {
        if self
            .pull
            .as_ref()
            .is_some_and(|p| p.edit.is_none() && (p.faces_only || p.sketch != Some(index)))
        {
            if self.pull.as_ref().is_some_and(Command::is_revolve) {
                self.begin_revolve(index);
            } else {
                self.open_pull(Some(index), None);
            }
        }
    }
    pub(super) fn open_pull(&mut self, index: Option<usize>, edit: Option<(usize, Option<usize>)>) {
        if !self.begin_edit() { return; }
        match Command::new(&self.doc, index, edit) {
            Ok(command) => {
                self.controls = Default::default();
                self.face = None;
                self.texture = None;
                self.assembly.clear();
                self.picking_plane = false;
                self.shell.hide_right = false;
                if edit.is_none() {
                    self.last_action = Some("extrude");
                }
                self.pull = Some(command);
                self.message.clear();
            }
            Err(e) => self.message = e.to_string(),
        }
    }
}
mod automatic;
mod planar;
pub(super) use planar::face_profiles;
mod join;
mod panel;
mod scene;
mod revolution;
pub(super) use scene::tint;
#[cfg(test)]
mod tests;

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn cylinder_example(&mut self, plane: usize) {
        let s=Profile{
            model_id:1, plane,tool:Tool::Poly,
            book:Some(serde_json::from_value(serde_json::json!({"ops":[["circle.center",{"center":[0,0],"radius":50,"connect":false}]]})).unwrap()),
            ..Default::default()
        };
        self.draft = None;
        self.doc = Document {
            sketches: vec![s],
            ..Default::default()
        };
        self.path = "Цилиндр.sldrcad".into();
        self.camera = Camera::default();
        self.begin_pull(None);
        let c = self.pull.as_mut().unwrap();
        c.toggle(0);
        c.input.params.distance[0] = 80.;
    }
}

impl Profile {
    pub(super) fn limit_slots(&self,id:u64)->Vec<binding::Slot> {
        let p=if id==0 {self.pull.as_ref()} else { self.features.iter().find(|f| f.id==id).and_then(|f| f.pull.as_ref()) };
        p.into_iter().flat_map(|p| p.limits.iter().enumerate())
            .filter_map(|(i,l)|l.as_ref().map(|l|binding::Slot::Limit(i,l.body))).collect()
    }
    pub(super) fn repair_limit(&mut self, step:u64, side:usize, target:&Part, hit:viewport::Hit) -> Result<()> {
        let pose=self.component.pose;
        let (frame,pull)=if step==0 {
            (self.sketch_frame(),self.pull.as_mut())
        } else {
            let f=self.features.iter_mut().find(|f| f.id==step).ok_or("Шаг удалён")?;
            (f.frame,f.pull.as_mut())
        };
        let slot=pull.and_then(|p| p.limits.get_mut(side)).ok_or("Нет ограничения")?;
        let body=target.spec.model_id;
        if slot.as_ref().is_none_or(|link| link.body!=body){return Err("Ограничение изменилось".into())}
        let mut stop=if body==self.model_id {
            Limit::read(body,hit.id,target.local(),frame)?
        }else{
            Limit::read(body,hit.id,&target.mesh,pose.compose(Pose::from_frame(frame)).frame())?
        };
        let local=Pose::default().relative(target.spec.component.pose).point(hit.point);
        stop.anchor=Some(face::PlaneAnchor::capture_at(target.local(),hit.id,Some(local))?);
        *slot=Some(stop);
        Ok(())
    }
}
