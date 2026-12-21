//! Opt-in desktop build for interactive inspection. F6 reloads a disposable
//! example, F7/F8 go back and forward. All editing uses the regular Editor.
//! No commands are replayed as input. The log stores geometry state, not keys.
use super::*;
use std::io::Write;
use std::path::PathBuf;

pub(crate) struct Manual {
    editor: Editor,
    case: usize,
    log: std::fs::File,
    directory: PathBuf,
    last: String,
    serial: usize,
}
impl Manual {
    pub(crate) fn new() -> Self {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/native-qa")
            .join(format!(
                "session-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs()
            ));
        std::fs::create_dir_all(&directory).unwrap();
        let log = std::fs::File::create_new(directory.join("observations.txt")).unwrap();
        Self {
            editor: samples::setup(1),
            case: 1,
            log,
            directory,
            last: String::new(),
            serial: 1,
        }
    }
    fn switch(&mut self, case: usize, ctx: &Context) {
        self.case = case;
        self.serial += 1;
        self.editor = samples::setup(case);
        self.last.clear();
        ctx.memory_mut(|m| m.reset_areas());
        if case == 19 {
            let d = self.editor.draft.as_mut().unwrap();
            samples::add(
                d,
                "line",
                json!({"points":[[-20,0],[20,0]],"connect":false}),
            );
            samples::add(d, "centerline", json!({"curves":["l1"],"value":true}));
            let a = d.studio.as_mut().unwrap();
            a.filename = self
                .directory
                .join(format!("profile-{}.dxf", self.serial))
                .display()
                .to_string();
            a.exchange.mode = 0;
            d.fit();
        }
        ctx.request_repaint();
    }
    fn info(&self) -> String {
        let e = &self.editor;
        if let Some(d) = &e.draft
            && let (Some(a), Some(b)) = (&d.studio, &d.spec.book)
        {
            let mut s = format!(
                "{} curves | {} steps | {}",
                a.scene.lines.len(),
                if b.actions.is_empty() {
                    b.ops.len()
                } else {
                    b.actions.len()
                },
                a.tool
            );
            match self.case {
                1 | 2 => {
                    s += &format!(
                        " | areas {:?}, selected {:?}",
                        a.scene
                            .areas
                            .iter()
                            .map(|x| (x * 1000.).round() / 1000.)
                            .collect::<Vec<_>>(),
                        b.selected(&a.scene)
                    )
                }
                3 | 16 => {
                    s += &format!(
                        " | cut={} depth={}",
                        d.on_face.as_ref().is_some_and(|f| f.cut),
                        d.spec.depth
                    )
                }
                8 | 9 => {
                    s += &format!(
                        " | reference={:?}",
                        a.scene.dimension_roles.values().collect::<Vec<_>>()
                    )
                }
                10 | 11 => {
                    s += &format!(" | {} | duplicate={}", a.scene.status, a.feedback.duplicate)
                }
                12 | 14 | 22 => {
                    s += &format!(
                        " | pick {:?} | first {:?}",
                        a.picks.first(),
                        a.scene.lines.first().and_then(|l| l.path.first())
                    )
                }
                13 => s += &format!(" | snaps={} | input {:?}", a.magnet, a.xy),
                15 => {
                    s += &format!(
                        " | {} links, {} frozen",
                        b.links.len(),
                        b.links.iter().filter(|l| l.frozen).count()
                    )
                }
                17 => s += &format!(" | preview={}", a.change_preview.is_some()),
                18 => s += &format!(" | XYZ {} view {:?}", a.scene.xyz.len(), a.forms.rotation),
                19 | 20 => {
                    s += &format!(
                        " | mode={} | {}",
                        a.exchange.mode,
                        a.report.chars().take(50).collect::<String>()
                    )
                }
                21 => s += &format!(" | prompt={} | input {:?}", e.recovery.prompt, a.xy),
                _ => {}
            }
            s
        } else {
            format!(
                "volume {:.5} | history preview={} | parameters open={}",
                e.doc.parts.first().map_or(0., |p| p.volume),
                e.project.stage_preview.is_some(),
                e.parameter_panel.is_some()
            )
        }
    }
}
impl eframe::App for Manual {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        let key = ctx.input(|i| {
            [Key::F6, Key::F7, Key::F8]
                .into_iter()
                .find(|k| i.key_pressed(*k))
        });
        if let Some(key) = key {
            let case = match key {
                Key::F7 => (self.case + 20) % 22 + 1,
                Key::F8 => self.case % 22 + 1,
                _ => self.case,
            };
            self.switch(case, ctx);
        }
        self.editor.update(ctx, frame);
        let dpi = ctx.native_pixels_per_point().unwrap_or_default() * 96.;
        let label = format!(
            "SK-{:02} | Windows {:.0} dpi | egui {:.2} | {} | F6/F7/F8",
            self.case,
            dpi,
            ctx.pixels_per_point(),
            self.info()
        );
        if self.last != label {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Title(label.clone()));
            let _ = writeln!(self.log, "{:.2}  {}", ctx.input(|i| i.time), label);
            self.last = label;
        }
    }
}
