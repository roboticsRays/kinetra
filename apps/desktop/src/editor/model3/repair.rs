//! Explicit STEP import on a transient design. No file path from a saved
//! operation is ever opened during regeneration or Undo/Redo.
use super::*;
use std::path::Path;
impl Panel {
    pub(super) fn repaired_snapshot(&self) -> Result<Op> {
        let path = Path::new(self.repair_file.trim().trim_matches('"'));
        if !path.is_file()
            || !path
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("step") || ext.eq_ignore_ascii_case("stp")
                })
        {
            return Err("Укажите файл STEP или STP с одной деталью".into());
        }
        let gap = self.op.args["gap"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0. && *v <= 1.)
            .ok_or("Зазор должен быть больше 0 и не больше 1 мм")?;
        let patch = self.op.args["patch_holes"]
            .as_bool()
            .ok_or("Проверьте режим закрытия отверстий")?;
        let mut s = Box::new(Session::default());
        let reply = s.execute(
            "file.insert_step",
            &json!({"path":std::path::absolute(path)?}),
        )?;
        let feature = reply["feature"]
            .as_u64()
            .ok_or("Не удалось вставить STEP")?;
        if let Some(report) = s
            .model
            .result(feature)
            .and_then(|r| r.import_report.clone())
        {
            let _ = report.settled();
        }
        s.model.settle_import_checks();
        let state = s.model.state();
        let [part] = state.bodies.as_slice() else {
            return Err("Для восстановления нужен STEP с одним телом".into());
        };
        let name = part.name.to_string();
        let response = s
            .execute(
                "body.repair",
                &json!({"body":name,"gap":gap,"patch_holes":patch}),
            )
            .map_err(|why| format!("Восстановление не выполнено. {why}"))?;
        let report = &response["repair"];
        if report["closed"] != true || report["modelling"] != true {
            return Err("Осталась открытая или непригодная для моделирования оболочка. Проверьте зазор и отверстия".into());
        }
        let state = s.model.state();
        let body = state.body(&name).ok_or("Ядро не вернуло деталь")?;
        let record = serde_json::to_string(&body.body.try_record()?)?;
        let mut op = Op::new("snapshot", None);
        op.tool = Some(Operand {
            id: 0,
            record: record.into(),
        });
        op.args = json!({"repaired":true,"gap":gap,"patch_holes":patch,"faces":report["faces"],"area_patches":report["holes"].as_array().map(|a|a.iter().filter(|v|v["patched"]==true).count())});
        Ok(op)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn step_repair_must_not_reopen_the_input_during_rebuild() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("solidarcad-repair-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let file = dir.join("block.step");
        let text = include_str!(
            "../../../../../tmp/sc/tests/step-regressions/block_edge_off_its_face.step"
        );
        std::fs::write(&file, text)?;
        let mut panel = Panel::new(Op::new("repair_step", None), Target::New, None);
        panel.repair_file = file.to_string_lossy().into();
        panel.op.args["gap"] = json!(2);
        assert!(panel.repaired_snapshot().is_err());
        panel.op.args["gap"] = json!(0.2);
        // An invalid tolerance alone must not produce an allegedly repaired solid.
        assert!(panel.repaired_snapshot().is_err());
        let example = include_str!("../../../../../examples/view3d-repair.step");
        std::fs::write(&file, example)?;
        let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
        e.doc = Document::default();
        panel.apply(&mut e)?;
        assert_eq!(e.doc.parts.len(), 1);
        assert!(e.doc.parts[0].volume > 0.);
        std::fs::remove_file(file)?;
        std::fs::remove_dir(dir)?;
        let bytes = e.doc.bytes()?;
        e.travel(false);
        assert!(e.doc.parts.is_empty());
        e.travel(true);
        assert_eq!(e.doc.parts.len(), 1);
        let restored = File::restore(serde_json::from_slice(&bytes)?)?;
        assert!((e.doc.parts[0].volume - restored.parts[0].volume).abs() < 1e-6);
        Ok(())
    }
}
