use super::*;
use solidcraft_engine::{
    doc::expr::{Kind, definition},
    kernel::planar,
};
use std::f64::consts::TAU;

fn sign(n: f64) -> f64 {
    if n < 0. { -1. } else { 1. }
}
fn angle(a: Pt, b: Pt) -> f64 {
    (b[1] - a[1]).atan2(b[0] - a[0])
}
fn polar(a: Pt, theta: f64, r: f64) -> Pt {
    [a[0] + theta.cos() * r, a[1] + theta.sin() * r]
}
fn across(a: Pt, b: Pt, p: Pt) -> f64 {
    let dir = angle(a, b);
    (p[1] - a[1]) * dir.cos() - (p[0] - a[0]) * dir.sin()
}
fn perpendicular(a: Pt, b: Pt, p: Pt, width: f64) -> Pt {
    polar(a, angle(a, b) + TAU / 4., sign(across(a, b, p)) * width)
}
fn width(k: &str, a: Pt, b: Pt, c: Pt, p: Pt) -> f64 {
    match k {
        "slot.arc_center" => 2. * (dist(a, p) - dist(a, b)).abs(),
        "slot.arc_three_point" => planar::three_point_circle(a, c, b)
            .map_or(0., |(center, r, _)| 2. * (dist(center, p) - r).abs()),
        _ if k.starts_with("slot.") => 2. * across(a, b, p).abs(),
        _ => across(a, b, p).abs(),
    }
}
impl Studio2 {
    pub(super) fn number(&self, key: &str) -> Result<Option<f64>> {
        let text = parameters::decimal(self.expression(key));
        if text.is_empty() {
            return Ok(None);
        }
        let kind = match key {
            "angle" | "guide_angle" | "sweep" => Kind::Angle,
            "rho" | "sides" => Kind::Unitless,
            _ => Kind::Length,
        };
        let rhs = definition(&text).map_or(text.as_str(), |(_, s)| s);
        let doc = &self.session.as_ref().ok_or("Нет активного эскиза")?.doc;
        let v = doc
            .eval(&doc.with_design_unit(rhs, kind), kind)
            .map_err(|_| format!("{} · проверьте выражение", name(key)))?;
        if !v.is_finite() || v.abs() > 1e9 {
            return Err("Значение вне диапазона".into());
        }
        match key {
            "angle" | "guide_angle" | "along" => (),
            "sweep"
                if v.abs() >= TAU - 1e-9
                    || v.abs() < 1e-9
                    || v < 0. && self.tool != "arc.center_point" =>
            {
                return Err("Проверьте угол дуги, он должен быть меньше полного оборота".into());
            }
            "sweep" => (),
            "sides" if v.fract() != 0. || !(3.0..=500.).contains(&v) => {
                return Err("Укажите целое число сторон от 3 до 500".into());
            }
            "rho" if !(0. < v && v < 1.) => return Err("Параметр ρ должен быть между 0 и 1".into()),
            _ if v <= 1e-9 => {
                return Err(format!("{} · требуется положительное значение", name(key)).into());
            }
            _ => (),
        }
        Ok(Some(v))
    }
    pub(super) fn readout(&self, key: &str) -> String {
        let p = self.entry.raw.unwrap_or([0.; 2]);
        let a = self.xy.first().copied().unwrap_or(p);
        let b = self.xy.get(1).copied().unwrap_or(p);
        let c = self.xy.get(2).copied().unwrap_or(p);
        let k = self.tool.as_str();
        let twice = if k == "rectangle.center" { 2. } else { 1. };
        let radius = || match k {
            "circle.two_point" => dist(a, p) / 2.,
            "arc.three_point" | "circle.three_point" => {
                planar::three_point_circle(a, b, p).map_or(0., |v| v.1)
            }
            _ => dist(a, p),
        };
        let value = match key {
            "guide_length" if self.guide_length.is_empty() => return "∞".into(),
            "guide_length" => return self.guide_length.clone(),
            "offset" if !self.guide_distance.is_empty() => return self.guide_distance.clone(),
            "offset" => {
                if k.ends_with("vertical") {
                    p[0].abs()
                } else {
                    p[1].abs()
                }
            }
            "along" => {
                if k.ends_with("vertical") {
                    p[1]
                } else {
                    p[0]
                }
            }
            "guide_angle" => return format!("{:.2}°", self.angle),
            "length" => {
                dist(a, p)
                    * if matches!(
                        k,
                        "line.midpoint" | "slot.center_point" | "rectangle.edge_center"
                    ) {
                        2.
                    } else {
                        1.
                    }
            }
            "angle" => return format!("{:.2}°", angle(a, p).to_degrees()),
            "sweep" => {
                return format!(
                    "{:.2}°",
                    if k == "arc.three_point" {
                        planar::three_point_circle(a, b, p).map_or(0., |v| v.2.abs())
                    } else {
                        (angle(a, p) - angle(a, b)).rem_euclid(TAU)
                    }
                    .to_degrees()
                );
            }
            "width" if self.xy.len() > 1 => width(k, a, b, c, p),
            "width" => twice * (p[0] - a[0]).abs(),
            "height" => twice * (p[1] - a[1]).abs(),
            "diameter" => 2. * radius(),
            "minor_radius" => across(a, b, p).abs(),
            "corner" | "rho" | "tangent_radius" => return self.amount.clone(),
            "sides" => return self.n.to_string(),
            _ => radius(),
        };
        format!("{value:.3} мм")
    }

    /// Keep the anchor fixed while sizing. Passing a displaced mouse endpoint to
    /// the solver can move the *start* of an otherwise free segment.
    pub(in crate::editor::atelier) fn sized_point(&self, p: Pt) -> Result<Pt> {
        if !self.stage_has_input() {
            return Ok(p);
        }
        for &key in self.fields() {
            self.number(key)?;
        }
        let k = self.tool.as_str();
        let n = |s| self.number(s);
        let a = self.xy.first().copied().unwrap_or(p);
        let b = self.xy.get(1).copied().unwrap_or(p);
        let radius = || -> Result<_> { Ok(n("radius")?.or(n("diameter")?.map(|v| v / 2.))) };
        let offset = n("along")?;
        Ok(match (k, self.xy.len()) {
            ("construction_line.horizontal", _) => [offset.unwrap_or(p[0]), p[1]],
            ("construction_line.vertical", _) => [p[0], offset.unwrap_or(p[1])],
            ("rectangle.center" | "rectangle.rounded" | "rectangle.two_point", 1) => {
                let scale = if k == "rectangle.center" { 0.5 } else { 1. };
                let x = n("width")?.map_or(p[0], |w| a[0] + sign(p[0] - a[0]) * w * scale);
                let y = n("height")?.map_or(p[1], |h| a[1] + sign(p[1] - a[1]) * h * scale);
                [x, y]
            }
            (
                "line"
                | "line.midpoint"
                | "rectangle.three_point"
                | "rectangle.edge_center"
                | "slot.center_point"
                | "slot.overall"
                | "slot.center_to_center"
                | "polygon.edge",
                1,
            ) => {
                let scale = if matches!(
                    k,
                    "line.midpoint" | "rectangle.edge_center" | "slot.center_point"
                ) {
                    0.5
                } else {
                    1.
                };
                polar(
                    a,
                    n("angle")?.unwrap_or_else(|| angle(a, p)),
                    n("length")?.map_or_else(|| dist(a, p), |v| v * scale),
                )
            }
            ("rectangle.three_point" | "rectangle.edge_center", 2) => perpendicular(
                a,
                b,
                p,
                n("width")?.unwrap_or_else(|| across(a, b, p).abs()),
            ),
            (
                "circle.center"
                | "circle.two_point"
                | "arc.center_point"
                | "slot.arc_center"
                | "polygon.inscribed"
                | "polygon.circumscribed",
                1,
            ) => {
                let mul = if k == "circle.two_point" { 2. } else { 1. };
                polar(
                    a,
                    angle(a, p),
                    radius()?.map_or_else(|| dist(a, p), |r| mul * r),
                )
            }
            ("ellipse", 1) => polar(
                a,
                angle(a, p),
                n("major_radius")?.unwrap_or_else(|| dist(a, p)),
            ),
            ("ellipse", 2) => perpendicular(
                a,
                b,
                p,
                n("minor_radius")?.unwrap_or_else(|| across(a, b, p).abs()),
            ),
            ("arc.center_point" | "slot.arc_center", 2) => {
                polar(a, angle(a, b) + n("sweep")?.unwrap_or_default(), dist(a, b))
            }
            ("arc.three_point" | "circle.three_point", 2) => {
                planar::arc_third_point(a, b, p, radius()?, n("sweep")?)
                    .ok_or("Размер несовместим с заданными точками")?
            }
            _ => p,
        })
    }

    pub(in crate::editor::atelier) fn size_args(&self, k: &str, v: &mut V) -> Result<()> {
        let q = &self.xy;
        let raw = |key| val(&parameters::decimal(self.expression(key)));
        if k.starts_with("construction_line.") {
            for (key, param) in [
                ("guide_length", "length"),
                ("offset", "offset"),
                ("guide_angle", "angle"),
            ] {
                if let Some(num) = self.number(key)? {
                    v[param] = if key == "guide_angle" {
                        json!(num.to_degrees())
                    } else {
                        raw(key)
                    };
                }
            }
        }
        if k.starts_with("polygon.")
            && let Some(n) = self.number("sides")?
        {
            v["sides"] = json!(n as usize);
        }
        for (creator, field, param) in [
            ("conic", "rho", "rho"),
            ("rectangle.rounded", "corner", "radius"),
            ("circle.two_tangent", "tangent_radius", "radius"),
        ] {
            if k == creator && self.number(field)?.is_some() {
                v[param] = raw(field);
            }
        }
        if k.starts_with("slot.") && q.len() >= 3 {
            let w = self
                .number("width")?
                .unwrap_or_else(|| width(k, q[0], q[1], q[2], *q.last().unwrap()));
            if w <= 1e-8 {
                return Err("Укажите ширину паза".into());
            }
            v["width"] = json!(w);
        }
        if k == "rectangle.edge_center"
            && let [a, b, c] = q.as_slice()
        {
            let theta = angle(*a, *b);
            let d = across(*a, *b, *c);
            v["corner"] = json!([b[0] - theta.sin() * d, b[1] + theta.cos() * d]);
            v["direction"] = json!([theta.cos(), theta.sin()]);
        }
        Ok(())
    }
}
