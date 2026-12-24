use super::*;
const KINDS: [&str; 7] = [
    "Диаметр и посадка",
    "Линейный размер",
    "Шероховатость",
    "Допуск формы",
    "База",
    "Радиус",
    "Общая шероховатость",
];
const FORM: [&str; 7] = [
    "Плоскостность",
    "Прямолинейность",
    "Параллельность",
    "Перпендикулярность",
    "Круглость",
    "Соосность",
    "Позиция",
];
const FIELDS: [&str; 16] = [
    "Номинал",
    "Указанные отклонения",
    "H7",
    "h6",
    "g6",
    "k6",
    "p6",
    "H7/h6",
    "H7/g6",
    "H7/k6",
    "H7/p6",
    "H8",
    "h7",
    "H8/h7",
    "H8/h8",
    "h8",
];
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Mark {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) anchors: Option<Box<associative::MarkLinks>>,
    #[serde(skip)]
    pub(super) lost: bool,
    pub(super) kind: usize,
    pub(super) view: usize,
    pub(super) point: Pt,
    shift: Pt,
    field: usize,
    pub(super) nom: f64,
    hi: f64,
    lo: f64,
    qty: usize,
    base: String,
    form: usize,
    process: usize,
    rz: bool,
    pub(super) vertical: bool,
}
impl Default for Mark {
    fn default() -> Self {
        Self {
            anchors: None,
            lost: false,
            kind: 0,
            view: 1,
            point: [0.; 2],
            shift: [25., -18.],
            field: 0,
            nom: 6.,
            hi: 0.1,
            lo: -0.1,
            qty: 1,
            base: String::new(),
            form: 0,
            process: 0,
            rz: false,
            vertical: false,
        }
    }
}
// ГОСТ 25347-2013. Upper bound inclusive, deviations in micrometres.
fn limits(d: f64, field: &str) -> Result<[i32; 2]> {
    if d <= 0. {
        return Err("Размер должен быть положительным".into());
    }
    let i = [
        3., 6., 10., 18., 30., 50., 80., 120., 180., 250., 315., 400., 500.,
    ]
    .iter()
    .position(|&n| d <= n)
    .ok_or("Таблица полей допуска ограничена 500 мм")?;
    let it6 = [6, 8, 9, 11, 13, 16, 19, 22, 25, 29, 32, 36, 40][i];
    let it7 = [10, 12, 15, 18, 21, 25, 30, 35, 40, 46, 52, 57, 63][i];
    let it8 = [14, 18, 22, 27, 33, 39, 46, 54, 63, 72, 81, 89, 97][i];
    Ok(match field {
        "H7" => [0, it7],
        "H8" => [0, it8],
        "h6" => [-it6, 0],
        "h7" => [-it7, 0],
        "h8" => [-it8, 0],
        "g6" => {
            let e = -[2, 4, 5, 6, 7, 9, 10, 12, 14, 15, 17, 18, 20][i];
            [e - it6, e]
        }
        "k6" => {
            let e = [0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5][i];
            [e, e + it6]
        }
        "p6" => {
            let e = [6, 12, 15, 18, 22, 26, 32, 37, 43, 50, 56, 62, 68][i];
            [e, e + it6]
        }
        _ => return Err("Неизвестное поле допуска".into()),
    })
}
fn signed(v: f64) -> String {
    if v > 0. {
        format!("+{}", fmt(v))
    } else {
        fmt(v)
    }
}
impl Mark {
    fn calc(&self) -> Result<String> {
        if self.nom <= 0. || self.nom > 100000. || self.qty == 0 {
            return Err("Проверьте размер и количество".into());
        }
        let field = FIELDS.get(self.field).ok_or("Проверьте поле допуска")?;
        if self.field == 0 {
            return Ok(String::new());
        }
        if let Some((hole, shaft)) = field.split_once('/') {
            let h = limits(self.nom, hole)?;
            let s = limits(self.nom, shaft)?;
            let (a, b) = (h[0] - s[1], h[1] - s[0]);
            return Ok(format!(
                "Отверстие {}…{}, вал {}…{} мкм. {}",
                h[0],
                h[1],
                s[0],
                s[1],
                if a >= 0 {
                    format!("Зазор {a}…{b} мкм")
                } else if b <= 0 {
                    format!("Натяг {}…{} мкм", -b, -a)
                } else {
                    format!("Натяг до {} мкм, зазор до {b} мкм", -a)
                }
            ));
        }
        let (a, b) = self.bounds()?;
        if a >= b || self.nom + a <= 0. {
            return Err("Проверьте нижнее и верхнее отклонения".into());
        }
        Ok(format!(
            "Предельные размеры {}…{} мм",
            fmt(self.nom + a),
            fmt(self.nom + b)
        ))
    }
    fn bounds(&self) -> Result<(f64, f64)> {
        if self.field == 1 {
            return Ok((self.lo, self.hi));
        }
        let [a, b] = limits(self.nom, FIELDS.get(self.field).ok_or("Поле допуска")?)?;
        Ok((a as f64 / 1000., b as f64 / 1000.))
    }
    fn ui(&mut self, ui: &mut Ui, views: &[&str]) {
        ui.horizontal_wrapped(|ui| {
            combo(ui, "kind", &mut self.kind, &KINDS);
            if self.kind != 6 {
                combo(ui, "view", &mut self.view, views);
                coords(ui, &mut self.point, ["U", "V"]);
                coords(ui, &mut self.shift, ["ΔX", "ΔY"]);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if self.kind != 4 {
                ui.label(match self.kind {
                    2 | 6 => "мкм",
                    3 => "Допуск, мм",
                    _ => "Номинал, мм",
                });
                ui.add(
                    DragValue::new(&mut self.nom)
                        .speed(0.01)
                        .range(0.001..=100000.),
                );
            }
            match self.kind {
                2 | 6 => {
                    ui.selectable_value(&mut self.rz, false, "Ra");
                    ui.selectable_value(&mut self.rz, true, "Rz");
                    combo(
                        ui,
                        "method",
                        &mut self.process,
                        &["Любой способ", "Снятие материала", "Без снятия"],
                    );
                }
                3 | 4 => {
                    if self.kind == 3 {
                        combo(ui, "form", &mut self.form, &FORM);
                    }
                    ui.label("База");
                    ui.add(
                        TextEdit::singleline(&mut self.base)
                            .desired_width(45.)
                            .char_limit(2),
                    );
                }
                _ => {
                    if self.kind == 1 {
                        ui.checkbox(&mut self.vertical, "Вертикально");
                    }
                    combo(ui, "field", &mut self.field, &FIELDS);
                    if self.field == 1 {
                        ui.label("Нижнее / верхнее");
                        ui.add(DragValue::new(&mut self.lo).speed(0.001));
                        ui.add(DragValue::new(&mut self.hi).speed(0.001));
                    }
                    ui.label("Кол.");
                    ui.add(DragValue::new(&mut self.qty).range(1..=999));
                    match self.calc() {
                        Ok(t) => {
                            ui.small(t);
                        }
                        Err(e) => {
                            ui.colored_label(ui.colors().error, e.to_string());
                        }
                    }
                }
            }
        });
    }
}
fn combo(ui: &mut Ui, id: &str, v: &mut usize, labels: &[&str]) {
    ComboBox::from_id_salt(id)
        .selected_text(labels.get(*v).copied().unwrap_or("?"))
        .show_ui(ui, |ui| {
            for (i, &s) in labels.iter().enumerate() {
                ui.selectable_value(v, i, s);
            }
        });
}
pub(super) fn panel(c: &mut Settings, ui: &mut Ui) {
    ui.collapsing("Посадки и обозначения",|ui|{
 ui.small("U и V задают точку на виде в мм модели. ΔX и ΔY смещают полку в мм листа. Для размера задайте первую точку и длину в положительном направлении.");
 let names:Vec<_>=(0..3+c.cuts.len()).map(|i|c.view_name(i)).collect();
 let views:Vec<_>=names.iter().map(String::as_str).collect();
 let mut remove=None;
 for (i,m) in c.marks.iter_mut().enumerate(){ui.push_id(i,|ui|{
 ui.separator();if ui.small_button(format!("× Удалить {}",i+1)).clicked(){remove=Some(i)}
 let old=m.clone();
 m.ui(ui,&views);
 if !m.same_geometry(&old){m.anchors=None;m.lost=false;}
 });}
 if let Some(i)=remove{c.marks.remove(i);}
 if ui.button("+ Обозначение").clicked(){c.marks.push(Default::default())}
 });
}
impl Sheet {
    pub(super) fn ring(&mut self, x: f64, y: f64, r: f64) {
        self.paths.push((
            0,
            (0..=48)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / 48.;
                    [x + r * a.cos(), y + r * a.sin()]
                })
                .collect(),
        ));
    }
    pub(super) fn arrow(&mut self, x: f64, y: f64, u: f64, v: f64) {
        if self.circuit.is_none() {
            self.head([x, y], [u, v], 3.8, 0.6);
            return;
        }
        let l = (u - x).hypot(v - y).max(0.001);
        let (a, b) = ((u - x) / l, (v - y) / l);
        for s in [-0.5, 0.5] {
            self.line(0, x, y, x + 3.5 * a - b * s, y + 3.5 * b + a * s)
        }
    }
    fn surface(&mut self, x: f64, y: f64, m: &Mark) {
        self.paths.push((
            0,
            vec![
                [x - 2., y - 3.5],
                [x, y],
                [x + 5., y - 8.66],
                [x + 24., y - 8.66],
            ],
        ));
        if m.process == 1 {
            self.line(0, x - 2., y - 3.5, x + 2., y - 3.5);
        }
        if m.process == 2 {
            self.ring(x, y - 2.5, 1.25);
        }
        self.text(
            x + 14.,
            y - 11.5,
            3.5,
            &format!("{} {}", if m.rz { "Rz" } else { "Ra" }, fmt(m.nom)),
        );
    }
    fn tolerance(&mut self, x: f64, y: f64, m: &Mark) -> Result<()> {
        if m.form >= FORM.len() {
            return Err("Неверный допуск формы".into());
        }
        let w = if m.base.is_empty() { 27. } else { 35. };
        self.rect(x, y - 4., w, 8.);
        self.line(1, x + 8., y - 4., x + 8., y + 4.);
        if w > 27. {
            self.line(1, x + 27., y - 4., x + 27., y + 4.);
            self.text(x + 31., y, 3.5, &m.base)
        }
        let a = x + 4.;
        match m.form {
            0 => self.paths.push((
                0,
                vec![
                    [a - 2.7, y + 1.6],
                    [a - 1., y - 1.6],
                    [a + 2.7, y - 1.6],
                    [a + 1., y + 1.6],
                    [a - 2.7, y + 1.6],
                ],
            )),
            1 => self.line(0, a - 2.6, y, a + 2.6, y),
            2 => {
                for t in [-1., 1.] {
                    self.line(0, a + t - 1., y + 2., a + t + 1., y - 2.)
                }
            }
            3 => {
                self.line(0, a - 2.5, y + 2., a + 2.5, y + 2.);
                self.line(0, a, y + 2., a, y - 2.5)
            }
            _ => {
                self.ring(a, y, 2.1);
                if m.form == 5 {
                    self.ring(a, y, 1.2)
                }
                if m.form == 6 {
                    self.line(0, a - 3., y, a + 3., y);
                    self.line(0, a, y - 3., a, y + 3.)
                }
            }
        }
        self.cell(
            x + 17.5,
            y,
            18.,
            3.5,
            &format!("{}{}", if m.form >= 5 { "Ø" } else { "" }, fmt(m.nom)),
        );
        Ok(())
    }

    pub(super) fn annotations(&mut self, c: &Settings, f: section::Frame2) -> Result<()> {
        if c.marks.iter().filter(|m| m.kind == 6).count() > 1 {
            return Err("Оставьте одно общее обозначение шероховатости".into());
        }
        for m in &c.marks {
            if m.kind >= KINDS.len() || m.view >= 3 + c.cuts.len() || m.nom <= 0. || m.process > 2 {
                return Err("Некорректное обозначение".into());
            }
            if m.kind == 6 {
                self.surface(self.w - 36., 24., m);
                continue;
            }
            let Some(f) = self.frame_for(f, m.view) else {
                continue;
            };
            if m.lost {
                return Err(
                    "Обозначение потеряло опору. Проверьте раздел «Посадки и обозначения».".into(),
                );
            }
            let [x, y] = f.point(m.view, m.point);
            let [dx, dy] = m.shift;
            let (mut u, mut v) = (x + dx, y + dy);
            if m.kind == 2 {
                if dx.abs() + dy.abs() > 1e-6 {
                    self.line(0, x, y, u, v);
                    self.arrow(x, y, u, v);
                    self.line(0, u, v, u + 10., v);
                    u += 5.;
                }
                self.surface(u, v, m);
                continue;
            }
            if m.kind == 4 {
                if m.base.trim().is_empty() {
                    return Err("Укажите обозначение базы".into());
                }
                let n = dx.hypot(dy).max(0.001);
                let (a, b) = (dx / n, dy / n);
                for j in 0..=16 {
                    let h = j as f64 / 4.;
                    let w = (4. - h) * 0.55;
                    self.line(
                        0,
                        x + h * a - b * w,
                        y + h * b + a * w,
                        x + h * a + b * w,
                        y + h * b - a * w,
                    )
                }
                self.line(0, x, y, u, v);
                self.rect(u - 4., v - 8., 8., 8.);
                self.text(u, v - 4., 3.5, &m.base);
                continue;
            }
            if m.kind == 3 {
                if [2, 3, 5].contains(&m.form) && m.base.trim().is_empty() {
                    return Err("Укажите базу для допуска расположения".into());
                }
                self.line(0, x, y, u, v);
                self.arrow(x, y, u, v);
                self.tolerance(u, v, m)?;
                continue;
            }
            m.calc()?;
            let prefix = match m.kind {
                0 => "Ø",
                5 => "R",
                _ => "",
            };
            let count = if m.qty > 1 {
                format!("{}×", m.qty)
            } else {
                String::new()
            };
            let num = format!("{count}{prefix}{}", fmt(m.nom));
            let field = FIELDS[m.field];
            let width = if m.field == 0 { 20. } else { 38. };
            if m.kind == 1 {
                let d = m.nom * f.s;
                if m.vertical {
                    self.line(0, x, y, u + 2. * dx.signum(), y);
                    self.line(0, x, y - d, u + 2. * dx.signum(), y - d);
                    self.line(0, u, y, u, y - d);
                    self.arrow(u, y, u, y - d);
                    self.arrow(u, y - d, u, y);
                    self.line(0, u, y - d / 2., u + width, y - d / 2.);
                    v = y - d / 2.;
                } else {
                    self.line(0, x, y, x, v + 2. * dy.signum());
                    self.line(0, x + d, y, x + d, v + 2. * dy.signum());
                    self.line(0, x, v, x + d, v);
                    self.arrow(x, v, x + d, v);
                    self.arrow(x + d, v, x, v);
                    u = x + d / 2. - width / 2.;
                }
            } else {
                self.line(0, x, y, u, v);
                self.arrow(x, y, u, v);
                if dx < 0. {
                    u -= width;
                }
                self.line(0, u, v, u + width, v);
            }
            let mid = u + width / 2.;
            if let Some((a, b)) = field.split_once('/') {
                self.text(mid - 5., v - 5., 4., &num);
                self.text(mid + 6., v - 7., 3., a);
                self.text(mid + 6., v - 2.5, 3., b);
                self.line(0, mid + 2., v - 4.8, mid + 10., v - 4.8);
            } else if m.field == 0 {
                self.text(mid, v - 3.5, 3.5, &num)
            } else {
                let (lo, hi) = m.bounds()?;
                if m.field == 1 && (lo + hi).abs() < 1e-10 {
                    self.text(mid, v - 3.5, 3.5, &format!("{num} ±{}", fmt(hi)))
                } else {
                    self.cell(
                        mid - 7.,
                        v - 4.,
                        22.,
                        3.5,
                        &format!("{num}{}", if m.field == 1 { "" } else { field }),
                    );
                    for (num, y) in [(hi, v - 6.), (lo, v - 2.3)] {
                        if num != 0. {
                            self.text(mid + 11., y, 2.5, &signed(num))
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
#[test]
fn fits() {
    assert_eq!(limits(6., "H7").unwrap(), [0, 12]);
    assert_eq!(limits(6.001, "H7").unwrap(), [0, 15]);
    assert_eq!(limits(6., "g6").unwrap(), [-12, -4]);
    assert_eq!(limits(30., "p6").unwrap(), [22, 35]);
    assert!(limits(501., "h6").is_err());
    let mut m = Mark {
        field: 8,
        ..Default::default()
    };
    assert!(m.calc().unwrap().contains("4…24"));
    m.field = 1;
    m.lo = 0.3;
    assert!(m.calc().is_err());
}

pub(super) fn at(f: section::Frame2, p: Pt) -> Option<Mark> {
    let view = f.hit(p, 1.)?;
    let mut m = on_view(f, view, p);
    m.point = m.point.map(|v| (1000. * v).round() / 1000.);
    Some(m)
}
pub(super) fn on_view(f: Frame2, view: usize, p: Pt) -> Mark {
    let point = f.model(view, p);
    let shift = [
        if view == 2 { -25. } else { 25. },
        if p[1] < 38. { 18. } else { -18. },
    ];
    Mark {
        view,
        point,
        shift,
        ..Default::default()
    }
}
impl Mark {
    pub(super) fn describes(&self, view: usize, r: f64) -> bool {
        self.view == view
            && ((self.kind == 0 && (self.nom - 2. * r).abs() < 0.001)
                || (self.kind == 5 && (self.nom - r).abs() < 0.001))
    }
}

#[test]
fn annotation_round_trip() {
    let doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/section.sldrcad"
    ))
    .unwrap();
    let s = Sheet::build(&doc, &doc.drawing).unwrap();
    let f = s.frame.unwrap();
    for view in 0..3 {
        let p = [2., 4.];
        let anchor = f.point(view, p);
        let mark = at(f, anchor).unwrap();
        assert_eq!(view, mark.view);
        assert_eq!(p, mark.point);
    }
    for txt in ["Ra 1,6", "Ra 6,3", "6×Ø6H7", "+0,012", "0,05", "А–А"] {
        assert!(s.texts.iter().any(|t| t.2 == txt), "{txt}");
    }
    let mut cfg = doc.drawing.clone();
    cfg.marks.clear();
    for form in 0..7 {
        cfg.marks = vec![
            Mark {
                kind: 3,
                form,
                base: "Б".into(),
                nom: 0.02,
                ..Default::default()
            },
            Mark {
                kind: 4,
                base: "Б".into(),
                shift: [0., -15.],
                ..Default::default()
            },
        ];
        let mut test = Sheet::blank();
        test.annotations(&cfg, f).unwrap();
        assert!(test.texts.iter().any(|t| t.2 == "Б"));
    }
}
