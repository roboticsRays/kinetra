use super::*;

fn editor() -> Result<Editor> {
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.doc = File::load(&home::sample_path("view3d-params.sldrcad"))?;
    Ok(e)
}
fn column(field: Field) -> Aspect {
    Aspect {
        body: 1,
        stage: 0,
        field,
    }
}

pub(in crate::editor) fn sample_configurations() -> Result<Document> {
    let mut e = editor()?;
    e.doc.sketches.clear();
    let mut p = ConfigPanel::begin(&e.doc, "variants")?;
    p.series = "12; 16".into();
    p.series(&e.doc)?;
    for f in [
        Field::Dimension("length".into()),
        Field::Material,
        Field::Appearance,
        Field::Visible,
        Field::Code,
    ] {
        p.toggle_aspect(&e.doc, column(f))?;
    }
    for (i, (name, h, l, m)) in [
        ("Компактный", "8", "32", 3),
        ("Стандарт", "12", "40", 1),
        ("Усиленный", "16", "55", 0),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Arc::make_mut(&mut p.table.rows[i]);
        r.name = name.into();
        r.cells[0] = h.into();
        let data = p.aspects.rows.get_mut(&r.id).unwrap();
        data.code = format!("КФ.0{}", i + 1);
        data.description = format!("Блок {l} × 20 × {h} мм");
        let (mat, rho, rgb) = workbench::MATERIALS[m];
        data.cells[0] = Cell::Text(l.into());
        data.cells[1] = Cell::Stock(Some((mat.into(), rho)));
        data.cells[2] = Cell::Look(Some((mat.into(), [rgb[0], rgb[1], rgb[2], 255])));
        data.cells[4] = Cell::Text(data.code.clone());
    }
    p.table.active = Some("Компактный".into());
    p.perform(Action::Apply(1), &mut e, &Context::default())?;
    Ok(e.doc)
}

#[test]
fn config_family_geometry_properties_roundtrip_and_export() -> Result<()> {
    let doc = sample_configurations()?;
    assert_eq!(doc.drawing.code, "КФ.02");
    assert_eq!(doc.views.materials[&1].0, "Алюминий");
    assert!((doc.parts[0].volume - 9600.).abs() < 1e-5);
    let bytes = doc.bytes()?;
    let copy = File::restore(serde_json::from_slice(&bytes)?)?;
    let t = copy.views.configs.as_ref().unwrap();
    assert_eq!(t.active.as_deref(), Some("Стандарт"));
    for (i, (name, volume, mat)) in [
        ("Компактный", 5120., "АБС"),
        ("Стандарт", 9600., "Алюминий"),
        ("Усиленный", 17600., "Сталь"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = copy.resolve_configuration(t, name)?;
        assert!((r.parts[0].volume - volume).abs() < 1e-5);
        assert_eq!(r.views.materials[&1].0, mat);
        assert_eq!(r.body_look(1).unwrap().0, mat);
        assert_eq!(r.parts[0].spec.component.code, format!("КФ.0{}", i + 1));
        assert_eq!(
            r.drawing.note,
            copy.views.aspects.rows[&t.rows[i].id].description
        );
    }
    if let Some(dir) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
        std::fs::write(
            std::path::Path::new(&dir).join("configuration-family.sldrcad"),
            bytes,
        )?;
    }
    Ok(())
}

#[test]
fn config_default_duplicate_sort_and_inactive_row_edit() -> Result<()> {
    let mut e = editor()?;
    e.doc = sample_configurations()?;
    let ctx = Context::default();
    let mut p = ConfigPanel::begin(&e.doc, "new_config")?;
    let base = p.table.rows[0].id;
    let active = p.table.rows[1].id;
    let copy = p.table.rows[3].id;
    assert_eq!(p.table.rows[3].cells[0], "12");
    assert!(p.aspects.rows[&copy] == p.aspects.rows[&active]);
    assert_ne!(p.table.row_identity(copy), p.table.row_identity(active));
    p.perform(Action::Remove(0), &mut e, &ctx)?;
    p.perform(Action::Move(0, 1), &mut e, &ctx)?;
    p.perform(Action::Sort(true), &mut e, &ctx)?;
    assert_eq!(p.table.rows[0].id, base);
    let i = p.selected_index();
    assert_eq!(p.table.rows[i].id, copy);
    Arc::make_mut(&mut p.table.rows[i]).cells[0] = "13,5".into();
    p.aspects.rows.get_mut(&copy).unwrap().cells[3] = Cell::Flag(false);
    p.perform(Action::Save, &mut e, &ctx)?;
    assert!(e.doc.hidden.is_empty());
    assert_eq!(
        e.doc
            .views
            .configs
            .as_ref()
            .unwrap()
            .active_row()
            .unwrap()
            .id,
        active
    );
    let mut p = ConfigPanel::begin(&e.doc, "config")?;
    assert!(!p.perform(Action::Activate(i), &mut e, &ctx)?);
    assert_eq!(e.doc.hidden, vec![0]);
    assert!((e.doc.parts[0].volume - 10800.).abs() < 1e-5);
    p.remove(i);
    p.perform(Action::Save, &mut e, &ctx)?;
    assert!(e.doc.hidden.is_empty());
    assert_eq!(
        e.doc
            .views
            .configs
            .as_ref()
            .unwrap()
            .active_row()
            .unwrap()
            .id,
        base
    );
    assert!(!e.doc.views.aspects.rows.contains_key(&copy));
    e.travel(false);
    assert_eq!(e.doc.hidden, vec![0]);
    e.travel(true);
    assert!(e.doc.hidden.is_empty());
    Ok(())
}

#[test]
fn config_stage_and_plain_extrusion_without_user_parameters() -> Result<()> {
    let mut e = editor()?;
    let mut s = Profile {
        model_id: 1,
        tool: Tool::Rect,
        points: vec![[-20., -20.], [20., 20.]],
        depth: 10.,
        ..Default::default()
    };
    s.features.push(Feature {
        outer_support: false,
        reserve: None,
        pull: None,
        id: 5,
        book: None,
        rules: vec![],
        witness: None,
        frame: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0., 0., 10.]],
        cut: true,
        tool: Tool::Rect,
        points: vec![[0., 0.], [5., 5.]],
        depth: 2.,
    });
    e.doc = Document {
        parts: vec![Rc::new(s.make()?)],
        selected: Some(0),
        ..Default::default()
    };
    let mut p = ConfigPanel::begin(&e.doc, "new_config")?;
    p.toggle_aspect(&e.doc, column(Field::Depth))?;
    p.toggle_aspect(
        &e.doc,
        Aspect {
            stage: 5,
            ..column(Field::Suppressed)
        },
    )?;
    let id = p.table.rows[1].id;
    let data = p.aspects.rows.get_mut(&id).unwrap();
    data.cells = vec![Cell::Text("15".into()), Cell::Flag(true)];
    p.perform(Action::Apply(1), &mut e, &Context::default())?;
    assert_eq!(e.doc.parts[0].spec.suppressed, [0]);
    assert!((e.doc.parts[0].volume - 24000.).abs() < 1e-5);
    let copy = File::restore(serde_json::from_slice(&e.doc.bytes()?)?)?;
    let restored = copy.resolve_configuration(copy.views.configs.as_ref().unwrap(), "Основное")?;
    assert!(restored.parts[0].spec.suppressed.is_empty());
    assert!((restored.parts[0].volume - 15950.).abs() < 1e-5);
    Ok(())
}

#[test]
fn config_series_atomic_rules_and_legacy() -> Result<()> {
    let mut e = editor()?;
    e.doc = File::load(&home::sample_path("view3d-config.sldrcad"))?;
    let original = e.doc.bytes()?;
    let mut p = ConfigPanel::begin(&e.doc, "variants")?;
    p.series = "10;;25".into();
    assert!(p.series(&e.doc).is_err());
    assert_eq!(p.table.rows.len(), 3);
    p.series = "7,5; 12; 25".into();
    p.series(&e.doc)?;
    let ctx = Context::default();
    assert!(p.perform(Action::Activate(5), &mut e, &ctx).is_err());
    assert_eq!(e.doc.bytes()?, original);
    p.perform(Action::Check, &mut e, &ctx)?;
    assert!(p.report.contains("с ошибками 1"), "{}", p.report);
    p.perform(Action::Apply(3), &mut e, &ctx)?;
    assert!((e.doc.parts[0].volume - 6000.).abs() < 1e-5);
    let mut vars = e.doc.variables.clone();
    vars[0].expression = "11".into();
    let changed = e.doc.reparameterize(vars)?;
    assert_eq!(
        changed.views.configs.unwrap().active_row().unwrap().cells[0],
        "11"
    );
    Ok(())
}

#[test]
fn config_feature_expression_and_parameter_rename() -> Result<()> {
    let mut e = editor()?;
    let ctx = Context::default();
    let mut p = ConfigPanel::begin(&e.doc, "new_config")?;
    p.toggle_aspect(&e.doc, column(Field::Dimension("length".into())))?;
    let a = p.table.rows[0].id;
    let b = p.table.rows[1].id;
    p.aspects.rows.get_mut(&a).unwrap().cells[0] = Cell::Text("32,5".into());
    p.aspects.rows.get_mut(&b).unwrap().cells[0] = Cell::Text("Height3 * 3".into());
    p.perform(Action::Apply(0), &mut e, &ctx)?;
    assert!((e.doc.parts[0].volume - 6500.).abs() < 1e-5);
    let mut vars = e.doc.variables.clone();
    vars[0].name = "HeightB".into();
    let renamed = e.doc.reparameterize(vars)?;
    let next =
        renamed.resolve_configuration(renamed.views.configs.as_ref().unwrap(), "Вариант 1")?;
    assert!((next.parts[0].volume - 6000.).abs() < 1e-5);
    Ok(())
}

#[test]
fn config_direct_edits_follow_only_the_active_row() -> Result<()> {
    let mut e = editor()?;
    e.doc = sample_configurations()?;
    let mut changed = e.doc.clone();
    changed.solid_finish(1, [14, 100, 217]);
    changed.drawing.code = "КФ.02-А".into();
    let mut s = changed.parts[0].spec.clone();
    s.base.as_mut().unwrap().args["length"] = json!(48.);
    changed.parts[0] = Rc::new(s.make()?);
    e.change(changed);
    let t = e.doc.views.configs.as_ref().unwrap();
    let other = e.doc.resolve_configuration(t, "Компактный")?;
    assert_eq!(other.body_look(1).unwrap().0, "АБС");
    assert_eq!(other.drawing.code, "КФ.01");
    let restored = other.resolve_configuration(t, "Стандарт")?;
    assert_eq!(restored.body_look(1).unwrap().1, [14, 100, 217, 255]);
    assert_eq!(restored.drawing.code, "КФ.02-А");
    assert!((restored.parts[0].volume - 11520.).abs() < 1e-5);
    e.travel(false);
    assert_eq!(e.doc.drawing.code, "КФ.02");
    Ok(())
}

#[test]
fn config_invalid_aspect_and_missing_feature_do_not_commit() -> Result<()> {
    let mut e = editor()?;
    e.doc = sample_configurations()?;
    let before = e.doc.bytes()?;
    let mut p = ConfigPanel::begin(&e.doc, "config")?;
    let ctx = Context::default();
    let id = p.table.rows[0].id;
    p.aspects.rows.get_mut(&id).unwrap().cells[0] = Cell::Text("0".into());
    assert!(p.perform(Action::Apply(0), &mut e, &ctx).is_err());
    p.aspects.columns[0].body = 999;
    assert!(p.perform(Action::Apply(1), &mut e, &ctx).is_err());
    assert_eq!(e.doc.bytes()?, before);
    let mut file: File = serde_json::from_slice(&before)?;
    file.views.aspects.rows.remove(&id);
    assert!(File::restore(file).is_err());
    Ok(())
}
