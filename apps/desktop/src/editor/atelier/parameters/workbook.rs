//! A model owns its sibling workbook. Never follow a path supplied by a CAD
//! file, and never overwrite an untracked or concurrently edited spreadsheet.
use super::*;
use std::io::Read;
use std::path::{Path, PathBuf};

fn sibling(path: &Path) -> PathBuf {
    path.with_extension("parameters.xlsx")
}

pub(in crate::editor) fn read(path: &Path, current: &[Variable]) -> Result<(storage::Hash, Vec<Variable>)> {
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err("Для параметров нужен обычный файл Excel".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(8_000_001)
        .read_to_end(&mut bytes)?;
    let vars = xlsx::read(&bytes, current).map_err(|e| format!("{} · {e}", path.display()))?;
    Ok((storage::digest(&bytes), vars))
}

impl Document {
    pub(in crate::editor) fn load_parameters(
        &mut self,
        path: &Path,
        baseline: &mut storage::Baseline,
    ) -> Result<()> {
        let book = sibling(path);
        if !book.try_exists()? {
            return Ok(()); // A model sent on its own still opens from its snapshot.
        }
        let (hash, rows) = read(&book, &self.variables)?;
        if rows != self.variables {
            let mut rebuilt = self
                .reparameterize(rows)
                .map_err(|e| format!("{} · {e}", book.display()))?;
            rebuilt.track_configuration_edits(self)?;
            rebuilt.check_build()?;
            rebuilt.refresh_lattices(self)?;
            *self = rebuilt;
        }
        baseline.workbook = Some((hash, self.variables.clone()));
        Ok(())
    }

    pub(in crate::editor) fn stage_model(
        &self,
        save: &mut storage::Batch,
        path: &Path,
        expected: Option<storage::Hash>,
        baseline: Option<&storage::Baseline>,
    ) -> Result<storage::Baseline> {
        let old = baseline.and_then(|b| b.workbook.as_ref());
        let linked = old.is_some() || !self.variables.is_empty();
        let data = self.model_bytes(linked)?;
        let mut state = storage::Baseline::new(path, &data);
        state.base = Some(Rc::new(self.clone()));
        if linked {
            let book = sibling(path);
            let previous = old.map(|(hash, _)| *hash);
            if storage::current(&book)? != previous {
                return Err(format!("Книга {} изменена или уже существует. Загрузите её через «Параметры документа» или сохраните модель под другим именем.",book.display()).into());
            }
            if let Some((hash, vars)) = old
                && *vars == self.variables
            {
                // A geometry-only save must not reformat the user's Excel file.
                save.depend_on(book, *hash);
                state.workbook = Some((*hash, vars.clone()));
            } else {
                let sheet = xlsx::write(&self.variables)?;
                save.add(&book, &sheet, previous)?;
                state.workbook = Some((storage::digest(&sheet), self.variables.clone()));
            }
        }
        save.add(path, &data, expected)?;
        Ok(state)
    }
    pub(in crate::editor) fn create_model(&self, path: &Path) -> Result<()> {
        let mut save = storage::Batch::default();
        self.stage_model(&mut save, path, None, None)?;
        save.commit()
    }
}

impl Editor {
    pub(super) fn workbook_bar(&self, ui: &mut Ui, rows: &[Variable]) -> bool {
        let path = Path::new(self.path.trim());
        let book = sibling(path);
        let tracked = self
            .baseline
            .as_ref()
            .is_some_and(|b| b.expected(path).is_some());
        let available = tracked && book.is_file() && rows == self.doc.variables;
        let mut reload = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Excel");
            ui.label(book.file_name().unwrap_or_default().to_string_lossy())
                .on_hover_text(book.display().to_string());
            reload = ui
                .add_enabled(available, Button::new("Обновить из Excel"))
                .on_hover_text(
                    "Применить всю сохранённую таблицу к модели. Можно отменить через Ctrl+Z.",
                )
                .on_disabled_hover_text(
                    "Сохраните модель с параметрами. Примените или отмените правки в таблице CAD.",
                )
                .clicked();
        });
        ui.small("Книга обновляется при сохранении модели. В столбце B вводите число или формулу, например =B4+B5.");
        reload
    }

    pub(super) fn reload_parameters(&mut self) -> Result<()> {
        let path = Path::new(self.path.trim());
        if self
            .baseline
            .as_ref()
            .and_then(|b| b.expected(path))
            .is_none()
        {
            return Err("Сначала сохраните модель".into());
        }
        let (hash, rows) = read(&sibling(path), &self.doc.variables)?;
        let doc = self.doc.reparameterize(rows)?;
        let rev = self.doc.revision;
        if doc.variables != self.doc.variables
            || self.baseline.as_ref().is_none_or(|b| b.workbook.is_none())
        {
            self.change(doc);
            if self.doc.revision == rev {
                return Err(self.message.clone().into());
            }
        }
        if let Some(b) = &mut self.baseline {
            b.workbook = Some((hash, self.doc.variables.clone()));
        }
        Ok(())
    }
}
