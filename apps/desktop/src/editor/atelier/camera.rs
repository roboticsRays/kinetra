use super::*;
type World = [f64; 3];

pub(super) struct Camera {
    right: World,
    up: World,
    ray: World,
}
fn dot(a: World, b: World) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
impl Camera {
    pub fn new([yaw, pitch]: Pt) -> Self {
        let (s, c) = yaw.sin_cos();
        let (u, v) = pitch.sin_cos();
        Self {
            right: [c, -s, 0.],
            up: [s * u, c * u, v],
            ray: [-s * v, -c * v, u],
        }
    }
    pub fn project(&self, p: World) -> Vec2 {
        vec2(dot(self.right, p) as f32, -dot(self.up, p) as f32)
    }
    pub fn intersect(&self, p: Vec2, plane: usize, h: f64) -> Option<World> {
        let k = [2, 1, 0][plane];
        if self.ray[k].abs() < 1e-6 {
            return None;
        }
        let origin: World =
            std::array::from_fn(|i| self.right[i] * p.x as f64 - self.up[i] * p.y as f64);
        let t = (h - origin[k]) / self.ray[k];
        Some(std::array::from_fn(|i| origin[i] + self.ray[i] * t))
    }
    pub fn candidates<'a>(&self, scene: &'a Scene, p: Vec2, tol: f32) -> Vec<(&'a str, World)> {
        let mut hits: Vec<_> = scene
            .xyz
            .iter()
            .filter(|(id, _)| !scene.hidden.contains(id))
            .filter_map(|(id, &w)| {
                let d = (self.project(w) - p).length();
                (d <= tol).then_some((id.as_str(), w, d, dot(w, self.ray)))
            })
            .collect();
        hits.sort_by(|a, b| {
            a.2.total_cmp(&b.2)
                .then(b.3.total_cmp(&a.3))
                .then(a.0.cmp(b.0))
        });
        hits.into_iter().map(|(id, w, _, _)| (id, w)).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orbit_plane_depth_and_rotation() {
        let mut scene = Scene::default();
        scene.xyz.insert("near".into(), [10., -3., 30.]);
        scene.xyz.insert("far".into(), [10., -3., 5.]);
        let top = Camera::new([0., std::f64::consts::FRAC_PI_2]);
        let p = top.project(scene.xyz["near"]);
        assert_eq!(
            top.candidates(&scene, p, 0.01)
                .iter()
                .map(|x| x.0)
                .collect::<Vec<_>>(),
            ["near", "far"]
        );
        assert!(top.intersect(p, 2, 10.).is_none());
        for rotation in [[0.38, 1.3], [-1.2, -0.75], [2.5, 0.54]] {
            let cam = Camera::new(rotation);
            for (id, &w) in &scene.xyz {
                let p = cam.project(w);
                assert_eq!(cam.candidates(&scene, p, 0.01), vec![(id.as_str(), w)]);
                for plane in 0..3 {
                    let actual = cam.intersect(p, plane, w[2 - plane]).unwrap();
                    assert!(actual.into_iter().zip(w).all(|(x, y)| (x - y).abs() < 2e-5));
                }
            }
        }
    }
}
