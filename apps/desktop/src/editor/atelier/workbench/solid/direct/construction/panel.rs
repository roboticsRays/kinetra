use super::*;

impl Form<'_> {
    pub(in super::super) fn construction_fields(&mut self, d: &mut Edit, e: &mut Editor) {
        let ucs = d.key == "ucs";
        let section = if ucs {
            "Начало и ориентация"
        } else {
            "Опорная геометрия"
        };
        if !self.section(section, &mut d.folded[1]) {
            return;
        }
        let modes: &[&str] = match d.key {
            "plane.offset" | "plane.perpendicular" => &["Расстояние", "Через точку"],
            "plane.tangent" => &["От касания", "От плоскости"],
            "plane.along_path" | "point.along_path" => &["Доля пути", "Расстояние", "До точки"],
            _ => &[],
        };
        if !modes.is_empty() {
            let old = d.geo.params.mode.min(modes.len() - 1);
            let mut mode = old;
            if self.choice("Привязка", modes, &mut mode) {
                let t = d.path_fraction();
                d.geo.params.mode = mode;
                if d.key.ends_with("along_path") {
                    d.input = if mode == 2 {
                        "0.00".to_owned()
                    } else if mode == 1 {
                        format!("{:.5}", t * d.geo.length)
                    } else {
                        format!("{t:.6}")
                    }
                    .replace('.', ",");
                }
                d.geo.params.refs[1] = None;
                d.geo.slot = d.missing();
                d.geo.cache = None;
                d.dirty = true;
            }
        }
        let needs = d.needs();
        for (i, &need) in needs.iter().enumerate() {
            let label = if ucs {
                ["Начало", "Ось Z", "Ось X"][i].into()
            } else if d.key == "axis.normal_to_face" && i == 0 {
                "Грань".into()
            } else if i > 0
                && matches!(
                    d.key,
                    "plane.offset" | "plane.tangent" | "plane.perpendicular"
                )
            {
                "Опора".into()
            } else if needs.iter().filter(|&&n| n == need).count() > 1 {
                format!("{} {}", need.label(), i + 1)
            } else {
                need.label().to_string()
            };
            let mut r = self.field(&label);
            if d.geo.params.refs[i].is_some() {
                let x = centered(r.right_center() - vec2(16., 0.), 30.);
                r.max.x -= 35.;
                if ib(
                    self.ui,
                    x,
                    "X",
                    ("remove-anchor", i),
                    "Очистить опору",
                    false,
                    14.,
                )
                .clicked()
                {
                    d.geo.params.refs[i] = None;
                    if i == 0 {
                        d.geo.path.clear();
                        if d.key == "axis.normal_to_face" {
                            d.geo.params.refs[1] = None;
                        }
                    }
                    d.geo.slot = Some(i);
                    d.geo.cache = None;
                    d.dirty = true;
                }
            }
            let on = d.geo.slot == Some(i);
            let selected = d.geo.params.refs[i].as_ref();
            let name = selected.map_or(
                if ucs && i > 0 {
                    "Авто"
                } else {
                    "Выбрать"
                },
                Anchor::label,
            );
            outline(
                self.ui,
                r,
                5.,
                if on { self.ui.colors().active } else { self.ui.colors().panel },
                if on { self.ui.colors().accent } else { self.ui.colors().border },
            );
            let cap = ((r.width() - 16.) / 7.6).max(5.) as usize;
            let text = if name.chars().count() > cap {
                format!("{}…", name.chars().take(cap - 1).collect::<String>())
            } else {
                name.to_string()
            };
            center(
                self.ui,
                r.center(),
                &text,
                12.5,
                on,
                if on || selected.is_some() { self.ui.colors().accent } else { self.ui.colors().ink },
            );
            let response = hit(self.ui, r, ("anchor", i), true);
            if response.clicked() {
                d.geo.slot = Some(i);
                d.geo.cache = None;
            }
            if let Some(a) = selected {
                response.on_hover_text(format!(
                    "{}  ·  {:.3}, {:.3}, {:.3} мм",
                    a.label(),
                    a.at[0],
                    a.at[1],
                    a.at[2]
                ));
            }
            if on
                && matches!(need, Plane | Line | Direction | Vertex | Location | Curve)
                && !(need == Location && !ucs)
            {
                let axes = matches!(need, Line | Direction | Curve);
                let plane = need == Plane;
                let choices: &[&str] = if axes {
                    &["X", "Y", "Z"]
                } else if plane {
                    &["XY", "XZ", "YZ"]
                } else {
                    &["Начало координат"]
                };
                let row = self.next(27.);
                for (j, &name) in choices.iter().enumerate() {
                    let w = (row.width() + 5.) / choices.len() as f32;
                    let a = box_at(row.left() + j as f32 * w, row.top(), w - 5., row.height());
                    let res = hit(self.ui, a, ("base", i, j), true);
                    outline(
                        self.ui,
                        a,
                        4.,
                        if res.hovered() { self.ui.colors().active } else { self.ui.colors().wash },
                        self.ui.colors().border,
                    );
                    center(self.ui, a.center(), name, 12., false, self.ui.colors().ink);
                    if res.clicked() {
                        d.select_anchor(i, picks::base(e, need, j));
                    }
                }
            }
        }
        if ucs {
            for (j, label) in ["Развернуть ось Z", "Развернуть ось X"]
                .into_iter()
                .enumerate()
            {
                d.dirty |= self.checkbox(label, &mut d.geo.flipped[j]);
            }
            for (i, t) in ["X", "Y", "Z"].iter().enumerate() {
                let a = self.field(t);
                outline(self.ui, a, 5., self.ui.colors().panel, self.ui.colors().border);
                let res = self.ui.put(
                    a.shrink2(vec2(8., 4.)),
                    TextEdit::singleline(&mut d.geo.coords[i])
                        .id_source(("origin", i))
                        .frame(false)
                        .vertical_align(Align::Center),
                );
                if res.changed() {
                    d.geo.params.refs[0] = None;
                    d.dirty = true;
                }
            }
            let world = self.next(30.);
            let reset = hit(self.ui, world, "reset-ucs", true);
            outline(
                self.ui,
                world,
                5.,
                if reset.hovered() { self.ui.colors().active } else { self.ui.colors().panel },
                self.ui.colors().border,
            );
            center(self.ui, world.center(), "Мировая система", 13., false, self.ui.colors().accent);
            if reset.clicked() {
                d.reset_construction(e, "ucs");
                d.geo.coords = std::array::from_fn(|_| "0".to_string());
                d.geo.world = true;
            }
        }
        if d.key == "plane.perpendicular" {
            d.dirty |= self.choice("Направление", &["U", "V"], &mut d.direction);
        } else if d.key == "plane.along_path" {
            d.dirty |= self.choice("Ориентация", &["Поперёк", "Вдоль"], &mut d.direction);
        }
        if d.key.ends_with("along_path") && self.checkbox("Цепочка касательных", &mut d.chain)
        {
            d.geo.path.clear();
            d.dirty = true;
        }
        if let Some((label, unit)) = d.dimension_type() {
            self.dimension(d, label, unit, !d.key.ends_with("along_path"));
        }
        self.line();
    }
}
