//! A tool's menu entry and its button in the inspector share the same command ID.
use super::*;

#[path = "sketch_catalog.rs"]
mod data;

pub(super) struct Method {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
}
struct Family {
    key: &'static str,
    title: &'static str,
    methods: &'static [Method],
}
pub(super) fn methods(key: &str) -> Option<&'static [Method]> {
    data::FAMILIES.iter().find(|f| f.key == key).map(|f| f.methods)
}

pub(in crate::editor) fn tool_icon(
    ui: &Ui, id: &str, fallback: &str, rect: Rect, enabled: bool,
) {
    // Shared actions and commands without handlers can have distinct illustrations.
    let key = if fallback.starts_with('#') {
        fallback
    } else if id == ">projection" {
        "@project"
    } else if let Some(sub) = id.strip_prefix('>') {
        methods(sub).map_or(id, |items| items[0].id)
    } else {
        id
    };
    let tint = if enabled { WHITE } else { WHITE.gamma_multiply(0.39) };
    if let Some(i) = data::index(key) {
        let t = workspace::asset(
            ui.ctx(), "sketch-icons",
            include_bytes!("../../../../../../assets/ui/sketch-icons.png"),
        );
        atlas_icon(ui, &t, data::LEVELS, i, rect, tint);
    } else if let Some(name) = data::shared(key) {
        solid_icon_tint(ui, name, rect.center(), rect.width(), tint);
    } else {
        glyph(ui, fallback, rect.center(), rect.width(), enabled);
    }
}

pub(in crate::editor::atelier) fn inspector_title(ui: &mut Ui, studio: &mut Studio2, id: &str) {
    let Some((family, active)) = data::FAMILIES.iter().find_map(|f| {
        f.methods.iter().find(|m| m.id == id).map(|m| (f, m))
    }) else {
        ui.horizontal(|ui| {
            if data::index(id).is_some() || data::shared(id).is_some() {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(24.), Sense::hover());
                tool_icon(ui, id, "", r, true);
            }
            ui.label(RichText::new(label(id)).strong().size(18.).color(ui.colors().accent));
        });
        return;
    };
    if !studio.is_profile_edit() {
        ui.label(RichText::new(family.title).strong().size(18.).color(ui.colors().ink));
    }
    let n = family.methods.len() as f32;
    let gap = 4.;
    let side = ((ui.available_width() - (n - 1.) * gap) / n).min(44.).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for m in family.methods {
            let on = id == m.id;
            let (r, res) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
            res.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, m.label));
            let (fill, edge) = if on {
                (ui.colors().active, ui.colors().accent)
            } else if res.hovered() {
                (ui.colors().wash, Color32::from_rgb(149, 187, 235))
            } else {
                (ui.colors().panel, ui.colors().line)
            };
            outline(ui, r, 6., fill, edge);
            tool_icon(ui, m.id, "", centered(r.center(), (side - 9.).min(32.)), true);
            if res.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("{}\n{}", m.label, m.tip)).clicked() && !on
            {
                // Preserve unfinished geometry through the usual confirmation dialog.
                studio.request_tool(m.id);
            }
        }
    });
    ui.label(RichText::new(active.label).strong().color(ui.colors().accent));
}

pub(in crate::editor::atelier) fn method_hint(id: &str) -> Option<&'static str> {
    data::FAMILIES.iter().flat_map(|f| f.methods).find(|m| m.id == id).map(|m| m.tip)
}
