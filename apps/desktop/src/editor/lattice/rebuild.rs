//! Rebuild derived meshes on the candidate document, before its undo snapshot.
use super::*;

fn remap(old: &Part, new: &Part, id: u32) -> Result<u32> {
    if let Ok(plane) = face::PlaneAnchor::capture(old.local(), id) {
        return plane.resolve(new.local());
    }
    // A render triangle centroid can be inside a curved solid. Project to
    // the original surface before matching the analytic support in the new B-rep.
    let m = &old.mesh;
    let [a, b, c] = m
        .triangles
        .iter()
        .zip(&m.tri_face)
        .filter(|(_, f)| **f == id)
        .map(|(tri, _)| tri.map(|i| coord(m, i)))
        .max_by(|a, b| {
            let area = |&[p, q, r]: &[Point; 3]| {
                let v = cross(add(q, p, -1.), add(r, p, -1.));
                dot(v, v)
            };
            area(a).total_cmp(&area(b))
        })
        .ok_or("Нет исходной грани усиления")?;
    let center = add(add(a, b, 1.), c, 1.).map(|v| v / 3.);
    let body = old.pick_geometry()?;
    let at =
        body.face_surface_points(id as usize, &[center])?[0].ok_or("Не найдена зона усиления")?;
    let n = body
        .face_normal_at(id as usize, at.into())?
        .ok_or("Не найдена нормаль зоны")?;
    let saved = model3::SavedSurface::capture(old, id, at, [n.x, n.y, n.z])?;
    Ok(saved.resolve(new)?.0 as u32)
}

fn source(doc: &Document, id: u64) -> Option<&Rc<Part>> {
    doc.parts
        .iter()
        .chain(doc.deferred.iter().map(|(p, _)| p))
        .find(|p| p.spec.model_id == id)
}

impl Document {
    pub(in crate::editor) fn refresh_lattices(&mut self, before: &Self) -> Result<()> {
        let mut updates = vec![];
        for (i, item) in self.views.meshes.iter().enumerate() {
            let Some(r) = &item.lattice else { continue };
            // New or explicitly edited meshes were already built by the command.
            if !before
                .views
                .meshes
                .iter()
                .any(|m| m.id == item.id && m == item)
            {
                continue;
            }
            let Some(old) = source(before, r.source) else {
                continue;
            };
            let Some(new) = source(self, r.source) else {
                // Keep the last mesh as a standalone STL when its source is deleted.
                let mut detached = item.clone();
                detached.lattice = None;
                updates.push((i, detached));
                continue;
            };
            if Rc::ptr_eq(old, new)
                || (Rc::ptr_eq(&old.local_body, &new.local_body)
                    && old.spec.component.pose == new.spec.component.pose)
            {
                continue;
            }
            let mut recipe = r.clone();
            if !Rc::ptr_eq(&old.local_body, &new.local_body) {
                for face in &mut recipe.faces {
                    *face = remap(old, new, *face)
                        .map_err(|e| format!("{} · Перевыберите зону усиления. {e}", item.name))?;
                }
                recipe.faces.sort_unstable();
                recipe.faces.dedup();
            }
            let data = generate(new, &recipe)
                .and_then(|mesh| binary(&mesh))
                .map_err(|err| format!("{} · {err}", item.name))?;
            updates.push((
                i,
                exchange::Stl::generated(item.id, item.name.clone(), &data, recipe)?,
            ));
        }
        if !updates.is_empty() {
            for (i, m) in updates {
                self.views.meshes[i] = m;
            }
            exchange::validate(&self.views.meshes)?;
            self.bytes()?;
        }
        Ok(())
    }
}

#[test]
fn lattice_follows_source_and_undo() -> Result<()> {
    let make = |width: f64| -> Result<Rc<Part>> {
        let mut op = model3::Op::new("box", None);
        op.args["width"] = serde_json::json!(width);
        Ok(Rc::new(
            Profile {
                base: Some(op),
                model_id: 19,
                ..Default::default()
            }
            .make()?,
        ))
    };
    let mut doc = Document::default();
    let part = make(20.)?;
    let mut recipe = Recipe {
        source: 19,
        resolution: 7,
        ..Default::default()
    };
    recipe.faces.push(
        part.pick_geometry()?
            .face_at([3., 20., 5.].into(), 1e-6)
            .unwrap() as u32,
    );
    let stl = exchange::Stl::generated(
        21,
        "Соты".into(),
        &binary(&generate(&part, &recipe)?)?,
        recipe,
    )?;
    doc.views.meshes.push(stl.clone());
    doc.parts.push(part);
    doc.hidden.push(0);
    let mut editor = Editor::new(crate::Studio::new(
        crate::build(crate::Plate::SAMPLE).unwrap(),
    ));
    editor.doc = doc.clone();
    doc.parts[0] = make(27.)?;
    editor.change(doc);
    let changed = &editor.doc.views.meshes[0];
    assert!(changed != &stl, "{}", editor.message);
    assert_eq!(changed.id, 21);
    assert_eq!(changed.name, "Соты");
    let y = changed
        .display()
        .next()
        .unwrap()
        .positions
        .iter()
        .map(|p| p.y)
        .fold(0., f64::max);
    assert!((y - 27.).abs() < 1., "{y}");
    let snapshot = editor.doc.bytes()?;
    let restored = crate::editor::File::restore(serde_json::from_slice(&snapshot)?)?;
    assert!(restored.views.meshes[0] == *changed);
    editor.travel(false);
    assert!(editor.doc.views.meshes[0] == stl);
    editor.travel(true);
    assert!(editor.doc.views.meshes[0] != stl);
    let mut rotated = editor.doc.clone();
    let mut spec = rotated.parts[0].spec.clone();
    spec.component.pose.rotate([0., 0., 1.], 0.7, [5., 5., 0.]);
    let pose = spec.component.pose;
    rotated.parts[0] = Rc::new(spec.make()?);
    rotated.refresh_lattices(&editor.doc)?;
    let first = editor.doc.views.meshes[0].display().next().unwrap();
    let next = rotated.views.meshes[0].display().next().unwrap();
    assert_eq!(first.positions.len(), next.positions.len());
    for (a, b) in first.positions.iter().zip(&next.positions).step_by(101) {
        let q = add(pose.point([a.x, a.y, a.z]), [b.x, b.y, b.z], -1.);
        assert!(dot(q, q) < 1e-8);
    }
    let mut invalid = editor.doc.clone();
    invalid.parts[0] = make(9000.)?;
    let revision = editor.doc.revision;
    editor.change(invalid);
    assert_eq!(editor.doc.revision, revision);
    assert!(editor.message.contains("Соты"), "{}", editor.message);
    let mut removed = editor.doc.clone();
    removed.parts.clear();
    removed.hidden.clear();
    removed.refresh_lattices(&editor.doc)?;
    let copy = &removed.views.meshes[0];
    assert!(copy.lattice.is_none());
    assert_eq!(copy.id, 21);
    assert_eq!(copy.name, "Соты");
    Ok(())
}
