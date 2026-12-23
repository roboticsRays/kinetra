//! Read stored definitions, including those outside the active history.
//! Geometry is rebuilt separately so a broken step can still be inspected.
use super::*;
use solidcraft_engine::doc::expr;

fn describe_op(op: &model3::Op, lines: &mut Vec<String>) -> V {
    lines.push(format!("{} · solid.{}", op.title(), op.key));
    for id in op
        .chain_source()
        .into_iter()
        .chain(op.section_sources())
        .collect::<BTreeSet<_>>()
    {
        lines.push(format!("Эскиз · S{id}"));
    }
    for id in op.source_bodies() {
        lines.push(format!("Источник · B{id}"));
    }
    op.args.clone()
}

fn extrusion(profile: &Profile, lines: &mut Vec<String>) -> V {
    if let Some(id) = profile
        .shared
        .or_else(|| profile.pull.as_ref()?.source)
        .or_else(|| profile.book.as_ref()?.live_source())
    {
        lines.push(format!("Эскиз · S{id}"));
    }
    if let Some(p) = &profile.pull && p.is_revolve() {
        let turn = json!(p)["revolution"].clone();
        return json!({"Угол, °":turn["angle"], "Ось":turn["axis"]["label"]});
    }
    let mut params = json!({"depth":profile.depth,"offset":profile.offset});
    if let Some(p) = &profile.pull {
        params["pull"] = json!(p);
    } else if let Some(b) = &profile.book {
        if !b.depth_expr.is_empty() {
            params["depth"] = json!(b.depth_expr);
        }
        if !b.offset_expr.is_empty() {
            params["offset"] = json!(b.offset_expr);
        }
    }
    params
}

fn fields(lines: &mut Vec<String>, name: &str, v: &V, refs: &mut BTreeSet<String>) {
    if let V::Object(map) = v {
        for (k, item) in map {
            let path = if name.is_empty() {
                k.clone()
            } else {
                format!("{name}.{k}")
            };
            fields(lines, &path, item, refs);
        }
        return;
    }
    if v.is_null() || v.as_str() == Some("") {
        return;
    }
    let label = match name {
        "length" => "Длина, мм",
        "height" => "Высота, мм",
        "width" => "Ширина, мм",
        "depth" => "Глубина, мм",
        "offset" => "Смещение, мм",
        "corner" => "Угол, мм",
        "radius" => "Радиус, мм",
        "diameter" => "Диаметр, мм",
        "curves" => "Кривые",
        "keep_name_at" => "Сохранить имя в точке, мм",
        "plane" => "Плоскость",
        "cuts" => "Разрезов",
        "whole_curves" => "Целые кривые",
        "extend" => "Продлить",
        "operation" => "Операция",
        "size" => "Размер, мм",
        "edges" => "Рёбер",
        "pull.distance" => "Расстояния, мм",
        "pull.start" => "Начало, мм",
        "pull.direction" => "Направление",
        "pull.reverse" => "Обратить",
        "pull.beyond" => "За объект, мм",
        "pull.taper" => "Уклон, °",
        _ => name,
    };
    let value = match v {
        V::String(s) => s.clone(),
        V::Bool(true) => "да".into(),
        V::Bool(false) => "нет".into(),
        _ => v.to_string(),
    };
    if v.is_array() || v.is_string() {
        refs.extend(expr::references(&value));
    }
    lines.push(format!("{label} · {value}"));
}

impl Document {
    pub(super) fn inspect_event(&self, key: BuildEvent, label: &str) -> Result<String> {
        let events = self.build_order();
        let k = events.iter().position(|e| *e == key).ok_or("Этап удалён")? + 1;
        let mut lines = vec![format!("Сведения · {label}")];
        let body = |id| {
            self.all_specs()
                .find(|p| p.model_id == id)
                .ok_or("Нет тела")
        };
        let mut disabled = false;
        let params = match key {
            Base(id) => {
                let s = body(id)?;
                lines.push(format!("Тело · B{id}"));
                if let Some(op) = &s.base {
                    describe_op(op, &mut lines)
                } else {
                    lines.push(if s.pull.as_ref().is_some_and(|p| p.is_revolve()) { "Вращение".into() } else { "Выдавливание".into() });
                    extrusion(s, &mut lines)
                }
            }
            Sketch(id) => {
                let s = self
                    .sketches
                    .iter()
                    .chain(&self.deferred_sketches)
                    .find(|s| s.model_id == id)
                    .ok_or("Нет эскиза")?;
                let plane = self
                    .views
                    .supports
                    .get(&id)
                    .map(String::as_str)
                    .unwrap_or_else(|| {
                        if s.mount.is_some() {
                            "Локальная"
                        } else {
                            ["XY", "XZ", "YZ"].get(s.plane).copied().unwrap_or("Другая")
                        }
                    });
                lines.push(format!("Эскиз S{id} · {plane}"));
                if let Some(b) = &s.book {
                    lines.push(format!("Команд эскиза · {}", b.ops.len()));
                    for src in b.sketch_sources().collect::<BTreeSet<_>>() {
                        lines.push(format!("Источник · S{src}"));
                    }
                }
                json!({"Базис":s.sketch_frame()})
            }
            Datum(i) => {
                let (command, args) = self.views.datum_definition(i).ok_or("Нет построения")?;
                lines.push(command.to_owned());
                args.clone()
            }
            Operation([id, step]) => {
                let s = body(id)?;
                let q = s
                    .order()
                    .into_iter()
                    .find(|q| q.id(s) == step)
                    .ok_or("Нет операции")?;
                disabled = !s.stage_enabled(q);
                lines.push(format!("Тело · B{id} · шаг #{step}"));
                match q {
                    Stage::Feature(i) => {
                        let f = &s.features[i];
                        lines.push(f.name().to_owned());
                        let mut p = f.profile();
                        p.pull = f.pull.clone();
                        let mut params = extrusion(&p, &mut lines);
                        params["Базис"] = json!(f.frame);
                        params
                    }
                    Stage::Detail(i) => {
                        let d = &s.details[i];
                        match &d.kind {
                            Kind::Exclude => {
                                lines.push(d.title());
                                json!({"Тело":id})
                            }
                            Kind::Model(op) => describe_op(op, &mut lines),
                            Kind::Finish { size, edges, .. } => {
                                lines.push(d.title());
                                json!({"size":size,"edges":edges.len(),"Выражения":d.expressions})
                            }
                            Kind::Repeat { source, layout } => {
                                lines.push(d.title());
                                json!({"Источник":s.features.get(*source).map(|f| f.id),"Размещение":layout,"Выражения":d.expressions})
                            }
                        }
                    }
                }
            }
            Mate(id, i) => {
                let p = body(id)?;
                let (target, m) = if let Some(m) = p.component.mates.get(i) {
                    (
                        self.all_specs().nth(m.target).ok_or("Нет опоры")?.model_id,
                        m,
                    )
                } else {
                    let (target, m) = self
                        .views
                        .build
                        .rest
                        .get(&id)
                        .and_then(|r| r.mates.get(i - p.component.mates.len()))
                        .ok_or("Нет сопряжения")?;
                    (*target, m)
                };
                lines.push(format!("Сопряжение · B{id} с B{target}"));
                disabled = m.disabled;
                m.definition()
            }
        };
        let later = self.build_range().0.map_or_else(
            || match key {
                Operation([id, step]) => body(id).is_ok_and(|s| {
                    s.order()
                        .into_iter()
                        .skip_while(|q| Some(q.id(s)) != s.resume_at)
                        .any(|q| q.id(s) == step)
                }),
                Base(id) => self.deferred.iter().any(|(p, _)| p.spec.model_id == id),
                _ => false,
            },
            |at| k > at,
        );
        lines.insert(
            1,
            format!(
                "{} · {}",
                if later {
                    "За указателем"
                } else {
                    "До указателя"
                },
                if disabled {
                    "Подавлено"
                } else {
                    "Включено"
                }
            ),
        );
        let mut refs = BTreeSet::new();
        fields(&mut lines, "", &params, &mut refs);
        let mut shown = BTreeSet::new();
        loop {
            let Some(v) = self
                .variables
                .iter()
                .find(|v| refs.contains(&v.name) && !shown.contains(&v.id))
            else {
                break;
            };
            shown.insert(v.id);
            lines.push(format!("{} = {} {}", v.name, v.expression, v.unit));
            refs.extend(expr::references(&v.expression));
        }
        match self.build_at(k) {
            Ok(state) => {
                let total = state.finished_parts().map(|(_, p)| p.volume).sum::<f64>();
                lines.push(format!(
                    "После этапа · тел {} · {total:.3} мм³",
                    state.parts.len()
                ));
                let origins = state.split_origins();
                for (i, p) in state.parts.iter().enumerate() {
                    let id = p.spec.model_id;
                    if matches!(key,Base(b)|Operation([b,_])|Mate(b,_) if b==id)
                        || origins.get(&id).is_some_and(|&o| key == Operation(o))
                    {
                        lines.push(format!("B{id} · {} · {:.3} мм³", state.name(i), p.volume));
                    }
                }
            }
            Err(e) => lines.push(format!("Ошибка перестроения · {e}")),
        }
        Ok(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_reports_definition_and_intermediate_volume_at_any_marker() -> Result<()> {
        let d = File::load(&home::sample_path("view3d-cascade-before.sldrcad"))?;
        for at in [0, 2, 3, 5] {
            let d = d.build_at(at)?;
            let original = d.bytes()?;
            let base = d.inspect_event(Base(1), "Блок")?;
            for expected in [
                "solid.box",
                "Высота, мм · Height3",
                "Height3 = 10 mm",
                "8000.000 мм³",
            ] {
                assert!(base.contains(expected), "{base}");
            }
            assert!(!base.contains("Half3"));
            let first = d.inspect_event(Operation([1, 1]), "Первый")?;
            assert_eq!(first.contains("За указателем"), at < 3);
            for expected in ["Эскиз · S2", "тел 3", "4600.000 мм³", "B3 ·", "B4 ·", "l1"]
            {
                assert!(first.contains(expected), "{first}");
            }
            assert!(!first.contains("B6 ·"));
            let second = d.inspect_event(Operation([1, 2]), "Второй")?;
            for expected in ["Эскиз · S5", "тел 4", "2000.000 мм³", "B6 ·"] {
                assert!(second.contains(expected), "{second}");
            }
            assert_eq!(original, d.bytes()?);
        }
        Ok(())
    }
    #[test]
    fn inspect_suspended_construction_sketch_extrusion_and_mates() -> Result<()> {
        for name in ["view3d-datum-marker.sldrcad", "view3d-mates-result.sldrcad"] {
            let d = File::load(&home::sample_path(name))?.build_at(0)?;
            let original = d.bytes()?;
            for event in d.build_order() {
                let report = d.inspect_event(event, "Проверка")?;
                assert!(report.contains("За указателем"), "{report}");
                assert!(report.contains("После этапа"), "{report}");
                match event {
                    Datum(_) => {
                        assert!(report.contains("construct.plane.offset") && report.contains("12"))
                    }
                    Mate(..) => assert!(report.contains("Сопряжение · B")),
                    Sketch(_) => assert!(report.contains("Эскиз S")),
                    _ => {}
                }
            }
            assert_eq!(original, d.bytes()?);
        }
        Ok(())
    }
}
