//! Pattern transforms are computed once in world coordinates for the entire selection.
//! The viewport and the committed copies use the same placements.
use super::*;
use crate::editor::model3::arrays::{
    Definition, Guide, Layout, Link,
    path::{Binding, Route},
};
use crate::editor::{
    assembly::Pose,
    modify::{self, Point as P, add, cross, dot, unit},
    settings,
};
use crate::view::{self, Projection};
mod canvas;
mod links;
mod panel;
mod pick;
mod suppression;

const XYZ: [P; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
fn length(d: P) -> f64 {
    dot(d, d).sqrt()
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Bodies,
    Axis(usize),
    Ready,
}
impl Guide {
    fn axis(i: usize) -> Self {
        Self {
            binding: None,
            title: ["X", "Y", "Z"][i].into(),
            origin: [0.; 3],
            dir: XYZ[i],
            line: vec![],
            circle: None,
        }
    }
}
pub(super) struct Pattern {
    pub(super) edit: Option<u64>,
    axes: [usize; 2],
    refs: [Option<Guide>; 2],
    pick: Pick,
    confirmed: bool,
    extent: bool,
    both: [bool; 2],
    route: Option<Route>,
    start: f64,
    follow: bool,
    second: modify::Handle,
    quantity: Option<(usize, Pos2, Vec2, usize)>,
    moving_start: bool,
    fit: bool,
    saved_view: Option<([f32; 2], f32)>,
    preview: bool,
    show_checks: bool,
    excluded: std::collections::BTreeSet<[i32; 2]>,
    cache: Option<canvas::Preview>,
}
impl Pattern {
    pub(super) fn new(key: &str, e: &Editor) -> Self {
        Self {
            edit: None,
            axes: if key == "radial" { [2, 0] } else { [0, 1] },
            refs: [None, None],
            pick: if e.selected_bodies().is_empty() {
                Pick::Bodies
            } else {
                Pick::Axis(0)
            },
            confirmed: false,
            extent: false,
            both: [false; 2],
            route: None,
            start: 0.,
            follow: false,
            second: Default::default(),
            quantity: None,
            moving_start: false,
            fit: false,
            saved_view: None,
            preview: true,
            show_checks: false,
            excluded: Default::default(),
            cache: None,
        }
    }
    pub(super) fn restore_view(&self, e: &mut Editor) {
        if self.edit.is_some() {
            e.texture = None;
        }
        if let Some((pan, zoom)) = self.saved_view {
            e.camera.pan = pan;
            e.camera.zoom = zoom;
            e.texture = None;
        }
    }
    pub(super) fn dragging(&self) -> bool {
        self.second.dragging() || self.quantity.is_some() || self.moving_start
    }
    fn dir(&self, i: usize) -> P {
        self.refs[i].as_ref().map_or(XYZ[self.axes[i]], |g| g.dir)
    }
    fn set_axis(&mut self, i: usize, guide: Guide) -> Result<()> {
        let other = 1 - i;
        if (i == 1 || self.refs[other].is_some())
            && length(cross(guide.dir, self.dir(other))) < 1e-7
        {
            return Err("Направления массива не должны быть параллельны".into());
        }
        if let Some(j) = XYZ.iter().position(|&a| a == guide.dir) {
            self.axes[i] = j;
        }
        self.refs[i] = Some(guide);
        Ok(())
    }
}
impl Form {
    pub(super) fn is_pattern(&self) -> bool {
        matches!(self.key, "array" | "radial" | "pattern.path")
    }
    pub(super) fn pattern_invalid(&self, e: &Editor) -> bool {
        if !self.is_pattern() || !self.pattern.confirmed {
            return false;
        }
        let n = self.pattern.sources(e).len();
        n > 0 && self.placements(&e.doc, n).is_err()
    }
    fn layout(&self) -> Layout<'_> {
        let p = &self.pattern;
        Layout {
            axes: p.axes,
            guides: &p.refs,
            count: [self.count, self.count_y],
            values: self.v,
            extent: p.extent,
            both: p.both,
            radial: self.key == "radial",
        }
    }
    fn axis_origin(&self) -> P {
        self.layout().origin()
    }
    fn direction(&self, i: usize) -> P {
        self.layout().direction(i)
    }
    fn placements(&self, doc: &Document, n: usize) -> Result<Vec<Pose>> {
        if n == 0 {
            return Err("Выберите одно или несколько тел".into());
        }
        if self.key == "copy" {
            let mut copy = Pose::default();
            copy.t = [self.v[0], self.v[1], self.v[2]];
            return Ok(vec![copy]);
        }
        let p = &self.pattern;
        if !(2..=100).contains(&self.count) || !(1..=100).contains(&self.count_y) {
            return Err("Проверьте количество экземпляров".into());
        }
        let [a, b, _, _] = self.v;
        let layout = self.layout();
        let total = layout
            .cells()
            .filter(|cell| !p.excluded.contains(cell))
            .count();
        let replacing = p.edit.map_or(0, |id| doc.pattern_rows(id).len());
        if doc.parts.len() + doc.deferred.len() - replacing + total * n > 100 {
            return Err("В документе допускается до 100 тел".into());
        }
        if a.abs() < 1e-8
            || !a.is_finite()
            || self.count_y > 1 && (b.abs() < 1e-8 || !b.is_finite())
        {
            return Err("Задайте ненулевой размер массива".into());
        }
        if self.key == "pattern.path" {
            let route = p.route.as_ref().ok_or("Выберите траекторию на модели")?;
            return route.placements(self.count, a, p.extent, p.both[0], p.start, p.follow);
        }
        layout.cells().map(|cell| layout.pose(cell)).collect()
    }
    pub(super) fn make_pattern(&self, doc: &mut Document, ids: &[usize]) -> Result<()> {
        if self.is_pattern() {
            return self.update_pattern(doc, ids);
        }
        let i = *ids.first().ok_or("Выберите исходное тело")?;
        let delta = self.placements(doc, 1)?[0];
        let mut spec = doc.parts[i].spec.clone();
        let id = doc.next_id();
        let material = doc.views.materials.get(&spec.model_id).cloned();
        spec.refresh_pattern(None)?;
        spec.remap_owner(id);
        spec.model_id = id;
        spec.component.name = format!("{} · 2", doc.name(i));
        spec.component.source = None;
        spec.component.fixed = false;
        spec.component.pose = delta.compose(spec.component.pose);
        doc.parts.push(Rc::new(spec.make()?));
        if let Some(m) = material {
            doc.views.materials.insert(id, m);
        }
        doc.selected = Some(doc.parts.len() - 1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rectangular_extent_keeps_the_selected_group_and_one_undo() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0, 1]);
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.axes = [2, 0];
        f.pattern.extent = true;
        f.v = [100., 15., 0., 0.];
        f.count = 3;
        f.count_y = 2;
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 12);
        for i in 0..2 {
            let base = e.doc.parts[i].spec.component.pose.t;
            let mid = e.doc.parts[i + 2].spec.component.pose.t;
            let last = e.doc.parts[i + 10].spec.component.pose.t;
            assert_eq!(mid[2] - base[2], 50.);
            assert_eq!(last[2] - base[2], 100.);
            assert_eq!(last[0] - base[0], 15.);
        }
        e.travel(false);
        assert_eq!(e.doc.parts.len(), 2);
        Ok(())
    }

    fn seed_editor() -> Result<Editor> {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.doc = Document::default();
        for key in ["base", "copy"] {
            e.solid_action(key);
            e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        }
        Ok(e)
    }

    #[test]
    fn pattern_suppression_signed_cells_with_two_seeds() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0, 1]);
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.count = 4;
        f.count_y = 2;
        f.pattern.both[0] = true;
        f.pattern.excluded.extend([[-1, 0], [3, 1], [1, 0]]);
        f.run(&mut e)?;
        let owner = e.doc.parts[2].spec.array_link().unwrap().owner;
        assert_eq!(e.doc.parts.len(), (7 * 2 - 3) * 2);
        for n in [2, 5] {
            e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
            e.edit_pattern(owner)?;
            let mut f = e.sk_ui.solid.extra.take().unwrap();
            assert!(f.pattern.show_checks);
            assert_eq!(f.pattern.excluded.len(), 3);
            f.count = n;
            f.v[0] = -23.;
            f.run(&mut e)?;
            assert_eq!(
                e.doc.parts.len(),
                ((2 * n - 1) * 2 - if n == 2 { 2 } else { 3 }) * 2
            );
            for p in &e.doc.parts[2..] {
                let link = p.spec.array_link().unwrap();
                assert!(![[-1, 0], [3, 1], [1, 0]].contains(&link.cell));
                assert_eq!(link.delta.t[0], -23. * link.cell[0] as f64);
            }
        }
        Ok(())
    }

    #[test]
    fn pattern_all_copies_excluded_survives_without_placeholder_bodies() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0]);
        e.solid_action("radial");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.run(&mut e)?;
        let owner = e.doc.parts[2].spec.model_id;
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.excluded.extend([[1, 0], [2, 0]]);
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 2);
        e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        assert!(e.doc.next_id() > owner);
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        assert_eq!(f.pattern.excluded.len(), 2);
        f.pattern.excluded.remove(&[2, 0]);
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 3);
        assert!(e.doc.views.empty_patterns.is_empty());
        assert_eq!(e.doc.parts[2].spec.array_link().unwrap().cell, [2, 0]);
        assert_eq!(e.doc.pattern_rows(owner), vec![2]);
        Ok(())
    }

    #[test]
    fn pattern_suppression_does_not_redirect_a_dependent_feature() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0]);
        e.solid_action("array");
        e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        let owner = e.doc.parts[2].spec.model_id;
        let seed = e.doc.parts[3].spec.model_id;
        e.pick_group(vec![3]);
        e.solid_action("radial");
        e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.excluded.insert([1, 0]);
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 5);
        assert_eq!(e.doc.parts[3].spec.array_seed(), Some(seed));
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.excluded.insert([2, 0]);
        let before = e.doc.bytes()?;
        assert!(f.run(&mut e).is_err());
        assert_eq!(before, e.doc.bytes()?);
        Ok(())
    }

    #[test]
    fn pattern_suppression_guide_edit_retains_cells_and_full_spacing() -> Result<()> {
        for tag in ["circular", "rect", "sketch"] {
            let mut e = seed_editor()?;
            e.doc = crate::editor::File::load(&crate::editor::home::sample_path(&format!(
                "array-{tag}.sldrcad"
            )))?;
            let id = e
                .doc
                .parts
                .iter()
                .find_map(|p| p.spec.pattern_owner())
                .unwrap();
            e.edit_pattern(id)?;
            let mut f = e.sk_ui.solid.extra.take().unwrap();
            f.pattern.excluded.insert([1, 0]);
            f.run(&mut e)?;
            e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
            let active = e.doc.pattern_rows(id);
            let last = *active.last().unwrap();
            let original = e.doc.parts[last].spec.component.pose.t;
            let last_id = e.doc.parts[last].spec.model_id;
            if tag == "sketch" {
                let sketch = &mut e.doc.sketches[0];
                let mut value = serde_json::to_value(sketch.book.as_ref().unwrap())?;
                value["ops"][0][1]["radius"] = serde_json::json!(21);
                sketch.book = Some(serde_json::from_value(value)?);
            } else {
                let mut s = e.doc.parts[0].spec.clone();
                if tag == "rect" {
                    s.component
                        .pose
                        .rotate(XYZ[2], std::f64::consts::FRAC_PI_2, [0.; 3]);
                } else {
                    s.component.pose.t[0] = 10.;
                }
                e.doc.parts[0] = Rc::new(s.make()?);
            }
            e.doc.solve_edited_inputs()?;
            assert_eq!(e.doc.pattern_rows(id), active);
            let p = &e.doc.parts[e.doc.row_id(last_id).unwrap()].spec;
            let t = p.component.pose.t;
            assert!(
                e.doc
                    .pattern_definition(id)
                    .unwrap()
                    .excluded
                    .contains(&[1, 0])
            );
            match tag {
                "rect" => assert!(length(add(t, [-original[1], original[0], 0.], -1.)) < 1e-6),
                "circular" => assert!(((t[0] - 10.).hypot(t[1]) - 44.).abs() < 1e-6),
                _ => assert!(
                    (length(p.array_link().unwrap().delta.t)
                        / length(add(original, e.doc.parts[0].spec.component.pose.t, -1.))
                        - 1.5)
                        .abs()
                        < 0.005
                ),
            }
        }
        Ok(())
    }

    #[test]
    fn pattern_edit_reuses_cells_and_tracks_each_seed() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0, 1]);
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.count_y = 2;
        f.run(&mut e)?;
        let owner = e.doc.parts[2].spec.model_id;
        let y_id = e.doc.parts[6].spec.model_id;
        let id_2 = e.doc.parts[1].spec.model_id;
        let saved = e.doc.bytes()?;
        e.doc = crate::editor::File::restore(serde_json::from_slice(&saved)?)?;
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        assert_eq!(f.count_y, 2);
        f.v[1] = -77.;
        f.count = 4;
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 16, "{}", e.message);
        let y = &e.doc.parts[e.doc.row_id(y_id).unwrap()].spec;
        assert_eq!(y.array_link().unwrap().cell, [0, 1]);
        assert_eq!(y.component.pose.t[1], -77.);
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.count = 2;
        f.run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 8, "{}", e.message);
        assert!(e.doc.row_id(y_id).is_some());
        let mut seed = e.doc.parts[1].spec.clone();
        let z = seed.component.pose.t[2] + 30.;
        seed.component.pose.t[2] = z;
        e.doc.parts[1] = Rc::new(seed.make()?);
        e.doc.solve_edited_inputs()?;
        for i in e.doc.pattern_rows(owner) {
            let spec = &e.doc.parts[i].spec;
            assert_eq!(
                spec.component.pose.t[2],
                if spec.array_seed() == Some(id_2) {
                    z
                } else {
                    0.
                }
            );
        }
        Ok(())
    }

    #[test]
    fn pattern_nested_outputs_protect_references_and_recompute_in_order() -> Result<()> {
        let mut e = seed_editor()?;
        e.pick_group(vec![0]);
        e.solid_action("array");
        e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        let owner = e.doc.parts[2].spec.model_id;
        e.pick_group(vec![3]);
        e.solid_action("radial");
        e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
        assert_eq!(e.doc.parts.len(), 6);
        let bytes = e.doc.bytes()?;
        e.edit_pattern(owner)?;
        let mut edit = e.sk_ui.solid.extra.take().unwrap();
        edit.count = 2;
        assert!(edit.run(&mut e).is_err());
        assert_eq!(e.doc.parts.len(), 6);
        e.doc = crate::editor::File::restore(serde_json::from_slice(&bytes)?)?;
        e.edit_pattern(owner)?;
        let mut edit = e.sk_ui.solid.extra.take().unwrap();
        edit.v[0] = 38.;
        edit.run(&mut e)?;
        for p in &e.doc.parts[4..] {
            let t = p.spec.component.pose.t;
            assert!((t[0].hypot(t[1]) - 76.).abs() < 1e-6);
        }
        let mut trial = e.doc.clone();
        assert!(trial.erase_bodies(&[0]).is_err());
        Ok(())
    }
    #[test]
    fn pattern_oblique_axes_spacing_symmetry_and_capacity() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        let d = unit([1., 2., 3.]).unwrap();
        let guide = || Guide {
            dir: d,
            ..Guide::axis(0)
        };
        f.choose_guide(0, guide(), None)?;
        assert!(dot(f.direction(1), d).abs() < 1e-8);
        assert!(f.choose_guide(1, guide(), None).is_err());
        f.choose_guide(1, Guide::axis(2), None)?;
        f.v = [-7., 11., 0., 0.];
        f.pattern.both[0] = true;
        let v = f.placements(&e.doc, 1)?;
        assert_eq!(v.len(), 9);
        let last = add(d.map(|x| -14. * x), XYZ[2], 11.);
        assert!(length(add(v[8].t, last, -1.)) < 1e-8);
        assert!(f.placements(&e.doc, 12).is_err());
        Ok(())
    }
    #[test]
    fn pattern_both_sketch_directions_rebuild_and_reject_parallel_edits() -> Result<()> {
        let mut e = seed_editor()?;
        let first = e.doc.next_id();
        let line = |id, end: [i32; 2]| -> Result<Profile> {
            Ok(Profile {
                model_id: id,
                book: Some(serde_json::from_value(serde_json::json!({
                    "ops":[["line",{"points":[[0,0],end],"connect":false}]]
                }))?),
                ..Default::default()
            })
        };
        e.doc
            .sketches
            .extend([line(first, [20, 0])?, line(first + 1, [0, 20])?]);
        e.pick_group(vec![0]);
        e.solid_action("array");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        for (slot, s) in e.doc.sketches.iter().enumerate() {
            let (key, points) = s.pattern_curves()?.remove(0);
            let g = Guide {
                binding: Some(Binding::curve(s.model_id, key, None)),
                title: "Линия эскиза".into(),
                line: points.iter().map(|q| q.map(f64::from)).collect(),
                ..Guide::axis(slot)
            };
            f.choose_guide(slot, g, None)?;
        }
        f.count = 3;
        f.count_y = 2;
        f.v[0] = 40.;
        f.v[1] = -8.;
        f.pattern.extent = true;
        f.run(&mut e)?;
        assert!(e.doc.used_by_body(first) && e.doc.used_by_body(first + 1));
        e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        let original = e.doc.parts[6].spec.model_id;
        for (i, end) in [[30, 40], [-50, 0]].into_iter().enumerate() {
            e.edit_saved_sketch(i);
            e.draft.as_mut().unwrap().spec = line(first + i as u64, end)?;
            e.store_sketch();
            assert!(e.draft.is_none(), "{}", e.message);
        }
        assert_eq!(e.doc.parts[6].spec.model_id, original);
        for p in &e.doc.parts[2..] {
            let l = p.spec.array_link().unwrap();
            let [x, y] = l.cell.map(f64::from);
            assert!(
                length(add(l.delta.t, [12. * x + 8. * y, 16. * x, 0.], -1.)) < 1e-6,
                "{:?}",
                l.delta.t
            );
        }
        let mut invalid = e.doc.clone();
        invalid.sketches[1] = line(first + 1, [60, 80])?;
        assert!(invalid.solve_edited_inputs().is_err());
        assert!(invalid.parts[6].spec.component.pose == e.doc.parts[6].spec.component.pose);
        e.travel(false);
        let t = e.doc.parts[6].spec.array_link().unwrap().delta.t;
        assert!(length(add(t, [24., 24., 0.], -1.)) < 1e-6, "{t:?}");
        Ok(())
    }

    #[test]
    fn pattern_model_frame_moves_while_panel_axis_stays_fixed() -> Result<()> {
        for linked in [false, true] {
            let mut e = seed_editor()?;
            e.pick_group(vec![0]);
            e.solid_action("radial");
            let mut f = e.sk_ui.solid.extra.take().unwrap();
            let g = Guide {
                binding: linked.then(|| Binding::frame(2)),
                ..Guide::axis(2)
            };
            f.choose_guide(0, g, None)?;
            f.count = 2;
            f.v[0] = 360.;
            f.run(&mut e)?;
            let mut doc = e.doc.clone();
            doc.set_local_frame([20., 0., 0.], 0, 2)?;
            e.change(doc);
            let d = e.doc.parts[2].spec.array_link().unwrap().delta;
            let x = if linked { 40. } else { 0. };
            assert!((d.t[0] - x).abs() < 1e-6, "{:?}", d.t);
        }
        Ok(())
    }

    #[test]
    fn pattern_datum_axis_survives_rename_and_tilt() -> Result<()> {
        let mut e = seed_editor()?;
        e.doc = e.datum_trial(
            "axis.two_points",
            serde_json::json!({"a":{"point":[0,0,0]},"b":{"point":[0,0,10]}}),
            None,
        )?;
        let name = e.doc.views.datum_names().next().unwrap().to_string();
        let g = Guide {
            binding: Some(Binding::datum()),
            title: name,
            line: vec![[0., 0., -30.], [0., 0., 30.]],
            ..Guide::axis(2)
        };
        e.pick_group(vec![0]);
        e.solid_action("radial");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.choose_guide(0, g, None)?;
        f.count = 2;
        f.v[0] = 360.;
        f.run(&mut e)?;
        e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        e.doc.views.tree_datum_name(0, "Новая ось")?;
        e.doc.solve()?;
        e.doc = e.datum_trial(
            "axis.two_points",
            serde_json::json!({"a":{"point":[10,0,0]},"b":{"point":[10,10,0]}}),
            Some(0),
        )?;
        e.doc.solve_edited_inputs()?;
        e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        let link = e.doc.parts[2].spec.array_link().unwrap();
        assert_eq!(
            link.definition.as_ref().unwrap().guides[0]
                .as_ref()
                .unwrap()
                .title,
            "Новая ось"
        );
        assert!((link.delta.t[0] - 20.).abs() < 1e-6, "{:?}", link.delta.t);
        assert!((link.delta.dir([0., 0., 1.])[2] + 1.).abs() < 1e-6);
        e.doc.views.remove_support(0)?;
        assert!(e.doc.solve().is_err());
        Ok(())
    }

    #[test]
    fn pattern_path_keeps_the_selected_sketch_curve_and_direction() -> Result<()> {
        let mut e = seed_editor()?;
        let id = e.doc.next_id();
        let sketch = |end: [i32; 2]| -> Result<Profile> {
            Ok(Profile {
                model_id: id,
                book: Some(serde_json::from_value(serde_json::json!({
                    "ops":[["line",{"points":[[12,12],[12,42]],"connect":false}],
                           ["line",{"points":[[0,0],end],"connect":false}]]
                }))?),
                ..Default::default()
            })
        };
        let src = sketch([0, 20])?;
        let (key, points) = src
            .pattern_curves()?
            .into_iter()
            .find(|(_, line)| line[0] == [0.; 3])
            .unwrap();
        let guide = Guide {
            binding: Some(Binding::curve(id, key, None)),
            title: "Линия эскиза".into(),
            line: points.iter().map(|q| q.map(f64::from)).collect(),
            ..Guide::axis(1)
        };
        let end = guide.line.last().copied();
        e.doc.sketches.push(src);
        e.pick_group(vec![0]);
        e.solid_action("pattern.path");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.choose_guide(0, guide, end)?;
        f.run(&mut e)?;
        assert!(e.doc.used_by_body(id), "{}", e.message);
        assert_eq!(
            e.doc.parts[3].spec.array_link().unwrap().delta.t,
            [0., -20., 0.]
        );
        let bytes = e.doc.bytes()?;
        e.doc = crate::editor::File::restore(serde_json::from_slice(&bytes)?)?;
        e.sketch_overlay.show(id, false);
        e.edit_saved_sketch(0);
        e.draft.as_mut().unwrap().spec = sketch([32, 24])?;
        e.store_sketch();
        assert!(e.draft.is_none(), "{}", e.message);
        for (i, p) in e.doc.parts[2..].iter().enumerate() {
            let delta = p.spec.array_link().unwrap().delta.t;
            let k = (i + 1) as f64;
            assert!(length(add(delta, [16., 12., 0.], k)) < 1e-6, "{delta:?}");
        }
        let mut lost = e.doc.clone();
        lost.sketches[0].book = Some(serde_json::from_value(serde_json::json!({
            "ops":[["line",{"points":[[12,12],[12,42]],"connect":false}]]
        }))?);
        assert!(lost.solve_edited_inputs().is_err());
        Ok(())
    }

    #[test]
    fn pattern_partial_path_stays_fixed_and_symmetric_path_recenters() -> Result<()> {
        let mut e = seed_editor()?;
        let id = e.doc.next_id();
        let sketch = |len: i32| -> Result<Profile> {
            Ok(Profile {
                model_id: id,
                book: Some(serde_json::from_value(serde_json::json!({
                    "ops":[["line",{"points":[[0,0],[len,0]],"connect":false}]]
                }))?),
                ..Default::default()
            })
        };
        let src = sketch(40)?;
        let key = src.pattern_curves()?.remove(0).0;
        e.doc.sketches.push(src);
        e.pick_group(vec![0, 1]);
        e.solid_action("pattern.path");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.choose_guide(
            0,
            Guide {
                binding: Some(Binding::curve(id, key, None)),
                title: "Линия эскиза".into(),
                line: vec![[0.; 3], [40., 0., 0.]],
                ..Guide::axis(0)
            },
            None,
        )?;
        f.v[0] = 24.;
        f.run(&mut e)?;
        let owner = e.doc.parts[2].spec.array_link().unwrap().owner;
        for len in [24, 60] {
            e.doc.sketches[0] = sketch(len)?;
            e.doc.solve_edited_inputs()?;
            assert_eq!(
                e.doc.parts[5].spec.array_link().unwrap().delta.t,
                [24., 0., 0.]
            );
            e.doc = crate::editor::File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
        }
        let mut short = e.doc.clone();
        short.sketches[0] = sketch(18)?;
        assert!(short.solve_edited_inputs().is_err());
        assert_eq!(
            short.parts[5].spec.array_link().unwrap().delta.t,
            [24., 0., 0.]
        );
        e.edit_pattern(owner)?;
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        f.pattern.both[0] = true;
        f.pattern.start = 30.;
        f.v[0] = 30.;
        f.run(&mut e)?;
        e.doc.sketches[0] = sketch(32)?;
        e.doc.solve_edited_inputs()?;
        assert_eq!(e.doc.pattern_rows(owner).len(), 8);
        for i in e.doc.pattern_rows(owner) {
            let link = e.doc.parts[i].spec.array_link().unwrap();
            assert_eq!(link.delta.t, [8. * link.cell[0] as f64, 0., 0.]);
        }
        Ok(())
    }

    #[test]
    fn pattern_closed_path_does_not_repeat_the_seed_and_transports_orientation() -> Result<()> {
        let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
        e.draft = None;
        e.solid_action("pattern.path");
        let mut f = e.sk_ui.solid.extra.take().unwrap();
        let q = [
            [0., 0., 0.],
            [8., 0., 0.],
            [8., 8., 0.],
            [0., 8., 0.],
            [0., 0., 0.],
        ];
        f.choose_guide(
            0,
            Guide {
                line: q.to_vec(),
                ..Guide::axis(0)
            },
            None,
        )?;
        f.count = 4;
        let poses = f.placements(&e.doc, 1)?;
        assert_eq!(poses.len(), 3);
        for (pose, p) in poses.iter().zip(&q[1..]) {
            assert_eq!(pose.t, *p);
            assert_eq!(pose.dir(XYZ[0]), XYZ[0]);
        }
        f.pattern.follow = true;
        let turns = f.placements(&e.doc, 1)?;
        assert!(length(add(turns[0].dir(XYZ[0]), XYZ[1], -1.)) < 1e-8);
        f.pattern.extent = false;
        f.v[0] = 11.;
        assert!(f.placements(&e.doc, 1).is_err());
        Ok(())
    }
}
