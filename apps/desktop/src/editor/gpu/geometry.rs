use super::*;
use wgpu::util::DeviceExt;

// A placement keeps the exact local solid alive even when its world mesh has
// changed. Retaining a Weak prevents ABA reuse of a freed allocation address.
// The face palette is part of the key; body color / selection are instance data.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    body: usize,
    faces: std::collections::BTreeMap<u32, [u8; 4]>,
}

pub(super) struct Geometry {
    _owner: std::rc::Weak<solidarcad_step::Body>,
    pub buffer: wgpu::Buffer,
    pub surfaces: u32,
    pub end: u32,
    pub used: u64,
}

impl Key {
    pub fn new(part: &Part, finish: &Finish) -> Self {
        Self {
            body: Rc::as_ptr(&part.local_body) as usize,
            faces: finish.faces.clone(),
        }
    }

    pub fn upload(&self, device: &wgpu::Device, part: &Part) -> Geometry {
        let mesh = part.local();
        let mut words = Vec::<[u32; 8]>::with_capacity(mesh.triangles.len() * 3);
        for (tri, &face) in mesh.triangles.iter().zip(&mesh.tri_face) {
            let paint = self
                .faces
                .get(&face)
                .copied()
                .map(u32::from_le_bytes)
                .unwrap_or(0);
            for &i in tri {
                let v = mesh.positions[i as usize];
                let n = mesh.normals[i as usize];
                let [x, y, z, a, b, c] =
                    [v.x, v.y, v.z, n.x, n.y, n.z].map(|f| (f as f32).to_bits());
                words.push([x, y, z, a, b, c, face, paint]);
            }
        }
        let surfaces = words.len() as u32;
        for (i, line) in mesh.edges.iter().enumerate() {
            if mesh.seams.get(i) == Some(&true) || mesh.smooth_edges.get(i) == Some(&true) {
                continue;
            }
            for pair in line.windows(2) {
                for p in pair {
                    let [x, y, z] = [p.x, p.y, p.z].map(|f| (f as f32).to_bits());
                    words.push([x, y, z, 0, 0, 0, u32::MAX, 0]);
                }
            }
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("CAD local positions, normals, faces and edges"),
            contents: bytemuck::cast_slice(&words),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Geometry {
            _owner: Rc::downgrade(&part.local_body),
            buffer,
            surfaces,
            end: words.len() as u32,
            used: 0,
        }
    }
}

#[derive(PartialEq)]
pub(super) struct Instance {
    pub key: Key,
    pub words: [u32; 16],
}
impl Instance {
    pub fn new(
        i: usize,
        count: usize,
        part: &Part,
        selected: bool,
        highlight: Option<u32>,
        finish: &Finish,
    ) -> Self {
        let color = finish.base.unwrap_or(if !selected {
            [177, 192, 214, 255]
        } else if count > 1 {
            [64, 137, 243, 255]
        } else {
            [190, 210, 231, 255]
        });
        let mut id = i as u32 + 1;
        if finish.no_edges {
            id |= 1 << 31;
        }
        if selected && (finish.base.is_some() || !finish.faces.is_empty()) {
            id |= 1 << 30;
        }
        let pose = part.spec.component.pose.frame();
        let mut words = [0; 16];
        for i in 0..3 {
            for j in 0..3 {
                words[4 * i + j] = (pose[i][j] as f32).to_bits();
            }
            words[4 * i + 3] = (pose[3][i] as f32).to_bits();
        }
        words[12..].copy_from_slice(&[
            id,
            u32::from_le_bytes(color),
            highlight.unwrap_or(u32::MAX),
            finish.base.is_some() as u32,
        ]);
        Self {
            key: Key::new(part, finish),
            words,
        }
    }
    pub fn edges(&self) -> bool {
        self.words[12] & (1 << 31) == 0
    }
}
