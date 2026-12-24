//! Full editor frames, including native texture upload, egui and a queue fence.
//! Run explicitly in release mode on a real adapter. No window, swapchain or vsync.
use super::*;
use eframe::egui_wgpu::{RenderState, ScreenDescriptor, WgpuConfiguration};

const SIZE: [u32; 2] = [1920, 1080];
mod linked;
mod bank;

fn device() -> Result<RenderState> {
    let config = WgpuConfiguration::default();
    let instance = pollster::block_on(config.wgpu_setup.new_instance());
    let state = pollster::block_on(RenderState::create(
        &config, &instance, None, None, 1, false,
    ))?;
    let info = state.adapter.get_info();
    println!(
        "ADAPTER {} {:?} {:?} {}",
        info.name, info.device_type, info.backend, info.driver_info
    );
    assert_ne!(info.device_type, wgpu::DeviceType::Cpu);
    Ok(state)
}

fn output(state: &RenderState) -> wgpu::Texture {
    state.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test viewport"),
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn draw(w: &mut Workbench, state: &RenderState, target: &wgpu::Texture, events: Vec<Event>) -> f64 {
    w.time -= 0.1 - 1. / 60.;
    let start = std::time::Instant::now();
    let out = w.frame(events);
    let editor_ms = start.elapsed().as_secs_f64() * 1000.;
    let screen = ScreenDescriptor {
        size_in_pixels: SIZE,
        pixels_per_point: out.pixels_per_point,
    };
    let list = w.ctx.tessellate(out.shapes, out.pixels_per_point);
    let mut painter = state.renderer.write();
    for (id, delta) in out.textures_delta.set {
        painter.update_texture(&state.device, &state.queue, id, &delta);
    }
    let mut encoder = state.device.create_command_encoder(&Default::default());
    let commands =
        painter.update_buffers(&state.device, &state.queue, &mut encoder, &list, &screen);
    let view = target.create_view(&Default::default());
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        painter.render(&mut pass.forget_lifetime(), &list, &screen);
    }
    let done = state
        .queue
        .submit(commands.into_iter().chain([encoder.finish()]));
    for id in out.textures_delta.free {
        painter.free_texture(&id);
    }
    drop(painter);
    state
        .device
        .poll(wgpu::Maintain::WaitForSubmissionIndex(done));
    editor_ms
}

// A two-part as-built revolute with a sketch-based lever is a different
// workload from moving an independent imported part in heavy_assembly_frames.
#[test]
#[ignore = "requires a hardware GPU and KINETRA_JOINT_MODEL"]
fn revolute_pointer_frames() -> Result<()> {
    let Ok(file) = std::env::var("KINETRA_JOINT_MODEL") else {
        println!("Set KINETRA_JOINT_MODEL to run the optional sketch-based revolute case.");
        return Ok(());
    };
    let state = device()?;
    let screen = output(&state);
    pointer_frames(File::load(&file)?, &state, &screen, None)
}

#[test]
#[ignore = "requires a hardware GPU and KINETRA_JOINT_MODEL"]
fn all_joint_pointer_frames() -> Result<()> {
    let Ok(file) = std::env::var("KINETRA_JOINT_MODEL") else {
        println!("Set KINETRA_JOINT_MODEL to run the optional joint cases.");
        return Ok(());
    };
    let state = device()?;
    let screen = output(&state);
    let doc = File::load(&file)?;
    for (name, variant, axis) in doc.bench_pairs()? {
        pointer_frames(variant, &state, &screen, Some((name, axis)))?;
    }
    doc.bench_previews()
}

fn pointer_frames(
    doc: Document,
    state: &RenderState,
    screen: &wgpu::Texture,
    case: Option<(&str, usize)>,
) -> Result<()> {
    let mut w = Workbench::new(1, 100, SIZE);
    w.editor.load_placed_sample()?;
    w.editor.doc = doc;
    w.editor.go_home();
    w.editor.enable_gpu(state);
    let pivot = w.editor.doc.parts[1].spec.component.mates[0]
        .info
        .mount
        .as_ref()
        .unwrap()
        .point;
    let anchor = w.editor.doc.parts[0]
        .spec
        .component
        .pose
        .point(pivot)
        .map(|v| v as f32);
    let project = |w: &Workbench| {
        let r = w.editor.nav.scene_frame.unwrap().0;
        let [x, y, _] = w.editor.scene_projection(r).unwrap().point(anchor);
        r.min + vec2(x, y)
    };
    for _ in 0..3 {
        draw(&mut w, state, screen, vec![]);
    }
    if case.is_none() {
        let mut solve = vec![];
        for _ in 0..5 {
            let mut d = w.editor.doc.clone();
            let start = std::time::Instant::now();
            d.solve()?;
            solve.push(start.elapsed().as_secs_f64() * 1000.);
        }
        solve.sort_by(f64::total_cmp);
        println!("SOLVE full={:.3} ms", solve[2]);
    }
    let r = w.editor.nav.scene_frame.unwrap().0;
    let origin = project(&w);
    let before = w.editor.doc.bench_coordinates();
    let (tag, path) = if let Some((name, j)) = case {
        (format!("PAIR {name} axis={j}"), w.editor.bench_path(r, j))
    } else {
        let (a, _) = w.editor.test_joint_handle(r).unwrap();
        let v = a - origin;
        let path = (0..=35)
            .map(|i| {
                let (s, c) = (i as f32 * 0.055).sin_cos();
                origin + v * c + v.rot90() * s
            })
            .collect();
        ("REVOLVE".into(), path)
    };
    let a = path[0];
    let initial = w.editor.doc.parts[1].spec.component.pose;
    draw(&mut w, state, screen, vec![Event::PointerMoved(a)]);
    let press = std::time::Instant::now();
    draw(&mut w, state, screen, vec![button(a, true)]);
    let press = press.elapsed().as_secs_f64() * 1000.;
    assert!(w.editor.dragging_joint(), "{tag}");
    let mut times = vec![];
    let mut drift = 0_f32;
    let mut reuse = 0;
    for (i, &last) in path.iter().enumerate().skip(1) {
        let start = std::time::Instant::now();
        let ui = draw(&mut w, state, screen, vec![Event::PointerMoved(last)]);
        let dt = start.elapsed().as_secs_f64() * 1000.;
        if i > 5 {
            times.push([dt, ui, dt - ui]);
        }
        drift = drift.max(project(&w).distance(origin));
        reuse += w.editor.gpu.as_ref().unwrap().stats.reused;
    }
    let end = std::time::Instant::now();
    draw(
        &mut w,
        state,
        screen,
        vec![button(*path.last().unwrap(), false)],
    );
    let release = end.elapsed().as_secs_f64() * 1000.;
    drift = drift.max(project(&w).distance(origin));
    let [total, ui, finish] = [0, 1, 2].map(|j| {
        times.sort_by(|a, b| a[j].total_cmp(&b[j]));
        (times[14][j] + times[15][j]) / 2.
    });
    times.sort_by(|a, b| a[0].total_cmp(&b[0]));
    println!(
        "{tag} total={total:.3} p95={:.3} ui={ui:.3} finish={finish:.3} release={release:.3} drift={drift:.3} reused={reuse} press={press:.3}",
        times[28][0]
    );
    if let Some((name, j)) = case {
        let after = w.editor.doc.bench_coordinates();
        for k in 0..3 {
            assert_eq!(
                (after[k] - before[k]).abs() > 1e-6,
                j == k || (name == "screw" && k < 2),
                "{tag}: {before:?} -> {after:?}"
            );
        }
    }
    if !w.editor.camera.perspective() {
        assert!(drift < 0.02, "pivot moved {drift} px");
    }
    assert!(
        !w.editor.dragging_joint() && w.editor.doc.parts[1].spec.component.pose != initial,
        "{}",
        w.editor.message
    );
    Ok(())
}

// Read back only outside the timed interval. 1920 RGBA pixels are row-aligned.
fn pixels(state: &RenderState, tex: &wgpu::Texture) -> image::RgbaImage {
    let d = &state.device;
    let bytes = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test readback"),
        size: (4 * SIZE[0] * SIZE[1]) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = d.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &bytes,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * SIZE[0]),
                rows_per_image: None,
            },
        },
        tex.size(),
    );
    state.queue.submit([enc.finish()]);
    let slice = bytes.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    d.poll(wgpu::Maintain::Wait);
    let data = slice.get_mapped_range().to_vec();
    image::RgbaImage::from_raw(SIZE[0], SIZE[1], data).unwrap()
}

fn heavy() -> Result<Document> {
    robot_scene(98)
}

fn robot_scene(count: usize) -> Result<Document> {
    let mut w = Workbench::new(1, 100, SIZE);
    w.editor.load_placed_sample()?;
    let mut d = w.editor.doc;
    let robot = Editor::test_manipulator()?;
    for y in [-1, 1] {
        for x in -1..=1 {
            for part in &robot.parts {
                if d.parts.len() == count {
                    break;
                }
                let mut spec = part.spec.clone();
                let id = d.parts.len() as u64 + 1;
                spec.model_id = id;
                spec.component.pose.t = [x as f64 * 650., y as f64 * 900., 0.];
                d.views.tree.instances.insert(id);
                if let Some(coat) = robot.views.finishes.get(&part.spec.model_id) {
                    d.views.finishes.insert(id, coat.clone());
                }
                d.parts.push(Rc::new(part.with_local_geometry(spec)?));
            }
        }
    }
    d.sync_sequence(&Document::default());
    d.sync_build(&Document::default());
    d.sync_items();
    d.check_build()?;
    println!(
        "SCENE parts={} triangles={}",
        d.parts.len(),
        d.parts
            .iter()
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>()
    );
    Ok(d)
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn replay(doc: &Document, state: &RenderState, backend: &str) -> Result<()> {
    let mut w = Workbench::new(1, 100, SIZE);
    w.editor.load_placed_sample()?;
    w.editor.doc = doc.clone();
    if backend == "gpu" {
        w.editor.enable_gpu(state);
        assert!(w.editor.gpu.is_some());
    }
    let camera = Camera {
        yaw: 0.15,
        tilt: 0.67,
        zoom: 1.32,
        ..Default::default()
    };
    w.editor.camera = camera;
    if backend == "gpu"
        && let Some(dir) = std::env::var_os("KINETRA_BENCH_IMAGES")
    {
        std::fs::create_dir_all(&dir)?;
        let mut sample = doc.clone();
        sample.save_orientation(camera);
        let bytes = sample.bytes()?;
        let restored = File::restore(serde_json::from_slice(&bytes)?)?;
        assert_eq!(restored.parts.len(), 98);
        std::fs::write(Path::new(&dir).join("assembly-98.sldrcad"), bytes)?;
    }
    let screen = output(state);
    for _ in 0..3 {
        draw(&mut w, state, &screen, vec![]);
    }
    for mode in ["orbit", "drag"] {
        let rect = w.editor.nav.scene_frame.unwrap().0;
        let [x, y, _] = w.editor.scene_projection(rect).unwrap().point([0., 0., 5.]);
        let at = rect.min + vec2(x, y);
        if mode == "drag" {
            draw(&mut w, state, &screen, vec![Event::PointerMoved(at)]);
            draw(&mut w, state, &screen, vec![button(at, true)]);
        }
        let mut times = vec![];
        for i in 1..=35 {
            let t = std::time::Instant::now();
            let input = if mode == "orbit" {
                w.editor.camera.rotate(2., 0.2);
                vec![]
            } else {
                vec![Event::PointerMoved(at + vec2(6. + i as f32 * 1.4, 0.))]
            };
            draw(&mut w, state, &screen, input);
            let elapsed = t.elapsed().as_secs_f64() * 1000.;
            if i > 5 {
                if let Some(gpu) = &w.editor.gpu {
                    assert_eq!(gpu.stats.meshes, 0);
                    assert_eq!(gpu.stats.instances, usize::from(mode == "drag"));
                    assert_eq!(
                        gpu.stats.reused,
                        if mode == "drag" {
                            doc.parts.len() - 1
                        } else {
                            0
                        }
                    );
                }
                times.push(elapsed);
            }
        }
        times.sort_by(f64::total_cmp);
        let size = w.editor.texture.as_ref().unwrap().1;
        if let Some(gpu) = &w.editor.gpu {
            println!("UPDATES {mode} {:?}", gpu.stats);
        }
        println!(
            "HEAVY {backend} {mode} size={size:?} median={:.3} p95={:.3} max={:.3} ms",
            (times[14] + times[15]) / 2.,
            times[28],
            times[29]
        );
        if let Some(dir) = std::env::var_os("KINETRA_BENCH_IMAGES") {
            std::fs::create_dir_all(&dir)?;
            pixels(state, &screen).save(Path::new(&dir).join(format!("{backend}-{mode}.png")))?;
        }
        if mode == "drag" {
            if backend == "gpu" {
                let reuse = pixels(state, &screen);
                // Force the full-scene path with an identical placement.
                w.editor.texture = None;
                draw(&mut w, state, &screen, vec![]);
                let full = pixels(state, &screen);
                assert_eq!(w.editor.gpu.as_ref().unwrap().stats.drawn, doc.parts.len());
                let r = w.editor.nav.scene_frame.unwrap().0.shrink(2.);
                let differences = full
                    .enumerate_pixels()
                    .filter(|(x, y, p)| {
                        r.contains(pos2(*x as f32, *y as f32)) && **p != *reuse.get_pixel(*x, *y)
                    })
                    .count();
                println!("Incremental vs full differing pixels {differences}");
                assert!(differences < 50);
            }
            draw(
                &mut w,
                state,
                &screen,
                vec![button(at + vec2(55., 0.), false)],
            );
            assert_ne!(
                w.editor.doc.parts[1].spec.component.pose.t, doc.parts[1].spec.component.pose.t,
                "{}",
                w.editor.message
            );
        } else {
            w.editor.camera = camera;
            for _ in 0..10 {
                draw(&mut w, state, &screen, vec![]);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a hardware GPU, manual release benchmark"]
fn heavy_assembly_frames() -> Result<()> {
    let state = device()?;
    let doc = heavy()?;
    if std::env::var_os("KINETRA_BENCH_GPU_ONLY").is_none() {
        replay(&doc, &state, "cpu-cached")?;
    }
    replay(&doc, &state, "gpu")
}

#[test]
#[ignore = "requires a hardware GPU"]
fn gpu_assembly_occlusion_and_fallback() -> Result<()> {
    let state = device()?;
    let screen = output(&state);
    let mut w = Workbench::new(1, 100, SIZE);
    w.editor.load_placed_sample()?;
    w.editor.enable_gpu(&state);
    w.editor.camera = Camera {
        tilt: 0.,
        yaw: 0.,
        style: view::Style::Shaded,
        occlusion: false,
        ..Default::default()
    };
    for _ in 0..3 {
        draw(&mut w, &state, &screen, vec![]);
    }
    let plate = w.editor.doc.parts[1].clone();
    let mut colors = vec![];
    for z in [-15., 15., -15.] {
        let mut spec = plate.spec.clone();
        spec.component.pose.t = [43., 0., z];
        w.editor.doc.parts[1] = Rc::new(plate.with_local_geometry(spec)?);
        w.editor.texture = None;
        draw(&mut w, &state, &screen, vec![]);
        let r = w.editor.nav.scene_frame.unwrap().0;
        let [x, y, _] = w.editor.scene_projection(r).unwrap().point([45., 2., 0.]);
        let shot = pixels(&state, &screen);
        colors.push(shot.get_pixel((r.min.x + x) as u32, (r.min.y + y) as u32)[0]);
    }
    assert_eq!(colors[0], colors[2]);
    // The matte blue plate has red=48 before lighting. A second gamma
    // conversion on the egui texture would turn it into a much lighter blue.
    assert!((35..=53).contains(&colors[1]), "{colors:?}");
    assert!(colors[0] > colors[1] + 35, "{colors:?}");
    assert_eq!(w.editor.gpu.as_ref().unwrap().stats.meshes, 0);
    assert_eq!(w.editor.gpu.as_ref().unwrap().stats.reused, 1);
    w.editor.camera.section = Some((0, 0.5, false));
    draw(&mut w, &state, &screen, vec![]);
    assert!(matches!(
        w.editor.texture.as_ref().unwrap().2,
        gpu::SceneTexture::Cpu(_)
    ));
    w.editor.camera.section = None;
    w.editor.camera.lens = view::Lens::Perspective;
    draw(&mut w, &state, &screen, vec![]);
    assert!(matches!(
        w.editor.texture.as_ref().unwrap().2,
        gpu::SceneTexture::Gpu(_)
    ));
    assert_eq!(w.editor.gpu.as_ref().unwrap().stats.drawn, 2);
    Ok(())
}
