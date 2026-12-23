//! Shared positioning for drag preview, creation and later rebuilds.
use super::*;
use crate::editor::modify::{Point as P, add, cross, dot, unit};

const XYZ: [P; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

pub(in crate::editor) struct Layout<'a> {
    pub axes: [usize; 2],
    pub guides: &'a [Option<Guide>; 2],
    pub count: [usize; 2],
    pub values: [f64; 4],
    pub extent: bool,
    pub both: [bool; 2],
    pub radial: bool,
}
impl Layout<'_> {
    // Each position is addressed relative to the seed, never by its row in the document.
    pub fn cells(&self) -> impl Iterator<Item = [i32; 2]> + use<> {
        let range = |n: usize, both: bool| {
            let last = n as i32 - 1;
            (if both { -last } else { 0 })..=last
        };
        let full = self.radial && self.values[0].abs() == 360.;
        let xs = range(self.count[0], self.both[0] && !full);
        range(self.count[1], self.both[1])
            .flat_map(move |y| xs.clone().map(move |x| [x, y]))
            .filter(|&cell| cell != [0, 0])
    }
    pub fn direction(&self, i: usize) -> P {
        if i == 1 && self.guides[1].is_none() && self.guides[0].is_some() {
            return unit(cross(XYZ[2], self.direction(0))).unwrap_or(XYZ[0]);
        }
        self.guides[i].as_ref().map_or(XYZ[self.axes[i]], |g| g.dir)
    }
    pub fn origin(&self) -> P {
        if let Some(g) = &self.guides[0] {
            return g.origin;
        }
        let j = self.axes[0];
        let mut o = [0.; 3];
        o[(j + 1) % 3] = self.values[1];
        o[(j + 2) % 3] = self.values[2];
        o
    }
    pub fn pose(&self, [x, y]: [i32; 2]) -> Result<Pose> {
        let [nx, ny] = self.count;
        let [a, b, _, _] = self.values;
        let full = self.radial && a.abs() == 360.;
        if x.unsigned_abs() as usize >= nx
            || y.unsigned_abs() as usize >= ny
            || (x < 0 && (!self.both[0] || full))
            || (y < 0 && !self.both[1])
            || (x == 0 && y == 0)
        {
            return Err("Недопустимая позиция экземпляра массива".into());
        }
        let u = self.direction(0);
        let mut pose = Pose::default();
        if self.radial {
            if a.abs() > 360. || self.both[0] && !full && a.abs() >= 180. {
                return Err("Задайте угол без наложения крайних экземпляров".into());
            }
            let angle = a / if full { nx } else { nx - 1 } as f64;
            pose.rotate(u, angle.to_radians() * x as f64, self.origin());
        } else {
            let v = self.direction(1);
            let normal = cross(u, v);
            if ny > 1 && dot(normal, normal) < 1e-14 {
                return Err(
                    "Направления массива стали параллельны. Выберите другое направление.".into(),
                );
            }
            let step = |size: f64, n: usize| {
                if self.extent {
                    size / (n - 1).max(1) as f64
                } else {
                    size
                }
            };
            pose.t = add(
                u.map(|d| d * step(a, nx) * x as f64),
                v,
                step(b, ny) * y as f64,
            );
        }
        Ok(pose)
    }
}
impl Definition {
    pub(super) fn layout(&self) -> Layout<'_> {
        Layout {
            axes: self.axes,
            guides: &self.guides,
            count: self.count,
            values: self.values,
            extent: self.extent,
            both: self.both,
            radial: self.kind == "radial",
        }
    }
    pub(super) fn has_binding(&self) -> bool {
        self.guides.iter().flatten().any(|g| g.binding.is_some())
    }
}
impl Op {
    pub(in crate::editor) fn pattern_bindings(&self) -> impl Iterator<Item = &Binding> {
        self.array
            .iter()
            .filter_map(|a| a.definition.as_ref())
            .flat_map(|def| def.guides.iter().flatten())
            .filter_map(|g| g.binding.as_ref())
    }
    pub(in crate::editor) fn linked_axes(&self) -> bool {
        self.array
            .as_ref()
            .and_then(|a| a.definition.as_ref())
            .is_some_and(|d| d.kind != "pattern.path" && d.has_binding())
    }
}
