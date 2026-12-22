//! The sketch toolbar is a per-user preference, independent of the model and its undo log.
use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type PinLists = BTreeMap<String, Vec<String>>;

pub(super) struct Pin {
    pub row: Row,
    pub title: String,
}

impl Pin {
    fn id(&self) -> &'static str {
        let (command, icon, _) = self.row;
        if icon.starts_with('#') { icon } else { command }
    }
}

fn choices(group: usize) -> &'static [Pin] {
    static ALL: std::sync::OnceLock<[Vec<Pin>; 8]> = std::sync::OnceLock::new();
    &ALL.get_or_init(|| {
        std::array::from_fn(|i| {
            let mut list = Vec::new();
            for &row in rows(KEYS[i]) {
                let (cmd, glyph, label) = row;
                if let Some(sub) = cmd.strip_prefix('>') {
                    for item in entries(sub) {
                        if !matches!(item.0, "" | "-") {
                            list.push(Pin {
                                row: item,
                                title: format!("{label} · {}", item.2),
                            });
                        }
                    }
                } else if cmd != "-" && (!cmd.is_empty() || QUICK[i].contains(&glyph)) {
                    list.push(Pin {
                        row,
                        title: label.to_owned(),
                    });
                }
            }
            list
        })
    })[group]
}

fn defaults(group: usize) -> Vec<String> {
    QUICK[group].iter().map(|id| (*id).to_owned()).collect()
}

fn restore(path: &Path) -> PinLists {
    let mut layout: PinLists = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    layout.retain(|group, ids| {
        let Some(i) = KEYS.iter().position(|k| *k == group) else {
            return false;
        };
        let mut seen = std::collections::BTreeSet::new();
        ids.retain(|id| choices(i).iter().any(|pin| pin.id() == id) && seen.insert(id.clone()));
        true
    });
    layout
}

fn save(path: &Path, layout: &PinLists) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(layout)?)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

fn preference_path() -> Option<PathBuf> {
    if cfg!(any(test, feature = "manual-audit")) {
        return None;
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")))?;
    Some(root.join("Kinetra").join("sketch-toolbar.json"))
}

fn pin_row(ui: &mut Ui, pin: &Pin, ids: &mut Vec<String>) {
    let id = pin.id();
    let index = ids.iter().position(|item| item == id);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 33.), Sense::hover());
    let mut label = r;
    label.max.x -= 100.;
    let res = hit(ui, label, ("pin", id), true);
    res.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Checkbox,
            true,
            index.is_some(),
            pin.title.as_str(),
        )
    });
    if res.hovered() || index.is_some() {
        ui.painter()
            .rect_filled(r, 4., if res.hovered() { PALE } else { TINT });
    }
    let mark = r.left_center() + vec2(15., 0.);
    if index.is_some() {
        outline(ui, centered(mark, 17.), 4., BLUE, BLUE);
        check(ui, mark, WHITE);
    } else {
        outline(ui, centered(mark, 17.), 4., WHITE, OFF);
    }
    tool_icon(
        ui,
        pin.row.0,
        pin.row.1,
        centered(mark + vec2(30., 0.), 25.),
        true,
    );
    let title = ui
        .painter()
        .layout_no_wrap(pin.title.clone(), font(ui, 14., false), NAVY);
    let clipped = title.size().x > label.width() - 66.;
    ui.painter()
        .with_clip_rect(label.intersect(ui.clip_rect()))
        .galley(
            r.left_center() + vec2(66., -title.size().y * 0.5),
            title,
            NAVY,
        );
    if res.clicked() {
        if let Some(j) = index {
            ids.remove(j);
        } else {
            ids.push(id.to_owned());
        }
        return;
    }
    if clipped {
        res.on_hover_text(&pin.title);
    }
    let Some(j) = index else { return };
    center(
        ui,
        r.right_center() - vec2(85., 0.),
        &(j + 1).to_string(),
        13.,
        true,
        MUTED,
    );
    for (delta, text, inset) in [(-1, "Сдвинуть влево", 54.), (1, "Сдвинуть вправо", 22.)]
    {
        let next = j.checked_add_signed(delta).filter(|n| *n < ids.len());
        let c = r.right_center() - vec2(inset, 0.);
        let button = centered(c, 27.);
        let resp = hit(ui, button, ("shift", id, delta), next.is_some());
        if resp.hovered() && next.is_some() {
            ui.painter().rect_filled(button, 4., PALE);
        }
        let s = Stroke::new(1.6, if next.is_some() { NAVY } else { OFF });
        let v = vec2(6. * delta as f32, 0.);
        ui.painter().line_segment([c - v, c + v], s);
        ui.painter().add(Shape::line(
            vec![c - vec2(0., 5.), c + v, c + vec2(0., 5.)],
            s,
        ));
        if resp.on_hover_text(text).clicked()
            && let Some(n) = next
        {
            ids.swap(j, n);
        }
    }
}

struct Edit {
    group: usize,
    layout: PinLists,
    error: String,
}

pub(super) struct Toolbar {
    layout: PinLists,
    edit: Option<Edit>,
    pub first: [usize; 8],
}

impl Default for Toolbar {
    fn default() -> Self {
        Self {
            layout: preference_path()
                .as_deref()
                .map(restore)
                .unwrap_or_default(),
            edit: None,
            first: [0; 8],
        }
    }
}

impl Toolbar {
    pub(super) fn pins(&self, group: usize) -> Vec<&'static Pin> {
        let find = |id: &str| choices(group).iter().find(|pin| pin.id() == id);
        match self.layout.get(KEYS[group]) {
            Some(ids) => ids.iter().filter_map(|id| find(id)).collect(),
            None => QUICK[group].iter().filter_map(|id| find(id)).collect(),
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.edit.is_some()
    }

    pub(super) fn open(&mut self, group: usize) {
        self.edit = Some(Edit {
            group,
            layout: self.layout.clone(),
            error: String::new(),
        });
    }

    pub(super) fn cancel(&mut self) {
        self.edit = None;
    }

    pub(super) fn dialog(&mut self, ctx: &Context) {
        let Some(edit) = &mut self.edit else { return };
        let mut close = false;
        let mut apply = false;
        let modal = Modal::new(Id::new("sketch-toolbar")).show(ctx, |ui| {
            let size = ctx.screen_rect().size();
            ui.set_width((size.x - 56.).clamp(360., 680.));
            ui.heading("Настройка панели инструментов");
            ui.label("Отметьте команды для ленты. Стрелки меняют порядок кнопок в группе.");
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                for (i, title) in [
                    "Создание",
                    "Изменение",
                    "Зависимости",
                    "Конфигурации",
                    "Анализ",
                    "Вставка",
                    "Сборка",
                    "Выбор",
                ]
                .into_iter()
                .enumerate()
                {
                    ui.selectable_value(&mut edit.group, i, title);
                }
            });
            ui.separator();
            let i = edit.group;
            let ids = edit
                .layout
                .entry(KEYS[i].to_owned())
                .or_insert_with(|| defaults(i));
            let height = (size.y - 235.).clamp(108., 420.);
            ScrollArea::vertical()
                .id_salt(("pin-choices", i))
                // Keep rows in place while the centered modal measures its contents.
                .min_scrolled_height(height)
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    for pin in choices(i) {
                        pin_row(ui, pin, ids);
                    }
                });
            ui.separator();
            if !edit.error.is_empty() {
                ui.colored_label(Color32::DARK_RED, &edit.error);
            }
            ui.horizontal(|ui| {
                if ui
                    .button("По умолчанию")
                    .on_hover_text("Восстановить все группы")
                    .clicked()
                {
                    edit.layout.clear();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    apply = ui.add(primary("Применить")).clicked();
                    close = ui.button("Отмена").clicked();
                });
            });
        });
        if apply {
            if let Some(path) = preference_path()
                && let Err(e) = save(&path, &edit.layout)
            {
                edit.error = format!("Не удалось сохранить настройку панели · {e}");
                return;
            }
            self.layout = std::mem::take(&mut edit.layout);
            self.first = [0; 8];
            close = true;
        }
        if close || modal.should_close() {
            self.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sketch_ribbon_order_and_defaults_resolve() {
        let toolbar = Toolbar::default();
        for (i, ids) in QUICK.iter().enumerate() {
            assert_eq!(
                toolbar
                    .pins(i)
                    .iter()
                    .map(|pin| pin.id())
                    .collect::<Vec<_>>(),
                *ids
            );
        }
        assert_eq!(
            rows("create").iter().map(|row| row.0).collect::<Vec<_>>(),
            [
                "line",
                "line.midpoint",
                ">rectangle.",
                ">circle.",
                ">arc.",
                ">polygon.",
                "ellipse",
                ">slot.",
                ">spline.",
                "conic",
                "point",
                "text",
                "-",
                "mirror",
                "pattern.circular",
                "pattern.rectangular",
                "-",
                ">projection",
                "-",
                "dimension"
            ]
        );
    }

    #[test]
    fn sketch_ribbon_preference_round_trip_and_reset() {
        let path =
            std::env::temp_dir().join(format!("kinetra-toolbar-{}.json", std::process::id()));
        let mut layout = PinLists::new();
        layout.insert(
            "create".into(),
            vec![
                "circle.center".into(),
                "line".into(),
                "unknown".into(),
                "line".into(),
            ],
        );
        layout.insert("modify".into(), vec!["break".into(),"fillet".into(),"scale".into(),"extend".into()]);
        save(&path, &layout).unwrap();
        let restored = restore(&path);
        assert_eq!(restored["create"], ["circle.center", "line"]);
        assert_eq!(restored["modify"],["fillet"]);
        save(&path, &PinLists::new()).unwrap();
        assert!(restore(&path).is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
