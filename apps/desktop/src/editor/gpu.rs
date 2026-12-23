//! Native wgpu viewport. The model stays authoritative for exact picks,
//! dimensions, captures and STEP. No framebuffer readback on the UI path.
use super::*;
use eframe::egui_wgpu::RenderState;
use std::collections::HashMap;
use view::{Finish, Ground, Projection, Style};
mod geometry;
mod pipeline;
use geometry::{Geometry, Instance, Key};
use pipeline::{Layer, Pipelines, Targets};

pub(super) enum SceneTexture {
    Cpu(TextureHandle),
    Gpu(TextureId),
}
impl SceneTexture {
    pub fn id(&self) -> TextureId {
        match self {
            Self::Cpu(t) => t.id(),
            Self::Gpu(id) => *id,
        }
    }
}

#[derive(Default, Debug)]
pub(super) struct Stats {
    pub meshes: usize,
    pub instances: usize,
    pub drawn: usize,
    pub reused: usize,
}

pub(super) struct Viewport {
    state: RenderState,
    pipes: Pipelines,
    targets: Option<Targets>,
    shapes: HashMap<Key, Geometry>,
    rows: Vec<Instance>,
    transforms: Option<wgpu::Buffer>,
    view: Option<Uniforms>,
    moving: Vec<bool>,
    serial: u64,
    pub stats: Stats,
}

impl Editor {
    pub(crate) fn enable_gpu(&mut self, state: &RenderState) {
        if std::env::var_os("KINETRA_SOFTWARE_3D").is_some()
            || matches!(state.adapter.get_info().device_type, wgpu::DeviceType::Cpu)
            || state.device.limits().max_color_attachments < 2
        {
            return;
        }
        self.gpu = Some(Viewport {
            state: state.clone(),
            pipes: Pipelines::new(&state.device),
            targets: None,
            shapes: HashMap::new(),
            rows: vec![],
            transforms: None,
            view: None,
            moving: vec![],
            serial: 0,
            stats: Stats::default(),
        });
        self.texture = None;
    }
}

impl Drop for Viewport {
    fn drop(&mut self) {
        if let Some(t) = self.targets.take() {
            self.state.renderer.write().free_texture(&t.id);
        }
    }
}

fn uniforms(cam: Camera, [w, h]: [usize; 2], (lo, hi): ([f32; 3], [f32; 3])) -> Uniforms {
    let p = Projection::new(cam, [w as f32, h as f32], lo, hi);
    let [x, y, z] = cam.project_axes().map(|[a, b, c]| [a, b, c, 0.]);
    let radius = if cam.occlusion {
        (w.min(h) / 90).clamp(2, 14) as f32
    } else {
        0.
    };
    let shadow = cam.ground == Ground::Ellipse && cam.tilt.cos() > 0.01 && cam.style != Style::Wire;
    [
        x,
        y,
        z,
        [p.center[0], p.center[1], p.center[2], p.inv_eye],
        [p.origin[0], p.origin[1], 2. / w as f32, 2. / h as f32],
        [
            p.scale,
            p.diameter * 4.,
            radius,
            match cam.style {
                Style::Shaded => 0.,
                Style::Wire => 2.,
                _ => 1.,
            },
        ],
        [
            (0.65 * (hi[0] - lo[0])).max(0.001),
            (0.65 * (hi[1] - lo[1])).max(0.001),
            lo[2] - p.center[2],
            shadow as u8 as f32,
        ],
    ]
}

type Uniforms = [[f32; 4]; 7];

#[test]
fn background_requires_matching_projection_and_depth_range() {
    let c = Camera::default();
    let old = uniforms(c, [900, 442], ([-50.; 3], [50.; 3]));
    let mut expanded = old;
    expanded[5][1] *= 1.5;
    assert!(same_projection(old, expanded));
    expanded[5][1] *= 4.;
    assert!(!same_projection(old, expanded));
    for (row, col) in [
        (0, 1),
        (3, 3),
        (4, 0),
        (4, 2),
        (5, 0),
        (5, 2),
        (5, 3),
        (6, 3),
    ] {
        let mut next = old;
        next[row][col] += 1.;
        assert!(!same_projection(old, next));
    }
}

#[test]
fn special_materials_use_the_reference_renderer() {
    let mut f = Finish::default();
    assert!(supported(&f));
    f.faces.insert(9, [91, 83, 13, 170]);
    assert!(!supported(&f));
    f.faces.clear();
    f.opacity = Some(150);
    assert!(!supported(&f));
    f.opacity = None;
    f.triangles = true;
    assert!(!supported(&f));
}

// Dragging beyond the original envelope changes the fit bounds. motion_camera
// compensates for that with a new pan and zoom. Keep the old depth scale when
// the resulting parallel projections agree to within 1/100 pixel everywhere.
fn same_projection(a: Uniforms, b: Uniforms) -> bool {
    if a == b {
        return true;
    }
    if a[..3] != b[..3]
        || a[3][3] != 0.
        || b[3][3] != 0.
        || a[4][2..] != b[4][2..]
        || a[5][2..] != b[5][2..]
        || a[6][3] != 0.
        || b[6][3] != 0.
    {
        return false;
    }
    let shift = |axis: usize| {
        (0..3)
            .map(|k| (b[3][k] - a[3][k]) * a[k][axis])
            .sum::<f32>()
    };
    let radius = b[5][1] / 8.;
    shift(2).abs() + radius < a[5][1] * 0.49
        && (0..2).all(|axis| {
            let error = a[4][axis] - b[4][axis] + shift(axis) * a[5][0];
            error.abs() + radius * (a[5][0] - b[5][0]).abs() < 0.01
        })
}

fn supported(f: &Finish) -> bool {
    !f.triangles
        && f.analysis.is_none()
        && f.opacity.is_none_or(|a| a == 255)
        && f.base.iter().chain(f.faces.values()).all(|c| c[3] == 255)
}

impl Viewport {
    pub fn draw(
        &mut self,
        parts: &[(&Part, bool)],
        cam: Camera,
        size: [usize; 2],
        frame: ([f32; 3], [f32; 3]),
        highlight: Option<(usize, u32)>,
        finishes: &[Finish],
    ) -> Option<SceneTexture> {
        self.stats = Stats::default();
        let device = &self.state.device;
        let queue = &self.state.queue;
        let limits = device.limits();
        if parts.is_empty()
            || cam.section.is_some()
            || cam.ground == Ground::Projected
            || cam.style == Style::Hidden
            || !finishes.iter().all(supported)
            || size
                .iter()
                .any(|&v| v < 3 || v > limits.max_texture_dimension_2d as usize)
            || parts.iter().any(|(p, _)| {
                let mesh = p.local();
                mesh.triangles.is_empty() || mesh.normals.len() != mesh.positions.len()
            })
        {
            return None;
        }

        // Check the allocation limit on new meshes only. In particular a
        // drag must not walk the edge polylines of stationary components.
        let plain = Finish::default();
        let mut next = Vec::with_capacity(parts.len());
        for (i, &(part, selected)) in parts.iter().enumerate() {
            let face = highlight.filter(|h| h.0 == i).map(|h| h.1);
            let row = Instance::new(
                i,
                parts.len(),
                part,
                selected,
                face,
                finishes.get(i).unwrap_or(&plain),
            );
            if !self.shapes.contains_key(&row.key) {
                let mesh = part.local();
                let lines = mesh
                    .edges
                    .iter()
                    .map(|e| e.len().saturating_sub(1) * 2)
                    .sum::<usize>();
                if (mesh.triangles.len() * 3 + lines) as u64 * 32 > limits.max_buffer_size {
                    return None;
                }
            }
            next.push(row);
        }
        self.serial += 1;
        let extent = wgpu::Extent3d {
            width: size[0] as u32,
            height: size[1] as u32,
            depth_or_array_layers: 1,
        };
        let resized = self.targets.as_ref().is_none_or(|t| t.size != extent);
        if resized {
            if let Some(t) = self.targets.take() {
                self.state.renderer.write().free_texture(&t.id);
            }
            self.targets = Some(Targets::new(&self.state, &self.pipes, extent));
        }
        let targets = self.targets.as_mut().unwrap();
        let view = uniforms(cam, size, frame);
        let same_camera = !resized && self.view.is_some_and(|old| same_projection(old, view));
        if !same_camera {
            queue.write_buffer(&self.pipes.uniforms, 0, bytemuck::cast_slice(&view));
            self.view = Some(view);
        }
        let same_count = self.rows.len() == parts.len();
        if !same_count {
            self.transforms = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("CAD instance transforms"),
                size: 64 * parts.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let transforms = self.transforms.as_ref().unwrap();
        let mut dirty = vec![false; parts.len()];
        for (i, row) in next.iter().enumerate() {
            let shape = self.shapes.entry(row.key.clone()).or_insert_with(|| {
                self.stats.meshes += 1;
                row.key.upload(device, parts[i].0)
            });
            shape.used = self.serial;
            dirty[i] = !same_count || self.rows[i] != *row;
            if !same_count || self.rows[i].words != row.words {
                self.stats.instances += 1;
                queue.write_buffer(
                    transforms,
                    (64 * i) as u64,
                    bytemuck::cast_slice(&row.words),
                );
            }
        }
        self.shapes.retain(|_, g| g.used == self.serial);
        self.rows = next;
        // Only a stable view can reuse rasterized background pixels. A camera
        // change still reuses all local vertex buffers and instance transforms.
        let incremental =
            same_camera && same_count && dirty.iter().any(|v| *v) && dirty.iter().any(|v| !*v);
        let mut encoder = device.create_command_encoder(&Default::default());
        let draw = |pass: &mut wgpu::RenderPass<'_>, filter: Option<bool>| {
            pass.set_vertex_buffer(1, transforms.slice(..));
            for lines in [false, true] {
                if (lines && cam.style == Style::Shaded) || (!lines && cam.style == Style::Wire) {
                    continue;
                }
                let (pipeline, group) = if lines {
                    (&self.pipes.edge, &self.pipes.edge_group)
                } else {
                    (&self.pipes.surface, &self.pipes.surface_group)
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                for (i, row) in self.rows.iter().enumerate() {
                    if filter.is_some_and(|changed| dirty[i] != changed) || (lines && !row.edges())
                    {
                        continue;
                    }
                    let shape = &self.shapes[&row.key];
                    let range = if lines {
                        shape.surfaces..shape.end
                    } else {
                        0..shape.surfaces
                    };
                    if !range.is_empty() {
                        pass.set_vertex_buffer(0, shape.buffer.slice(..));
                        pass.draw(range, i as u32..i as u32 + 1);
                    }
                }
            }
        };
        if incremental {
            let background = targets
                .background
                .get_or_insert_with(|| Layer::new(device, extent));
            if self.moving != dirty {
                draw(&mut background.begin(&mut encoder, false), Some(false));
            } else {
                self.stats.reused = dirty.iter().filter(|v| !**v).count();
            }
            // Restore both color and depth before drawing movers. A part can
            // pass in front of and behind fixed parts without leaving trails.
            background.copy_to(&mut encoder, &targets.layer);
            draw(&mut targets.layer.begin(&mut encoder, true), Some(true));
            self.moving = dirty;
        } else {
            draw(&mut targets.layer.begin(&mut encoder, false), None);
            self.moving.clear();
        }
        self.stats.drawn = parts.len() - self.stats.reused;
        let result = targets.finish(&mut encoder, &self.pipes);
        queue.submit([encoder.finish()]);
        Some(result)
    }
}
