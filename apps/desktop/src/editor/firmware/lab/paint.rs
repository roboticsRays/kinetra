use super::canvas::{View, at, part_origin};
mod devices;
mod motor;
mod parts;
mod stepper;
use super::*;

const EDGE: Color32 = Color32::from_rgb(170, 186, 202);
const DARK: Color32 = Color32::from_rgb(27, 42, 59);
const GOLD: Color32 = Color32::from_rgb(238, 192, 103);
const SILVER: Color32 = Color32::from_rgb(197, 212, 226);

macro_rules! sprite {
    ($p:expr,$name:literal,$rect:expr,$alpha:expr) => {{
        let tex = asset(
            $p.ctx(),
            concat!("uno-r3/", $name),
            include_bytes!(concat!(
                "../../../../../../assets/ui/uno-r3/",
                $name,
                ".png"
            )),
        );
        $p.image(
            tex.id(),
            $rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::from_white_alpha($alpha),
        );
    }};
}
fn draw_uno(p: &Painter, r: Rect, alpha: u8) {
    let scale = r.width() * p.ctx().pixels_per_point() / uno::SIZE[0];
    if scale < 0.44 {
        sprite!(p, "thumb", r, alpha);
    } else if scale < 1.17 {
        sprite!(p, "uno1", r, alpha);
    } else if scale < 2.35 {
        sprite!(p, "uno2", r, alpha);
    } else {
        sprite!(p, "uno4", r, alpha);
    }
}
pub(super) fn thumbnail(p: &Painter, r: Rect, kind: Item) {
    let fit = |w: f32, h: f32| {
        Rect::from_center_size(r.center(), vec2(w, h) * (r.width() / w).min(r.height() / h))
    };
    match kind {
        Item::Board(Controller::Uno) => draw_uno(p, fit(438., 314.), 255),
        Item::Board(Controller::Nano) => {
            let r = fit(nano::SIZE[0], nano::SIZE[1]);
            Draw {
                p,
                corner: r.min,
                s: r.width() / nano::SIZE[0],
            }
            .nano(false, 0);
        }
        Item::Device(Component::Led) => sprite!(p, "led", fit(64., 110.), 255),
        Item::Device(Component::Resistor) => sprite!(p, "res-thumb", fit(156., 104.), 255),
        Item::Device(k) if k != Component::Breadboard => {
            let mut part = Part::new(k, [0.; 2]);
            if k == Component::Ws2812b {
                part.value = 4;
            }
            let [w, h] = part.size();
            let r = fit(w, h);
            let d = Draw {
                p,
                corner: r.min,
                s: r.width() / w,
            };
            d.device(&part, None, true);
        }
        _ => {
            let r = fit(374., 270.);
            p.rect(r, 2., WASH, Stroke::new(1., EDGE), StrokeKind::Inside);
            let d = r.width() / 19.;
            for i in 0..17 {
                for j in 0..10 {
                    let pos = r.min
                        + vec2(
                            d * (i as f32 + 1.5),
                            r.height() / 14. * (j as f32 + 2. + if j > 4 { 1. } else { 0. }),
                        );
                    p.rect_filled(
                        Rect::from_center_size(pos, Vec2::splat(d * 0.49)),
                        0.,
                        MUTED,
                    );
                }
            }
            p.hline(r.x_range(), r.center().y, Stroke::new(1., SILVER));
            for (top, col) in [(r.top() + 1.8, COLORS[0]), (r.bottom() - 1.8, COLORS[3])] {
                p.hline(r.shrink(2.).x_range(), top, Stroke::new(0.7, col));
            }
        }
    }
}
pub(super) fn ghost(p: &Painter, v: View, pos: Point, kind: Item) {
    let d = Draw {
        p,
        corner: v.screen(pos),
        s: v.scale,
    };
    let size = match kind {
        Item::Board(c) => c.size(),
        Item::Device(Component::Resistor) => [28., 130.],
        Item::Device(k) => k.size(),
    };
    let r = Rect::from_min_size(d.corner, Vec2::from(size) * d.s);
    match kind {
        Item::Board(Controller::Uno) => draw_uno(p, r, 195),
        Item::Board(Controller::Nano) => d.nano(false, 0),
        Item::Device(Component::Breadboard) => d.breadboard(None),
        Item::Device(k) => {
            let part = Part::new(k, pos);
            d.device(&part, None, false);
            for k in 0..part.kind.ports() {
                let [x, y] = part.pad(k);
                p.circle(d.xy(x, y), 5. * d.s, GREEN, Stroke::new(1.3, WHITE));
            }
        }
    }
    p.rect_stroke(
        r.expand(4.),
        6.,
        Stroke::new(1.5, BLUE),
        StrokeKind::Outside,
    );
}

struct Draw<'a> {
    p: &'a Painter,
    corner: Pos2,
    s: f32,
}
impl Draw<'_> {
    fn xy(&self, x: f32, y: f32) -> Pos2 {
        self.corner + vec2(x, y) * self.s
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32) {
        self.p.rect_filled(
            Rect::from_min_size(self.xy(x, y), vec2(w, h) * self.s),
            r * self.s,
            c,
        );
    }
    fn line(&self, x: f32, y: f32, u: f32, v: f32, w: f32, c: Color32) {
        self.p
            .line_segment([self.xy(x, y), self.xy(u, v)], Stroke::new(w * self.s, c));
    }
    fn dot(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.p.circle_filled(self.xy(x, y), r * self.s, c);
    }
    fn label(&self, x: f32, y: f32, size: f32, c: Color32, t: &str) {
        if self.s < 0.4 {
            return;
        }
        self.p.text(
            self.xy(x, y),
            Align2::CENTER_CENTER,
            t,
            FontId::proportional((size * self.s).max(7.)),
            c,
        );
    }
    fn uno(&self, on: bool, level: u8) {
        let size = Vec2::from(uno::SIZE) * self.s;
        let r = Rect::from_min_size(self.corner, size);
        let mut shadow = r.translate(vec2(0., 5. * self.s));
        shadow.min.x += 34. * self.s;
        shadow.max.x -= 16. * self.s;
        self.p
            .rect_filled(shadow, 5., Color32::from_black_alpha(24));
        draw_uno(self.p, r, 255);
        if on {
            self.dot(391., 91., 5., Color32::from_rgb(150, 249, 97));
            self.dot(
                391.,
                91.,
                8.,
                Color32::from_rgba_unmultiplied(150, 255, 90, 55),
            );
        }
        if level > 0 {
            self.rect(175., 73., 11., 6., 1., Color32::YELLOW);
            self.dot(
                180.,
                76.,
                9.,
                Color32::from_rgba_unmultiplied(255, 230, 60, 55),
            );
        }
    }
    fn breadboard(&self, group: Option<usize>) {
        self.rect(0., 4., 374., 335., 9., EDGE);
        self.rect(0., 0., 374., 334., 9., Color32::from_rgb(216, 225, 236));
        self.rect(1., 1., 372., 330., 8., Color32::from_rgb(252, 253, 255));
        self.rect(2., 161., 370., 12., 2., Color32::from_rgb(223, 230, 240));
        self.rect(2., 161., 370., 2., 0., SILVER);
        for y in [23., 292.] {
            for (row, c, m) in [(y, COLORS[0], "+"), (y + 19., COLORS[3], "−")] {
                let track = if row == y { row - 10. } else { row + 10. };
                self.line(24., track, 350., track, 1.7, c);
                for x in [13., 361.] {
                    self.label(x, row, 15., c, m);
                }
            }
        }
        for col in 0..bb::COLS {
            for y in [59., 275.] {
                self.label(bb::socket(col)[0], y, 10., MUTED, &(col + 1).to_string())
            }
        }
        for row in 0..10 {
            let y = bb::socket(row * bb::COLS)[1];
            for x in [13., 361.] {
                self.label(x, y, 12., MUTED, &((b'a' + row) as char).to_string());
            }
        }
        for h in 0..bb::HOLES {
            let [x, y] = bb::socket(h);
            if group == Some(bb::strip(h)) {
                self.dot(x, y, 9., Color32::from_rgb(131, 225, 191));
            }
            self.rect(x - 5., y - 5., 10., 10., 2., SILVER);
            self.rect(x - 2.8, y - 2.8, 5.6, 5.6, 1., DARK);
        }
    }
    fn led(&self, level: u8) {
        let lower = self.xy(23.5, 64.);
        let r = Rect::from_min_max(self.xy(0., 0.), self.xy(47., 67.));
        for x in [14., 33.] {
            self.line(x, 36., x, 64., 2., MUTED);
        }
        sprite!(self.p, "led", r, 255);
        for (x, t) in [(4., "+"), (43., "−")] {
            self.dot(x, 54., 6., WHITE);
            self.label(x, 54., 12., if x < 10. { COLORS[0] } else { INK }, t);
        }
        if level > 0 {
            let v = level as f32 / 255.;
            let center = lower - vec2(0., 43. * self.s);
            for i in 0..18 {
                self.p.circle_filled(
                    center,
                    (18. + i as f32 * 2.7) * self.s,
                    Color32::from_rgba_unmultiplied(255, 51, 10, (14. * v) as u8),
                );
            }
            for i in 0..16 {
                self.dot(
                    23.5,
                    21.,
                    18. - i as f32 * 0.9,
                    Color32::from_rgba_unmultiplied(255, 232, 133, (42. * v) as u8),
                );
            }
            self.dot(23.5, 21., 7. * v, Color32::from_rgb(255, 253, 222));
        }
    }
    fn resistor(&self, vertical: bool) {
        if vertical {
            sprite!(
                self.p,
                "resistor",
                Rect::from_min_max(self.corner, self.xy(28., 130.)),
                255
            );
        } else {
            sprite!(
                self.p,
                "axial",
                Rect::from_min_max(self.corner, self.xy(92., 28.)),
                255
            );
        }
    }
}
impl Lab {
    pub(super) fn paint(&self, p: &Painter, v: View, hover: Option<Pin>, pointer: Option<Point>) {
        let screen = |pt| v.screen(pt);
        let pin = |k| screen(at(&self.scene, k));
        let s = v.scale;
        let mode = self.sim.as_ref();
        if self.grid {
            let dot = p.colors().border;
            // Screen-sized loops keep the grid cost independent of pan and zoom.
            let rect = p.clip_rect();
            let step = 20. * s;
            let step = step * (13. / step).log2().ceil().max(0.).exp2();
            let phase = screen([10., 10.]) - rect.min;
            let first = rect.min + vec2(phase.x.rem_euclid(step), phase.y.rem_euclid(step));
            for col in 0..(rect.width() / step).ceil() as usize {
                for row in 0..(rect.height() / step).ceil() as usize {
                    p.circle_filled(
                        first + vec2(col as f32, row as f32) * step,
                        1.,
                        dot,
                    );
                }
            }
        }
        let draw = |i| Draw {
            p,
            corner: screen(part_origin(&self.scene, i)),
            s,
        };
        if self.scene.has_board {
            let level = mode.map_or(0, |m| m.board.pwm[13]);
            match self.scene.controller {
                Controller::Uno => draw(0).uno(mode.is_some(), level),
                Controller::Nano => draw(0).nano(mode.is_some(), level),
            }
        }
        for (i, c) in self.scene.parts.iter().enumerate() {
            if c.kind == Component::CncShield {
                draw(i + 1).shield(
                    c,
                    self.scene.shield_on_uno(c),
                    mode.is_some_and(|m| !m.signals.unpowered[i]),
                );
            }
            if c.kind == Component::Breadboard {
                let group = hover
                    .or_else(|| self.tools.pending.as_ref().map(|t| t.0))
                    .filter(|h| h.0 == i + 1)
                    .map(|h| bb::strip(h.1));
                draw(i + 1).breadboard(group)
            }
        }
        for (i, w) in self.scene.wires.iter().enumerate() {
            self.draw_wire(p, v, i, w);
        }
        for id in usize::from(!self.scene.has_board)..=self.scene.parts.len() {
            if id > 0 && self.scene.parts[id - 1].kind != Component::Breadboard {
                continue;
            }
            let bounds = super::canvas::bounds(&self.scene, id);
            let (code, title) = self.designation(id);
            let center = screen(bounds.center_bottom().into()) + vec2(0., (19. * s).max(14.));
            if center.y < p.clip_rect().bottom() - 7. && s > 0.48 {
                let font = FontId::proportional((13. * s).clamp(10., 17.));
                let code = p.layout_no_wrap(code, font.clone(), p.colors().accent);
                let name = p.layout_no_wrap(title, font, p.colors().muted);
                let gap = (8. * s).clamp(5., 10.);
                let size = vec2(code.size().x + gap + name.size().x, name.size().y);
                // Slide the caption sideways to avoid wires leaving the lower headers.
                let room = (bounds.width() * s - size.x).max(0.) * 0.5;
                let slots = [0., -0.25, 0.25, -0.5, 0.5, -0.75, 0.75, -1., 1.];
                let Some(label) = slots
                    .into_iter()
                    .map(|t| Rect::from_center_size(center + vec2(room * t, 0.), size))
                    .find(|r| {
                        let free = r.expand(5. * s + 3.);
                        !self.scene.wires.iter().any(|w| {
                            wire::nodes(&self.scene, w).windows(2).any(|line| {
                                free.intersects(Rect::from_two_pos(
                                    screen(line[0].into()),
                                    screen(line[1].into()),
                                ))
                            })
                        })
                    })
                else {
                    continue;
                };
                p.galley(label.min, code, p.colors().accent);
                p.galley(label.right_top() - vec2(name.size().x, 0.), name, p.colors().muted);
            }
        }
        for (i, c) in self.scene.parts.iter().enumerate() {
            let d = draw(i + 1);
            if matches!(c.kind, Component::Breadboard | Component::CncShield) {
                continue;
            }
            d.device(c, mode.map(|m| (m, i)), false);
            for k in 0..c.kind.ports() {
                let a = pin(Pin(i + 1, k));
                p.circle_filled(a, 4.8 * s, DARK);
                p.circle_filled(a, 3.0 * s, GOLD);
            }
        }
        if let Some(Selection::Part(i)) = self.tools.selected {
            let r = super::canvas::bounds(&self.scene, i);
            let border = Rect::from_min_size(screen(r.min.into()), r.size() * s);
            p.rect_stroke(
                border.expand(5.),
                8.,
                Stroke::new(1.7, p.colors().accent),
                StrokeKind::Outside,
            );
        }
        if let Some((from, path)) = &self.tools.pending {
            let pos = pin(*from);
            p.circle_stroke(pos, 9. * s, Stroke::new(2., p.colors().accent));
            let mut line = vec![Pos2::from(at(&self.scene, *from))];
            line.extend(path.iter().copied().map(Pos2::from));
            if let Some(q) = hover.map(|k| at(&self.scene, k)).or(pointer) {
                line.push(q.into())
            }
            wire::stroke(p, v, &line, COLORS[self.tools.color], false);
        }
        if let Some(h) = hover {
            p.circle_stroke(pin(h), 8. * s + 1., Stroke::new(2., p.colors().accent));
        }
    }
}
