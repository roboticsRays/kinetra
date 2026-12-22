use super::*;
type World = [f64; 3];
pub(super) fn project([x, y, z]: World) -> Pt {
    [x - 0.42 * z, y + 0.42 * z]
}
pub(super) fn intersect([u, v]: Pt, plane: usize, level: f64) -> World {
    match plane {
        1 => [u + v - level, level, (v - level) / 0.42],
        2 => [level, u + v - level, (level - u) / 0.42],
        _ => [u + 0.42 * level, v - 0.42 * level, level],
    }
}
impl Studio2 {
    pub(super) fn reference_count(&self) -> usize {
        match self.tool.as_str() {
            "arc.tangent"
            | "construction_line.parallel"
            | "construction_line.perpendicular"
            | "construction_line.tangent_at"
            | "construction_line.tangent_external" => 1,
            "circle.two_tangent"
            | "construction_line.tangent_two"
            | "construction_line.bisector" => 2,
            "circle.three_tangent" => 3,
            _ => 0,
        }
    }
    pub(super) fn waiting_for_reference(&self) -> bool {
        self.picks.len() < self.reference_count()
    }
    pub(super) fn xyz_args(&self, id: &str, to: World) -> V {
        match self.scene.wire_points.get(id) {
            Some((wire, index)) => json!({"wire":wire,"index":index,"to":to}),
            None => json!({"point":id,"to":to}),
        }
    }
    pub(super) fn probe_point(&self, id: &str) -> Result<Vec<Pt>> {
        let (_, from, fixed) = self
            .scene
            .points
            .iter()
            .find(|(p, _, _)| p == id)
            .ok_or("Точка не найдена")?;
        let mut moves: Vec<Pt> = vec![];
        if *fixed || self.scene.determined.iter().any(|s| s == id) {
            return Ok(moves);
        }
        for [x, y] in [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
            let mut s = self.session.as_ref().ok_or("Нет сеанса")?.scratch();
            let reply = execute(
                &mut s,
                "drag",
                &json!({"entity":id,"from":from,"to":[from[0]+x*0.01,from[1]+y*0.01]}),
            );
            if let Ok(v) = reply
                && let Ok(p) = serde_json::from_value::<Pt>(v["at"].clone())
            {
                let r = dist(p, *from);
                if r > 1e-6 {
                    let u = [(p[0] - from[0]) / r, (p[1] - from[1]) / r];
                    if !moves.iter().any(|v| dist(u, *v) < 0.05) {
                        moves.push(u)
                    }
                }
            }
        }
        Ok(moves)
    }
    pub(super) fn spatial_target(&self, p: Pt, tol: f64, bypass: bool) -> Option<(String, World)> {
        if bypass || !self.magnet || self.scene.view.no_snap || !self.palette.filters[0] {
            return None;
        }
        let mut points: Vec<_> = self
            .scene
            .xyz
            .iter()
            .filter(|(id, xyz)| {
                dist(project(**xyz), p) < tol
                    && !self.scene.hidden.contains(id)
                    && self.drag.as_ref() != Some(id)
            })
            .collect();
        points.sort_by(|(a, x), (b, y)| {
            dist(project(**x), p)
                .total_cmp(&dist(project(**y), p))
                .then(a.cmp(b))
        });
        points
            .get(self.cycle % points.len().max(1))
            .map(|(id, v)| ((*id).clone(), **v))
    }
    pub(super) fn point_xyz(&mut self, b: &mut Book, xyz: World) {
        let level = self.level;
        self.level = xyz[2];
        self.point(b, [xyz[0], xyz[1]]);
        self.level = level;
    }
    pub(super) fn drawing_op(&self, k: &str, v: V) -> Op {
        let keys = roles(k);
        let mut dimensions = json!({});
        for (&role, s) in keys.iter().zip(&self.dims) {
            if !s.trim().is_empty() {
                dimensions[role] = val(&parameters::decimal(s))
            }
        }
        if !keys.is_empty()
            && (dimensions != json!({})
                || ((self.auto_dim || self.locate) && k != "arc.three_point"))
        {
            (
                "draw.dimensioned".into(),
                json!({"command":format!("sketch.{k}"),"params":v,"dimensions":dimensions,"locate":self.locate&&k!="arc.three_point","as_drawn":self.auto_dim&&k!="arc.three_point"}),
            )
        } else {
            (k.to_owned(), v)
        }
    }
    // Same args, snapping and solver as the click. No journal or selection changes.
    pub(super) fn trial_geometry(
        &mut self,
        p: Pt,
        reference: Option<String>,
        world: Option<World>,
        bypass: bool,
    ) -> Result<Vec<Vec<Pt>>> {
        // The pointer is still on the first pick in the frame it was accepted.
        // Wait for a distinct endpoint. A second click is still validated.
        if matches!(
            self.tool.as_str(),
            "circle.center" | "circle.two_point" | "line" | "rectangle.two_point"
        ) && self.xy.as_slice() == [p]
        {
            return Ok(Vec::new());
        }
        let xyz = world.unwrap_or([p[0], p[1], 0.]);
        let xy = self.xy.clone();
        let z = self.z_values.clone();
        let refs = self.palette.refs.clone();
        let k = self.tool.clone();
        if self.xy.len() >= needed(&k) {
            self.xy.pop();
        }
        self.palette.refs.resize(self.xy.len(), None);
        self.palette.refs.push(if self.stage_has_input() {
            None
        } else {
            reference
        });
        self.z_values.truncate(self.xy.len());
        self.z_values.push(xyz[2]);
        self.xy.push([xyz[0], xyz[1]]);
        self.bypass_infer = bypass;
        let v = self.args();
        let anchors = self.axis_anchors();
        self.bypass_infer = false;
        self.xy = xy;
        self.z_values = z;
        self.palette.refs = refs;
        let (key, args) = self.drawing_op(&k, v?);
        let mut s = self
            .session
            .as_ref()
            .ok_or("Нет решённого сеанса")?
            .scratch();
        if spatial(&k) {
            execute(&mut s, "options", &json!({"sketch_3d":true}))?;
        }
        execute(&mut s, &key, &args)?;
        self.attach_axes(&mut s,&anchors)?;
        let scene = Scene::read(&mut s)?;
        if let Some(msg) = scene.error {
            return Err(msg.into());
        }
        let before: std::collections::BTreeMap<_, _> =
            self.scene.lines.iter().map(|l| (&l.id, &l.path)).collect();
        let result = scene
            .lines
            .into_iter()
            .filter(|l| before.get(&l.id).is_none_or(|old| **old != l.path))
            .map(|l| l.path)
            .collect();
        Ok(result)
    }
}
