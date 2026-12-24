//! Exercise the illustrated assembly workflow in a temporary project.
//! Set SKETCH_INPUT_CAPTURE when running the ignored test to export the images.
use super::team_guide::{click_text, display};
use super::*;
use std::fs;

const SIZE: [u32; 2] = [1440, 1000];

fn shot(w: &mut Workbench, label: &str) {
    // Limit the screenshot to the relevant controls at 100% scale.
    let [x, y, width, height] = match label {
        "project" => [462, 359, 516, 282],
        "menu" => [0, 0, 1052, 710],
        "base" | "bar" => [1018, 179, 419, 436],
        "moving" => [380, 180, 1058, 540],
        "joint" => [355, 180, 1083, 550],
        "hinge" => [356, 179, 1082, 804],
        "axis" => [540, 140, 896, 660],
        "mates" => [265, 174, 1172, 558],
        "rotate" => [0, 0, 1440, 890],
        _ => unreachable!(),
    };
    let mut out = display(w);
    let delta = vec2(-(x as f32), -(y as f32));
    for clipped in &mut out.shapes {
        clipped.clip_rect = clipped.clip_rect.translate(delta);
        clipped.shape.translate(delta);
    }
    let dir = std::path::PathBuf::from(std::env::var_os("SKETCH_INPUT_CAPTURE").unwrap());
    fs::create_dir_all(&dir).unwrap();
    w.capture.as_ref().unwrap().save(
        &w.ctx,
        out,
        [width, height],
        &dir.join(format!("{label}-100.png")),
    );
}

fn insert_part(w: &mut Workbench, name: &str, fixed: bool) {
    click_text(w, "СБОРКА");
    if fixed {
        shot(w, "menu");
    }
    click_text(w, "Вставить компонент");
    let out = display(w);
    w.click(w.visible(&out, "Обзор…") - vec2(130., 0.));
    let input = format!("examples\\Сборка\\{name}.sldrcad");
    // Cargo runs tests from the desktop crate. Direct runs start at the repository root.
    let input = if Path::new(&input).is_file() {
        input
    } else {
        format!("..\\..\\{input}")
    };
    w.key(Key::A, true);
    w.frame(vec![Event::Text(input)]);
    let out = display(w);
    w.visible(&out, "Закрепить в сборке");
    if !fixed {
        let x = w.visible(&out, "X");
        w.click(x + vec2(32., 0.));
        w.key(Key::A, true);
        w.frame(vec![Event::Text("100".into())]);
        w.key(Key::Enter, false);
    }
    w.key(Key::Tab, false);
    shot(w, if fixed { "base" } else { "bar" });
    click_text(w, "Вставить");
    let i = usize::from(!fixed);
    assert_eq!(w.editor.doc.parts.len(), i + 1, "{}", w.editor.message);
    assert_eq!(w.editor.doc.grounded(i), fixed);
    assert_eq!(w.editor.doc.name(i), name);
    assert_eq!(
        w.editor.doc.parts[i].spec.component.pose.t[0],
        if fixed { 0. } else { 100. }
    );
}

fn project_point(w: &Workbench, point: [f32; 3]) -> Pos2 {
    let r = w.editor.nav.scene_frame.unwrap().0;
    let [x, y, _] = w.editor.scene_projection(r).unwrap().point(point);
    r.min + vec2(x, y)
}

#[test]
#[ignore = "Regenerate the assembly illustrations with SKETCH_INPUT_CAPTURE"]
fn capture_assembly_guide() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut w = Workbench::new(6, 100, SIZE);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.load_workspace("", "")?;
    display(&mut w);
    click_text(&mut w, "Файл");
    click_text(&mut w, "Создать");
    // Display a portable example path, never a user's home directory.
    w.editor.project_form.as_mut().unwrap().path = r"D:\Проекты".into();
    click_text(&mut w, "Робот");
    w.frame(vec![Event::Text("Шарнир".into())]);
    click_text(&mut w, "Добавить программу Arduino");
    shot(&mut w, "project");
    w.editor.project_form.as_mut().unwrap().path = dir.path().display().to_string();
    click_text(&mut w, "Создать");
    if let Some(f) = &w.editor.project_form {
        panic!("form error {}", f.error);
    }
    let root = dir.path().join("Шарнир");
    assert!(root.join("project.sldrproj").exists());
    w.editor.switch_tab("Сборка.sldrcad")?;
    assert!(w.editor.is_assembly());
    display(&mut w);
    Ok(())
}

#[test]
#[ignore = "Regenerate the assembly illustrations with SKETCH_INPUT_CAPTURE"]
fn capture_assembly_guide_parts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = std::path::PathBuf::from(std::env::var_os("SKETCH_INPUT_CAPTURE").unwrap());
    let root = dir.path().join("Шарнир");
    fs::create_dir(&root)?;
    fs::write(
        root.join("project.sldrproj"),
        r#"{"format":"solidarcad.project/1","assembly":"Сборка.sldrcad"}"#,
    )?;
    for name in ["Сборка.sldrcad", "Деталь 1.sldrcad"] {
        fs::write(root.join(name), Document::default().bytes()?)?;
    }
    let path = root.join("Сборка.sldrcad").display().to_string();
    let mut w = Workbench::new(6, 100, SIZE);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.load_workspace(&path, &path)?;
    display(&mut w);
    assert!(w.editor.is_assembly());
    insert_part(&mut w, "Основание", true);
    insert_part(&mut w, "Планка", false);
    w.editor.clear_model_selection();
    w.editor.camera.yaw = -0.43;
    w.editor.camera.tilt = 0.66;
    w.editor.camera.zoom = 0.85;
    w.editor.camera.pan = [-0.19, 0.];
    display(&mut w);
    w.editor.save_all()?;
    let file = root.join("Сборка.sldrcad");
    fs::copy(&file, dest.join("До сопряжения.sldrcad"))?;
    w.key(Key::J, false);
    display(&mut w);
    let at = project_point(&w, [100., 0., 7.]);
    w.click(at);
    shot(&mut w, "moving");
    assert_eq!(w.editor.assembly.picking, Some(1), "{at:?}");
    let at = project_point(&w, [0., 0., 10.]);
    w.click(at);
    shot(&mut w, "joint");
    assert_eq!(w.editor.assembly.picking, None, "{at:?}");
    click_text(&mut w, "Жёсткая связь");
    display(&mut w);
    click_text(&mut w, "Вращательная пара");
    shot(&mut w, "hinge");
    click_text(&mut w, "Применить");
    assert_eq!(
        w.editor.doc.parts[1].spec.component.mates.len(),
        1,
        "{}",
        w.editor.message
    );
    w.editor.camera.pan = [0.; 2];
    w.editor.camera.zoom = 1.1;
    display(&mut w);
    let rest = w.editor.doc.parts[1].spec.component.pose;
    // The selected surface of the inverted bar rests on the top of the base.
    let p = rest.point([0., 0., 7.]);
    assert!(p[0].abs() < 1e-5 && p[1].abs() < 1e-5 && (p[2] - 10.).abs() < 1e-5);
    w.editor.save_all()?;
    fs::copy(&file, dest.join("Шарнир.sldrcad"))?;
    let back = File::load(&file.display().to_string())?;
    assert!(back.grounded(0));
    assert_eq!(back.parts[1].spec.component.mates.len(), 1);
    check_rotation(&mut w);
    Ok(())
}

#[test]
#[ignore = "Regenerate the in-place illustration with SKETCH_INPUT_CAPTURE"]
fn capture_assembly_guide_inplace() -> Result<()> {
    let dest = std::path::PathBuf::from(std::env::var_os("SKETCH_INPUT_CAPTURE").unwrap());
    fs::create_dir_all(&dest)?;
    // Check an independent connection on parts already in place.
    let mut placed = Workbench::new(1, 100, SIZE);
    placed.capture = Some(Atlas::default());
    placed.editor.load_placed_sample()?;
    fs::write(
        dest.join("Поворотная пластина.sldrcad"),
        placed.editor.doc.bytes()?,
    )?;
    display(&mut placed);
    click_text(&mut placed, "СБОРКА");
    click_text(&mut placed, "Соединение по месту");
    display(&mut placed);
    for p in [[-20., 0., 5.], [45., 0., 5.]] {
        placed.click(project_point(&placed, p));
    }
    display(&mut placed);
    click_text(&mut placed, "Вращательная пара");
    placed.click(project_point(&placed, [0., 0., 5.]));
    shot(&mut placed, "axis");
    click_text(&mut placed, "Создать соединение");
    assert!(!placed.editor.placing());
    Ok(())
}
// The extended face-mate dialog uses the opposite order from the J tool.
#[test]
#[ignore = "Regenerate the face mate illustration with SKETCH_INPUT_CAPTURE"]
fn capture_assembly_guide_faces() -> Result<()> {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Сборка/До сопряжения.sldrcad");
    let dir = tempfile::tempdir()?;
    let copy = dir.path().join("До сопряжения.sldrcad");
    fs::copy(source, &copy)?;
    let path = copy.display().to_string();
    let mut w = Workbench::new(6, 100, SIZE);
    w.capture = Some(Atlas::default());
    w.editor.draft = None;
    w.editor.load_workspace(&path, &path)?;
    w.editor.clear_model_selection();
    w.editor.camera.yaw = -0.43;
    w.editor.camera.tilt = 0.66;
    w.editor.camera.zoom = 0.8;
    w.editor.camera.pan = [-0.17, 0.];
    click_text(&mut w, "Вид");
    click_text(&mut w, "Расширенный интерфейс");
    click_text(&mut w, "Вставка");
    click_text(&mut w, "Сборка");
    display(&mut w);
    for (label, point) in [
        ("1. Опора", [0., 0., 10.]),
        ("2. Подвижная", [100., 0., 7.]),
    ] {
        click_text(&mut w, label);
        w.click(project_point(&w, point));
    }
    display(&mut w);
    click_text(&mut w, "Совпадение");
    shot(&mut w, "mates");
    click_text(&mut w, "Совпадение");
    click_text(&mut w, "Добавить сопряжение");
    assert_eq!(
        w.editor.doc.parts[1].spec.component.mates.len(),
        1,
        "{}",
        w.editor.message
    );
    Ok(())
}
#[test]
fn assembly_help_menu_and_about() -> Result<()> {
    let size = [1440, 900];
    let mut w = Workbench::new(6, 100, size);
    w.capture = Some(Atlas::default());
    w.editor.load_workspace("", "")?;
    click_text(&mut w, "Справка");
    click_text(&mut w, "Сборки и сопряжения");
    let titles = [
        "Создайте проект для сборки",
        "Откройте сборку и выберите команду вставки",
        "Вставьте и закрепите основание",
        "Добавьте подвижную планку",
        "Выберите подвижную грань и опору",
        "Совместите центры граней",
        "Разрешите планке вращаться",
        "Проверьте движение и сохраните сборку",
        "Соедините уже расставленные детали",
        "Задайте отдельное условие для двух граней",
    ];
    for (i, title) in titles.iter().enumerate() {
        let out = display(&mut w);
        w.visible(&out, title);
        w.visible(&out, &format!("{} из {}", i + 1, titles.len()));
        if matches!(i, 0 | 4 | 8) {
            w.save_frame(&format!("assembly-guide-{}", i + 1), 100, size);
        }
        if i + 1 < titles.len() {
            w.click(w.visible(&out, "Далее"));
        }
    }
    click_text(&mut w, "Назад");
    click_text(&mut w, "Увеличить снимок");
    click_text(&mut w, "К инструкции");
    assert!(!w.editor.has_pending_changes());

    let size = [880, 640];
    let mut small = Workbench::new(6, 100, size);
    small.capture = Some(Atlas::default());
    small.editor.load_workspace("", "")?;
    small.editor.shell.about = true;
    click_text(&mut small, "Сборки и сопряжения · инструкция");
    click_text(&mut small, "3  Опора");
    let out = display(&mut small);
    small.visible(&out, titles[2]);
    small.visible(&out, "Увеличить снимок");
    small.save_frame("assembly-compact", 100, size);
    Ok(())
}

#[test]
fn assembly_guide_project_shortcut_preserves_model() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Шарнир");
    fs::create_dir(&root)?;
    fs::write(
        root.join("project.sldrproj"),
        r#"{"format":"solidarcad.project/1","assembly":"Сборка.sldrcad"}"#,
    )?;
    let dir_source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Сборка");
    let file = root.join("Сборка.sldrcad");
    fs::copy(dir_source.join("Шарнир.sldrcad"), &file)?;
    let mut w = Workbench::new(6, 100, SIZE);
    let name = file.display().to_string();
    w.editor.load_workspace(&name, &name)?;
    assert_eq!(w.editor.doc.parts.len(), 2);
    assert!(w.editor.doc.grounded(0));
    assert_eq!(w.editor.doc.parts[1].spec.component.mates.len(), 1);
    let before = w.editor.doc.parts[1].spec.component.pose;
    click_text(&mut w, "Шарнир");
    click_text(&mut w, "Сборки и сопряжения · инструкция");
    let out = display(&mut w);
    w.visible(&out, "Справка · Сборки и сопряжения");
    assert!(w.editor.doc.parts[1].spec.component.pose == before);
    assert!(!w.editor.has_pending_changes());
    Ok(())
}

fn check_rotation(w: &mut Workbench) {
    display(w);
    let rest = w.editor.doc.parts[1].spec.component.pose;
    let r = w.editor.nav.scene_frame.unwrap().0;
    let (a, b) = w.editor.test_joint_handle(r).expect("rotation grip");
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    w.frame(vec![Event::PointerMoved(a)]);
    w.frame(vec![button(a, true)]);
    w.frame(vec![Event::PointerMoved(b)]);
    w.frame(vec![button(b, false)]);
    if w.capture.is_some() {
        shot(w, "rotate");
    }
    assert!(w.editor.doc.parts[1].spec.component.pose != rest);
    assert!(w.editor.doc.parts[0].spec.component.pose == Default::default());
    click_text(w, "Вернуть изначальное положение");
    assert!(w.editor.doc.parts[1].spec.component.pose == rest);
}

#[test]
fn assembly_example_rotation_after_reopening() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Сборка/Шарнир.sldrcad");
    let file = dir.path().join("Шарнир.sldrcad");
    fs::copy(source, &file)?;
    let name = file.display().to_string();
    let mut w = Workbench::new(6, 100, SIZE);
    w.editor.draft = None;
    w.editor.load_workspace(&name, &name)?;
    check_rotation(&mut w);
    Ok(())
}
