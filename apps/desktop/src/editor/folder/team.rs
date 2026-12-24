//! Collaborative folder projects. A scan only signals change. Before applying
//! it we validate the actual on-disk versions and build a complete replacement
//! for each affected model. No editor state is transferred over the network.
use super::*;
use scan::{Files, Peer, Presence, Scan};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
mod locks;
mod scan;
mod sync;
#[cfg(test)]
mod tests;
mod ui;

type Worker = std::thread::JoinHandle<std::result::Result<Scan, String>>;
#[derive(Default)]
pub(super) struct Team {
    seen: Files,
    next: Option<Instant>,
    last_full_scan: Option<Instant>,
    worker: Option<Worker>,
    pending: Option<Scan>,
    assembly: bool,
    open: bool,
    force: bool,
    alias: String,
    presence: Option<Presence>,
    peers: Vec<Peer>,
    held: BTreeMap<String, locks::Guard>,
    owners: BTreeMap<String, String>,
    conflicts: BTreeSet<String>,
    problem: String,
    status: String,
    autosave: bool,
    timer: Option<(u64, Instant)>,
}
impl Team {
    pub(super) fn refresh_assembly(&mut self) {
        self.assembly = true;
        self.next = None;
    }
    fn receive(&mut self, result: std::result::Result<Scan, String>) {
        match result {
            Ok(mut scan) => {
                self.peers = std::mem::take(&mut scan.peers);
                self.update_owners(std::mem::take(&mut scan.owners));
                self.pending = Some(scan);
            }
            Err(error) => {
                self.pending = None;
                self.problem = error;
            }
        }
    }
    fn schedule(&mut self, root: &Path, ctx: &Context, part: String, editing: bool) -> Result<()> {
        if self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            let job = self.worker.take().unwrap();
            self.receive(
                job.join()
                    .unwrap_or_else(|_| Err("Прервана проверка проекта".into())),
            );
        }
        let delay = Duration::from_secs(2);
        ctx.request_repaint_after(delay);
        if self.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
            return Ok(());
        }
        if !self.force && self.next.is_some_and(|at| Instant::now() < at) {
            return Ok(());
        }
        let pulse = self
            .presence
            .as_ref()
            .map(|p| {
                p.writer(Peer {
                    name: self.alias.clone(),
                    part,
                    editing,
                })
            })
            .transpose()?;
        // Some servers preserve timestamps on replace or round them to
        // seconds. Refresh the hashes periodically even for equal sizes.
        let cache = if self.force
            || self
                .last_full_scan
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
        {
            self.last_full_scan = Some(Instant::now());
            Files::new()
        } else {
            self.seen.clone()
        };
        self.force = false;
        self.next = Some(Instant::now() + delay);
        let root = root.to_owned();
        let wake = ctx.clone();
        self.worker = Some(
            std::thread::Builder::new()
                .name("project-watch".into())
                .spawn(move || {
                    let result = scan::inspect(&root, &cache, pulse).map_err(|e| e.to_string());
                    wake.request_repaint();
                    result
                })?,
        );
        Ok(())
    }
}
impl Editor {
    fn editing_model(&self) -> bool {
        self.draft.is_some()
            || self.model_tool.is_some()
            || self.direct_edit_active()
            || self.joint_interaction()
            || self.pull.is_some()
            || self.controls.current.is_some()
            || self.controls.mirror.is_some()
            || self.picking_plane
            || self.body_command()
    }
    pub(in crate::editor) fn finish_edit_frame(&mut self) {
        if self.folder.is_none() {
            return;
        }
        if self.editing_model() && !self.begin_edit() {
            self.stop_direct();
            self.cancel_model_tool();
            self.cancel_body_command();
            self.assembly.clear();
            self.controls = Controls::default();
        }
        self.release_idle_edits();
    }
    fn team_busy(&self) -> bool {
        self.editing_model()
            || self.config_panel.is_some()
            || self.project_form.is_some()
            || self.shell.save_path.is_some()
            || self.exchange.is_some()
            || self.shared_setup_open()
            || self
                .parameter_panel
                .as_ref()
                .is_some_and(|r| *r != self.doc.variables)
    }
    pub(in crate::editor) fn watch_team(&mut self, ctx: &Context) {
        let Some(p) = &mut self.folder else { return };
        // Regression workbenches have their own synthetic clock and drive the
        // same reconcile step explicitly, without background filesystem jobs.
        if cfg!(test) && !p.team.force && p.team.worker.is_none() && p.team.pending.is_none() {
            return;
        }
        let active = filename(&self.path).to_owned();
        if let Err(e) = p.team.schedule(
            &p.root,
            ctx,
            active,
            self.project.dirty || self.draft.is_some(),
        ) {
            p.team.problem = e.to_string();
            return;
        }
        if self.team_busy() || ctx.wants_keyboard_input() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(scan) = self.folder.as_mut().unwrap().team.pending.take() else {
            return;
        };
        match self.reconcile(scan.files) {
            Ok(()) => self.maybe_publish(Instant::now()),
            Err(e) => {
                let text = e.to_string();
                let team = &mut self.folder.as_mut().unwrap().team;
                if team.problem != text {
                    self.message = format!("Команда · {text}");
                }
                team.problem = text;
            }
        }
    }
    fn maybe_publish(&mut self, now: Instant) {
        let p = self.folder.as_ref().unwrap();
        if !p.team.autosave
            || !p.team.conflicts.is_empty()
            || !p.team.problem.is_empty()
            || self.team_busy()
            || self.code.dirty()
            || !self.has_pending_changes()
        {
            self.folder.as_mut().unwrap().team.timer = None;
            return;
        }
        let rev = self.next_revision;
        let team = &mut self.folder.as_mut().unwrap().team;
        let (last, since) = *team.timer.get_or_insert((rev, now));
        if last != rev {
            team.timer = Some((rev, now));
            return;
        }
        if now.duration_since(since) < Duration::from_secs(3) {
            return;
        }
        team.timer = None;
        match self.save_all() {
            Ok(()) => {
                self.folder.as_mut().unwrap().team.status = "Модели сохранены в общей папке".into()
            }
            Err(e) => {
                let team = &mut self.folder.as_mut().unwrap().team;
                team.autosave = false;
                team.problem = format!("Автосохранение остановлено · {e}");
                self.message = team.problem.clone();
            }
        }
    }

    #[cfg(test)]
    pub(in crate::editor) fn sync_team_now(&mut self) -> Result<()> {
        if self.team_busy() {
            return Err("Завершите редактирование".into());
        }
        let p = self.folder.as_ref().ok_or("Нет проекта")?;
        let scan = scan::inspect(&p.root, &Files::new(), None)?;
        self.folder
            .as_mut()
            .unwrap()
            .team
            .update_owners(scan.owners);
        self.reconcile(scan.files)
    }
}
