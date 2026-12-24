//! One checkbox per position, including all bodies in a pattern of a selection.
use super::*;

impl Form {
    fn include_cell(&mut self, cell: [i32; 2], included: bool) {
        if included {
            self.pattern.excluded.remove(&cell);
        } else {
            self.pattern.excluded.insert(cell);
        }
        self.error.clear();
    }

    fn cell_label(&self, [x, y]: [i32; 2]) -> String {
        let number = |i: i32, axis: usize| {
            if self.pattern.both[axis] {
                format!("{i:+}")
            } else {
                (i + 1).to_string()
            }
        };
        if self.count_y > 1 {
            format!("{} × {}", number(x, 0), number(y, 1))
        } else {
            number(x, 0)
        }
    }

    pub(super) fn check_controls(&mut self, ui: &mut Ui) {
        let p = &mut self.pattern;
        if ui
            .checkbox(&mut p.show_checks, "Исключение экземпляров")
            .on_hover_text("Показать или скрыть галочки. Выбор сохраняется.")
            .changed()
            && p.show_checks
        {
            p.preview = true;
            if p.confirmed {
                p.pick = Pick::Ready;
            }
        }
        if !p.show_checks && p.excluded.is_empty() {
            return;
        }
        let cells = self.layout().cells().collect::<Vec<_>>();
        let count = cells
            .iter()
            .filter(|c| self.pattern.excluded.contains(*c))
            .count();
        let outside = self.pattern.excluded.len() - count;
        if !self.pattern.excluded.is_empty() {
            ui.horizontal(|ui| {
                ui.label(format!("Исключено · {count}"));
                if ui
                    .small_button("Включить все")
                    .on_hover_text(
                        "Сбросить все исключения, в том числе за пределами текущего количества",
                    )
                    .clicked()
                {
                    self.pattern.excluded.clear();
                    self.error.clear();
                }
            });
            if outside > 0 {
                ui.small(format!("За пределами массива · {outside}")).on_hover_text("Эти исключения восстановятся, если увеличить количество или вернуть симметрию.");
            }
        }
        if !self.pattern.show_checks {
            return;
        }
        ui.collapsing("Выбор по номерам", |ui| {
            if self.count_y > 1 {
                ui.small("Столбец × ряд");
            }
            if self.pattern.both.contains(&true) {
                ui.small("Знак показывает сторону от оригинала.");
            }
            let width = if self.count_y > 1 { 98. } else { 68. };
            let cols = (ui.available_width() / width).floor().max(1.) as usize;
            ScrollArea::vertical()
                .id_salt("pattern-cells")
                .max_height(110.)
                .show_rows(ui, 27., cells.len().div_ceil(cols), |ui, rows| {
                    for row in rows {
                        ui.horizontal(|ui| {
                            for &cell in cells.iter().skip(row * cols).take(cols) {
                                let mut checked = !self.pattern.excluded.contains(&cell);
                                let name = self.cell_label(cell);
                                let label = ui.add_sized(
                                    [width - 8., 27.],
                                    Checkbox::new(&mut checked, name),
                                );
                                if label.changed() {
                                    self.include_cell(cell, checked);
                                }
                            }
                        });
                    }
                });
        });
    }

    pub(super) fn paint_checks(
        &mut self,
        ui: &Ui,
        res: &Response,
        checks: Vec<([i32; 2], Pos2)>,
    ) -> bool {
        let p = ui.painter_at(res.rect);
        let mut occupied = Vec::<Pos2>::new();
        let mut captured = false;
        for (cell, center) in checks {
            if !res.rect.contains(center) {
                continue;
            }
            let bounds = res.rect.shrink(12.);
            let mut at = bounds.clamp(center);
            // Separate coincident projections, for example in a view along the axis.
            if occupied.iter().any(|q| q.distance(at) < 28.) {
                'find: for radius in 1..=6 {
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            if i32::max(i32::abs(dx), i32::abs(dy)) != radius {
                                continue;
                            }
                            let q = at + vec2(dx as f32, dy as f32) * 28.;
                            if bounds.contains(q) && occupied.iter().all(|v| v.distance(q) >= 28.) {
                                at = q;
                                break 'find;
                            }
                        }
                    }
                }
            }
            occupied.push(at);
            let area = Rect::from_center_size(at, Vec2::splat(22.));
            let hot = !captured && res.hover_pos().is_some_and(|q| area.contains(q));
            let mut on = !self.pattern.excluded.contains(&cell);
            if hot {
                captured = true;
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if res.clicked() {
                    on = !on;
                    self.include_cell(cell, on);
                    ui.ctx().request_repaint();
                }
            }
            if at.distance(center) > 3. {
                p.line_segment([center, at], Stroke::new(1., ui.colors().accent));
            }
            let tile = area.shrink(2.);
            p.rect_filled(
                area,
                6.,
                if hot {
                    Color32::from_rgb(151, 213, 255)
                } else {
                    ui.colors().panel
                },
            );
            p.rect(
                tile,
                4.,
                if on { BLUE } else { ui.colors().panel },
                Stroke::new(1.7, ui.colors().accent),
                StrokeKind::Inside,
            );
            if on {
                p.add(Shape::line(
                    vec![at + vec2(-4.5, 0.), at + vec2(-1., 3.5), at + vec2(5., -4.)],
                    Stroke::new(2.2, WHITE),
                ));
            }
            if hot {
                let action = if on {
                    "Исключить"
                } else {
                    "Вернуть"
                };
                let text = format!("{action} · {}", self.cell_label(cell));
                let tip = Rect::from_center_size(at - vec2(0., 27.), vec2(144., 24.));
                p.rect(tip, 5., ui.colors().panel, Stroke::new(1., ui.colors().accent), StrokeKind::Inside);
                p.text(
                    tip.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(13.),
                    BLUE,
                );
            }
        }
        captured
    }
}
