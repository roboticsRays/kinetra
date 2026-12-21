//! Input for the pilot fixture only. All dimensions are in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub diameter: f64,
    pub inset: f64,
}

impl Plate {
    pub const SAMPLE: Self = Self {
        width: 80.0,
        height: 50.0,
        thickness: 4.0,
        diameter: 6.0,
        inset: 10.0,
    };
}

#[derive(Debug, PartialEq)]
pub struct Measurements {
    pub pitch_mm: f64,
    pub volume_mm3: f64,
}

#[derive(Debug, PartialEq)]
pub enum PlateError {
    OutOfRange,
    HoleContact,
}
