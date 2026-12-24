//! Bundled, editable pairs. The gallery never writes to the original sample files.
use super::*;

struct Example {
    name: &'static str,
    group: &'static str,
    title: &'static str,
    detail: &'static str,
    keywords: &'static str,
    sketch: &'static str,
    circuit: &'static str,
}

macro_rules! example {
    ($name:literal, $group:expr, $title:literal, $detail:literal, $keywords:literal) => {
        Example {
            name: $name,
            group: $group,
            title: $title,
            detail: $detail,
            keywords: $keywords,
            sketch: include_str!(concat!(
                "../../../../../examples/",
                $name,
                "/",
                $name,
                ".ino"
            )),
            circuit: include_str!(concat!(
                "../../../../../examples/",
                $name,
                "/",
                $name,
                ".sldrcircuit"
            )),
        }
    };
}

const LIGHT: &str = "Свет";
const ANALOG: &str = "Аналоговые сигналы";
const MOTION: &str = "Моторы";
const ASSEMBLIES: &str = "Сборки";
pub(super) const WHEEL: &str = "@example/TTWheel";
pub(super) const ROVER: &str = "@example/TTRover";
pub(super) const LINE_ROVER: &str = "@example/LineRover";
pub(super) const SONAR_ROVER: &str = "@example/SonarRover";
pub(super) fn assembly(path: &str) -> Result<Document> {
    match path {
        SONAR_ROVER => File::restore(serde_json::from_str(include_str!(
            "../../../../../examples/SonarRover/Сборка.sldrcad"
        ))?),
        LINE_ROVER => File::restore(serde_json::from_str(include_str!(
            "../../../../../examples/LineRover/Сборка.sldrcad"
        ))?),
        ROVER => File::restore(serde_json::from_str(include_str!(
            "../../../../../examples/TTRover/Сборка.sldrcad"
        ))?),
        WHEEL => wheel_assembly(),
        _ => Err("Неизвестный пример сборки".into()),
    }
}

pub(super) fn wheel_assembly() -> Result<Document> {
    File::restore(serde_json::from_str(include_str!(
        "../../../../../examples/TTWheel/Сборка.sldrcad"
    ))?)
}
const NANO: &str = "Nano";
const ALL: &str = "Все";
const SAMPLES: &[Example] = &[
    example!(
        "Blink",
        LIGHT,
        "Мигание светодиода",
        "D13 · Мигание с периодом 1 с",
        "макетная плата резистор led"
    ),
    example!(
        "TrafficLight",
        LIGHT,
        "Светофор",
        "WS2812B · Четыре фазы за 8 с",
        "лента адресная пиксели D6"
    ),
    example!(
        "Rainbow",
        LIGHT,
        "Лента и потенциометр",
        "WS2812B · Яркость радуги на A0",
        "адресная регулятор D6"
    ),
    example!(
        "Dimmer",
        ANALOG,
        "Диммер",
        "ШИМ · Яркость светодиода на D9",
        "потенциометр регулятор резистор A0 LED"
    ),
    example!(
        "LevelMeter",
        ANALOG,
        "Индикатор уровня",
        "A0 · Шкала из двух лент WS2812B",
        "адресная лента потенциометр D6"
    ),
    example!(
        "RCTimer",
        ANALOG,
        "Заряд конденсатора",
        "RC · Наблюдайте за A0 в Serial",
        "электролит ёмкость таймер резистор D9"
    ),
    example!(
        "MotorTT",
        MOTION,
        "Мотор TT и L298N",
        "ШИМ · Разгон, остановка и реверс",
        "драйвер мотор-редуктор D9"
    ),
    example!(
        "MotorKnob",
        MOTION,
        "Мотор с регулятором",
        "A0 · Скорость и направление",
        "потенциометр L298N TT ШИМ скорость"
    ),
    example!(
        "TwinDrive",
        MOTION,
        "Два мотора TT",
        "L298N · Прямой ход и разворот",
        "привод два канала торможение реверс"
    ),
    Example {
        name: "TTWheel",
        group: MOTION,
        title: "Мотор TT с колесом",
        detail: "3D-сборка · Прямой ход и реверс",
        keywords: "колесо колёса сопряжение вал реверс вращение сборка",
        sketch: include_str!("../../../../../examples/TTWheel/Arduino/TTWheel.ino"),
        circuit: include_str!("../../../../../examples/TTWheel/Arduino/TTWheel.sldrcircuit"),
    },
    Example {
        name: "TTRover",
        group: MOTION,
        title: "Робот на двух моторах TT",
        detail: "3D-полигон · Ход, реверс и повороты",
        keywords: "полигон колёса физика шасси разворот робот движение сцепление сборка",
        sketch: include_str!("../../../../../examples/TTRover/Arduino/TTRover.ino"),
        circuit: include_str!("../../../../../examples/TTRover/Arduino/TTRover.sldrcircuit"),
    },
    Example {
        name: "LineRover",
        group: MOTION,
        title: "Робот по чёрной линии",
        detail: "2 мотора TT · 2 датчика линии · CAD",
        keywords: "полигон датчик линии следование черной черная чёрная робот сборка line follower",
        sketch: include_str!("../../../../../examples/LineRover/Arduino/LineRover.ino"),
        circuit: include_str!("../../../../../examples/LineRover/Arduino/LineRover.sldrcircuit"),
    },
    Example {
        name: "SonarRover",
        group: MOTION,
        title: "Робот объезжает препятствия",
        detail: "Два мотора TT · HC-SR04 · CAD",
        keywords: "робот полигон сборка ультразвуковой датчик расстояния дальномер объезд препятствий sonar hc sr04 hcsr04 trig echo pulseIn",
        sketch: include_str!("../../../../../examples/SonarRover/Arduino/SonarRover.ino"),
        circuit: include_str!("../../../../../examples/SonarRover/Arduino/SonarRover.sldrcircuit"),
    },
    example!(
        "DriveBot",
        MOTION,
        "Робот на двух моторах",
        "L298N · движение, поворот и свет",
        "полигон колёса гусеницы TT LED симуляция"
    ),
    example!(
        "NanoSweep",
        NANO,
        "Поворот SG90",
        "Nano · Плавный ход от 0 до 180°",
        "сервопривод серво сервомотор servo нано"
    ),
    example!(
        "SerialSG90",
        NANO,
        "SG90 через Serial",
        "Nano · Введите угол от 0 до 180°",
        "монитор порта сервопривод серво сервомотор servo управление нано градусы команды"
    ),
    example!(
        "ServoKnob",
        NANO,
        "MG996 и потенциометр",
        "Nano · Угол от ручки на A6",
        "серво сервомотор сервопривод servo источник питания нано"
    ),
    example!(
        "NanoN20",
        NANO,
        "Мотор N20 и L298N",
        "Nano · Две скорости и остановка",
        "мотор драйвер двигатель источник питания нано"
    ),
    example!(
        "Meters",
        ANALOG,
        "Вольтметр и амперметр",
        "D9 · Ток и напряжение при ШИМ",
        "приборы измерения резистор мультиметр ток напряжение ammeter voltmeter Nano"
    ),
    example!(
        "Scope",
        ANALOG,
        "Осциллограф",
        "ШИМ · Сравнение D9 и D6",
        "график сигнал каналы шим осцилограф время напряжение pwm scope oscilloscope Nano"
    ),
    example!(
        "CncShield",
        MOTION,
        "CNC Shield и NEMA 17",
        "Ось X · Оборот и реверс",
        "nema17 чпу шилд шаговый двигатель мотор драйвер a4988 uno шаг step dir"
    ),
    example!(
        "Stepper",
        MOTION,
        "NEMA 17 и A4988",
        "STEP/DIR · Поворот на 90°",
        "nema17 шаговый двигатель мотор драйвер uno"
    ),
    example!(
        "SerialLed",
        LIGHT,
        "Светодиод через Serial",
        "D13 · Команды 1, 0 и ?",
        "монитор порта управление светодиодом свет led ввод команды serial"
    ),
];

impl Example {
    fn assembly(&self) -> Option<&'static str> {
        match self.name {
            "TTWheel" => Some(WHEEL),
            "TTRover" => Some(ROVER),
            "LineRover" => Some(LINE_ROVER),
            "SonarRover" => Some(SONAR_ROVER),
            _ => None,
        }
    }
    fn scene(&self) -> Scene {
        let mut scene = Scene::decode(self.circuit).expect("tested, embedded Arduino circuit");
        if let Some(path) = self.assembly()
            && let Some(link) = &mut scene.assembly
        {
            link.path = path.to_owned();
        }
        scene
    }
    fn matches(&self, group: &str, query: &str, lab: &Lab) -> bool {
        if group != ALL
            && self.group != group
            && !(group == MOTION && self.group == NANO)
            && !(group == ASSEMBLIES && self.assembly().is_some())
        {
            return false;
        }
        if query.is_empty() {
            return true;
        }
        let text = format!(
            "{} {} {} {} {}",
            self.name, self.group, self.title, self.detail, self.keywords
        )
        .to_lowercase();
        query.split_whitespace().all(|word| {
            if word
                .strip_prefix(['d', 'a'])
                .is_some_and(|s| s.parse::<u8>().is_ok())
            {
                lab.wired_pin(word)
            } else {
                text.contains(word) || lab.wired_pin(word)
            }
        })
    }
}

pub(super) struct Gallery {
    pub(super) open: bool,
    query: String,
    group: &'static str,
    previews: Vec<Lab>,
    thumbnails: std::collections::BTreeMap<&'static str, TextureHandle>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            group: ALL,
            previews: vec![],
            thumbnails: Default::default(),
        }
    }
}

impl Program {
    pub(super) fn ui_examples(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.gallery.open = false;
            ctx.request_repaint();
            return;
        }
        let result = CentralPanel::default()
            .frame(panel_frame(ctx, 16))
            .show(ctx, |ui| self.gallery.show(ui))
            .inner;
        if let Some((item, run)) = result {
            self.open_sketch(item.name, item.sketch, item.scene());
            self.request_demo = item.assembly().is_some();
            self.monitor = matches!(item.name, "RCTimer" | "SerialLed" | "SerialSG90");
            if let Some(lab) = &mut self.files[self.active].lab {
                lab.focus_controls();
                if run {
                    lab.start(item.sketch, ctx.input(|i| i.time), false);
                }
            }
            ctx.request_repaint();
        }
    }
}

impl Gallery {
    fn show(&mut self, ui: &mut Ui) -> Option<(&'static Example, bool)> {
        if self.previews.is_empty() {
            self.previews = SAMPLES
                .iter()
                .map(|item| Lab::example_preview(item.scene(), item.sketch))
                .collect();
        }
        let previous = (self.group, self.query.clone());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Примеры Arduino")
                    .size(21.)
                    .strong()
                    .color(ui.colors().ink),
            );
            ui.add_space(12.);
            for group in [ALL, LIGHT, ANALOG, MOTION, NANO, ASSEMBLIES] {
                ui.selectable_value(&mut self.group, group, group);
            }
            if ui.available_size_before_wrap().x > 278. {
                ui.add_space(ui.available_size_before_wrap().x - 274.);
            }
            Frame::new()
                .stroke(Stroke::new(1., ui.colors().line))
                .corner_radius(6.)
                .inner_margin(5)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.), Sense::hover());
                        icon(ui, "Search", r);
                        ui.add(
                            TextEdit::singleline(&mut self.query)
                                .id_salt("example-search")
                                .desired_width(192.)
                                .frame(false)
                                .hint_text("Устройство или пин"),
                        );
                        if !self.query.is_empty()
                            && ui
                                .small_button("×")
                                .on_hover_text("Очистить поиск")
                                .clicked()
                        {
                            self.query.clear();
                        }
                    });
                });
        });
        ui.add_space(3.);
        ui.label(
            RichText::new("Нажмите на схему, чтобы открыть её вместе со скетчем в новой вкладке.")
                .color(ui.colors().muted),
        );
        ui.add_space(8.);
        let query = self.query.to_lowercase();
        let mut action = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt("arduino-gallery")
            .auto_shrink([false, false]);
        if self.group != previous.0 || self.query != previous.1 {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let available = ui.available_height();
        scroll.show(ui, |ui| {
            let gap = 12.;
            let width = ui.available_width();
            let cols = ((width + gap) / 330.).floor().clamp(1., 3.) as usize;
            let w = (width - (cols - 1) as f32 * gap) / cols as f32;
            let h = ((available - 2. * gap) / 3.).clamp(187., 274.);
            let items: Vec<_> = SAMPLES
                .iter()
                .enumerate()
                .filter(|(i, e)| e.matches(self.group, &query, &self.previews[*i]))
                .collect();
            if items.is_empty() {
                ui.add_space(26.);
                ui.vertical_centered(|ui| {
                    title(ui, "Примеры не найдены");
                    if ui.button("Показать все").clicked() {
                        self.query.clear();
                        self.group = ALL;
                    }
                });
            }
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for row in items.chunks(cols) {
                ui.horizontal(|ui| {
                    for &(i, item) in row {
                        if let Some(run) = card(
                            ui,
                            item,
                            &self.previews[i],
                            vec2(w, h),
                            &mut self.thumbnails,
                        ) {
                            action = Some((item, run));
                        }
                    }
                });
            }
        });
        action
    }
}

fn card(
    ui: &mut Ui,
    item: &Example,
    preview: &Lab,
    size: Vec2,
    thumbnails: &mut std::collections::BTreeMap<&'static str, TextureHandle>,
) -> Option<bool> {
    let (r, main) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(r) {
        return None;
    }
    let open = main.on_hover_cursor(CursorIcon::PointingHand);
    let play_rect = Rect::from_center_size(r.right_bottom() - vec2(34., 32.), Vec2::splat(36.));
    let play = ui
        .interact(
            play_rect,
            Id::new(("example-run", item.name)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Открыть и запустить симуляцию");
    let active = open.hovered() || play.hovered();
    let p = ui.painter();
    let line = r.bottom() - 64.;
    let image = Rect::from_min_max(r.min, pos2(r.right(), line));
    p.rect_filled(r, 10., ui.colors().wash);
    p.rect_filled(
        Rect::from_min_max(image.left_bottom(), r.max),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 10,
            se: 10,
        },
        ui.colors().panel,
    );
    p.hline(r.x_range(), line, Stroke::new(1., ui.colors().line));
    p.rect_stroke(
        r,
        10.,
        Stroke::new(1., if active { ui.colors().accent } else { ui.colors().line }),
        StrokeKind::Inside,
    );
    if let Some(sample) = item.assembly() {
        if !thumbnails.contains_key(sample)
            && let Ok(doc) = assembly(sample)
        {
            let mut camera = Camera {
                zoom: 1.16,
                ..Default::default()
            };
            if sample == LINE_ROVER {
                camera.look([-0.45, 1., 0.38]);
            } else if sample == SONAR_ROVER {
                camera.look([0.3, 1., 0.22]);
            }
            let thumb = simulation::render(&doc, camera, [520, 280], None);
            thumbnails.insert(
                sample,
                ui.ctx().load_texture(sample, thumb, TextureOptions::LINEAR),
            );
        }
        if let Some(tex) = thumbnails.get(sample) {
            let size = tex.size_vec2();
            let ratio = (image.shrink(4.).size() / size).min_elem();
            p.image(
                tex.id(),
                Rect::from_center_size(image.center(), size * ratio),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
        }
    } else {
        preview.paint_preview(p, image.shrink(5.));
    }
    p.rect_filled(play_rect, 8., if play.hovered() { BLUE } else { ui.colors().active });
    let c = play_rect.center();
    p.add(Shape::convex_polygon(
        vec![c + vec2(-4., -7.), c + vec2(7., 0.), c + vec2(-4., 7.)],
        if play.hovered() { WHITE } else { ui.colors().accent },
        Stroke::NONE,
    ));
    let text = p.with_clip_rect(Rect::from_min_max(
        image.left_bottom(),
        pos2(play_rect.left() - 5., r.bottom()),
    ));
    for (s, y, font, col) in [
        (item.title, 21., 16., if active { ui.colors().accent } else { ui.colors().ink }),
        (item.detail, 43., 13., ui.colors().muted),
    ] {
        text.text(
            pos2(r.left() + 15., line + y),
            Align2::LEFT_CENTER,
            s,
            FontId::proportional(font),
            col,
        );
    }
    if play.clicked() {
        Some(true)
    } else if open.clicked() {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_uses_connected_pins_and_groups() {
        let find = |group, query| {
            SAMPLES
                .iter()
                .filter(|e| e.matches(group, query, &Lab::new(e.scene())))
                .map(|e| e.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(find(ALL, "d13"), ["Blink", "DriveBot", "SerialLed"]);
        assert_eq!(find(LIGHT, "монитор порта"), ["SerialLed"]);
        assert_eq!(find(MOTION, "sg90 монитор порта"), ["SerialSG90"]);
        assert_eq!(find(MOTION, "nema17"), ["CncShield", "Stepper"]);
        assert_eq!(find(ASSEMBLIES, "колесо"), ["TTWheel"]);
        assert_eq!(
            find(ASSEMBLIES, "робот"),
            ["TTRover", "LineRover", "SonarRover"]
        );
        assert_eq!(find(ASSEMBLIES, "hc-sr04"), ["SonarRover"]);
        assert_eq!(find(ASSEMBLIES, "датчик линии"), ["LineRover"]);
        assert_eq!(find(NANO, "d9 serial"), ["SerialSG90"]);
        assert!(find(ALL, "d1").is_empty());
        assert_eq!(find(MOTION, "d8 a0"), ["MotorKnob", "LineRover"]);
        assert_eq!(find(MOTION, "d2 d5 d8"), ["CncShield"]);
        assert_eq!(find(ANALOG, "ws2812b a0"), ["LevelMeter"]);
        assert_eq!(find(LIGHT, "потенциометр"), ["Rainbow"]);
    }

    #[test]
    fn copies_preserve_current_work_and_save_paired_files() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "solidar-examples-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&root)?;
        let mut p = Program::from_project(&root)?;
        p.files[0].text.push_str("// Незаконченная работа");
        for item in SAMPLES {
            p.open_sketch(item.name, item.sketch, item.scene());
            assert!(p.files[p.active].dirty());
        }
        let first = &SAMPLES[0];
        p.files[1].text.push_str("// Копия");
        p.open_sketch(first.name, first.sketch, first.scene());
        assert_ne!(p.files[1].path, p.path);
        assert!(p.files[0].text.ends_with("// Незаконченная работа"));
        assert_eq!(p.files[p.active].text, first.sketch);
        p.save_project_files()?;
        for (i, item) in SAMPLES.iter().enumerate() {
            let path = Path::new(&p.files[i + 1].path);
            assert!(std::fs::read_to_string(path)?.starts_with(item.sketch));
            assert_eq!(
                Scene::decode(&std::fs::read_to_string(
                    path.with_extension("sldrcircuit")
                )?)?,
                item.scene()
            );
        }
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
}
