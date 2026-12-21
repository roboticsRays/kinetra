//! Values copied out of a sketch. Never replay a second, nested command journal.
use super::*;
use cad_values::Vec2;
use solidcraft_engine::cmd::sketch_clipboard::{ClipConstraint, ClipCurve, ClipGroup, SketchClip};

// The engine exposes its clipboard but does not serialize it. Mirror just the
// editable geometry, leaving behind selection state and references outside it.
macro_rules! record {
    ($name:ident, $engine:ident, { $($field:ident : $ty:ty),+ $(,)? }) => {
        #[derive(Clone, PartialEq, Serialize, Deserialize)]
        struct $name { $($field:$ty),+ }
        impl From<&$engine> for $name {
            fn from(r:&$engine) -> Self { Self { $($field:r.$field.clone()),+ } }
        }
        impl From<&$name> for $engine {
            fn from(r:&$name) -> Self { Self { $($field:r.$field.clone()),+ } }
        }
    }
}
record!(Curve, ClipCurve, {
    id:String, kind:sketch::CurveKind, construction:bool, centerline:bool,
    reversed:bool, infinite:bool, spline_handle_of:Option<String>, spline_control_polygon_of:Option<String>
});
record!(Constraint, ClipConstraint, {
    kind:sketch::ConstraintKind, param:Option<(String,String)>, driven:bool,
    text:Option<Vec2>, tolerance:Option<sketch::DimensionTolerance>, role:sketch::DimensionRole,
    count:Option<u32>
});
record!(Group, ClipGroup, {
    curves:Vec<usize>, axis:Option<usize>, scale:sketch::GroupScale, name:Option<String>,
    held:Vec<usize>, show_held:bool
});
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Snapshot {
    cut: bool,
    center: Vec2,
    extent: f64,
    points: Vec<Vec2>,
    point_ids: Vec<String>,
    curves: Vec<Curve>,
    constraints: Vec<Constraint>,
    groups: Vec<Group>,
    texts: Vec<(sketch::LinkSource, Option<usize>)>,
    lone: Vec<usize>,
    offsets: V,
}
impl Snapshot {
    pub(super) fn capture(s: &Session, clip: &SketchClip) -> Result<Rc<Self>> {
        let state = s.model.state();
        let sk = &state
            .sketch(s.active_sketch.ok_or("Нет эскиза")?)
            .ok_or("Нет геометрии")?
            .sketch;
        let has = |id: &String| clip.offsets.owns_output(id);
        let offsets = json!([
            sk.offsets
                .iter()
                .filter(|o| o.outputs.iter().any(has))
                .collect::<Vec<_>>(),
            sk.freeform_offsets
                .iter()
                .filter(|o| has(&o.output))
                .collect::<Vec<_>>(),
            sk.freeform_chain_offsets
                .iter()
                .filter(|o| o.outputs.iter().any(has))
                .collect::<Vec<_>>()
        ]);
        Ok(Rc::new(Self {
            cut: clip.sketch == u64::MAX,
            center: clip.center,
            extent: clip.extent,
            points: clip.points.clone(),
            point_ids: clip.point_ids.clone(),
            curves: clip.curves.iter().map(Curve::from).collect(),
            constraints: clip.constraints.iter().map(Constraint::from).collect(),
            groups: clip.groups.iter().map(Group::from).collect(),
            texts: clip.texts.clone(),
            lone: clip.lone.clone(),
            offsets,
        }))
    }
    pub(super) fn expressions(&self) -> impl Iterator<Item = &str> {
        self.constraints
            .iter()
            .filter_map(|c| Some(c.param.as_ref()?.0.as_str()))
    }
    pub(super) fn rename(&mut self, changes: &[(String, String)]) {
        for c in &mut self.constraints {
            if let Some((e, _)) = &mut c.param {
                *e = parameters::rewrite(e, changes);
            }
        }
    }
    pub(super) fn install(&self, s: &mut Session, pastes: u32) -> Result<()> {
        let n = self.points.len();
        let m = self.curves.len();
        if self.extent < 0.
            || self.point_ids.len() != n
            || self.lone.iter().any(|&i| i >= n)
            || self
                .curves
                .iter()
                .any(|c| c.kind.point_ids().iter().any(|&i| i >= n))
            || self.groups.iter().any(|g| {
                g.axis.iter().chain(&g.curves).any(|&i| i >= m)
                    || g.held.iter().any(|&i| i >= self.constraints.len())
            })
            || self.texts.iter().any(|(t, i)| {
                !matches!(t, sketch::LinkSource::Text { .. }) || i.is_some_and(|i| i >= m)
            })
            || self.constraints.iter().any(|c| {
                !c.kind
                    .clone()
                    .remap(&|i| (i < n).then_some(i), &|i| (i < m).then_some(i))
            })
        {
            return Err("Повреждены данные вставки".into());
        }
        let mut sk = sketch::Sketch::new();
        (sk.offsets, sk.freeform_offsets, sk.freeform_chain_offsets) =
            serde_json::from_value(self.offsets.clone())?;
        let ids = self.curves.iter().map(|c| c.id.as_str()).collect();
        s.sketch_clipboard = Some(SketchClip {
            sketch: if self.cut {
                u64::MAX
            } else {
                s.active_sketch.ok_or("Нет эскиза")?
            },
            center: self.center,
            extent: self.extent,
            pastes,
            points: self.points.clone(),
            point_ids: self.point_ids.clone(),
            curves: self.curves.iter().map(ClipCurve::from).collect(),
            constraints: self.constraints.iter().map(ClipConstraint::from).collect(),
            groups: self.groups.iter().map(ClipGroup::from).collect(),
            texts: self.texts.clone(),
            lone: self.lone.clone(),
            offsets: sk.offsets_among(&ids),
            ..Default::default()
        });
        Ok(())
    }
}
