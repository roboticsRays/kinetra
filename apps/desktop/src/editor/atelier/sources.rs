use super::*;

// A reference is to a document model, never to the current row in the tree.
// The journal of Source is a last evaluated snapshot, also used when frozen.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Source {
    pub id: u64,
    pub frozen: bool,
    #[serde(default)]
    pub prefix: String,
}
impl Book {
    pub(super) fn sketch_sources(&self) -> impl Iterator<Item = u64> + '_ {
        self.live_source().into_iter().chain(self.links.iter()
            .filter(|l| !l.frozen && l.sketch_curve.is_some())
            .map(|l| l.source_id))
    }
    pub(super) fn live_source(&self) -> Option<u64> {
        self.source.as_ref().filter(|s| !s.frozen).map(|s| s.id)
    }
    pub(super) fn from_source(&self, src: &Profile, live: bool, prefix: &str) -> Result<Self> {
        if src.model_id == 0 && live {
            return Err("У источника нет постоянного номера".into());
        }
        let mut b = self.clone();
        let other = src.book.as_ref().ok_or("Источник без журнала")?;
        b.source_ops = self.source_commands(other, prefix)?;
        if b.source_ops.is_empty() {
            return Err("Эскиз-источник пуст".into());
        }
        b.source_plane = src.plane;
        b.source_world = true;
        b.source_mount = src.mount;
        b.source = live.then(|| Source {
            id: src.model_id,
            frozen: false,
            prefix: prefix.to_owned(),
        });
        Ok(b)
    }
    pub(super) fn update_source(&mut self, doc: &Document) -> Result<bool> {
        let Some(link) = self.source.as_ref().filter(|l| !l.frozen) else {
            return Ok(false);
        };
        let src = doc
            .sketches
            .iter()
            .find(|p| p.model_id == link.id)
            .ok_or("Не найден исходный эскиз")?;
        let next = self.from_source(src, true, &link.prefix)?;
        if *self == next {
            return Ok(false);
        }
        *self = next;
        Ok(true)
    }
}
impl Profile {
    fn source_ids(&self) -> impl Iterator<Item = u64> + '_ {
        // An inherited journal is a snapshot, not an additional provider.
        // Its former references can even point back to this consumer.
        self.book
            .iter()
            .filter(|_| self.shared.is_none())
            .chain(self.features.iter()
                .filter(|f| f.pull.as_ref().and_then(|p| p.source).is_none())
                .filter_map(|f| f.book.as_ref()))
            .flat_map(Book::sketch_sources)
            .chain(self.features.iter().filter_map(|f| f.pull.as_ref()?.source))
            .chain(self.operations3().filter_map(|op| op.chain_source()))
            .chain(self.operations3().flat_map(|op| op.section_sources()))
    }
    pub(in crate::editor) fn dependencies_ready(
        &self,
        doc: &Document,
        parts: &[bool],
        sketches: &[bool],
    ) -> Result<bool> {
        let active = self.active_inputs()?;
        for id in active.source_ids().chain(active.shared) {
            let i = doc
                .sketches
                .iter()
                .position(|p| p.model_id == id && id != 0)
                .ok_or_else(|| format!("Эскиз-источник #{id} не найден"))?;
            if !sketches[i] {
                return Ok(false);
            }
        }
        Ok(active.ready(parts)? && active.limits_ready(doc, parts)?)
    }
    pub(in crate::editor) fn uses_sketch(&self, id: u64) -> bool {
        self.shared == Some(id) || self.source_ids().any(|i| i == id)
    }
}
impl Studio2 {
    pub(super) fn sources_ui(
        &mut self,
        ui: &mut Ui,
        doc: &Document,
        b: &mut Book,
        mount: Option<extrusion::Frame>,
    ) {
        ui.separator();
        ui.label("Исходный эскиз Source");
        let mut next = None;
        if let Some(link) = &b.source {
            ui.label(format!(
                "Эскиз #{} · {}",
                link.id,
                if link.frozen {
                    "заморожен"
                } else {
                    "связан"
                }
            ));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(if link.frozen {
                        "Возобновить"
                    } else {
                        "Заморозить"
                    })
                    .clicked()
                {
                    let mut n = b.clone();
                    n.source.as_mut().unwrap().frozen = !link.frozen;
                    next = Some(n.update_source(doc).map(|_| n));
                }
                if ui.button("Сделать независимым").clicked() {
                    let mut n = b.clone();
                    n.source = None;
                    next = Some(Ok(n));
                }
            });
        }
        if b.source.is_none() {
            ui.horizontal(|ui| {
                for (i, p) in PLANES.iter().enumerate() {
                    if ui.selectable_label(b.source_plane == i, *p).clicked() {
                        let mut n = b.clone();
                        n.source_plane = i;
                        n.source_world = true;
                        n.source_mount = None;
                        n.reference_mount = mount;
                        next = Some(Ok(n))
                    }
                }
            });
        }
        ui.label("Префикс локальных параметров");
        ui.add(TextEdit::singleline(&mut self.source_prefix).hint_text("Например, Base_"));
        ui.small("Префикс изменит имена локальных параметров копии и ссылки на них. Общие параметры сохранят имена.");
        for (i, s) in doc
            .sketches
            .iter()
            .enumerate()
            .filter(|(_, s)| s.book.is_some())
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Эскиз {} · #{}", i + 1, s.model_id));
                for (live, title) in [(true, "Связать"), (false, "Взять копию")] {
                    if ui.small_button(title).clicked() {
                        next = Some(b.from_source(s, live, self.source_prefix.trim()).map(
                            |mut n| {
                                n.reference_mount = mount;
                                n
                            },
                        ))
                    }
                }
            });
        }
        if let Some(next) = next {
            self.report = match next.and_then(|n| self.accept_revision(b, n)) {
                Ok(()) => "Источник обновлён".into(),
                Err(e) => e.to_string(),
            }
        }
    }
}
