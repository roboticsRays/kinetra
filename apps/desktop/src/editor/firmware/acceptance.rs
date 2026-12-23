//! Exercise the real workspace, including toolbar layout, pointer events and virtual time.
use super::*;

fn tap(w: &mut Workbench, name: &str) {
    let frame = w.frame(vec![]);
    let point = w.visible(&frame, name);
    w.click(point);
}
fn capture(w: &mut Workbench, name: &str, pct: u32, size: [u32; 2]) {
    // Keep virtual time identical with and without PNG output.
    let out = w.frame(vec![]);
    if let Some(base) = std::env::var_os("UNO_CAPTURE") {
        std::fs::create_dir_all(&base).unwrap();
        w.capture.as_ref().unwrap().save(
            &w.ctx,
            out,
            size,
            &Path::new(&base).join(format!("{name}-{pct}.png")),
        );
    }
}

#[test]
fn arduino_sonar_rover() {
    let size = [1500, 940];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Сборки");
    expect(&mut w, "Робот объезжает препятствия");
    capture(&mut w, "sonar-gallery", 100, size);
    let run = w
        .ctx
        .read_response(Id::new(("example-run", "SonarRover")))
        .unwrap();
    w.click(run.rect.center());
    capture(&mut w, "sonar-start", 100, size);
    expect(&mut w, "Пауза");
    expect(&mut w, "US1 · HC-SR04");
    expect(&mut w, "Эхо ");
    for _ in 0..9 {
        w.frame(vec![]);
    }
    expect(&mut w, "Поворот направо");
    capture(&mut w, "sonar-turn", 100, size);
    for _ in 0..39 {
        w.frame(vec![]);
    }
    capture(&mut w, "sonar-run", 100, size);
    tap(&mut w, "Следить за роботом");
    capture(&mut w, "sonar-follow", 100, size);
    tap(&mut w, "Расставить в CAD");
    tap(&mut w, "US1 · HC-SR04");
    expect(&mut w, "Со стороны излучателей");
    capture(&mut w, "sonar-cad", 100, size);
    tap(&mut w, "Готово");
    tap(&mut w, "Симуляция");
    tap(&mut w, "К схеме");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("hc-sr04".into())]);
    expect(&mut w, "УЗ · 2–400 см");
    capture(&mut w, "sonar-circuit", 100, size);
}

#[test]
fn arduino_line_rover() {
    let size = [1500, 940];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Сборки");
    expect(&mut w, "Робот по чёрной линии");
    capture(&mut w, "line-gallery", 100, size);
    let run = w
        .ctx
        .read_response(Id::new(("example-run", "LineRover")))
        .unwrap();
    w.click(run.rect.center());
    capture(&mut w, "line-start", 100, size);
    expect(&mut w, "Пауза");
    expect(&mut w, "Датчик линии");
    for _ in 0..38 {
        w.frame(vec![]);
    }
    expect(&mut w, "Поворот направо");
    capture(&mut w, "line-run", 100, size);
    tap(&mut w, "Следить за роботом");
    capture(&mut w, "line-follow", 100, size);
    tap(&mut w, "Расставить в CAD");
    expect(&mut w, "Левое колесо");
    capture(&mut w, "line-cad", 100, size);
    tap(&mut w, "LS1 · Датчик линии");
    tap(&mut w, "Показать оптику");
    capture(&mut w, "line-optics", 100, size);
    tap(&mut w, "Готово");
    tap(&mut w, "Симуляция");
    expect(&mut w, "LS2 · Датчик линии");
    tap(&mut w, "К схеме");
    capture(&mut w, "line-circuit", 100, size);
}

#[test]
fn arduino_rover_track() {
    let size = [1500, 940];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Сборки");
    expect(&mut w, "Робот на двух моторах TT");
    capture(&mut w, "rover-gallery", 100, size);
    let run = w
        .ctx
        .read_response(Id::new(("example-run", "TTRover")))
        .unwrap();
    w.click(run.rect.center());
    capture(&mut w, "rover-start", 100, size);
    expect(&mut w, "Пауза");
    expect(&mut w, "Контакт колёс");
    for _ in 0..6 {
        w.frame(vec![]);
    }
    expect(&mut w, "Вперёд");
    capture(&mut w, "rover-forward", 100, size);
    for _ in 0..13 {
        w.frame(vec![]);
    }
    expect(&mut w, "Назад");
    for _ in 0..9 {
        w.frame(vec![]);
    }
    expect(&mut w, "Поворот направо");
    capture(&mut w, "rover-turn", 100, size);
    tap(&mut w, "Следить за роботом");
    capture(&mut w, "rover-follow", 100, size);
    tap(&mut w, "Карта и старт");
    expect(&mut w, "Окружение");
    capture(&mut w, "rover-map", 100, size);
    tap(&mut w, "Расставить в CAD");
    expect(&mut w, "Левое колесо");
    capture(&mut w, "rover-cad", 100, size);
}

#[test]
fn arduino_shaft_from_gallery() {
    let size = [1500, 940];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Моторы");
    expect(&mut w, "Мотор TT с колесом");
    capture(&mut w, "tt-gallery", 100, size);
    tap(&mut w, "Сборки");
    expect(&mut w, "Мотор TT с колесом");
    let run = w
        .ctx
        .read_response(Id::new(("example-run", "TTWheel")))
        .unwrap();
    w.click(run.rect.center());
    expect(&mut w, "Пауза");
    capture(&mut w, "tt-wheel", 100, size);
    expect(&mut w, "На валу");
    expect(&mut w, "Прямой ход");
    for _ in 0..29 {
        w.frame(vec![]);
    }
    expect(&mut w, "Остановка");
    for _ in 0..9 {
        w.frame(vec![]);
    }
    expect(&mut w, "Обратный ход");
    capture(&mut w, "tt-reverse", 100, size);
    tap(&mut w, "Расставить в CAD");
    expect(&mut w, "Сопрячь с валом");
    tap(&mut w, "Сопрячь с валом");
    capture(&mut w, "tt-mate", 100, size);
    tap(&mut w, "Снять с вала");
    assert!(!w.editor.doc.views.modules.has_drives());
    tap(&mut w, "Сопрячь с валом");
    tap(&mut w, "Закрепить");
    assert!(w.editor.doc.views.modules.has_drives());
    expect(&mut w, "На валу");
}

#[test]
fn arduino_electronics_assembly_workspace() {
    let size = [1500, 940];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/ServoBench/project.sldrproj");
    w.editor.open_simulation(root.to_str());
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    expect(&mut w, "Сборка 3D");
    tap(&mut w, "Запустить");
    expect(&mut w, "Пауза");
    expect(&mut w, "Горят 1 из 1");
    capture(&mut w, "assembly-simulation", 100, size);
    tap(&mut w, "Расставить в CAD");
    expect(&mut w, "Электроника");
    expect(&mut w, "Серво SG90");
    tap(&mut w, "Серво SG90");
    capture(&mut w, "assembly-placement", 100, size);
    tap(&mut w, "Сверху");
    w.frame(vec![]);
    let from = w.editor.electronics_test_point(1);
    let before = w.editor.doc.bytes().unwrap();
    drag(&mut w, from, from + vec2(35., 12.));
    let after = w.editor.doc.bytes().unwrap();
    assert_ne!(before, after);
    w.editor.rewind_ui(false);
    assert_eq!(before, w.editor.doc.bytes().unwrap());
    w.editor.rewind_ui(true);
    assert_eq!(after, w.editor.doc.bytes().unwrap());
    tap(&mut w, "Готово");
    tap(&mut w, "Симуляция");
    expect(&mut w, "Сборка 3D");
    tap(&mut w, "К схеме");
    expect(&mut w, "В сборку");
    tap(&mut w, "В сборку");
    expect(&mut w, "Электроника");
    assert_eq!(after, w.editor.doc.bytes().unwrap());
}

#[test]
fn arduino_blink_in_workspace() {
    for (pct, size) in [(100, [1440, 900]), (150, [1440, 930]), (200, [1920, 1240])] {
        let mut w = Workbench::new(1, pct, size);
        w.editor = Editor::new(crate::Studio::new(
            crate::build(crate::Plate::SAMPLE).unwrap(),
        ));
        w.editor.open_arduino(None);
        if std::env::var_os("UNO_CAPTURE").is_some() {
            w.capture = Some(Atlas::default())
        }
        for _ in 0..4 {
            w.frame(vec![]);
        }
        let canvas = w.ctx.read_response(Id::new("uno-circuit")).unwrap();
        assert!(
            canvas.rect.right() <= canvas.interact_rect.right() + 1.,
            "{:?} clipped to {:?}",
            canvas.rect,
            canvas.interact_rect
        );
        capture(&mut w, "empty", pct, size);
        expect(&mut w, "Перетащите компонент из библиотеки");
        if pct == 100 {
            pan_and_drop(&mut w, size);
        }
        tap(&mut w, "Примеры");
        tap(&mut w, "Мигание светодиода");
        capture(&mut w, "ready", pct, size);
        tap(&mut w, "Запустить");
        let out = w.frame(vec![]);
        w.visible(&out, "Горят 1 из 1");
        capture(&mut w, "on", pct, size);
        for _ in 0..2 {
            w.frame(vec![]);
        }
        let out = w.frame(vec![]);
        w.visible(&out, "Горят 0 из 1");
        capture(&mut w, "off", pct, size);
        tap(&mut w, "Пауза");
        tap(&mut w, "+100 мс");
        tap(&mut w, "Стоп");
        tap(&mut w, "Очистить");
        tap(&mut w, "Rev3 · ATmega328P");
        tap(&mut w, "170 гнёзд + 4 шины");
        tap(&mut w, "Красный · 5 мм");
        tap(&mut w, "330 Ом · 0,25 Вт");
        expect(&mut w, "330 Ом · 0,25 Вт");
        tap(&mut w, "Схема Blink");
        tap(&mut w, "Схема");
        capture(&mut w, "circuit", pct, size);
        library_and_bends(&mut w, pct, size);
        tap(&mut w, "Запустить");
        let out = w.frame(vec![]);
        w.visible(&out, "Горят 1 из 1");

        if pct == 100 {
            tap(&mut w, "Стоп");
            tap(&mut w, "Схема и код");
            edit_and_rewire(&mut w);
            // The LEDs, breadboard rails and library also contain “+” labels.
            let frame = w.frame(vec![]);
            let right = w
                .ctx
                .read_response(Id::new("uno-circuit"))
                .unwrap()
                .rect
                .right();
            let plus = frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == "+" && t.pos.x > right => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("new sketch button");
            w.click(plus);
            expect(&mut w, "Перетащите компонент из библиотеки");
        }
    }
}

#[track_caller]
fn expect(w: &mut Workbench, name: &str) {
    let frame = w.frame(vec![]);
    if !frame
        .shapes
        .iter()
        .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains(name)))
    {
        let status: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().len() > 6 => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        panic!("missing {name}. Visible {status:?}");
    }
    w.visible(&frame, name);
}
fn edit_and_rewire(w: &mut Workbench) {
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    let scale = ((r.width() - 16.) / 900.).min((r.height() - 8.) / 520.);
    let at = |x: f32, y: f32| r.center() + vec2(x - 450., y - 260.) * scale;
    w.click(at(400., 484.));
    w.key(Key::Delete, false);
    tap(w, "+100 мс");
    expect(w, "Горят 0 из 1");
    tap(w, "Стоп");
    w.click(at(293., 402.));
    w.click(at(740., 355.));
    tap(w, "+100 мс");
    expect(w, "Горят 1 из 1");
    tap(w, "Стоп");
    let from = at(730., 274.);
    let to = at(680., 70.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Default::default(),
    };
    w.frame(vec![Event::PointerMoved(from), button(from, true)]);
    w.frame(vec![Event::PointerMoved(to)]);
    w.frame(vec![button(to, false)]);
    tap(w, "+100 мс");
    expect(w, "Горят 0 из 1");
    tap(w, "Стоп");
    w.key(Key::Z, true);
    tap(w, "+100 мс");
    expect(w, "Горят 1 из 1");
    let frame = w.frame(vec![]);
    let p = frame
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text().contains("const byte led") => {
                Some(t.pos + vec2(15., 7.))
            }
            _ => None,
        })
        .unwrap();
    w.click(p);
    w.key(Key::A, true);
    w.frame(vec![Event::Paste(
        "void setup(){pinMode(12,OUTPUT);} void loop(){digitalWrite(12,HIGH);}".into(),
    )]);
    tap(w, "+100 мс");
    expect(w, "Горят 0 из 1");
}
fn drag(w: &mut Workbench, from: Pos2, to: Pos2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Default::default(),
    };
    w.frame(vec![Event::PointerMoved(from)]);
    w.frame(vec![press(from, true)]);
    w.frame(vec![Event::PointerMoved(from.lerp(to, 0.2))]);
    w.frame(vec![Event::PointerMoved(to)]);
    w.frame(vec![press(to, false)]);
    w.frame(vec![]);
}
fn library_and_bends(w: &mut Workbench, pct: u32, size: [u32; 2]) {
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    let scale = ((r.width() - 16.) / 900.).min((r.height() - 8.) / 520.);
    let at = |x: f32, y: f32| r.center() + vec2(x - 450., y - 260.) * scale;
    let frame = w.frame(vec![]);
    let led = w.visible(&frame, "Красный · 5 мм");
    drag(w, led, at(615., 281.));
    expect(w, "На плате");
    tap(w, "+100 мс");
    expect(w, "Горят 1 из 2");
    tap(w, "Стоп");
    w.key(Key::Z, true);
    drag(w, at(310., 41.), at(330., 81.));
    expect(w, "Тяните изгиб");
    capture(w, "bends", pct, size);
    drag(w, at(330., 81.), at(375., 76.));
    expect(w, "Тяните изгиб");
    w.key(Key::Delete, false);
    expect(w, "Тяните провод");
}

fn pan_and_drop(w: &mut Workbench, size: [u32; 2]) {
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    for _ in 0..4 {
        drag(
            w,
            r.lerp_inside(vec2(0.18, 0.21)),
            r.lerp_inside(vec2(0.82, 0.79)),
        );
    }
    let frame = w.frame(vec![]);
    let uno = w.visible(&frame, "Rev3 · ATmega328P");
    drag(w, uno, r.center());
    let frame = w.frame(vec![]);
    let label = w.visible(&frame, "A1");
    assert!(
        r.contains(label) && label.y > r.center().y,
        "Uno must land under the pointer"
    );
    capture(w, "far", 100, size);
    tap(w, "100%");
    let frame = w.frame(vec![]);
    assert!(r.contains(w.visible(&frame, "A1")));
}

#[test]
fn arduino_parts_and_live_pot() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Схема");
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    for (name, x, y) in [
        ("Драйвер моторов", 0.26, 0.46),
        ("WS2812B · 8 RGB", 0.7, 0.27),
        ("Керамика · 100 нФ", 0.52, 0.59),
        ("Полярный · 100 мкФ", 0.62, 0.59),
        ("Линейный · 10 кОм", 0.74, 0.59),
        ("ИК · аналоговый AO", 0.46, 0.27),
        ("330 Ом · 0,25 Вт", 0.86, 0.59),
    ] {
        // The strip can be below the fold on a 900 px display.
        if name.starts_with("WS2812B") {
            tap(&mut w, "Поиск компонентов");
            w.frame(vec![Event::Text("ws2812b".into())]);
        }
        let frame = w.frame(vec![]);
        let from = w.visible(&frame, name);
        drag(&mut w, from, r.lerp_inside(vec2(x, y)));
        if name.starts_with("WS2812B") {
            tap(&mut w, "На схеме");
            tap(&mut w, "Каталог");
        }
        if name.starts_with("ИК") {
            expect(&mut w, "Белый 0");
        }
    }
    expect(&mut w, "Сопротивление");
    capture(&mut w, "parts", 100, size);
    tap(&mut w, "Номиналы");
    tap(&mut w, "4.7 кОм");
    expect(&mut w, "кОм");
    w.click(r.lerp_inside(vec2(0.62, 0.59)));
    expect(&mut w, "Ёмкость");
    tap(&mut w, "Номиналы");
    tap(&mut w, "470 мкФ");
    capture(&mut w, "capacitor", 100, size);
    tap(&mut w, "На схеме");
    expect(&mut w, "470 мкФ");
    expect(&mut w, "4.7 кОм");
    tap(&mut w, "L298N");
    expect(&mut w, "Перемычки");
    tap(&mut w, "ENA");
    tap(&mut w, "WS2812B");
    expect(&mut w, "Пиксели");
    tap(&mut w, "Примеры");
    tap(&mut w, "Лента и потенциометр");
    tap(&mut w, "Запустить");
    expect(&mut w, "Выполняется");
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    let scale = ((r.width() - 16.) / 900.).min((r.height() - 8.) / 520.);
    w.click(r.center() + vec2(239., 36.) * scale);
    expect(&mut w, "Положение");
    expect(&mut w, "Светятся 8 из 8");
    capture(&mut w, "rainbow", 100, size);
    let frame = w.frame(vec![]);
    let start = w.visible(&frame, "Положение");
    drag(&mut w, start + vec2(165., 0.), start + vec2(44., 0.));
    expect(&mut w, "Выполняется");
    expect(&mut w, "Светятся 0 из 8");
    drag(&mut w, start + vec2(46., 0.), start + vec2(195., 0.));
    expect(&mut w, "Светятся 8 из 8");
}

#[test]
fn arduino_tt_motor_in_workspace() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    let frame = w.frame(vec![]);
    let from = w.visible(&frame, "DC · редуктор");
    drag(&mut w, from, r.center());
    expect(&mut w, "Мотор TT · 1:48");
    let scale = ((r.width() - 16.) / 900.).min((r.height() - 8.) / 520.);
    for (dy, mark) in [(-19., "M+"), (19., "M−")] {
        w.frame(vec![Event::PointerMoved(
            r.center() + vec2(-118., dy) * scale,
        )]);
        expect(&mut w, mark);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Мотор TT и L298N");
    tap(&mut w, "Запустить");
    expect(&mut w, "Вперёд");
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    w.click(r.center() + vec2(234., -124.) * scale);
    expect(&mut w, "Мотор TT · 1:48");
    capture(&mut w, "motor", 100, size);
    tap(&mut w, "Схема");
    capture(&mut w, "motor-circuit", 100, size);
    for _ in 0..35 {
        w.frame(vec![]);
    }
    expect(&mut w, "Назад");
    capture(&mut w, "motor-reverse", 100, size);
    tap(&mut w, "Пауза");
    expect(&mut w, "Продолжить");
}

#[test]
fn arduino_robot_circuit_and_track() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/DriveBot/DriveBot.ino");
    w.editor.open_arduino(Some(file.to_str().unwrap()));
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    expect(&mut w, "Привязать к сборке");
    tap(&mut w, "Симуляция");
    expect(&mut w, "Колёса");
    tap(&mut w, "Запустить");
    expect(&mut w, "Пауза");
    capture(&mut w, "drivebot", 100, size);
    tap(&mut w, "Гусеницы");
    expect(&mut w, "Скольжение");
    tap(&mut w, "+100 мс");
    expect(&mut w, "Продолжить");
    tap(&mut w, "Стоп");
    tap(&mut w, "К схеме");
    tap(&mut w, "Привязать к сборке");
    expect(&mut w, "Импортировать");
    capture(&mut w, "drivebot-link", 100, size);
    tap(&mut w, "Отмена");
}

#[test]
#[ignore = "opens the local demo produced by drive_bot_local_assembly"]
fn arduino_robot_embedded_steps() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let demo = root.join("output/Kinetra-Simulation/DriveBot/project.sldrproj");
    let file = if demo.is_file() {
        demo
    } else {
        root.join("tmp/drivebot-demo/project.sldrproj")
    };
    w.editor.open_simulation(Some(file.to_str().unwrap()));
    assert!(w.editor.folder.is_some());
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let start = std::time::Instant::now();
    for _ in 0..3 {
        w.frame(vec![]);
    }
    while !w.editor.doc.views.modules.ready(&w.ctx) {
        assert!(start.elapsed().as_secs() < 240);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    expect(&mut w, "Вращать выходной вал");
    tap(&mut w, "+100 мс");
    expect(&mut w, "Продолжить");
    capture(&mut w, "robot-assembly", 100, size);
    tap(&mut w, "Сверху");
    capture(&mut w, "robot-top", 100, size);
    tap(&mut w, "Полигон");
    tap(&mut w, "Продолжить");
    expect(&mut w, "Пауза");
    capture(&mut w, "robot-track", 100, size);
    tap(&mut w, "Стоп");
    tap(&mut w, "3D-вид");
    expect(&mut w, "STEP схемы");
}

#[test]
fn arduino_examples_gallery() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    expect(&mut w, "Мигание светодиода");
    capture(&mut w, "gallery", 100, size);
    expect(&mut w, "Два мотора TT");
    tap(&mut w, "Устройство или пин");
    w.frame(vec![Event::Text("L298N D5".into())]);
    expect(&mut w, "Два мотора TT");
    tap(&mut w, "×");
    expect(&mut w, "Мигание светодиода");
    tap(&mut w, "К редактору");
    expect(&mut w, "Перетащите компонент из библиотеки");
    tap(&mut w, "Примеры");
    tap(&mut w, "Аналоговые сигналы");
    expect(&mut w, "Диммер");
    let run = w
        .ctx
        .read_response(Id::new(("example-run", "LevelMeter")))
        .unwrap();
    w.click(run.rect.center());
    expect(&mut w, "Выполняется");
    expect(&mut w, "Положение");
    expect(&mut w, "Светятся 9 из 10");
    capture(&mut w, "level", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Заряд конденсатора");
    tap(&mut w, "Запустить");
    expect(&mut w, "Выполняется");
    capture(&mut w, "rc", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Моторы");
    tap(&mut w, "Мотор с регулятором");
    tap(&mut w, "Запустить");
    expect(&mut w, "Положение");
    capture(&mut w, "knob", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Два мотора TT");
    tap(&mut w, "Запустить");
    expect(&mut w, "Вперёд");
    capture(&mut w, "twin", 100, size);
    expect(&mut w, "TwinDrive");
    tap(&mut w, "Примеры");
    tap(&mut w, "Свет");
    tap(&mut w, "Светофор");
    tap(&mut w, "Запустить");
    expect(&mut w, "Светятся 1 из 3");
    capture(&mut w, "traffic", 100, size);
}

#[test]
fn arduino_nano_actuators_power_and_examples() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Схема");
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    let scale = ((r.width() - 16.) / 900.).min((r.height() - 8.) / 520.);
    let at = |x: f32, y: f32| r.center() + vec2(x - 450., y - 260.) * scale;
    for (q, name, x, y, mark) in [
        ("nano", "Classic · ATmega328P", 250., 145., "Arduino Nano"),
        ("sg90", "Серво SG90", 550., 145., "Угол"),
        ("mg996", "Серво MG996", 708., 351., "Угол"),
        ("n20", "Мотор N20", 439., 351., "Обороты"),
        ("источник", "Источник питания", 170., 351., "Мощность"),
    ] {
        tap(&mut w, "Поиск компонентов");
        w.frame(vec![Event::Text(q.into())]);
        let frame = w.frame(vec![]);
        let origin = w.visible(&frame, name);
        drag(&mut w, origin, at(x, y));
        expect(&mut w, mark);
        tap(&mut w, "×");
    }
    tap(&mut w, "На схеме");
    capture(&mut w, "devices", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Nano");
    capture(&mut w, "nano-gallery", 100, size);
    tap(&mut w, "MG996 и потенциометр");
    tap(&mut w, "Запустить");
    expect(&mut w, "Положение");
    expect(&mut w, "133°");
    capture(&mut w, "servo-knob", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Поворот SG90");
    tap(&mut w, "Запустить");
    expect(&mut w, "Выполняется");
    capture(&mut w, "sweep", 100, size);
    tap(&mut w, "Примеры");
    tap(&mut w, "Мотор N20 и L298N");
    tap(&mut w, "Запустить");
    for _ in 0..7 {
        w.frame(vec![]);
    }
    expect(&mut w, "300 об/мин");
    tap(&mut w, "На схеме");
    tap(&mut w, "Мотор N20");
    expect(&mut w, "Обороты");
    capture(&mut w, "n20", 100, size);
    tap(&mut w, "PS1");
    expect(&mut w, "Мощность");
    capture(&mut w, "power", 100, size);
}

#[test]
fn arduino_instruments_and_wire_picker() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Схема");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("прибор".into())]);
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    for (name, x, hint) in [
        ("Вольтметр", -160., "Подключите параллельно"),
        ("Амперметр", 160., "Подключите последовательно"),
    ] {
        let frame = w.frame(vec![]);
        let origin = w.visible(&frame, name);
        drag(&mut w, origin, r.center() + vec2(x, 0.));
        expect(&mut w, hint);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Аналоговые сигналы");
    tap(&mut w, "Вольтметр и амперметр");
    tap(&mut w, "Схема");
    tap(&mut w, "Запустить");
    expect(&mut w, "5.000");
    expect(&mut w, "мА");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("прибор".into())]);
    capture(&mut w, "meters", 100, size);
    tap(&mut w, "Провод");
    expect(&mut w, "Фиолетовый");
    capture(&mut w, "wire-colors", 100, size);
    tap(&mut w, "Зелёный");
    expect(&mut w, "Симуляция запущена");
}

#[test]
fn arduino_scope_drag_zoom_hold_and_return() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Схема");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("осциллограф".into())]);
    let frame = w.frame(vec![]);
    let start = w.visible(&frame, "2 канала · A, B, GND");
    let r = w.ctx.read_response(Id::new("uno-circuit")).unwrap().rect;
    drag(&mut w, start, r.center());
    expect(&mut w, "100 мс/дел");
    expect(&mut w, "Развернуть");
    tap(&mut w, "Примеры");
    tap(&mut w, "Аналоговые сигналы");
    tap(&mut w, "ШИМ · Сравнение D9");
    tap(&mut w, "Схема");
    tap(&mut w, "Запустить");
    expect(&mut w, "1 мс/дел");
    expect(&mut w, "25%");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("осциллограф".into())]);
    capture(&mut w, "scope", 100, size);
    tap(&mut w, "Развернуть");
    expect(&mut w, "490.2 Гц");
    expect(&mut w, "976.6 Гц");
    capture(&mut w, "scope-panel", 100, size);
    tap(&mut w, "Пауза");
    tap(&mut w, "1 мс/дел");
    tap(&mut w, "500 мкс/дел");
    tap(&mut w, "1 В/дел");
    tap(&mut w, "2 В/дел");
    expect(&mut w, "500 мкс/дел");
    expect(&mut w, "2 В/дел");
    expect(&mut w, "Продолжить");
    w.frame(vec![Event::PointerMoved(r.center())]);
    expect(&mut w, "t = ");
    capture(&mut w, "scope-zoom", 100, size);
    tap(&mut w, "К схеме");
    expect(&mut w, "500 мкс/дел");
    expect(&mut w, "Развернуть");
    tap(&mut w, "Продолжить");
    expect(&mut w, "Пауза");
}

#[test]
fn arduino_serial_send_button_enter_and_pause() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Свет");
    tap(&mut w, "Светодиод через Serial");
    expect(&mut w, "Введите команду");
    tap(&mut w, "Запустить");
    expect(&mut w, "Горят 0 из 1");
    expect(&mut w, "1 — включить");
    tap(&mut w, "Введите команду");
    w.frame(vec![Event::Text("1".into())]);
    tap(&mut w, "Отправить");
    expect(&mut w, "Светодиод включён");
    expect(&mut w, "Горят 1 из 1");
    capture(&mut w, "serial-led", 100, size);
    tap(&mut w, "Новая строка (LF)");
    tap(&mut w, "Оба (CRLF)");
    tap(&mut w, "Пауза");
    tap(&mut w, "Введите команду");
    w.frame(vec![Event::Text("0".into())]);
    w.key(Key::Enter, false);
    expect(&mut w, "В очереди 3 Б");
    expect(&mut w, "Горят 1 из 1");
    tap(&mut w, "+100 мс");
    expect(&mut w, "Горят 0 из 1");
    expect(&mut w, "Светодиод выключен");
    tap(&mut w, "Продолжить");
    tap(&mut w, "Очистить вывод");
    expect(&mut w, "Ожидание данных от скетча");
    tap(&mut w, "Введите команду");
    w.frame(vec![Event::Text("?".into())]);
    w.key(Key::Enter, false);
    expect(&mut w, "Светодиод выключен");
    tap(&mut w, "Стоп");
    expect(&mut w, "чтобы отправлять команды скетчу");
}

#[test]
fn arduino_serial_sg90_accepts_angles_from_the_monitor() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }

    tap(&mut w, "Примеры");
    tap(&mut w, "Nano");
    tap(&mut w, "SG90 через Serial");
    expect(&mut w, "Введите команду");
    tap(&mut w, "Запустить");
    expect(&mut w, "Введите угол от 0 до 180");
    expect(&mut w, "SV1  90°");
    tap(&mut w, "Введите команду");
    w.frame(vec![Event::Text("135".into())]);
    w.key(Key::Enter, false);
    for _ in 0..7 {
        w.frame(vec![]);
    }
    expect(&mut w, "Задан угол 135°");
    expect(&mut w, "SV1  135°");
    capture(&mut w, "serial-sg90", 100, size);

    w.frame(vec![Event::Text("181".into())]);
    tap(&mut w, "Отправить");
    expect(&mut w, "Нужно целое число");
    expect(&mut w, "SV1  135°");
    w.frame(vec![Event::Text("0".into())]);
    w.key(Key::Enter, false);
    for _ in 0..12 {
        w.frame(vec![]);
    }
    expect(&mut w, "SV1  0°");
}

#[test]
fn arduino_cnc_shield_and_stepstick() {
    let size = [1440, 900];
    let mut w = Workbench::new(1, 100, size);
    w.editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    w.editor.open_arduino(None);
    if std::env::var_os("UNO_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    for _ in 0..4 {
        w.frame(vec![]);
    }
    tap(&mut w, "Примеры");
    tap(&mut w, "Устройство или пин");
    w.frame(vec![Event::Text("nema17".into())]);
    tap(&mut w, "CNC Shield и NEMA 17");
    tap(&mut w, "+100 мс");
    expect(&mut w, "36.0°");
    tap(&mut w, "Поиск компонентов");
    w.frame(vec![Event::Text("nema17".into())]);
    expect(&mut w, "Драйвер · STEP/DIR");
    expect(&mut w, "Uno · 4 оси");
    capture(&mut w, "cnc-shield", 100, size);
    tap(&mut w, "×");
    tap(&mut w, "Стоп");
    tap(&mut w, "На схеме");
    tap(&mut w, "DRV1");
    expect(&mut w, "Микрошаг");
    tap(&mut w, "1/4");
    tap(&mut w, "+100 мс");
    expect(&mut w, "9.0°");
    tap(&mut w, "Примеры");
    tap(&mut w, "NEMA 17 и A4988");
    tap(&mut w, "+100 мс");
    expect(&mut w, "18.0°");
    capture(&mut w, "stepper", 100, size);
}
