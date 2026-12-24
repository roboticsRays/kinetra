//! Both 2D and 3D captions refer to the solver's parameter, not to the
//! formatted number (which may be rounded or carry a tolerance).
use super::*;
use eframe::egui::{
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use solidcraft_engine::doc::{Document as Design, expr::Kind};

pub(super) fn field(name: &str) -> Id {
    Id::new(("dimension_expression", name))
}

pub(super) fn preview(doc: &Design, name: &str, expression: &str) -> String {
    let angle = doc.eval(name, Kind::Angle).is_ok();
    let kind = if angle { Kind::Angle } else { Kind::Length };
    match doc.eval(&parameters::decimal(expression), kind) {
        Ok(v) if angle => format!("= {:.4}°", v.to_degrees()),
        Ok(v) => format!("= {v:.4} мм"),
        Err(_) => "Проверьте выражение и единицы".into(),
    }
}

fn focus(ctx: &Context, id: Id, state: &mut TextEditState, range: CCursorRange) {
    state.cursor.set_char_range(Some(range));
    state.clone().store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

fn insert(ctx: &Context, target: &str, text: &mut String, name: &str) {
    let id = field(target);
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let len = text.chars().count();
    let range = state
        .cursor
        .char_range()
        .map(|r| {
            let [a, b] = r.sorted();
            a.index..b.index
        })
        .unwrap_or(0..len);
    let byte = |i| text.char_indices().nth(i).map_or(text.len(), |(n, _)| n);
    text.replace_range(byte(range.start)..byte(range.end), name);
    let caret = CCursor::new(range.start.min(len) + name.chars().count());
    focus(ctx, id, &mut state, CCursorRange::one(caret));
}

impl Studio2 {
    fn reference_field(&self) -> Option<&'static str> {
        let fields = self.fields();
        let key = *fields.get(self.entry.active % fields.len().max(1))?;
        // Never reinterpret a selection for a constraint or a measuring tool.
        (key == "size" || roles(&self.tool).contains(&key)).then_some(key)
    }

    pub(super) fn accepts_dimension_reference(&self) -> bool {
        self.editing.is_some() || self.reference_field().is_some()
    }

    pub(super) fn click_dimension(&mut self, ctx: &Context, id: String, double: bool) {
        let name = self
            .scene
            .dimensions_by_param
            .iter()
            .find_map(|(name, dim)| (*dim == id).then(|| name.clone()));
        let driving = self.scene.dimension_roles.get(&id) == Some(&false);
        if self.accepts_dimension_reference() {
            let Some(name) = name.filter(|_| driving) else {
                self.report = "Выберите управляющий размер".into();
                return;
            };
            if let Some((target, text)) = &mut self.editing {
                if target == &name {
                    self.report = "Размер не может ссылаться на себя".into();
                    return;
                }
                insert(ctx, target, text, &name);
            } else if let Some(key) = self.reference_field() {
                let mut text = self.expression(key).to_owned();
                let caret = self.entry.caret.unwrap_or_else(|| {
                    text.clear();
                    0
                });
                let pos = caret.min(text.len());
                if !text.is_char_boundary(pos) || text.len() + name.len() > 4096 {
                    return;
                }
                text.insert_str(pos, &name);
                self.set_expression(key, text);
                self.entry.caret = Some(pos + name.len());
                ctx.memory_mut(|m| m.stop_text_input());
            }
            self.report.clear();
            self.conflicts.clear();
            self.feedback = Default::default();
        } else if double
            && driving
            && let Some(n) = name
            && let Some((_, expr)) = self.scene.params.iter().find(|p| p.0 == n)
        {
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(expr.chars().count()));
            focus(ctx, field(&n), &mut TextEditState::default(), all);
            self.editing = Some((n, expr.clone()));
            self.report.clear();
            self.picks.retain(|p| *p != id);
        } else if let Some(i) = self.picks.iter().position(|k| k == &id) {
            self.picks.remove(i);
        } else {
            self.picks.push(id);
        }
    }
}
