//! Solid model of the manipulator from the provided design study. Dimensions in mm.
use super::*;
use solidcraft_engine::kernel::{
    self, Body,
    api::record::{Loop2, Plane, Region2, Vec2 as V, Vec3 as P},
};
pub(super) fn block(x: f64, xx: f64, y: f64, yy: f64, z: f64, zz: f64) -> Result<Body> {
    Ok(kernel::box_solid(P::new(x, y, z), P::new(xx, yy, zz))?)
}
pub(super) fn shaft(a: [f64; 3], b: [f64; 3], r: f64) -> Result<Body> {
    let d = P::from(b) - P::from(a);
    let l = d.x.hypot(d.y).hypot(d.z);
    Ok(kernel::cylinder(a.into(), d * (1. / l), r, l)?)
}
pub(super) fn prism(poly: &[(f64, f64)], y: f64, yy: f64) -> Result<Body> {
    let p = Plane {
        origin: P::new(0., yy, 0.),
        x: P::new(1., 0., 0.),
        y: P::new(0., 0., 1.),
    };
    let region = Region2 {
        outer: Loop2::polygon(&poly.iter().map(|&(x, z)| V::new(x, z)).collect::<Vec<_>>()),
        holes: vec![],
    };
    kernel::extrude(&p, &[region], 0., yy - y)?
        .pop()
        .ok_or("Пустое сечение".into())
}
pub(super) fn part(id: u64, name: &str, mut bodies: Vec<Body>) -> Result<Rc<Part>> {
    let b = if bodies.len() == 1 {
        bodies.remove(0)
    } else {
        kernel::join_apart(&bodies)?.ok_or("Не удалось собрать тела")?
    };
    let mut p = model3::record_part(serde_json::to_string(&b.try_record()?)?, id)?;
    p.spec.component.name = name.into();
    Ok(Rc::new(p))
}
#[cfg(test)]
impl Document {
    pub(in crate::editor) fn bank_parts() -> Result<Vec<Rc<Part>>> {
        let circle = |x: f64, y: f64, radius: f64, z: f64, end: f64, count: usize| {
            (0..count).map(|i| {
                let (s,c) = (std::f64::consts::TAU * i as f64 / count as f64).sin_cos();
                let (a,b) = (x+c*radius, y+s*radius);
                shaft([a,b,z],[a,b,end], if count == 6 { 0.8 } else { 2.5 })
            }).collect::<Result<Vec<_>>>()
        };
        let cap = |id,x,y| {
            let mut pieces = circle(x,y,3.2,9.,10.5,6)?;
            pieces.push(shaft([x,y,6.],[x,y,9.],4.6)?);
            part(id,"Крышка пальца",pieces)
        };
        let rails = [-10.,10.].into_iter().flat_map(|y| (0..10).map(move |i| {
            let x = 43.+i as f64*9.;
            shaft([x,y,-23.],[x,y,-13.],3.)
        })).collect::<Result<Vec<_>>>()?;
        Ok(vec![
            cap(6,24.,18.)?, cap(7,104.,0.)?,
            part(8,"Опоры диска",circle(0.,0.,30.,-23.,-13.,20)?)?,
            part(9,"Опоры направляющей",rails)?,
            part(10,"Упор",vec![block(38.,42.,-9.,9.,-6.,-1.)?])?,
        ])
    }

    pub(in crate::editor) fn crank_parts() -> Result<Self> {
        let mut d = Self::default();
        let mut rod = assembly::Pose::default();
        rod.rotate([0.,0.,1.], (-18_f64).atan2(80.), [0.;3]);
        rod.t = [24.,18.,0.];
        for (id, name, color, shape) in [
            (1, "Стойка", [62, 83, 119], shaft([0.,0.,-13.], [0.,0.,-6.], 37.)?),
            (2, "Кривошип", [233, 166, 42], shaft([0.,0.,-6.], [0.,0.,0.], 34.)?),
            (3, "Шатун", [163, 183, 212], block(-5.,87.,-5.,5.,0.,6.)?),
            (4, "Ползун", [42, 105, 212], block(92.,116.,-10.,10.,-6.,0.)?),
            (5, "Направляющая", [18, 156, 145], block(38.,130.,-15.,15.,-13.,-6.)?),
        ] {
            let p = part(id, name, vec![shape])?;
            let mut s = p.spec.clone();
            s.component.fixed = matches!(id, 1 | 5);
            if id == 3 { s.component.pose = rod; }
            d.parts.push(Rc::new(p.with_local_geometry(s)?));
            d.views.tree.instances.insert(id);
            d.solid_finish(id, color);
        }
        d.sync_sequence(&Self::default());
        d.sync_build(&Self::default());
        d.save_orientation(Camera { yaw: 0.18, tilt: 0.86, zoom: 1.04, ..Default::default() });
        d.sync_items();
        d.check_build()?;
        Ok(d)
    }
}

#[cfg(test)]
fn robot() -> Result<Document> {
    let mut doc = Document::default();
    let navy = [37, 66, 119];
    let dark = [34, 43, 64];
    let steel = [165, 183, 208];
    let gun = [126, 146, 172];
    let mut add = |name: &str, col: [u8; 3], b: Vec<Body>| -> Result<()> {
        let id = doc.parts.len() as u64 + 1;
        doc.parts
            .push(part(id, name, b).map_err(|e| format!("{name} · {e}"))?);
        doc.solid_finish(id, col);
        Ok(())
    };
    let drum = |r, z, zz| shaft([0., 0., z], [0., 0., zz], r);
    let pivot = |x, z, r, y, yy| shaft([x, y, z], [x, yy, z], r);
    add(
        "Нижнее кольцо",
        steel,
        vec![
            drum(160., 28., 51.)?,
            drum(157., 51., 54.)?,
            drum(147., 54., 60.)?,
        ],
    )?;
    let mut b = vec![];
    for i in 0..4 {
        let (s, c) = (30. + 90. * i as f64).to_radians().sin_cos();
        b.push(shaft(
            [136. * c, 136. * s, 0.],
            [136. * c, 136. * s, 28.],
            10.,
        )?);
    }
    add("Опоры основания", [191, 140, 63], b)?;
    add(
        "Поворотная платформа",
        dark,
        vec![
            drum(118., 60., 67.)?,
            drum(112., 67., 131.)?,
            drum(113., 131., 137.)?,
            drum(114., 137., 141.)?,
        ],
    )?;
    add(
        "Верхний фланец",
        steel,
        vec![drum(114., 141., 149.)?, drum(104., 149., 154.)?],
    )?;
    add(
        "Корпус сервопривода",
        dark,
        vec![
            block(18., 144., -50., 48., 154., 234.)?,
            block(12., 150., -54., 53., 234., 246.)?,
            block(27., 135., -53., -50., 162., 221.)?,
        ],
    )?;
    add(
        "Шарнир плеча",
        navy,
        vec![
            pivot(88., 245., 46., 49., -69.)?,
            pivot(88., 245., 42., -69., -75.)?,
        ],
    )?;
    add(
        "Боковой кронштейн",
        navy,
        vec![prism(
            &[
                (-185., 168.),
                (-83., 145.),
                (-31., 167.),
                (-58., 252.),
                (-183., 225.),
            ],
            -65.,
            52.,
        )?],
    )?;
    add(
        "Нижний привод",
        dark,
        vec![
            block(-266., -86., -50., 53., 166., 245.)?,
            block(-272., -80., -57., 59., 245., 262.)?,
            prism(&[(-251., 173.), (-212., 173.), (-228., 214.)], -59., -50.)?,
        ],
    )?;
    add(
        "Плечо манипулятора",
        navy,
        vec![shaft([-167., 0., 253.], [-65., 0., 497.], 34.)?],
    )?;
    add(
        "Соединительная тяга",
        navy,
        vec![
            prism(
                &[(69., 243.), (106., 243.), (111., 541.), (62., 541.)],
                -93.,
                -69.,
            )?,
            prism(
                &[(75., 274.), (99., 274.), (103., 533.), (70., 533.)],
                -96.,
                -93.,
            )?,
            pivot(88., 245., 42., -96., -101.)?,
            pivot(88., 245., 32., -101., -106.)?,
            pivot(88., 245., 12., -106., -113.)?,
        ],
    )?;
    add(
        "Верхний шарнир",
        navy,
        vec![
            pivot(86., 543., 32., 14., -99.)?,
            pivot(86., 543., 23., -99., -103.)?,
            pivot(86., 543., 9., -103., -110.)?,
            block(44., 54., -60., 11., 522., 560.)?,
        ],
    )?;
    add(
        "Корпус запястья",
        navy,
        vec![block(-133., 45., -65., 65., 496., 610.)?],
    )?;
    add(
        "Косынка",
        navy,
        [-44., 23.]
            .into_iter()
            .map(|y| prism(&[(-162., 515.), (-133., 515.), (-133., 594.)], y, y + 14.))
            .collect::<Result<_>>()?,
    )?;
    add(
        "Привод запястья",
        dark,
        vec![
            block(-131., 44., -63., 63., 610., 617.)?,
            block(-115., 27., -46., 48., 617., 670.)?,
            block(-92., 5., -36., 37., 670., 689.)?,
        ],
    )?;
    add(
        "Ступица привода",
        navy,
        vec![
            pivot(-38., 613., 40., -45., -72.)?,
            pivot(-38., 613., 34., -72., -84.)?,
            pivot(-38., 613., 14., -84., -97.)?,
            pivot(-38., 613., 11., -97., -100.)?,
        ],
    )?;
    let mut bolts = vec![];
    for j in 0..10 {
        let (s, c) = (12. + 36. * j as f64).to_radians().sin_cos();
        let (x, y) = (132. * c, 132. * s);
        bolts.push(shaft([x, y, 60.], [x, y, 62.], 8.)?);
        bolts.push(shaft([x, y, 62.], [x, y, 67.], 5.5)?);
    }
    for j in 0..6 {
        let (s, c) = (60. * j as f64).to_radians().sin_cos();
        for (x, z, r, y) in [(88., 245., 24., -106.), (-38., 613., 26., -84.)] {
            bolts.push(pivot(x + c * r, z + s * r, 2.7, y, y - 2.)?);
        }
    }
    add("Крепёж", gun, bolts)?;
    doc.demo_metal(4, |p| p[2] > 234.)?;
    doc.demo_metal(7, |p| p[2] > 245.)?;
    doc.demo_metal(9, |p| p[1] < -106.)?;
    doc.demo_metal(10, |p| p[1] < -103.)?;
    doc.demo_metal(13, |p| p[2] < 617. || p[2] > 670.)?;
    doc.demo_metal(14, |p| p[1] < -84.)?;
    doc.selected = Some(11);
    doc.sync_sequence(&Document::default());
    doc.sync_build(&Document::default());
    doc.views.build.model_folder(1, "Основание", &[1, 2, 3, 4]);
    doc.views
        .build
        .model_folder(2, "Плечо", &[5, 6, 7, 8, 9, 10, 11]);
    doc.views
        .build
        .model_folder(3, "Запястье", &[12, 13, 14, 15, 16]);
    doc.save_orientation(Camera {
        yaw: 0.49,
        tilt: 1.28,
        zoom: 1.14,
        pan: [-0.017, -0.025],
        ground: view::Ground::Ellipse,
        ..Camera::default()
    });
    doc.sync_items();
    doc.check_build()?;
    Ok(doc)
}
#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn load_manipulator(&mut self) -> Result<()> {
        self.draft = None;
        self.picking_plane = false;
        self.navigate(Model);
        self.doc = robot()?;
        self.path = "Манипулятор.sldrcad".into();
        if let Some(base) = std::env::var_os("SKETCH_INPUT_CAPTURE") {
            std::fs::create_dir_all(&base)?;
            // Concurrent menu captures use the same sample file.
            static CAPTURE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = CAPTURE.lock().unwrap_or_else(|e| e.into_inner());
            let path = std::path::Path::new(&base).join(&self.path);
            std::fs::write(&path, self.doc.bytes()?)?;
            self.doc = File::load(path.to_str().unwrap())?;
        }
        self.go_home();
        self.clear_model_selection();
        self.message.clear();
        Ok(())
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn test_manipulator() -> Result<Document> { robot() }
    pub(in crate::editor) fn load_placed_sample(&mut self) -> Result<()> {
        use solidarcad_step::{Body as B, BooleanOp, boolean};
        let (outer, _) = B::from_record(shaft([0.,0.,-5.],[0.,0.,5.],50.)?.try_record()?,true)?;
        let (hole, _) = B::from_record(shaft([0.,0.,-7.],[0.,0.,7.],40.)?.try_record()?,false)?;
        let ring=boolean(outer,hole,BooleanOp::Subtract)?.ok_or("Кольцо не создано")?;
        let ring=Body::from_record(ring.to_record()?.0)?;
        let mut d=Document::default();
        for (id,name,shape,color) in [
            (1,"Кольцо",ring,[172,190,216]),(2,"Пластина",block(-35.,35.,-14.,14.,-5.,5.)?,[48,86,143])
        ]{
            let mut s=part(id,name,vec![shape])?.spec.clone();
            s.component.fixed=id==1;
            d.parts.push(Rc::new(s.make()?));
            d.views.tree.instances.insert(id);
            d.solid_finish(id,color);
        }
        d.selected=Some(1);
        d.sync_sequence(&Document::default());
        d.sync_build(&Document::default());
        d.save_orientation(Camera{yaw:0.36,tilt:0.56,zoom:1.04,..Default::default()});
        d.sync_items();
        d.check_build()?;
        self.draft=None;
        self.picking_plane=false;
        self.navigate(Model);
        self.doc=d;
        self.path="Поворотная пластина.sldrcad".into();
        self.go_home();
        self.clear_model_selection();
        self.message.clear();
        Ok(())
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn load_linear_sample(&mut self) -> Result<()> {
        // Matching dovetail sections in the YZ plane. One solid per component.
        fn section(
            x: f64,
            len: f64,
            outline: &[(f64, f64)],
            holes: &[(f64, f64)],
            radius: f64,
        ) -> Result<Body> {
            use solidarcad_step::{Body as B, BooleanOp, boolean};
            let plane = Plane {
                origin: P::new(x, 0., 0.),
                x: P::new(0., 1., 0.),
                y: P::new(0., 0., 1.),
            };
            let region = Region2 {
                outer: Loop2::polygon(
                    &outline
                        .iter()
                        .map(|&(y, z)| V::new(y, z))
                        .collect::<Vec<_>>(),
                ),
                holes: vec![],
            };
            let base = kernel::extrude(&plane, &[region], 0., len)?
                .pop()
                .ok_or("Пустое сечение")?;
            let (mut b, _) = B::from_record(base.try_record()?, true)?;
            for &(x, y) in holes {
                let cutter = shaft([x, y, -2.], [x, y, 45.], radius)?;
                let (tool, _) = B::from_record(cutter.try_record()?, false)?;
                b = boolean(b, tool, BooleanOp::Subtract)?
                    .ok_or("Не удалось построить отверстие")?;
            }
            Ok(Body::from_record(b.to_record()?.0)?)
        }
        let rail = section(
            -110.,
            220.,
            &[
                (-40., 0.),
                (40., 0.),
                (40., 7.),
                (38., 9.),
                (12., 9.),
                (19., 23.),
                (17., 25.),
                (-17., 25.),
                (-19., 23.),
                (-12., 9.),
                (-38., 9.),
                (-40., 7.),
            ],
            &[(-94., -29.), (-94., 29.), (94., -29.), (94., 29.)],
            4.5,
        )?;
        let slide = section(
            -56.,
            66.,
            &[
                (-35., 9.4),
                (-12.7, 9.4),
                (-19.7, 23.3),
                (-17.5, 25.5),
                (17.5, 25.5),
                (19.7, 23.3),
                (12.7, 9.4),
                (35., 9.4),
                (35., 31.),
                (33., 33.),
                (33., 39.),
                (30., 42.),
                (-30., 42.),
                (-33., 39.),
                (-33., 33.),
                (-35., 31.),
            ],
            &[(-44., -24.), (-44., 24.), (-2., -24.), (-2., 24.)],
            3.5,
        )?;
        let mut d = Document::default();
        for (id, name, shape, color) in [
            (1, "Направляющая", rail, [112, 135, 166]),
            (2, "Каретка", slide, [38, 88, 157]),
        ] {
            let mut s = part(id, name, vec![shape])?.spec.clone();
            s.component.fixed = id == 1;
            d.parts.push(Rc::new(s.make()?));
            d.views.tree.instances.insert(id);
            d.solid_finish(id, color);
        }
        d.demo_metal(0, |p| p[2] > 8.95)?;
        d.demo_metal(1, |p| p[2] > 39. && p[2] < 41.99)?;
        d.selected = Some(1);
        d.sync_sequence(&Document::default());
        d.sync_build(&Document::default());
        d.save_orientation(Camera {
            yaw: 0.51,
            tilt: 0.91,
            zoom: 1.55,
            ..Default::default()
        });
        d.sync_items();
        d.check_build()?;
        self.draft = None;
        self.picking_plane = false;
        self.navigate(Model);
        self.doc = d;
        self.path = "Линейная направляющая.sldrcad".into();
        self.go_home();
        self.clear_model_selection();
        self.message.clear();
        Ok(())
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn load_cylinder_sample(&mut self) -> Result<()> {
        self.load_shaft_sample(false)
    }
    pub(in crate::editor) fn load_shaft_sample(&mut self, screw: bool) -> Result<()> {
        use solidarcad_step::{Body as B, BooleanOp, boolean};
        let axial = |x, end, z, radius| shaft([x, 0., z], [end, 0., z], radius);
        let build = |first: Body, operations: Vec<(BooleanOp, Body)>| -> Result<Body> {
            let (mut b, _) = B::from_record(first.try_record()?, true)?;
            for (op, body) in operations {
                let (tool, _) = B::from_record(body.try_record()?, false)?;
                b = boolean(b, tool, op)?.ok_or("Не построен узел вала")?;
            }
            Ok(Body::from_record(b.to_record()?.0)?)
        };
        use BooleanOp::{Subtract, Union};
        let mut fixed = vec![
            (Union, axial(-33., 33., 0., 24.)?),
            (Union, axial(-37., -29., 0., 27.)?),
            (Union, axial(29., 37., 0., 27.)?),
            (Subtract, axial(-40., 40., 0., 12.4)?),
        ];
        for x in [-18., 18.] {
            for y in [-31., 31.] {
                fixed.push((Subtract, shaft([x, y, -38.], [x, y, -15.], 4.5)?));
            }
        }
        let support = build(block(-28., 28., -40., 40., -35., -19.)?, fixed)?;
        let crank = build(
            axial(-83., 91., 0., 12.)?,
            vec![
                (Union, axial(-72., -55., 0., 19.)?),
                (Union, block(-70., -57., -8., 8., 12., 52.)?),
                (Union, axial(-72., -55., 52., 12.)?),
                (Subtract, axial(-76., -52., 52., 6.)?),
            ],
        )?;
        let mut d = Document::default();
        for (id, name, shape, color) in [
            (1, if screw {"Ходовая гайка"} else {"Втулка с опорой"}, support, [142, 163, 190]),
            (2, if screw {"Винт с рычагом"} else {"Вал с рычагом"}, crank, [40, 86, 158]),
        ] {
            let mut s = part(id, name, vec![shape])?.spec.clone();
            s.component.fixed = id == 1;
            d.parts.push(Rc::new(s.make()?));
            d.views.tree.instances.insert(id);
            d.solid_finish(id, color);
        }
        d.demo_metal(0, |p| p[0].abs() > 32.)?;
        d.demo_metal(1, |p| p[0] > -54.)?;
        d.selected = Some(1);
        d.sync_sequence(&Document::default());
        d.sync_build(&Document::default());
        d.save_orientation(Camera {
            yaw: 0.72,
            tilt: 0.47,
            zoom: if screw { 1.0 } else { 1.26 },
            ..Default::default()
        });
        d.sync_items();
        d.check_build()?;
        self.draft = None;
        self.picking_plane = false;
        self.navigate(Model);
        self.doc = d;
        self.path = if screw { "Винтовая пара.sldrcad" } else { "Вал во втулке.sldrcad" }.into();
        self.go_home();
        self.clear_model_selection();
        self.message.clear();
        Ok(())
    }
}

#[cfg(test)]
impl Editor {
    pub(in crate::editor) fn load_spherical_sample(&mut self) -> Result<()> {
        use BooleanOp::{Subtract, Union};
        use solidarcad_step::{Body as B, BooleanOp, boolean};
        let build = |first: Body, operations: Vec<(BooleanOp, Body)>| -> Result<Body> {
            let (mut b, _) = B::from_record(first.try_record()?, true)?;
            for (op, body) in operations {
                let (tool, _) = B::from_record(body.try_record()?, false)?;
                b = boolean(b, tool, op)?.ok_or("Не удалось построить шаровую опору")?;
            }
            Ok(Body::from_record(b.to_record()?.0)?)
        };
        let axial = |z, top, r| shaft([0., 0., z], [0., 0., top], r);
        let center = P::new(0., 0., 36.);
        let mut cuts = vec![
            (Union, axial(4., 32., 29.)?),
            (Union, axial(25., 34., 32.)?),
            (Subtract, kernel::sphere(center, 22.4)?),
        ];
        for n in 0..6 {
            let a = n as f64 * std::f64::consts::TAU / 6.;
            let (x, y) = (39. * a.cos(), 39. * a.sin());
            cuts.push((Subtract, shaft([x, y, -1.], [x, y, 10.], 3.75)?));
        }
        let socket = build(axial(0., 8., 48.)?, cuts)?;
        let stem = build(
            kernel::sphere(center, 22.)?,
            vec![
                (Union, axial(45., 103., 8.)?),
                (Union, axial(90., 102., 12.)?),
                (Union, block(4., 42., -6., 6., 91., 101.)?),
                (Union, shaft([42., 0., 89.], [42., 0., 103.], 11.)?),
                (Subtract, shaft([42., 0., 87.], [42., 0., 105.], 5.)?),
            ],
        )?;
        self.load_pair_example(
            "Шаровая опора",
            [("Корпус опоры", socket), ("Шаровой палец с рычагом", stem)],
            0.96,
            1.17,
            [|p| p[2] <= 8.01 || p[2] >= 31., |p| p[2] < 55.],
        )
    }

    pub(in crate::editor) fn load_planar_sample(&mut self) -> Result<()> {
        use BooleanOp::{Subtract, Union};
        use solidarcad_step::{Body as B, BooleanOp, boolean};
        let machine = |first: Body, ops: Vec<(BooleanOp, Body)>| -> Result<Body> {
            let (mut b, _) = B::from_record(first.try_record()?, true)?;
            for (op, body) in ops {
                let (tool, _) = B::from_record(body.try_record()?, false)?;
                b = boolean(b, tool, op)?.ok_or("Не удалось построить стол")?;
            }
            Ok(Body::from_record(b.to_record()?.0)?)
        };
        let bore = |x, y, z, h, r| shaft([x, y, z], [x, y, h], r);
        let mut holes = vec![];
        for x in [-78., 78.] {
            for y in [-54., 54.] {
                holes.push((Subtract, bore(x, y, -1., 13., 4.5)?));
                holes.push((Subtract, bore(x, y, 7., 13., 7.5)?));
            }
        }
        let base = machine(block(-90., 90., -66., 66., 0., 12.)?, holes)?;
        let table = machine(
            block(-38., 38., -20., 20., 12., 22.)?,
            vec![
                (Union, bore(0., 0., 20., 26., 18.)?),
                (Union, bore(0., 0., 24., 30., 13.)?),
                (Subtract, bore(26., 0., 10., 23., 7.)?),
                (Subtract, bore(-27., -10., 10., 23., 4.)?),
                (Subtract, bore(-27., 10., 10., 23., 4.)?),
            ],
        )?;
        self.load_pair_example(
            "Поворотный стол",
            [("Опорная плита", base), ("Подвижный стол", table)],
            0.87,
            0.98,
            [|p| p[2] >= 11.99, |p| p[2] >= 25.99],
        )
    }

    fn load_pair_example(
        &mut self,
        title: &str,
        parts: [(&str, Body); 2],
        tilt: f32,
        zoom: f32,
        metal: [fn([f64; 3]) -> bool; 2],
    ) -> Result<()> {
        let mut d = Document::default();
        for (index, (name, shape)) in parts.into_iter().enumerate() {
            let id = (index + 1) as u64;
            let color = [[99, 123, 160], [39, 89, 174]][index];
            let mut s = part(id, name, vec![shape])?.spec.clone();
            s.component.fixed = id == 1;
            d.parts.push(Rc::new(s.make()?));
            d.views.tree.instances.insert(id);
            d.solid_finish(id, color);
        }
        for (i, include) in metal.into_iter().enumerate() {
            d.demo_metal(i, include)?;
        }
        d.selected = Some(1);
        d.sync_sequence(&Document::default());
        d.sync_build(&Document::default());
        d.save_orientation(Camera {
            yaw: 0.51,
            tilt,
            zoom,
            ..Default::default()
        });
        d.sync_items();
        d.check_build()?;
        self.draft = None;
        self.picking_plane = false;
        self.navigate(Model);
        self.doc = d;
        self.path = format!("{title}.sldrcad").into();
        self.go_home();
        self.clear_model_selection();
        self.message.clear();
        Ok(())
    }
}
