use super::SceneTexture;
use eframe::egui_wgpu::RenderState;
use wgpu::*;

const COLOR: TextureFormat = TextureFormat::Rgba8Unorm;
const ID: TextureFormat = TextureFormat::Rg32Uint;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

pub(super) struct Pipelines {
    pub surface: RenderPipeline,
    pub edge: RenderPipeline,
    pub finish: RenderPipeline,
    pub uniforms: Buffer,
    pub surface_group: BindGroup,
    pub edge_group: BindGroup,
}

impl Pipelines {
    pub fn new(device: &Device) -> Self {
        let module = device.create_shader_module(include_wgsl!("scene.wgsl"));
        let uniforms = device.create_buffer(&BufferDescriptor {
            label: Some("CAD projection"),
            size: 7 * 16,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let buffers = [
            VertexBufferLayout {
                array_stride: 32,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Uint32x2],
            },
            VertexBufferLayout {
                array_stride: 64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Uint32x4],
            },
        ];
        let pipeline = |entry: &str, topology, post: bool| {
            let targets = [Some(COLOR.into()), Some(ID.into())];
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some(if post { "fullscreen" } else { "model" }),
                    buffers: if post { &[] } else { &buffers },
                    compilation_options: Default::default(),
                },
                primitive: PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: (!post).then_some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: CompareFunction::GreaterEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: if post { &targets[..1] } else { &targets },
                }),
                multiview: None,
                cache: None,
            })
        };
        let surface = pipeline("surface", PrimitiveTopology::TriangleList, false);
        let edge = pipeline("edge", PrimitiveTopology::LineList, false);
        let finish = pipeline("finish", PrimitiveTopology::TriangleList, true);
        let group = |p: &RenderPipeline| {
            device.create_bind_group(&BindGroupDescriptor {
                label: Some("CAD view"),
                layout: &p.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                }],
            })
        };
        let surface_group = group(&surface);
        let edge_group = group(&edge);
        Self {
            surface,
            edge,
            finish,
            uniforms,
            surface_group,
            edge_group,
        }
    }
}

fn target(device: &Device, size: Extent3d, format: TextureFormat) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some("CAD viewport"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST,
        view_formats: if format == COLOR {
            &[TextureFormat::Rgba8UnormSrgb]
        } else {
            &[]
        },
    })
}

pub(super) struct Layer {
    textures: [Texture; 3],
    views: [TextureView; 3],
}

impl Layer {
    pub fn new(device: &Device, size: Extent3d) -> Self {
        let textures = [COLOR, ID, DEPTH].map(|format| target(device, size, format));
        let views = textures
            .each_ref()
            .map(|t| t.create_view(&Default::default()));
        Self { textures, views }
    }

    pub fn copy_to(&self, encoder: &mut CommandEncoder, other: &Self) {
        for (src, dst) in self.textures.iter().zip(&other.textures) {
            encoder.copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), src.size());
        }
    }

    pub fn begin<'a>(&self, encoder: &'a mut CommandEncoder, keep: bool) -> RenderPass<'a> {
        let color = |i: usize| {
            Some(RenderPassColorAttachment {
                view: &self.views[i],
                resolve_target: None,
                ops: Operations {
                    load: if keep {
                        LoadOp::Load
                    } else {
                        LoadOp::Clear(Color::TRANSPARENT)
                    },
                    store: StoreOp::Store,
                },
            })
        };
        encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("CAD bodies and boundaries"),
            color_attachments: &[color(0), color(1)],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.views[2],
                depth_ops: Some(Operations {
                    load: if keep {
                        LoadOp::Load
                    } else {
                        LoadOp::Clear(0.)
                    },
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }
}

pub(super) struct Targets {
    pub size: Extent3d,
    pub layer: Layer,
    pub background: Option<Layer>,
    pub id: eframe::egui::TextureId,
    output: TextureView,
    post: BindGroup,
}

impl Targets {
    pub fn new(state: &RenderState, pipes: &Pipelines, size: Extent3d) -> Self {
        let device = &state.device;
        let layer = Layer::new(device, size);
        // CAD paints and shading use display RGB. Write those bytes unchanged,
        // then let egui sample them through the same sRGB view as a ColorImage.
        let texture = target(device, size, COLOR);
        let output = texture.create_view(&Default::default());
        let sampled = texture.create_view(&TextureViewDescriptor {
            format: Some(TextureFormat::Rgba8UnormSrgb),
            ..Default::default()
        });
        let id =
            state
                .renderer
                .write()
                .register_native_texture(device, &sampled, FilterMode::Linear);
        let map = |i: usize| BindGroupEntry {
            binding: i as u32 + 1,
            resource: BindingResource::TextureView(&layer.views[i]),
        };
        let post = device.create_bind_group(&BindGroupDescriptor {
            label: Some("CAD postprocessing"),
            layout: &pipes.finish.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: pipes.uniforms.as_entire_binding(),
                },
                map(0),
                map(1),
                map(2),
            ],
        });
        Self {
            size,
            layer,
            background: None,
            id,
            output,
            post,
        }
    }
    pub fn finish(&self, encoder: &mut CommandEncoder, pipes: &Pipelines) -> SceneTexture {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("CAD outlines and occlusion"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.output,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipes.finish);
        pass.set_bind_group(0, &self.post, &[]);
        pass.draw(0..3, 0..1);
        SceneTexture::Gpu(self.id)
    }
}
