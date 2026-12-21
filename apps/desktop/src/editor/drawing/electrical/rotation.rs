use super::*;

// Screen and paper Y point down. Quarter turns use exact permutations, so
// terminals, hit boxes and the exported strokes share the same coordinates.
fn turn(mut p: Pt, center: Pt, steps: u8) -> Pt {
    for _ in 0..steps {
        p = [
            center[0] - (p[1] - center[1]),
            center[1] + (p[0] - center[0]),
        ];
    }
    p
}

impl Drawing<'_> {
    pub(super) fn place(&mut self, d: &Device, o: &Origin, pitch: f64) {
        let first_path = self.sheet.paths.len();
        let first_text = self.sheet.texts.len();
        let first_target = self.targets.len();
        let first_pin = self.terminals.len();
        d.draw(self, o.x, o.top, pitch, o.sign);
        let targets = &mut self.targets[first_target..];
        let (body, labels) = targets.split_first_mut().unwrap();
        let steps = self.layout.turns.get(&body.key).copied().unwrap_or(0) % 4;
        if steps == 0 {
            return;
        }
        let offset = self
            .layout
            .offsets
            .get(&body.key)
            .copied()
            .unwrap_or_default();
        let center = [
            o.x + offset[0] + o.sign * if d.symbol() { 13. } else { 26. },
            body.bounds.center()[1],
        ];
        let a = turn(body.bounds.lo, center, steps);
        let b = turn(body.bounds.hi, center, steps);
        body.bounds = Bounds {
            lo: [a[0].min(b[0]), a[1].min(b[1])],
            hi: [a[0].max(b[0]), a[1].max(b[1])],
        };
        for (_, path) in &mut self.sheet.paths[first_path..] {
            for p in path {
                *p = turn(*p, center, steps);
            }
        }
        let pins = &mut self.terminals[first_pin..];
        for pin in pins.iter_mut() {
            pin.rotate(center, steps);
        }
        let (captions, internal) = self.sheet.texts[first_text..].split_at_mut(labels.len());
        // Text inside a terminal table follows the rows. External text
        // stays horizontal and retains the user's paper-space offset.
        for (p, _, text, vertical) in internal {
            *p = turn(*p, center, steps);
            // The motor emblem is a single upright letter, outside the table.
            if !d.symbol() && steps % 2 == 1 && text != "M" {
                *vertical = !*vertical;
            }
        }
        let above = pins.first().is_none_or(|p| p.lead != DOWN);
        for (i, (target, (p, _, _, _))) in labels.iter_mut().zip(captions).enumerate() {
            let shift = self
                .layout
                .offsets
                .get(&target.key)
                .copied()
                .unwrap_or_default();
            let at = if d.symbol() {
                let anchor = turn([center[0] + 19. * o.sign, center[1]], center, steps);
                [anchor[0], anchor[1] + if i == 0 { -3.5 } else { 3.5 }]
            } else {
                [
                    center[0] + if i == 0 { -21. } else { 6. },
                    if above {
                        body.bounds.lo[1] - 4.5
                    } else {
                        body.bounds.hi[1] + 4.5
                    },
                ]
            };
            for k in 0..2 {
                let v = at[k] + shift[k];
                target.bounds.lo[k] += v - p[k];
                target.bounds.hi[k] += v - p[k];
                p[k] = v;
            }
        }
    }
}

impl Terminal {
    fn rotate(&mut self, center: Pt, steps: u8) {
        self.at = turn(self.at, center, steps).map(super::routing::precise);
        for _ in 0..steps {
            self.lead = match self.lead {
                LEFT => UP,
                UP => RIGHT,
                RIGHT => DOWN,
                _ => LEFT,
            };
        }
    }
}
