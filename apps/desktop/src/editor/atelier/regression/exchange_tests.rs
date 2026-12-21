use super::*;
fn name(ext: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir()
        .join(format!(
            "solidarcad-round-{}-{}-{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            ext
        ))
        .to_string_lossy()
        .to_string()
}
#[test]
fn profile_roundtrip_and_view_roles() {
    let mut d = sketch();
    add(&mut d, "line", json!({"points":[[12,1],[12,17]]}));
    add(&mut d, "centerline", json!({"curves":["l1"],"value":true}));
    let a = d.studio.as_mut().unwrap();
    a.filename = name("svg");
    assert!(a.export().is_err());
    add(
        &mut d,
        "circle.center",
        json!({"center":[10,10],"radius":6}),
    );
    let a = d.studio.as_mut().unwrap();
    for ext in ["svg", "dxf"] {
        a.filename = name(ext);
        a.exchange.mode = 0;
        a.export().unwrap();
        assert!(a.export().is_err());
        let mut other = sketch();
        let editor = other.studio.as_mut().unwrap();
        editor.filename = a.filename.clone();
        let data = editor.inspect_file().unwrap();
        assert!(data.contains("12"), "{data}");
        editor.import(other.spec.book.as_mut().unwrap()).unwrap();
        assert_eq!(editor.scene.lines.len(), if ext == "svg" { 2 } else { 1 });
        let delta = editor
            .scene
            .lines
            .iter()
            .flat_map(|l| &l.path)
            .map(|p| (dist(*p, [10., 10.]) - 6.).abs())
            .fold(0., f64::max);
        assert!(
            delta < 1e-4,
            "{ext} delta={delta} bounds={data} first={:?} area={:?} points={:?}",
            editor.scene.lines[0].path[0],
            editor.scene.areas,
            editor.scene.points
        );
        assert_eq!(editor.scene.profiles.len(), 1);
        let p = &editor.scene.profiles[0];
        assert!(
            (p.area - 36. * std::f64::consts::PI).abs() < 0.001,
            "{ext} {}",
            p.area
        );
        assert!(
            dist([p.centroid.x, p.centroid.y], [10., 10.]) < 0.0001,
            "{ext} {:?}",
            p.centroid
        );
        std::fs::remove_file(&a.filename).unwrap();
        a.exchange.mode = 2;
        a.export_view(std::path::Path::new(&a.filename), ext)
            .unwrap();
        assert!(
            std::fs::read_to_string(&a.filename)
                .unwrap()
                .contains("CENTER")
        );
        assert!(editor.import(other.spec.book.as_mut().unwrap()).is_err());
        std::fs::remove_file(&a.filename).unwrap();
    }
}
#[test]
fn standard_examples_roundtrip() {
    for name_in in [
        "sketch-snaps",
        "sketch-locked",
        "sketch-sector",
        "sketcher",
        "sketch-3d",
    ] {
        let file = format!(
            "{}/../../examples/{name_in}.sldrcad",
            env!("CARGO_MANIFEST_DIR")
        );
        let doc = File::load(&file).unwrap();
        let orig = doc
            .parts
            .first()
            .map(|p| &p.spec)
            .or_else(|| doc.sketches.first())
            .unwrap();
        let mut a = Studio2::new(Tool::Poly);
        a.refresh(orig.book.as_ref().unwrap()).unwrap();
        for ext in ["svg", "dxf"] {
            a.filename = name(ext);
            if name_in == "sketch-3d" {
                assert!(a.export().is_err());
                continue;
            }
            a.export().unwrap();
            let mut d = sketch();
            let view = d.studio.as_mut().unwrap();
            view.filename = a.filename.clone();
            let result = view.import(d.spec.book.as_mut().unwrap());
            std::fs::remove_file(&a.filename).unwrap();
            result.unwrap_or_else(|e| panic!("{name_in} {ext} {e}"));
            let after = &view.scene;
            assert_eq!(
                a.scene.profiles.len(),
                after.profiles.len(),
                "{name_in} {ext} {:?}",
                after.areas
            );
            let holes = |s: &Scene| {
                s.profiles
                    .iter()
                    .map(|p| p.hole_curves.len())
                    .sum::<usize>()
            };
            assert_eq!(holes(&a.scene), holes(after), "{name_in} {ext}");
            let bounds = |s: &Studio2| {
                let s = s.session.as_ref().unwrap();
                let state = s.model.state();
                let mut sk = state
                    .sketch(s.active_sketch.unwrap())
                    .unwrap()
                    .sketch
                    .clone();
                sk.curves
                    .retain(|c| !c.construction && !c.infinite && !c.centerline);
                let (a, b) = sk.bounds().unwrap();
                [a.x, a.y, b.x, b.y]
            };
            let lo = bounds(&a);
            let hi = bounds(view);
            assert!(
                lo.into_iter().zip(hi).all(|(x, y)| (x - y).abs() < 0.01),
                "{name_in} {ext} {lo:?} {hi:?}"
            );
            if name_in == "sketch-sector" {
                let mut max_err = 0f64;
                for line in &after.lines {
                    for w in line.path.windows(2) {
                        if w.iter().all(|q| q[0].hypot(q[1]) > 9.9) {
                            for t in [0., 0.5, 1.] {
                                let x = w[0][0] + t * (w[1][0] - w[0][0]);
                                let y = w[0][1] + t * (w[1][1] - w[0][1]);
                                max_err = max_err.max((x.hypot(y) - 10.).abs())
                            }
                        }
                    }
                }
                assert!(max_err < 0.05, "{ext} {max_err}");
            }
        }
    }
}
#[test]
fn selected_region_and_file_boundaries() {
    let mut d = sketch();
    for x in [1, 30] {
        add(&mut d, "circle.center", json!({"center":[x,0],"radius":4}));
    }
    let a = d.studio.as_mut().unwrap();
    a.exchange.mode = 1;
    a.filename = name("dxf");
    a.export().unwrap();
    let mut copy = sketch();
    let editor = copy.studio.as_mut().unwrap();
    editor.filename = a.filename.clone();
    editor.import(copy.spec.book.as_mut().unwrap()).unwrap();
    assert_eq!(editor.scene.profiles.len(), 1);
    std::fs::remove_file(&a.filename).unwrap();
    let b = d.spec.book.as_mut().unwrap();
    for (ext, bytes) in [("dxf", 0), ("svg", 2_000_001), ("bad", 3)] {
        a.filename = name(ext);
        std::fs::write(&a.filename, vec![32u8; bytes]).unwrap();
        assert!(a.import(b).is_err());
        assert_eq!(b.ops.len(), 2);
        std::fs::remove_file(&a.filename).unwrap()
    }
}

#[test]
fn export_split_arc_hole_and_units() {
    let mut d = sketch();
    add(
        &mut d,
        "circle.center",
        json!({"center":[40,20],"radius":10}),
    );
    add(&mut d, "line", json!({"points":[[20,20],[60,20]]}));
    add(
        &mut d,
        "circle.center",
        json!({"center":[40,25],"radius":2}),
    );
    let a = d.studio.as_mut().unwrap();
    let i = a
        .scene
        .profiles
        .iter()
        .position(|p| !p.region.holes.is_empty())
        .unwrap();
    let b = d.spec.book.as_mut().unwrap();
    b.select_region(&a.scene, i);
    a.refresh(b).unwrap();
    a.exchange.mode = 1;
    for ext in ["dxf", "svg"] {
        for u in 0..3 {
            a.exchange.units = u;
            a.exchange.curves = u;
            a.filename = name(ext);
            a.export().unwrap();
            let mut other = sketch();
            let c = other.studio.as_mut().unwrap();
            c.filename = a.filename.clone();
            c.import(other.spec.book.as_mut().unwrap())
                .unwrap_or_else(|e| panic!("{ext} {u} {e}"));
            std::fs::remove_file(&c.filename).unwrap();
            assert_eq!(c.scene.profiles.len(), 2, "{ext} {u} {:?}", c.scene.areas);
            let area = c
                .scene
                .profiles
                .iter()
                .find(|p| !p.region.holes.is_empty())
                .unwrap()
                .area;
            assert!(
                (area - 46. * std::f64::consts::PI).abs() < 0.01,
                "{ext} {u} {area}"
            );
            assert!(
                c.scene
                    .lines
                    .iter()
                    .flat_map(|l| &l.path)
                    .all(|p| p[1] >= 19.999 && p[1] <= 30.001 && (p[0] - 40.).abs() <= 10.001),
                "{ext} {u} {:?}",
                c.scene.points
            );
        }
    }
}

#[test]
fn svg_zero_extent_and_explicit_wire_projection() {
    for mode in [0, 3] {
        let mut d = sketch();
        if mode == 0 {
            add(&mut d, "line", json!({"points":[[-4,13],[25,13]]}));
        } else {
            let a = d.studio.as_mut().unwrap();
            a.choose("line3d");
            let b = d.spec.book.as_mut().unwrap();
            a.point_xyz(b, [-4., 11., 13.]);
            a.point_xyz(b, [25., 22., 13.]);
            a.filename = name("svg");
            assert!(a.export().is_err());
        }
        let a = d.studio.as_mut().unwrap();
        a.exchange.mode = mode;
        a.exchange.plane = 1;
        a.exchange.units = 2;
        for ext in ["svg", "dxf"] {
            a.filename = name(ext);
            a.export().unwrap();
            let mut other = sketch();
            let c = other.studio.as_mut().unwrap();
            c.filename = a.filename.clone();
            c.import(other.spec.book.as_mut().unwrap()).unwrap();
            std::fs::remove_file(&c.filename).unwrap();
            assert_eq!(c.scene.lines.len(), 1);
            let line = &c.scene.lines[0].path;
            assert!(
                dist(line[0], [-4., 13.]) < 0.0001
                    && dist(*line.last().unwrap(), [25., 13.]) < 0.0001,
                "{ext} {mode} {line:?}"
            );
        }
    }
}
#[test]
fn spline_exchange_deviation() {
    let mut d = sketch();
    add(
        &mut d,
        "spline.fit_point",
        json!({"points":[[2,3],[10,15],[30,4],[45,22]]}),
    );
    let a = d.studio.as_mut().unwrap();
    for (ext, style) in [("dxf", 1), ("dxf", 2), ("svg", 0)] {
        a.filename = name(ext);
        a.exchange.curves = style;
        a.export().unwrap();
        let mut other = sketch();
        let c = other.studio.as_mut().unwrap();
        c.filename = a.filename.clone();
        c.import(other.spec.book.as_mut().unwrap()).unwrap();
        std::fs::remove_file(&c.filename).unwrap();
        assert_eq!(c.scene.profiles.len(), 0);
        let sample = |from: &Scene, to: &Scene| {
            let mut worst = 0f64;
            for &p in from.lines.iter().flat_map(|l| &l.path) {
                let err = to
                    .lines
                    .iter()
                    .flat_map(|l| l.path.windows(2))
                    .map(|pair| {
                        let [x, y] = pair[0];
                        let dx = pair[1][0] - x;
                        let dy = pair[1][1] - y;
                        let t = (((p[0] - x) * dx + (p[1] - y) * dy)
                            / (dx * dx + dy * dy).max(1e-20))
                        .clamp(0., 1.);
                        dist(p, [x + t * dx, y + t * dy])
                    })
                    .fold(f64::INFINITY, f64::min);
                worst = worst.max(err);
            }
            worst
        };
        let delta = sample(&a.scene, &c.scene).max(sample(&c.scene, &a.scene));
        assert!(delta < 0.05, "{ext} {style} {delta}");
    }
}

#[test]
fn third_party_plate_and_utf8_dimension() {
    // ezdxf R2010, a closed LWPOLYLINE and an independent inner CIRCLE.
    let mut d = sketch();
    let a = d.studio.as_mut().unwrap();
    a.filename = format!(
        "{}/../../tests/fixtures/ezdxf-r2010-plate.dxf",
        env!("CARGO_MANIFEST_DIR")
    );
    a.import(d.spec.book.as_mut().unwrap()).unwrap();
    let area = 3200. - 36. * std::f64::consts::PI;
    assert!(
        a.scene
            .profiles
            .iter()
            .any(|p| p.hole_curves.len() == 1 && (p.area - area).abs() < 0.001),
        "{:?}",
        a.scene.areas
    );
    let doc = File::load(&format!(
        "{}/../../examples/sketch-parameters.sldrcad",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    a.refresh(doc.sketches[0].book.as_ref().unwrap()).unwrap();
    let f = name("dxf");
    a.export_view(std::path::Path::new(&f), "dxf").unwrap();
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::remove_file(f).unwrap();
    assert!(text.is_ascii() && text.contains("AC1015"));
    assert!(text.contains("  6\nCENTER\n") && text.contains("  2\nCENTER\n"));
    assert!(
        text.contains(r"\U+00D816 \U+043C\U+043C"),
        "{:?}",
        text.lines()
            .filter(|l| l.contains("16 "))
            .collect::<Vec<_>>()
    );
}
