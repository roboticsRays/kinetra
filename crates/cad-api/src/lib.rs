//! Small comparison surface for candidate geometry engines.
use solidarcad_contracts::{Measurements, Plate, PlateError};

pub trait PlateProbe {
    fn measure(&self, plate: Plate) -> Result<Measurements, PlateError>;
}

/// Analytic baseline. Does not construct a boundary representation.
pub struct Reference;

impl PlateProbe for Reference {
    fn measure(&self, p: Plate) -> Result<Measurements, PlateError> {
        let dims = [p.width, p.height, p.thickness, p.diameter, p.inset];
        if !dims.iter().all(|v| (0.1..=2000.0).contains(v)) {
            return Err(PlateError::OutOfRange);
        }
        let pitch_mm = p.width - 2.0 * p.inset;
        if pitch_mm.min(p.height).min(2.0 * p.inset) <= p.diameter {
            return Err(PlateError::HoleContact);
        }
        let holes = std::f64::consts::PI * p.diameter.powi(2) / 2.0;
        Ok(Measurements {
            pitch_mm,
            volume_mm3: (p.width * p.height - holes) * p.thickness,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_changes_both_measurements() {
        for (width, pitch, volume) in [(80.0, 60.0, 15773.805329), (100.0, 80.0, 19773.805329)] {
            let m = Reference
                .measure(Plate {
                    width,
                    ..Plate::SAMPLE
                })
                .unwrap();
            assert!((m.pitch_mm - pitch).abs() < 0.001);
            assert!((m.volume_mm3 - volume).abs() < 0.001);
        }
    }

    #[test]
    fn rejects_overlap_and_tangency() {
        for width in [24.0, 26.0] {
            assert_eq!(
                Reference.measure(Plate {
                    width,
                    ..Plate::SAMPLE
                }),
                Err(PlateError::HoleContact)
            );
        }
    }

    #[test]
    fn rejects_nonfinite_lengths() {
        for width in [f64::NAN, f64::INFINITY] {
            assert_eq!(
                Reference.measure(Plate {
                    width,
                    ..Plate::SAMPLE
                }),
                Err(PlateError::OutOfRange)
            );
        }
    }
}
