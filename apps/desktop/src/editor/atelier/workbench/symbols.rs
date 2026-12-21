use super::*;
pub(super) const NAVY: Color32 = Color32::from_rgb(25, 57, 104);
pub(super) const OFF: Color32 = Color32::from_rgb(155, 169, 192);
pub(super) const TINT: Color32 = Color32::from_rgb(242, 247, 255);
pub(super) fn box_at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub(super) fn centered(c: Pos2, s: f32) -> Rect {
    Rect::from_center_size(c, Vec2::splat(s))
}
// Sample the nearest physical size and snap to pixel boundaries on fractional DPI.
pub(super) fn atlas_icon(
    ui: &Ui, t: &TextureHandle, levels: &[(f32, usize, f32)], i: usize,
    rect: Rect, tint: Color32,
) {
    let pp = ui.ctx().pixels_per_point();
    let px = (rect.width() * pp).round();
    let &(side, columns, top) = levels.iter()
        .min_by_key(|(size, _, _)| (px - size).abs() as u32)
        .expect("generated icon atlas has at least one size");
    let origin = vec2((i % columns) as f32 * side, top + (i / columns) as f32 * side);
    let uv = Rect::from_min_size(
        (origin / t.size_vec2()).to_pos2(),
        Vec2::splat(side) / t.size_vec2(),
    );
    let min = ((rect.center().to_vec2() * pp - Vec2::splat(px * 0.5)).round() / pp).to_pos2();
    ui.painter().image(t.id(), Rect::from_min_size(min, Vec2::splat(px / pp)), uv, tint);
}
pub(super) fn family(ui: &Ui, name: &'static str) -> FontFamily {
    let key = FontFamily::Name(name.into());
    if ui.fonts(|f| f.families().contains(&key)) {
        key
    } else {
        FontFamily::Proportional
    }
}
pub(super) fn font(ui: &Ui, h: f32, medium: bool) -> FontId {
    FontId::new(
        h,
        family(ui, if medium { "cad-medium" } else { "cad-normal" }),
    )
}
pub(super) fn width(ui: &Ui, t: &str, h: f32, m: bool) -> f32 {
    ui.painter()
        .layout_no_wrap(t.into(), font(ui, h, m), INK)
        .size()
        .x
}
pub(super) fn text(ui: &Ui, at: Pos2, align: Align2, t: &str, h: f32, m: bool, col: Color32) {
    ui.painter().text(at, align, t, font(ui, h, m), col);
}
pub(super) fn left(ui: &Ui, at: Pos2, t: &str, h: f32, m: bool, col: Color32) {
    text(ui, at, Align2::LEFT_CENTER, t, h, m, col)
}
pub(super) fn center(ui: &Ui, at: Pos2, t: &str, h: f32, m: bool, col: Color32) {
    text(ui, at, Align2::CENTER_CENTER, t, h, m, col)
}
pub(super) fn outline(ui: &Ui, r: Rect, rad: f32, fill: Color32, col: Color32) {
    ui.painter()
        .rect(r, rad, fill, Stroke::new(1., col), StrokeKind::Inside);
}
pub(super) fn hit(ui: &Ui, r: Rect, id: impl std::hash::Hash, enabled: bool) -> Response {
    let res = ui.interact(
        r,
        ui.id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled {
        res.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        res
    }
}
pub(super) fn chev(ui: &Ui, at: Pos2, open: bool, col: Color32) {
    let d = if open { -1. } else { 1. };
    ui.painter().add(Shape::line(
        vec![
            at - vec2(4., 2. * d),
            at + vec2(0., 2. * d),
            at + vec2(4., -2. * d),
        ],
        Stroke::new(1.15, col),
    ));
}
pub(super) fn image_button(
    ui: &Ui,
    r: Rect,
    key: &str,
    name: &str,
    on: bool,
    enabled: bool,
) -> Response {
    let res = hit(
        ui,
        r,
        (name, r.left().to_bits(), r.top().to_bits()),
        enabled,
    );
    if on || enabled && res.hovered() {
        ui.painter().rect_filled(r, 5., PALE);
    }
    glyph(
        ui,
        key,
        r.center(),
        (r.height() - 10.).clamp(14., 21.),
        enabled,
    );
    res.on_hover_text(name)
}
pub(super) fn glyph(ui: &Ui, key: &str, c: Pos2, size: f32, enabled: bool) {
    let p = ui.painter();
    let a = if enabled { NAVY } else { OFF };
    let b = if enabled { BLUE } else { OFF };
    let s = size / 24.;
    let pt = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * s;
    let path = |points: &[(f32, f32)], col| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| pt(x, y)).collect(),
            Stroke::new((1.55 * s).max(1.), col),
        ));
    };
    let circle = |x, y, d: f32, col| {
        p.circle(pt(x, y), d * s, WHITE, Stroke::new(s * 1.45, col));
    };
    match key {
        "Play" | "StepBack" | "StepForward" | "SkipBack" | "SkipForward" => {
            let sign = if key.ends_with("Back") { -1. } else { 1. };
            let c = if key.starts_with("Skip") {
                13.5
            } else if key.starts_with("Step") {
                10.5
            } else {
                12.
            };
            let base = 12. + sign * (c - 18.);
            let tip = base + 13. * sign;
            path(&[(base, 4.), (tip, 12.), (base, 20.), (base, 4.)], a);
            if key != "Play" {
                let x = if key.starts_with("Skip") {
                    base - 4. * sign
                } else {
                    tip + 3. * sign
                };
                path(&[(x, 4.), (x, 20.)], a);
            }
        }
        "Pause" => {
            for i in [8., 16.] {
                path(&[(i, 4.), (i, 20.)], a);
            }
        }
        "Horiz" => {
            path(&[(7., 2.), (7., 18.), (23., 18.)], a);
            path(&[(3., 2.), (3., 14.), (15., 14.)], a);
            for i in [3., 7., 11.] {
                path(&[(3., i), (1., i - 2.)], b);
                path(&[(i + 7., 18.), (i + 5., 20.)], b);
            }
        }
        "Comment" => path(
            &[
                (2., 22.),
                (2., 4.),
                (22., 4.),
                (22., 19.),
                (6., 19.),
                (2., 22.),
            ],
            a,
        ),
        "Circular" => {
            circle(12., 12., 1.4, a);
            for j in 0..6 {
                let t = j as f32 * std::f32::consts::TAU / 6.;
                circle(12. + 9. * t.cos(), 12. + 9. * t.sin(), 1.7, b);
            }
        }
        "Seg" | "MidLine" => {
            path(&[(3., 21.), (21., 3.)], a);
            circle(3., 21., 1.65, b);
            circle(21., 3., 1.65, b);
            if key == "MidLine" {
                path(&[(8., 8.), (16., 16.)], b);
                circle(12., 12., 1.7, b);
            }
        }
        "Ellipse" => {
            let v = (0..=36)
                .map(|i| {
                    let t = i as f32 * std::f32::consts::TAU / 36.;
                    (
                        12. + 9. * t.cos() + 3. * t.sin(),
                        12. - 5. * t.cos() + 5. * t.sin(),
                    )
                })
                .collect::<Vec<_>>();
            path(&v, a);
            circle(19., 7., 1.4, b);
        }
        "Conic" => {
            path(
                &[
                    (2., 20.),
                    (6., 10.),
                    (10., 4.),
                    (14., 4.),
                    (18., 10.),
                    (22., 20.),
                ],
                a,
            );
            for (x, y) in [(2., 20.), (12., 4.), (22., 20.)] {
                circle(x, y, 1.3, b);
            }
        }
        "Lock" => {
            path(
                &[
                    (7., 11.),
                    (7., 6.),
                    (9., 3.),
                    (15., 3.),
                    (17., 6.),
                    (17., 11.),
                ],
                a,
            );
            path(
                &[(4., 11.), (20., 11.), (20., 22.), (4., 22.), (4., 11.)],
                b,
            );
            path(&[(12., 15.), (12., 18.)], a);
        }
        "Mid" => {
            path(&[(2., 19.), (12., 3.), (22., 19.), (2., 19.)], b);
            circle(12., 19., 2., a);
        }
        "Concentric" => {
            circle(12., 12., 10., a);
            circle(12., 12., 5., b);
            circle(12., 12., 0.9, a);
        }
        "RightAngle" => {
            path(&[(4., 2.), (4., 20.), (22., 20.)], a);
            path(&[(4., 14.), (10., 14.), (10., 20.)], b);
        }
        "Collinear" => {
            path(&[(2., 22.), (22., 2.)], a);
            path(&[(4., 3.), (10., 9.), (5., 9.)], b);
            path(&[(21., 20.), (15., 14.), (20., 14.)], b);
        }
        "Symmetry" => {
            path(&[(8., 5.), (3., 5.), (3., 19.), (8., 19.)], a);
            path(&[(16., 5.), (21., 5.), (21., 19.), (16., 19.)], b);
            for y in [2., 8., 14., 20.] {
                path(&[(12., y), (12., y + 3.)], MUTED);
            }
        }
        "Rule" => {
            path(
                &[(1., 13.), (23., 13.), (23., 21.), (1., 21.), (1., 13.)],
                a,
            );
            for x in [5., 9., 13., 17.] {
                path(&[(x, 13.), (x, 16.)], a);
            }
            path(&[(4., 4.), (1., 7.), (4., 10.)], b);
            path(&[(1., 7.), (23., 7.)], b);
            path(&[(20., 4.), (23., 7.), (20., 10.)], b);
        }
        "Extend" | "Break" => {
            path(&[(20., 3.), (20., 21.)], a);
            path(&[(2., 12.), (20., 12.)], b);
            circle(3., 12., 1.6, a);
            if key == "Break" {
                circle(14., 12., 1.6, b);
            } else {
                path(&[(14., 6.), (20., 12.), (14., 18.)], b);
            }
        }
        "Blend" => {
            path(
                &[
                    (2., 18.),
                    (3., 6.),
                    (6., 5.),
                    (17., 17.),
                    (21., 17.),
                    (22., 4.),
                ],
                b,
            );
            circle(2., 17., 1.6, a);
            circle(22., 7., 1.6, a);
        }
        "Picture" => {
            path(&[(2., 2.), (22., 2.), (22., 22.), (2., 22.), (2., 2.)], a);
            circle(8., 8., 2., a);
            path(&[(2., 21.), (14., 10.), (22., 18.)], a);
        }
        "Facet" => {
            path(
                &[
                    (2., 9.),
                    (11., 1.),
                    (22., 6.),
                    (18., 20.),
                    (6., 23.),
                    (2., 9.),
                    (22., 6.),
                    (6., 23.),
                    (11., 1.),
                    (18., 20.),
                    (2., 9.),
                ],
                a,
            );
        }
        "Auto" => {
            path(
                &[
                    (15., 1.),
                    (6., 13.),
                    (12., 13.),
                    (9., 23.),
                    (20., 9.),
                    (13., 9.),
                    (15., 1.),
                ],
                a,
            );
            path(&[(9., 4.), (2., 4.), (2., 20.), (7., 20.)], b);
        }
        "Comb" => {
            path(&[(1., 20.), (7., 10.), (13., 8.), (21., 14.)], a);
            for x in [3., 7., 11., 15., 19.] {
                path(&[(x, 12.), (x, 4.)], b);
            }
        }
        _ => {
            if enabled {
                icon(ui, key, centered(c, size))
            } else {
                icon_tint(ui, key, centered(c, size), WHITE.gamma_multiply(0.35));
            }
        }
    }
}

pub(super) fn check(ui: &Ui, at: Pos2, col: Color32) {
    ui.painter().add(Shape::line(
        vec![at + vec2(-6., 0.), at + vec2(-2., 4.), at + vec2(7., -5.)],
        Stroke::new(1.5, col),
    ));
}
