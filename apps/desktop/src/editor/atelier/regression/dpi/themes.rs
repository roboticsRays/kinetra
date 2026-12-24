//! Exercise the real title bars. Reuse a single egui context across documents.
use super::*;

#[test]
fn desktop_theme_roundtrip() {
    let size = [1440, 900];
    let mut w = Workbench::new(5, 100, size);
    if std::env::var_os("SKETCH_INPUT_CAPTURE").is_some() {
        w.capture = Some(Atlas::default());
    }
    let example = |name: &str| format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
    let button = |w: &Workbench| {
        let r = w
            .ctx
            .read_response(Id::new("theme-switch"))
            .expect("theme switch")
            .rect;
        assert!(
            w.screen.contains_rect(r),
            "switch outside the header: {r:?}"
        );
        r.center()
    };
    for (mode, name) in [
        (WorkspaceMode::Home, "home"),
        (WorkspaceMode::Model, "model"),
        (WorkspaceMode::Sketch, "sketch"),
        (WorkspaceMode::Model, "extrude"),
        (WorkspaceMode::Code, "code"),
        (WorkspaceMode::Sim, "sim"),
        (WorkspaceMode::Drawing, "drawing"),
    ] {
        if mode == WorkspaceMode::Sketch {
            w.editor = setup(10);
        } else {
            w.editor = Editor::new(Studio::new(build(Plate::SAMPLE).unwrap()));
            match name {
                "model" => w.editor.open_project(&example("support.sldrcad")),
                "extrude" => w.editor.open_extrusion(&example("cylinder.sldrcad")),
                "code" => w.editor.open_arduino(Some(&example("Blink/Blink.ino"))),
                "sim" => w
                    .editor
                    .open_simulation(Some(&example("DriveBot/DriveBot.ino"))),
                "drawing" => w.editor.open_drawing(&example("eskd-housing.sldrcad")),
                _ => w.editor.navigate(mode),
            }
        }
        for _ in 0..3 {
            w.frame(vec![]);
        }
        assert!(w.editor.mode() == mode, "{name}");
        let dirty = w.editor.project.dirty;
        let undo = w.editor.undo.len();
        if w.ctx.colors().dark {
            w.click(button(&w));
        }
        assert_eq!(w.ctx.theme(), Theme::Light, "{name}");
        if w.capture.is_some() {
            w.frame(vec![Event::PointerGone]);
            w.save_frame(&format!("day-{name}"), 100, size);
        }
        w.click(button(&w));
        assert_eq!(w.ctx.theme(), Theme::Dark, "{name}");
        let out = w.frame(vec![Event::PointerGone]);
        assert!(
            out.shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r)
            if r.fill == w.ctx.colors().panel && r.rect.width() > 150.)),
            "{name}"
        );
        w.save_frame(&format!("night-{name}"), 100, size);
        if mode == WorkspaceMode::Drawing {
            let at = w.visible(&out, "Белая бумага");
            w.click(at);
            let white = w.frame(vec![]);
            assert!(
                white
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, Shape::Rect(r)
                if r.fill == Color32::WHITE && r.rect.width() > 300.))
            );
            assert_eq!(w.ctx.theme(), Theme::Dark);
        }
        assert!(w.editor.mode() == mode && w.editor.project.dirty == dirty);
        assert_eq!(w.editor.undo.len(), undo, "{name}");
    }
}
