use super::tree::{icon, node};
use super::*;
use crate::editor::model_tree::Scope;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Branch(Scope),
    Group,
    Params,
    Image(usize),
    Stl(u64),
    Plane(Scope, usize),
    Datum(usize),
    Joint(usize, usize),
    Sketch(usize),
    Body(usize),
    Pattern(u64),
}
use self::Kind::{Body, Branch, Datum, Group, Image, Joint, Params, Plane, Sketch};
#[derive(Clone)]
struct Entry {
    kind: Kind,
    key: String,
    title: String,
    glyph: &'static str,
    shown: bool,
    grounded: bool,
    children: Vec<Entry>,
}
impl Entry {
    fn new(
        e: &Editor,
        kind: Kind,
        key: String,
        title: &str,
        glyph: &'static str,
        visible: bool,
    ) -> Self {
        let t = &e.doc.views.tree;
        Self {
            kind,
            title: t.title(&key, title),
            shown: t.visible(&key, visible),
            grounded: matches!(kind, Body(i) if e.doc.grounded(i)),
            key,
            glyph,
            children: vec![],
        }
    }
    fn walk(&self, out: &mut Vec<(Kind, String)>) {
        if self.children.is_empty() || matches!(self.kind, Branch(Scope::Component(_))) {
            out.push((self.kind, self.key.clone()));
        }
        for v in &self.children {
            v.walk(out);
        }
    }
    fn group(
        &mut self,
        e: &Editor,
        key: &str,
        name: &str,
        glyph: &'static str,
        children: Vec<Self>,
    ) {
        if children.is_empty() {
            return;
        }
        let mut g = Self::new(e, Group, format!("{}-{key}", self.key), name, glyph, true);
        g.shown = children.iter().any(|v| v.shown);
        g.children = children;
        self.children.push(g)
    }
    fn matches(&self, q: &str, filter: usize) -> bool {
        if q.is_empty() && filter == 0 {
            return true;
        }
        let ok = match filter {
            1 => self.shown,
            2 => !self.shown,
            _ => true,
        };
        (ok && self.title.to_lowercase().contains(q))
            || self.children.iter().any(|v| v.matches(q, filter))
    }
}
#[derive(Default)]
struct Objects {
    images: Vec<Entry>,
    planes: Vec<Entry>,
    joints: Vec<Entry>,
    sketches: Vec<Entry>,
    bodies: Vec<Entry>,
    patterns: Vec<Entry>,
    children: Vec<Scope>,
}
impl Editor {
    fn outline(&self) -> Entry {
        let d = &self.doc;
        let mut map: BTreeMap<Scope, Objects> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let joined = d.joined_stock();
        let scopes = d.body_scopes();
        for &id in d.views.tree.containers.keys() {
            for scope in d.path_to(Scope::Component(id)).into_iter().rev().skip(1) {
                if seen.insert(scope){map.entry(d.scope_parent(scope)).or_default().children.push(scope);}
            }
        }
        let patterns = d.parts.iter().filter_map(|p| {
            let id = p.spec.pattern_owner()?;
            if let Some(link) = p.spec.array_link() {
                Some((id, Some(link.definition.as_ref()?)))
            } else {
                (id == p.spec.model_id).then_some((id, None))
            }
        }).chain(d.views.empty_patterns.iter().map(|(&id, def)| (id, Some(def))));
        for (id, definition) in patterns {
            let group = &mut map.entry(Scope::Root).or_default().patterns;
            let (title, glyph) = match definition {
                Some(def) => (def.title(), match def.kind.as_str() {
                    "radial" => "radial",
                    "pattern.path" => "arrayPath",
                    _ => "array",
                }),
                None => ("По эскизу", "arrayPath"),
            };
            let name = format!("{} {}", title, group.len() + 1);
            let shown = d.pattern_rows(id).iter().any(|i| !d.hidden.contains(i));
            group.push(Entry::new(self, Kind::Pattern(id), format!("pattern-{id}"), &name, glyph, shown));
        }
        for (i, p) in d.parts.iter().enumerate() {
            if joined.contains(&p.spec.model_id) {
                continue;
            }
            let scope = scopes[i];
            for s in d.path_to(scope).into_iter().rev().skip(1) {
                if seen.insert(s) {
                    map.entry(d.scope_parent(s)).or_default().children.push(s);
                }
            }
            let key = format!("body-{}", p.spec.model_id);
            map.entry(scope).or_default().bodies.push(Entry::new(
                self,
                Body(i),
                key,
                &d.name(i),
                icon(p),
                !d.hidden.contains(&i),
            ));
            for (k, m) in p.spec.component.mates.iter().enumerate() {
                if m.is_internal() {
                    continue;
                }
                let owner = d.common_scope(scope, scopes[m.target]);
                let key = format!("mate-{}-{k}", p.spec.model_id);
                map.entry(owner).or_default().joints.push(Entry::new(
                    self,
                    Joint(i, k),
                    key,
                    &m.tree_name(k),
                    m.glyph(),
                    !m.info.hidden,
                ));
            }
        }
        for (i, img) in d.views.images.iter().enumerate() {
            let scope = img
                .body
                .and_then(|id| d.row_id(id))
                .map_or(Scope::Root, |j| scopes[j]);
            let name = if img.body.is_some() {
                "Декаль"
            } else {
                "Подложка"
            };
            map.entry(scope).or_default().images.push(Entry::new(
                self,
                Image(i),
                format!("image-{i}"),
                &format!("{name} {}", i + 1),
                "Image",
                true,
            ));
        }
        for (i, s) in d.sketches.iter().enumerate() {
            let owner = d.tree_sketch_scope(s.model_id);
            let name = format!("Эскиз {} · {}", i + 1, d.plane_name(s));
            map.entry(owner).or_default().sketches.push(Entry::new(
                self,
                Sketch(i),
                format!("sketch-{}", s.model_id),
                &name,
                "addsketch",
                self.sketch_overlay.visible(d, s.model_id),
            ));
        }
        if d.views.active_datums() > 0 {
            let mut owners = BTreeMap::new();
            for (i, p) in d.parts.iter().enumerate() {
                let ids = BTreeSet::from([p.spec.model_id]);
                for name in d.views.related_datums(&ids, None) {
                    owners
                        .entry(name)
                        .and_modify(|s| *s = d.common_scope(*s, scopes[i]))
                        .or_insert(scopes[i]);
                }
            }
            for (i, name) in d
                .views
                .datum_names()
                .take(d.views.active_datums())
                .enumerate()
            {
                let owner = owners.get(name).copied().unwrap_or(Scope::Root);
                let kind = d.views.datum_definition(i).map_or("", |v| v.0);
                let glyph = if kind.contains(".axis.") {
                    "axis3"
                } else if kind.contains(".point.") {
                    "point"
                } else {
                    "plane3"
                };
                map.entry(owner).or_default().planes.push(Entry::new(
                    self,
                    Datum(i),
                    format!("datum-{name}"),
                    name,
                    glyph,
                    true,
                ));
            }
        }
        fn branch(e: &Editor, map: &mut BTreeMap<Scope, Objects>, s: Scope) -> Entry {
            let mut objects = map.remove(&s).unwrap_or_default();
            let key = s.key();
            let title = if s == Scope::Root {
                e.active_name()
            } else {
                e.doc.scope_title(s)
            };
            let active=matches!(s, Scope::Component(id) if e.doc.views.tree.active==Some(id));
            let mut result = Entry::new(e, Branch(s), key.clone(), &title, if active{"Check"}else{"Boxes"}, true);
            if let Scope::Component(id) = s {
                result.grounded = if e.doc.views.tree.containers.contains_key(&id) {
                    e.doc.views.tree.grounded.contains(&id)
                } else {
                    objects.bodies.iter().any(|b| b.grounded)
                };
            }
            let params = format!("{key}-params");
            if !e.doc.views.tree.removed.contains(&params) {
                result.children.push(Entry::new(
                    e,
                    Params,
                    params,
                    "Параметры документа",
                    "FileCog",
                    false,
                ));
            }
            result.group(e, "images", "Изображения", "Image", objects.images);
            let mut planes = vec![];
            for (j, name) in ["XY", "XZ", "YZ"].iter().enumerate() {
                let plane = format!("{key}-plane-{j}");
                if !e.doc.views.tree.removed.contains(&plane) {
                    planes.push(Entry::new(e, Plane(s, j), plane, name, "plane3", false));
                }
            }
            planes.append(&mut objects.planes);
            result.group(e, "planes", "Плоскости", "plane3", planes);
            result.group(e, "joints", "Соединения", "joint3", objects.joints);
            result.group(e, "sketches", "Эскизы", "addsketch", objects.sketches);
            if s == Scope::Root {
                let meshes = e.doc.views.meshes.iter().map(|m|
                    Entry::new(e, Kind::Stl(m.id), m.key(), &m.name, "mesh", true)
                ).collect();
                result.group(e, "stl", "Сетки STL", "mesh", meshes);
            }
            result.group(e, "patterns", "Массивы", "array", objects.patterns);
            result.group(e, "bodies", "Тела", "box", objects.bodies);
            let nested = objects
                .children
                .into_iter()
                .map(|child| branch(e, map, child))
                .collect();
            result.group(e, "components", "Компоненты", "Boxes", nested);
            result.shown = result.children.iter().any(|v| v.shown);
            result
        }
        branch(self, &mut map, Scope::Root)
    }
}

#[derive(Default)]
pub(super) struct Browser {
    pub(super) dialog: Option<Dialog>,
    focus: String,
    last_click: Option<(String, f64)>,
    expanded: BTreeSet<String>,
}
pub(super) struct Dialog {
    entry: Entry,
    name: String,
    delete: bool,
    first: bool,
    revision: u64,
    error: String,
}
enum Action {
    Ground(bool),
    Select(bool),
    SketchOnPlane,
    Edit,
    Toggle(bool),
    Rename,
    Delete,
    Expand(bool),
    Command(&'static str),
    Restore,
    Convert,
    JointStart,
    Activate(Option<u64>),
}
impl Editor {
    pub(super) fn model_outline(&mut self, ui: &mut Ui, h: f32) {
        self.configuration_switch(ui);
        let q = self.sk_ui.query.trim().to_lowercase();
        let list = self.outline();
        self.outline_row(ui, h, &list, 0, &q);
    }
    fn outline_row(&mut self, ui: &mut Ui, h: f32, row: &Entry, depth: usize, q: &str) {
        let filter = self.sk_ui.solid.filter;
        if depth != 0 && !row.matches(q, filter) {
            return;
        }
        let branch = !row.children.is_empty();
        let default_closed =
            row.key.ends_with("-planes") || matches!(row.kind,Branch(s) if s!=Scope::Root);
        let open = !q.is_empty()
            || filter != 0
            || if default_closed {
                self.sk_ui.solid.browser.expanded.contains(&row.key)
            } else {
                !self.sk_ui.solid.closed.contains(&row.key)
            };
        let active = match row.kind {
            Body(i) => self.body_highlighted(i),
            Joint(i, k) => self.assembly.placement.active == Some((i, k)),
            _ => self.sk_ui.solid.browser.focus == row.key,
        };
        let (res, eye) = ui
            .push_id(&row.key, |ui| {
                node(
                    ui,
                    depth,
                    row.glyph,
                    &row.title,
                    branch.then_some(open),
                    (row.kind == Group).then_some(row.children.len()),
                    Some(row.shown),
                    active,
                    row.grounded,
                    h,
                )
            })
            .inner;
        if let Some(issue)=self.missing_binding() {
            let owner=issue.key[0];
            if matches!(row.kind,Body(i) if self.doc.parts[i].spec.model_id==owner)
                || matches!(row.kind,Joint(i,k) if self.doc.parts[i].spec.model_id==owner && matches!(issue.slot,binding::Slot::Mate(j,_,_) if j==k))
                || matches!(row.kind,Kind::Pattern(id) if id==owner)
                || matches!(row.kind,Sketch(i) if self.doc.sketches[i].model_id==owner) {
                ui.painter().rect_filled(res.rect,4.,Color32::from_rgba_unmultiplied(240,75,15,37));
                ui.painter().vline(res.rect.left()+2.,res.rect.y_range(),Stroke::new(3.,Color32::from_rgb(226,76,15)));
            }
        }
        let mut act = None;
        let arrow = res.interact_pointer_pos().is_some_and(|p| {
            p.x < res.rect.left()
                + 26.
                + (if ui.available_width() < 250. {
                    10.
                } else {
                    14.
                }) * depth.min(5) as f32
        });
        let last = &mut self.sk_ui.solid.browser.last_click;
        if eye || res.secondary_clicked() {
            *last = None;
            if eye {
                act = Some(Action::Toggle(!row.shown));
            }
        } else if res.clicked() {
            let time = ui.input(|s| s.time);
            let name_click = !(branch && arrow);
            let again = name_click
                && last
                    .as_ref()
                    .is_some_and(|(key, t)| *key == row.key && time - *t <= 0.35);
            *last = (name_click && !again).then(|| (row.key.clone(), time));
            act = Some(if again && matches!(row.kind, Kind::Pattern(_)) {
                Action::Edit
            } else if again {
                Action::Rename
            } else if branch && (arrow || row.kind == Group) {
                Action::Expand(!open)
            } else {
                Action::Select(ui.input(|i| i.modifiers.command))
            });
        }
        res.context_menu(|ui| {
            ui.set_min_width(196.);
            let mut cmd = |ui: &mut Ui, label: &str, v: Action| {
                if ui.button(label).clicked() {
                    act = Some(v);
                    ui.close_menu();
                }
            };
            if branch {
                cmd(
                    ui,
                    if open {
                        "Свернуть"
                    } else {
                        "Развернуть"
                    },
                    Action::Expand(!open),
                );
            }
            if !matches!(row.kind, Group) {
                cmd(ui, "Выбрать", Action::Select(false));
            }
            if matches!(row.kind, Branch(Scope::Component(_)))
                || matches!(row.kind, Body(i) if !matches!(self.doc.body_scope(i), Scope::Component(_)))
            {
                cmd(ui, if row.grounded { "Открепить" } else { "Закрепить" }, Action::Ground(!row.grounded));
            }
            match row.kind {
                Kind::Pattern(_) => cmd(ui, "Редактировать массив", Action::Edit),
                Body(i) => {
                    if self.doc.parts[i].spec.pattern_owner().is_some() {
                        cmd(ui, "Редактировать массив", Action::Edit);
                    }
                    cmd(ui, "Свойства", Action::Command("properties"));
                    cmd(ui, "Настроить конфигурации", Action::Command("variants"));
                    if let Some(pull) = &self.doc.parts[i].spec.pull {
                        cmd(ui, if pull.is_revolve() { "Изменить вращение" } else { "Изменить выдавливание" }, Action::Edit);
                    }
                    if self.doc.body_scope(i) == Scope::Root {
                        cmd(ui, "Создать компонент из тела", Action::Convert);
                    }
                    cmd(ui, "Соединение по месту", Action::JointStart);
                    cmd(ui, "Переместить или копировать", Action::Command("move"));
                    cmd(ui, "Внешний вид", Action::Command("paint"));
                    cmd(ui, "История операций", Action::Command("history"));
                }
                Branch(s) => {
                    if let Scope::Component(id)=s && self.doc.views.tree.containers.contains_key(&id){
                        cmd(ui,"Активировать компонент",Action::Activate(Some(id)));
                    }
                    if self.doc.views.tree.active.is_some(){cmd(ui,"Активировать документ",Action::Activate(None));}
                    if s != Scope::Root {
                        cmd(ui, "Соединение по месту", Action::JointStart);
                    }
                    cmd(ui, "Параметры документа", Action::Command("params"));
                    cmd(ui, "Таблица конфигураций", Action::Command("config"));
                    if !self.doc.views.tree.removed.is_empty() {
                        cmd(ui, "Восстановить системные узлы", Action::Restore);
                    }
                }
                Joint(i, k) => {
                    cmd(ui, "Изменить соединение", Action::Edit);
                    if !self.doc.grounded(i) && self.doc.parts[i].spec.component.mates[k].has_angle() {
                        cmd(ui, "Задать угол поворота", Action::Command("joint_angle"));
                    }
                    if !self.doc.grounded(i) && self.doc.parts[i].spec.component.mates[k].draggable() {
                        cmd(ui, "Привод соединений", Action::Command("drive"));
                    }
                }
                Kind::Stl(_) => cmd(ui, "STL в твёрдое тело…", Action::Command("meshbody")),
                Sketch(_) => cmd(ui, "Редактировать эскиз", Action::Edit),
                Datum(i) => {
                    if self.doc.construction_geometry(i, 1.).is_some_and(|g| g.0 == b'p') {
                        cmd(ui, "Эскиз на плоскости", Action::SketchOnPlane);
                    }
                    cmd(ui, "Редактировать построение", Action::Edit);
                }
                Params => cmd(ui, "Изменить параметры", Action::Edit),
                Plane(..) => cmd(ui, "Вид по нормали", Action::Edit),
                _ => {}
            }
            ui.separator();
            cmd(
                ui,
                if row.shown {
                    "Скрыть"
                } else {
                    "Показать"
                },
                Action::Toggle(!row.shown),
            );
            if branch {
                cmd(ui, "Показать всё", Action::Toggle(true));
            }
            cmd(ui, "Переименовать", Action::Rename);
            cmd(ui, "Удалить", Action::Delete);
        });
        if let Some(action) = act {
            self.sk_ui.solid.browser.focus = row.key.clone();
            if let Err(e) = self.tree_action(row, action, default_closed) {
                self.message = e.to_string();
            }
        }
        if row.kind == Params && row.shown {
            ui.indent(&row.key, |ui| {
                ui.small("Единицы длины · мм");
                for v in &self.doc.variables {
                    ui.small(format!("{} = {} {}", v.name, v.expression, v.unit));
                }
            });
        }
        if open {
            let child_q = if q.is_empty() || row.title.to_lowercase().contains(q) {
                ""
            } else {
                q
            };
            for child in &row.children {
                self.outline_row(ui, h, child, depth + 1, child_q);
            }
        }
    }
    fn tree_action(&mut self, row: &Entry, action: Action, collapsed: bool) -> Result<()> {
        match action {
            Action::Ground(fixed) => {
                let mut d = self.doc.clone();
                match row.kind {
                    Branch(s @ Scope::Component(_)) => d.set_grounded(s, None, fixed)?,
                    Body(i) => d.set_grounded(Scope::Root, Some(i), fixed)?,
                    _ => return Err("Выберите компонент".into()),
                }
                self.message.clear();
                self.change(d);
            }
            Action::Activate(id)=>{
                let mut d=self.doc.clone();
                d.views.tree.active=id;
                self.change(d);
            }
            Action::Expand(show) => {
                let set = if collapsed {
                    &mut self.sk_ui.solid.browser.expanded
                } else {
                    &mut self.sk_ui.solid.closed
                };
                if show == collapsed {
                    set.insert(row.key.clone());
                } else {
                    set.remove(&row.key);
                }
            }
            Action::Toggle(show) => self.set_tree_visibility(row, show)?,
            Action::SketchOnPlane => {
                if let Datum(i) = row.kind {
                    let name = self.doc.views.datum_names().nth(i)
                        .ok_or("Плоскость недоступна")?.to_owned();
                    self.start_plane_sketch(&name);
                }
            }
            Action::Rename | Action::Delete => {
                self.sk_ui.solid.browser.dialog = Some(Dialog {
                    entry: row.clone(),
                    name: row.title.clone(),
                    delete: matches!(action, Action::Delete),
                    first: true,
                    revision: self.doc.revision,
                    error: String::new(),
                });
            }
            Action::Select(add) => match row.kind {
                Kind::Pattern(id) => {
                    let mut rows = self.doc.pattern_rows(id);
                    rows.retain(|i| !self.doc.hidden.contains(i));
                    self.pick_group(rows);
                }
                Body(i) => {
                    if self.placing() {
                        self.choose_member(i);
                    } else if !self.doc.hidden.contains(&i) {
                        self.nav.pick(self.doc.selected, i, add);
                        self.doc.selected = Some(i);
                        self.face = None;
                        self.nav.hit = None;
                        self.texture = None;
                    }
                }
                Branch(s) => {
                    let mut rows = self.doc.scope_rows(s);
                    if self.placing() {
                        if let Some(&j) = rows.first() {
                            self.choose_member(j);
                        }
                    } else {
                        rows.retain(|i| !self.doc.hidden.contains(i));
                        if add {
                            rows.extend(self.selected_bodies());
                            rows.sort_unstable();
                            rows.dedup();
                        }
                        self.pick_group(rows);
                    }
                }
                Joint(i, k) => self.select_mate(i, k, false),
                Sketch(i) if self.pull.is_some() => self.switch_pull_sketch(i),
                _ => {}
            },
            Action::Edit => match row.kind {
                Kind::Pattern(id) => self.edit_pattern(id)?,
                Joint(i, k) => self.select_mate(i, k, true),
                Sketch(i) => self.edit_saved_sketch(i),
                Datum(i) => self.edit_tree_datum(i),
                Plane(s, k) => {
                    let (p, axes) = self.doc.tree_frame(s);
                    self.focus_normal(p.map(|x| x as f32), axes[[2, 1, 0][k]].map(|x| x as f32));
                }
                Body(i) => {
                    if let Some(owner) = self.doc.parts[i].spec.pattern_owner() {
                        self.edit_pattern(owner)?;
                    } else {
                        self.begin_pull(Some((i, None)));
                    }
                }
                Params => self.solid_action("params"),
                _ => {}
            },
            Action::Restore => {
                let mut d = self.doc.clone();
                d.views.tree.removed.clear();
                self.change(d);
            }
            Action::Convert => {
                if let Body(i) = row.kind {
                    let mut d = self.doc.clone();
                    let id = d.parts[i].spec.model_id;
                    d.views.tree.instances.insert(id);
                    self.change(d);
                }
            }
            Action::JointStart => {
                let i = match row.kind {
                    Body(i) => Some(i),
                    Branch(s) => self.doc.scope_rows(s).first().copied(),
                    _ => None,
                };
                self.solid_action("inplace");
                if let Some(i) = i {
                    self.choose_member(i);
                }
            }
            Action::Command(key @ ("drive" | "joint_angle")) if matches!(row.kind,Joint(..)) => {
                if let Joint(i,k)=row.kind {
                    self.select_mate(i,k,false);
                    self.solid_action(key);
                }
            }
            Action::Command("variants") => {
                if let Body(i) = row.kind {
                    self.open_configuration("variants",Some(self.doc.parts[i].spec.model_id));
                }
            }
            Action::Command("meshbody") => {
                if let Kind::Stl(id) = row.kind {
                    self.start_exchange("meshbody", None, Some(id));
                }
            }
            Action::Command(key) => {
                if let Body(i) | Joint(i, _) = row.kind {
                    self.pick_group(vec![i]);
                }
                self.solid_action(key)
            }
        }
        Ok(())
    }
    pub(in crate::editor) fn selected_stl(&self) -> Option<u64> {
        self.doc.views.meshes.iter().find(|m| m.key() == self.sk_ui.solid.browser.focus).map(|m| m.id)
    }
    fn set_tree_visibility(&mut self, row: &Entry, show: bool) -> Result<()> {
        let mut d = self.doc.clone();
        let mut leaves = vec![];
        row.walk(&mut leaves);
        let mut touched = false;
        for (kind, key) in leaves {
            match kind {
                Branch(_) => {}
                Kind::Pattern(id) => {
                    for i in d.pattern_rows(id) {
                        d.hidden.retain(|&j| j != i);
                        if !show { d.hidden.push(i); }
                    }
                }
                Body(i) => {
                    d.hidden.retain(|&j| j != i);
                    if !show {
                        d.hidden.push(i);
                    }
                }
                Joint(i, k) => {
                    let mut spec = d.parts[i].spec.clone();
                    spec.component.mates[k].info.hidden = !show;
                    d.parts[i] = Rc::new(spec.make()?);
                }
                Plane(..) | Params if matches!(row.kind, Branch(_)) => {
                    if !show {
                        d.views.tree.shown.insert(key, false);
                    }
                }
                _ => {
                    if matches!(kind, Datum(_) | Plane(..)) && show {
                        touched = true;
                    }
                    d.views.tree.shown.insert(key, show);
                }
            }
        }
        if d.selected.is_none_or(|i| d.hidden.contains(&i)) {
            d.selected = (0..d.parts.len()).find(|i| !d.hidden.contains(i));
        }
        if touched {
            self.reveal_tree_planes();
        }
        self.solo = false;
        self.change(d);
        Ok(())
    }
    fn rename_entry(&mut self, row: &Entry, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
            return Err("Введите название от 1 до 100 символов".into());
        }
        let mut d = self.doc.clone();
        match row.kind {
            Body(i) => {
                let mut s = d.parts[i].spec.clone();
                s.component.name = name.into();
                d.parts[i] = Rc::new(s.make()?);
            }
            Joint(i, k) => {
                let mut s = d.parts[i].spec.clone();
                s.component.mates[k].info.name = name.into();
                d.parts[i] = Rc::new(s.make()?);
            }
            Datum(i) => d.views.tree_datum_name(i, name)?,
            Branch(Scope::Folder(id)) => d.views.build.rename_tree_folder(id, name)?,
            _ => {
                d.views.tree.labels.insert(row.key.clone(), name.into());
            }
        }
        d.solve()?;
        self.change(d);
        Ok(())
    }
    fn delete_entry(&mut self, row: &Entry) -> Result<()> {
        let mut d = self.doc.clone();
        let mut leaves = vec![];
        row.walk(&mut leaves);
        let mut bodies = BTreeSet::new();
        let mut mates = BTreeSet::new();
        let mut images = BTreeSet::new();
        let mut datums = BTreeSet::new();
        let mut sketches = BTreeSet::new();
        for (kind, key) in leaves {
            d.views.tree.forget(&key);
            match kind {
                Branch(Scope::Component(id)) if d.views.tree.containers.contains_key(&id)=>{
                    d.views.tree.containers.remove(&id);
                    d.views.tree.grounded.remove(&id);
                    d.views.tree.owners.retain(|_,owner| *owner!=id);
                    if d.views.tree.active==Some(id){d.views.tree.active=None;}
                }
                Kind::Pattern(id) => {
                    d.views.empty_patterns.remove(&id);
                    bodies.extend(d.pattern_rows(id));
                }
                Body(i) => {
                    bodies.insert(i);
                }
                Kind::Stl(id) => d.views.meshes.retain(|m| m.id != id),
                Image(i) => {
                    images.insert(i);
                }
                Joint(i, k) => {
                    mates.insert((i, k));
                }
                Sketch(i) => {
                    sketches.insert(i);
                }
                Datum(i) => {
                    datums.insert(i);
                }
                Plane(..) | Params if !matches!(row.kind, Branch(_)) => {
                    d.views.tree.removed.insert(key);
                }
                _ => {}
            }
        }
        d.views.tree.forget(&row.key);
        if !bodies.is_empty() {
            for (i, p) in d.parts.iter().enumerate() {
                for (k, m) in p.spec.component.mates.iter().enumerate() {
                    if bodies.contains(&i) || bodies.contains(&m.target) {
                        mates.insert((i, k));
                    }
                }
            }
            for (i, img) in d.views.images.iter().enumerate() {
                if img
                    .body
                    .and_then(|id| d.row_id(id))
                    .is_some_and(|j| bodies.contains(&j))
                {
                    images.insert(i);
                }
            }
        }
        if !mates.is_empty() {
            d.drop_tree_mates(&self.doc, &mates.into_iter().collect::<Vec<_>>())?;
        }
        for k in images.into_iter().rev() {
            d.tree_image_removed(k);
        }
        if !bodies.is_empty() {
            for &i in &bodies {
                let id = d.parts[i].spec.model_id;
                d.views.tree.instances.remove(&id);
                d.views.tree.forget(&Scope::Component(id).key());
            }
            d.erase_bodies(&bodies.into_iter().collect::<Vec<_>>())?;
            d.selected = (0..d.parts.len()).find(|i| !d.hidden.contains(i));
        }
        for k in sketches.into_iter().rev() {
            let id = d.sketches[k].model_id;
            if d.used_by_body(id) {
                return Err(
                    "Эскиз используется телом. Сначала отсоедините его или удалите зависимое тело."
                        .into(),
                );
            }
            d.views.supports.remove(&id);
            d.sketches.remove(k);
        }
        for k in datums.into_iter().rev() {
            d.views.remove_support(k)?;
        }
        d.sync_sequence(&self.doc);
        d.sync_build(&self.doc);
        d.solve()?;
        d.check_build()?;
        self.change(d);
        Ok(())
    }
    pub(super) fn tree_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.sk_ui.solid.browser.dialog.take() else {
            return;
        };
        if dlg.revision != self.doc.revision {
            return;
        }
        let mut open = true;
        let mut ok = !dlg.delete && ctx.input(|i| i.key_pressed(Key::Enter));
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        Window::new(if dlg.delete{"Удалить из дерева"}else{"Переименовать"}).open(&mut open)
            .anchor(Align2::CENTER_CENTER,Vec2::ZERO).collapsible(false).resizable(false)
            .show(ctx,|ui|{
            ui.set_width(325.);
            if dlg.delete{
                ui.strong(&dlg.entry.title);
                ui.label(match dlg.entry.kind{
                    Params|Plane(..)=>"Системный узел можно восстановить из меню документа. Базовые координаты и формулы сохранятся.",
                    Group|Branch(_)=>"Удалить содержимое этого раздела и связанные соединения? Действие можно отменить.",
                    Body(_)=>"Удалить тело и его соединения?",
                    _=>"Удалить выбранный объект?",
                });
            }else{
                let mut response=TextEdit::singleline(&mut dlg.name).desired_width(325.).show(ui);
                if dlg.first{
                    response.response.request_focus();
                    response.state.cursor.set_char_range(Some(eframe::egui::text::CCursorRange::two(
                        eframe::egui::text::CCursor::new(0),eframe::egui::text::CCursor::new(dlg.name.chars().count()))));
                    response.state.store(ctx,response.response.id);
                    dlg.first=false;
                }
            }
            if !dlg.error.is_empty(){ui.colored_label(Color32::from_rgb(192,45,41),&dlg.error);}
            ui.horizontal(|ui|{
                ok|=ui.button(if dlg.delete{"Удалить"}else{"Сохранить"}).clicked();
                cancel|=ui.button("Отмена").clicked();
            });
        });
        if !open || cancel {
            return;
        }
        if ok {
            let result = if dlg.delete {
                self.delete_entry(&dlg.entry)
            } else {
                self.rename_entry(&dlg.entry, &dlg.name)
            };
            match result {
                Ok(()) => {
                    self.message.clear();
                    return;
                }
                Err(e) => dlg.error = e.to_string(),
            }
        }
        self.sk_ui.solid.browser.dialog = Some(dlg);
    }
}

#[cfg(test)]
#[test]
fn sketch_on_datum_from_context_menu() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.doc = e.datum_trial("plane.offset", json!({"base":"YZ","offset":12}), None)?;
    let tree = e.outline();
    let row = tree.children.iter().flat_map(|group| &group.children)
        .find(|row| matches!(row.kind, Datum(0))).unwrap();
    e.tree_action(row, Action::SketchOnPlane, false)?;
    let d = e.draft.as_ref().unwrap();
    assert_eq!(d.support_name.as_deref(), Some(row.title.as_str()));
    assert_eq!(d.spec.mount, Some(e.doc.datum_planes().next().unwrap().1));
    Ok(())
}

#[cfg(test)]
#[test]
fn tree_browser_recursive_sections_and_commands() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.load_placed_sample()?;
    let sections = |r: &Entry| {
        r.children
            .iter()
            .map(|n| n.title.clone())
            .collect::<Vec<_>>()
    };
    let tree = e.outline();
    assert_eq!(
        sections(&tree),
        ["Параметры документа", "Плоскости", "Компоненты"]
    );
    let components = &tree.children[2];
    let plate = &components.children[1];
    assert_eq!(
        sections(plate),
        ["Параметры документа", "Плоскости", "Тела"]
    );
    e.rename_entry(plate, "Рычаг")?;
    e.set_tree_visibility(plate, false)?;
    assert_eq!(e.doc.hidden, vec![1]);
    e.doc = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    assert_eq!(e.outline().children[2].children[1].title, "Рычаг");
    e.set_tree_visibility(plate, true)?;
    assert!(e.doc.hidden.is_empty());
    e.delete_entry(plate)?;
    assert_eq!(e.doc.parts.len(), 1);
    e.delete_entry(&e.outline().children[2])?;
    assert_eq!(sections(&e.outline()), ["Параметры документа", "Плоскости"]);
    e.travel(false);
    assert_eq!(e.doc.parts.len(), 1);
    Ok(())
}

#[cfg(test)]
#[test]
fn tree_browser_recursive_pattern_commands() -> Result<()> {
    let mut e = Editor::new(Studio::new(crate::build(crate::Plate::SAMPLE)?));
    e.draft = None;
    e.doc = Document::default();
    for key in ["base", "array"] {
        e.solid_action(key);
        e.sk_ui.solid.extra.take().unwrap().run(&mut e)?;
    }
    let tree = e.outline();
    let group = tree.children.iter().find(|r| r.title == "Массивы").unwrap();
    assert_eq!(group.children.len(), 1);
    let entry = &group.children[0];
    e.rename_entry(entry, "Опоры")?;
    e.set_tree_visibility(entry, false)?;
    assert_eq!(e.doc.hidden, vec![1, 2]);
    e.set_tree_visibility(entry, true)?;
    assert!(e.doc.hidden.is_empty());
    let owner = e.doc.parts[1].spec.model_id;
    let item = tree.children.iter().find(|r| r.title == "Тела").unwrap()
        .children.iter().find(|r| r.kind == Body(2)).unwrap();
    e.tree_action(item, Action::Edit, false)?;
    assert_eq!(e.editing_pattern(), Some(owner));
    e.cancel_body_command();
    e.delete_entry(entry)?;
    assert_eq!(e.doc.parts.len(), 1);
    assert!(!e.outline().children.iter().any(|r| r.title == "Массивы"));
    e.travel(false);
    assert_eq!(e.doc.parts.len(), 3);
    let group = e.outline().children.into_iter().find(|r| r.title == "Массивы").unwrap();
    assert_eq!(group.children[0].title, "Опоры");
    Ok(())
}
