//! Desktop appearance is local to the egui context, independent of documents,
//! material colours, export settings and the undo history.
use eframe::egui::*;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub(crate) struct Palette {
    pub dark: bool,
    pub base: Color32,
    pub panel: Color32,
    pub input: Color32,
    pub wash: Color32,
    pub line: Color32,
    pub border: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub active: Color32,
    pub good: Color32,
    pub error: Color32,
    pub warning: Color32,
    pub canvas: Color32,
    pub grid: Color32,
    pub major: Color32,
}

impl Palette {
    pub fn pair(&self, light: Color32, dark: Color32) -> Color32 {
        if self.dark { dark } else { light }
    }

    fn get(dark: bool) -> &'static Self {
        if dark { &DARK } else { &LIGHT }
    }
}

pub(crate) const LIGHT: Palette = Palette {
    dark: false,
    base: rgb(246, 249, 253),
    panel: Color32::WHITE,
    input: Color32::WHITE,
    wash: rgb(246, 249, 253),
    line: rgb(218, 228, 241),
    border: rgb(196, 214, 241),
    ink: rgb(18, 40, 77),
    muted: rgb(85, 107, 141),
    accent: rgb(8, 101, 246),
    active: rgb(231, 241, 255),
    good: rgb(15, 132, 100),
    error: Color32::DARK_RED,
    warning: rgb(157, 72, 16),
    canvas: rgb(248, 251, 255),
    grid: rgb(232, 239, 249),
    major: rgb(219, 229, 242),
};
const DARK: Palette = Palette {
    dark: true,
    base: rgb(16, 20, 28),
    panel: rgb(25, 31, 42),
    input: rgb(18, 24, 34),
    wash: rgb(34, 43, 58),
    line: rgb(45, 55, 71),
    border: rgb(64, 81, 106),
    ink: rgb(222, 232, 247),
    muted: rgb(164, 180, 203),
    accent: rgb(115, 178, 255),
    active: rgb(32, 59, 96),
    good: rgb(78, 220, 170),
    error: rgb(255, 136, 146),
    warning: rgb(255, 187, 112),
    canvas: rgb(16, 22, 32),
    grid: rgb(33, 44, 61),
    major: rgb(48, 65, 87),
};

pub(crate) trait Themed {
    fn colors(&self) -> &'static Palette;
}
impl Themed for Ui {
    fn colors(&self) -> &'static Palette {
        Palette::get(self.visuals().dark_mode)
    }
}
impl Themed for Context {
    fn colors(&self) -> &'static Palette {
        Palette::get(self.theme() == Theme::Dark)
    }
}
impl Themed for Painter {
    fn colors(&self) -> &'static Palette {
        self.ctx().colors()
    }
}

pub(crate) fn preference_dir() -> Option<PathBuf> {
    if cfg!(any(test, feature = "manual-audit")) {
        return None;
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")))?;
    Some(root.join("Kinetra"))
}

fn load(dir: &Path) -> Theme {
    match std::fs::read_to_string(dir.join("theme.txt")) {
        Ok(value) if value.trim() == "dark" => Theme::Dark,
        _ => Theme::Light,
    }
}

fn save(dir: &Path, theme: Theme) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(if theme == Theme::Dark {
        b"dark"
    } else {
        b"light"
    })?;
    tmp.persist(dir.join("theme.txt"))?;
    Ok(())
}

pub(crate) fn install(ctx: &Context) {
    ctx.set_theme(
        preference_dir()
            .as_deref()
            .map(load)
            .unwrap_or(Theme::Light),
    );
    for (theme, palette, visuals) in [
        (Theme::Light, &LIGHT, Visuals::light()),
        (Theme::Dark, &DARK, Visuals::dark()),
    ] {
        ctx.style_mut_of(theme, |s| {
            s.visuals = visuals;
            let v = &mut s.visuals;
            let c = palette;
            v.panel_fill = c.panel;
            v.window_fill = c.panel;
            v.window_corner_radius = CornerRadius::same(8);
            v.faint_bg_color = c.wash;
            v.extreme_bg_color = c.input;
            v.selection.bg_fill = c.pair(rgb(184, 216, 255), rgb(40, 79, 126));
            v.selection.stroke = Stroke::new(1.3, c.accent);
            v.hyperlink_color = c.accent;
            v.window_stroke = Stroke::new(1., c.line);
            if c.dark {
                v.warn_fg_color = c.warning;
                v.error_fg_color = c.error;
                v.text_cursor.stroke.color = c.accent;
            }
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = CornerRadius::same(5);
                w.fg_stroke = Stroke::new(1.25, c.ink);
                w.bg_stroke = Stroke::new(1., c.line);
                w.bg_fill = c.input;
                w.weak_bg_fill = c.wash;
                w.expansion = 0.;
            }
            v.widgets.noninteractive.bg_fill = c.panel;
            v.widgets.hovered.weak_bg_fill = c.active;
            v.widgets.hovered.bg_stroke =
                Stroke::new(1., c.pair(rgb(163, 201, 255), rgb(76, 127, 194)));
            v.widgets.hovered.fg_stroke.color = c.accent;
            v.widgets.active.weak_bg_fill = c.active;
            v.widgets.open.weak_bg_fill = c.active;
            v.widgets.open.fg_stroke.color = c.accent;
            v.widgets.open.bg_stroke.color = c.accent;
            v.widgets.active.bg_stroke.color = c.accent;
        });
    }
}

/// Apply after the last panel, so a click never produces a mixed-colour frame.
pub(crate) fn apply(ctx: &Context, next: Theme) -> io::Result<()> {
    ctx.set_theme(next);
    ctx.request_repaint();
    if let Some(dir) = preference_dir() {
        save(&dir, next)?;
    }
    Ok(())
}

pub(crate) fn switch(ui: &Ui, rect: Rect) -> Option<Theme> {
    let c = ui.colors();
    let (next, label) = if c.dark {
        (Theme::Light, "Включить светлую тему")
    } else {
        (Theme::Dark, "Включить тёмную тему")
    };
    let res = ui
        .interact(rect, Id::new("theme-switch"), Sense::click())
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let p = ui.painter();
    if res.hovered() || res.has_focus() {
        p.rect_filled(rect, 5., c.active);
    }
    let center = rect.center();
    if c.dark {
        let stroke = Stroke::new(1.65, rgb(255, 200, 115));
        p.circle_stroke(center, 4.3, stroke);
        for i in 0..8 {
            let dir = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
            p.line_segment([center + dir * 6.6, center + dir * 9.5], stroke);
        }
    } else {
        let arc = |offset: Vec2, r: f32, start: f32, sweep: f32| {
            (0..=24)
                .map(move |i| center + offset + Vec2::angled(start + i as f32 * sweep / 24.) * r)
        };
        let outline = arc(Vec2::ZERO, 8.3, -1.6, -4.65)
            .chain(arc(vec2(6., -6.), 6.45, 1.21, 2.29))
            .collect();
        p.add(Shape::closed_line(outline, Stroke::new(1.7, c.ink)));
    }
    res.clicked().then_some(next)
}

/// Recolour the navy strokes once per atlas. Keep transparency, the blue
/// brand mark and the orange/green construction markers in the original art.
pub(crate) fn adapt_icons(image: &mut image::RgbaImage, logo: bool) {
    if logo {
        // The small desktop lockup is RGB on white. Recover coverage from red,
        // which is near zero in both inks. Keep the white face inside the mark.
        for x in 0..image.width() {
            let mark = x < image.width() / 4;
            let mut ink = (0..image.height()).filter(|&y| image[(x, y)][0] < 80);
            let top = ink.next().unwrap_or(image.height());
            let bottom = ink.next_back().unwrap_or(top);
            for y in 0..image.height() {
                let pixel = &mut image[(x, y)];
                let alpha = ((250. - pixel[0] as f32) * 255. / 246.) as u8;
                if !mark {
                    pixel.0 = [240, 245, 255, alpha];
                } else if y < top || y > bottom {
                    pixel.0 = [0, 76, 182, alpha];
                }
            }
        }
        return;
    }
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        if a == 0 {
            continue;
        }
        let color = if b >= g && g >= r && g < 121 && b < 176 {
            [190, 208, 235]
        } else if b > 195 && g < 155 && r < 100 {
            [85, 162, 255]
        } else {
            continue;
        };
        pixel.0 = [color[0], color[1], color[2], a];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preference_roundtrip_and_fallback() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        assert_eq!(load(path), Theme::Light);
        save(path, Theme::Dark)?;
        assert_eq!(load(path), Theme::Dark);
        save(path, Theme::Light)?;
        assert_eq!(load(path), Theme::Light);
        std::fs::write(path.join("theme.txt"), "invalid")?;
        assert_eq!(load(path), Theme::Light);
        Ok(())
    }
}
