use super::*;
use sim::GND;

#[test]
fn circuit_project_persistence_and_external_edits() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "solidar-wiring-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir(&dir)?;
    create_sketch(&dir)?;
    let source = dir.join("Arduino/Arduino.ino");
    let file = source.with_extension("sldrcircuit");
    let mut p = Program::from_project(&dir)?;
    let lab = p.files[0].lab.as_mut().unwrap();
    assert_eq!(lab.scene, Scene::default());
    lab.change(|s| {
        *s = Scene::blink();
        s.wires.pop();
    });
    assert!(p.dirty());
    p.save_project_files()?;
    assert!(!p.dirty());
    assert_eq!(std::fs::read_to_string(&source)?, STARTER);
    let mut q = Program::from_project(&dir)?;
    let lab = q.files[0].lab.as_mut().unwrap();
    assert_eq!(lab.scene.wires.len(), 2);
    lab.change(|s| s.wires.clear());
    std::fs::write(&file, "external")?;
    assert!(q.save_project_files().is_err() && q.dirty());
    let mut loaded = Program::from_project(&dir)?;
    let lab = loaded.files[0].lab.as_mut().unwrap();
    assert!(lab.load_error.is_some());
    lab.add(Item::Device(Component::Led));
    assert!(loaded.save_project_files().is_err());
    assert_eq!(std::fs::read_to_string(&file)?, "external");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn add_remove_and_run() {
    let mut lab = Lab::new(Scene::default());
    lab.start(BLINK, 0., false);
    assert!(lab.error);
    lab.add(Item::Board(Controller::Uno));
    lab.add(Item::Device(Component::Led));
    for pin in [Pin(0, 13), Pin(1, 0), Pin(1, 1), Pin(0, GND)] {
        lab.contact(pin)
    }
    lab.start(BLINK, 0., false);
    assert_eq!(lab.sim.as_ref().unwrap().signals.led[0], 255);
    lab.tools.selected = Some(Selection::Part(0));
    lab.delete();
    assert!(!lab.scene.has_board && lab.scene.wires.is_empty() && lab.sim.is_none());
    lab.history(false);
    assert_eq!(lab.scene.wires.len(), 2);
    lab.history(true);
    assert!(!lab.scene.has_board);
    lab.history(false);
    lab.start("bad", 0., false);
    assert!(lab.error && lab.sim.is_none());
}

#[test]
fn empty_tabs_and_explicit_example() -> Result<()> {
    let mut p = Program::default();
    let scene = |p: &Program| p.files[p.active].lab.as_ref().unwrap().scene.clone();
    assert_eq!(scene(&p), Scene::default());
    p.open_sketch("Blink", BLINK, Scene::blink());
    assert_eq!(p.files[p.active].text, BLINK);
    assert_eq!(scene(&p), Scene::blink());
    p.new_tab();
    assert_eq!(scene(&p), Scene::default());
    p.open(true)?;
    assert_eq!(scene(&p), Scene::default());
    p.path = format!("test-blank-{}.ino", std::process::id());
    p.open(true)?;
    assert_eq!(scene(&p), Scene::default());
    let standalone = Source::loaded(Path::new(&p.path), BLINK);
    assert_eq!(standalone.lab.unwrap().scene, Scene::default());
    p.select(1);
    assert_eq!(scene(&p), Scene::blink());
    Ok(())
}

impl Program {
    pub(in crate::editor) fn edit_for_checkpoint(&mut self){
        self.files[0].text.push_str("// session");
        self.files[0].lab.as_mut().unwrap().change(|s| *s=Scene::blink());
    }
}
