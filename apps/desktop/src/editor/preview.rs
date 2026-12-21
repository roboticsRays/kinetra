//! In-progress previews only. Committed geometry always comes from the constraint engine.
use super::Pt;
use std::f64::consts::{PI, TAU};
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn plus(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn scale(a: Pt, k: f64) -> Pt {
    [k * a[0], k * a[1]]
}
fn length(a: Pt) -> f64 {
    a[0].hypot(a[1])
}
fn arg(a: Pt) -> f64 {
    a[1].atan2(a[0])
}
fn unit(t: f64) -> Pt {
    [t.cos(), t.sin()]
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn arc(c: Pt, r: f64, start: f64, sweep: f64, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| plus(c, scale(unit(start + sweep * i as f64 / n as f64), r)))
        .collect()
}
fn through(a: Pt, b: Pt, c: Pt) -> Option<Pt> {
    let u = sub(b, a);
    let v = sub(c, a);
    let d = 2. * (u[0] * v[1] - u[1] * v[0]);
    if d.abs() < 1e-10 {
        return None;
    }
    let (x, y) = (dot(u, u), dot(v, v));
    Some(plus(
        a,
        [(x * v[1] - y * u[1]) / d, (y * u[0] - x * v[0]) / d],
    ))
}
pub(super) fn path(tool: &str, pts: &[Pt], n: usize, size: &str) -> Vec<Pt> {
    let size = size.replace(',', ".").parse::<f64>().unwrap_or(0.);
    let sides = n.clamp(3, 500);
    match (tool, pts) {
        ("polygon.inscribed" | "polygon.circumscribed" | "polygon.edge", [a, b]) => {
            let t = PI / sides as f64;
            let d = sub(*b, *a);
            let (c, r, start) = match tool {
                "polygon.inscribed" => (*a, length(d), arg(d)),
                "polygon.circumscribed" => (*a, length(d) / t.cos(), arg(d) - t),
                _ => {
                    let c = plus(
                        scale(plus(*a, *b), 0.5),
                        scale([-d[1], d[0]], 0.5 / t.tan()),
                    );
                    (c, length(sub(*a, c)), arg(sub(*a, c)))
                }
            };
            arc(c, r, start, TAU, sides)
        }
        ("line.midpoint", [a, b]) => vec![sub(scale(*a, 2.), *b), *b],
        ("slot.center_to_center" | "slot.overall" | "slot.center_point", [a, b]) if size > 0. => {
            let d = sub(*b, *a);
            let t = arg(d);
            let r = size / 2.;
            let off = scale(unit(t), r);
            let (a, b) = match tool {
                "slot.overall" => (plus(*a, off), sub(*b, off)),
                "slot.center_point" => (sub(*a, d), *b),
                _ => (*a, *b),
            };
            let mut p = arc(a, r, t + PI / 2., PI, 32);
            p.extend(arc(b, r, t - PI / 2., PI, 32));
            p.push(p[0]);
            p
        }
        ("rectangle.three_point", [a, b, c]) => {
            let u = sub(*b, *a);
            let v = sub(*c, *a);
            let side = sub(v, scale(u, dot(u, v) / dot(u, u).max(1e-12)));
            vec![*a, *b, plus(*b, side), plus(*a, side), *a]
        }
        ("arc.center_point", [o, a, b]) => {
            let start = arg(sub(*a, *o));
            arc(
                *o,
                length(sub(*a, *o)),
                start,
                (arg(sub(*b, *o)) - start).rem_euclid(TAU),
                64,
            )
        }
        ("arc.three_point" | "slot.arc_three_point", [a, b, c]) => {
            let Some(o) = through(*a, *b, *c) else {
                return pts.to_vec();
            };
            let start = arg(sub(*a, o));
            let mut end = (arg(sub(*c, o)) - start).rem_euclid(TAU);
            if (arg(sub(*b, o)) - start).rem_euclid(TAU) > end {
                end -= TAU
            }
            arc(o, length(sub(*a, o)), start, end, 64)
        }
        ("ellipse", [c, a, b]) => {
            let u = sub(*a, *c);
            let v = [-u[1], u[0]];
            let r = length(u).max(1e-9);
            let w = sub(*b, *c);
            let f =
                dot(w, v).abs() / (r * r * (1. - (dot(w, u) / (r * r)).powi(2)).max(1e-8).sqrt());
            (0..=80)
                .map(|i| {
                    let (s, t) = (TAU * i as f64 / 80.).sin_cos();
                    plus(*c, plus(scale(u, t), scale(v, s * f.min(1.))))
                })
                .collect()
        }
        ("conic", [a, p, b]) if size > 0. && size < 1. => {
            let w = size / (1. - size);
            (0..=64)
                .map(|i| {
                    let t = i as f64 / 64.;
                    let r = 1. - t;
                    let m = 2. * r * t * w;
                    scale(
                        plus(plus(scale(*a, r * r), scale(*p, m)), scale(*b, t * t)),
                        1. / (r * r + t * t + m),
                    )
                })
                .collect()
        }
        _ => pts.to_vec(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_geometry() {
        let p = path("arc.three_point", &[[1., 0.], [0., -1.], [-1., 0.]], 6, "");
        assert!(p[32][1] < -0.999);
        let p = path("slot.overall", &[[1., 0.], [11., 0.]], 6, "4");
        assert!((p[16][0] - 1.).abs() < 1e-9);
        let p = path("polygon.inscribed", &[[0., 0.], [4., 0.]], 5, "");
        assert_eq!(p.len(), 6);
    }
}
