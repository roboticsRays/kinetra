//! Logical component hierarchy, shared by the model tree and the joint picker.
//! Browser preferences are saved with the document, not with the window.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::editor) struct Settings {
    pub labels: BTreeMap<String, String>,
    pub shown: BTreeMap<String, bool>,
    pub removed: BTreeSet<String>,
    pub instances: BTreeSet<u64>,
}
impl Settings {
    pub fn empty(&self) -> bool {
        self.labels.is_empty()
            && self.shown.is_empty()
            && self.removed.is_empty()
            && self.instances.is_empty()
    }
    pub fn visible(&self, key: &str, default: bool) -> bool {
        self.shown.get(key).copied().unwrap_or(default)
    }
    pub fn title(&self, key: &str, default: &str) -> String {
        self.labels
            .get(key)
            .cloned()
            .unwrap_or_else(|| default.into())
    }
    pub fn forget(&mut self, key: &str) {
        self.labels.remove(key);
        self.shown.remove(key);
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(in crate::editor) enum Scope {
    Root,
    Folder(u64),
    Component(u64),
}
use Scope::*;
impl Scope {
    pub fn key(self) -> String {
        match self {
            Root => "root".into(),
            Folder(id) => format!("group-{id}"),
            Component(id) => format!("component-{id}"),
        }
    }
}
impl Document {
    pub(in crate::editor) fn row_id(&self, id: u64) -> Option<usize> {
        self.parts.iter().position(|p| p.spec.model_id == id)
    }
    pub(in crate::editor) fn body_scope(&self, i: usize) -> Scope {
        let s = &self.parts[i].spec;
        if s.component.source.is_some()
            && let Ok(rows) = self.occurrence(i)
            && let Some(&j) = rows.first()
        {
            return Component(self.parts[j].spec.model_id);
        }
        let folder = self.views.build.model_group(s.model_id);
        if s.parent_row().is_some()
            || self.parts.iter().any(|b| b.spec.parent_row() == Some(i))
            || self.views.tree.instances.contains(&s.model_id)
            || (folder.is_none() && !s.component.group.is_empty())
        {
            Component(s.model_id)
        } else {
            folder.map_or(Root, |(g, _)| Folder(g))
        }
    }
    pub(in crate::editor) fn scope_parent(&self, scope: Scope) -> Scope {
        match scope {
            Component(id) => {
                if let Some(i) = self.row_id(id)
                    && let Some(j) = self.parts[i].spec.parent_row()
                {
                    return Component(self.parts[j].spec.model_id);
                }
                self.views
                    .build
                    .model_group(id)
                    .map_or(Root, |(g, _)| Folder(g))
            }
            Folder(g) => self
                .views
                .build
                .tree_folder(g)
                .and_then(|v| v.1)
                .map_or(Root, Folder),
            Root => Root,
        }
    }
    pub(in crate::editor) fn path_to(&self, mut s: Scope) -> Vec<Scope> {
        let mut path = vec![];
        while s != Root && !path.contains(&s) {
            path.push(s);
            s = self.scope_parent(s);
        }
        path.push(Root);
        path
    }
    pub(in crate::editor) fn scope_title(&self, s: Scope) -> String {
        let title = match s {
            Root => "Документ".into(),
            Component(id) => self.row_id(id).map(|i| self.name(i)).unwrap_or_default(),
            Folder(g) => self
                .views
                .build
                .tree_folder(g)
                .map_or_else(String::new, |f| f.0.to_owned()),
        };
        self.views.tree.title(&s.key(), &title)
    }
    pub(in crate::editor) fn scope_rows(&self, s: Scope) -> Vec<usize> {
        (0..self.parts.len())
            .filter(|&j| self.path_to(self.body_scope(j)).contains(&s))
            .collect()
    }
    pub(in crate::editor) fn component_set(&self, i: usize) -> Vec<usize> {
        if i >= self.parts.len() {
            return vec![];
        }
        match self.body_scope(i) {
            Root => vec![i],
            s => self.scope_rows(s),
        }
    }
    pub(in crate::editor) fn component_title(&self, i: usize) -> String {
        if i >= self.parts.len() {
            return "Компонент не найден".into();
        }
        match self.body_scope(i) {
            Root => self.name(i),
            s => self.scope_title(s),
        }
    }
    pub(in crate::editor) fn common_scope(&self, a: Scope, b: Scope) -> Scope {
        let p = self.path_to(b);
        self.path_to(a)
            .into_iter()
            .find(|k| p.contains(k))
            .unwrap_or(Root)
    }
    pub(in crate::editor) fn tree_sketch_scope(&self, id: u64) -> Scope {
        self.parts
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.spec.shared == Some(id)
                    || b.spec
                        .features
                        .iter()
                        .any(|f| f.pull.as_ref().and_then(|x| x.source) == Some(id))
            })
            .map(|(i, _)| self.body_scope(i))
            .reduce(|a, b| self.common_scope(a, b))
            .unwrap_or(Root)
    }
    pub(in crate::editor) fn tree_image_removed(&mut self, i: usize) {
        self.views.images.remove(i);
        let t = &mut self.views.tree;
        t.forget(&format!("image-{i}"));
        for k in i..self.views.images.len() {
            let old = format!("image-{}", k + 1);
            let key = format!("image-{k}");
            if let Some(v) = t.labels.remove(&old) {
                t.labels.insert(key.clone(), v);
            }
            if let Some(v) = t.shown.remove(&old) {
                t.shown.insert(key, v);
            }
        }
    }
}

impl Document {
    pub(in crate::editor) fn tree_frame(&self, s: Scope) -> ([f64; 3], [[f64; 3]; 3]) {
        if s != Root
            && let Some(&j) = self.scope_rows(s).first()
        {
            let [x, y, z, t] = self.parts[j].spec.component.pose.frame();
            return (t, [x, y, z]);
        }
        self.local_frame()
    }
}
impl Editor {
    pub(in crate::editor) fn paint_tree_planes(
        &self,
        p: &Painter,
        r: Rect,
        sketch: Option<&view::Projection>,
    ) {
        let t = &self.doc.views.tree;
        if !t
            .shown
            .iter()
            .any(|(key, on)| *on && key.contains("-plane-"))
        {
            return;
        }
        let scene;
        let proj = if let Some(s) = sketch {
            s
        } else {
            scene = self.scene_projection(r).unwrap_or_else(|| {
                view::Projection::new(self.camera, r.size().into(), [-40.; 3], [40.; 3])
            });
            &scene
        };
        let mut scopes = BTreeSet::from([Root]);
        for i in 0..self.doc.parts.len() {
            scopes.extend(self.doc.path_to(self.doc.body_scope(i)));
        }
        for scope in scopes {
            for (k, (u, v, name)) in [(0, 1, "XY"), (0, 2, "XZ"), (1, 2, "YZ")]
                .into_iter()
                .enumerate()
            {
                let key = format!("{}-plane-{k}", scope.key());
                if !t.visible(&key, false) || t.removed.contains(&key) {
                    continue;
                }
                let (o, b) = self.doc.tree_frame(scope);
                let pt = |a: f64, c: f64| {
                    let [x, y, _] = proj.point(std::array::from_fn(|m| {
                        (o[m] + a * b[u][m] + c * b[v][m]) as f32
                    }));
                    r.min + vec2(x, y)
                };
                let pts = vec![pt(-30., -30.), pt(30., -30.), pt(30., 30.), pt(-30., 30.)];
                p.add(eframe::egui::Shape::convex_polygon(
                    pts,
                    Color32::from_rgba_unmultiplied(255, 172, 26, 40),
                    Stroke::new(1.3, Color32::from_rgb(241, 147, 18)),
                ));
                p.text(
                    pt(-28., 28.),
                    Align2::LEFT_TOP,
                    t.title(&key, name),
                    FontId::proportional(13.),
                    Color32::from_rgb(171, 88, 0),
                );
            }
        }
    }
}
