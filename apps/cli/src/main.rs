use solidarcad_cad_api::{PlateProbe, Reference};
use solidarcad_contracts::Plate;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let value = args.next();
    let width = value
        .as_ref()
        .and_then(|s| s.to_str())
        .and_then(|s| s.parse::<f64>().ok());
    let (Some(width), None) = (width, args.next()) else {
        eprintln!("solidarcad-cli <width_mm>");
        return ExitCode::from(2);
    };
    match Reference.measure(Plate {
        width,
        ..Plate::SAMPLE
    }) {
        Ok(m) => {
            println!("pitch_mm={:.3} volume_mm3={:.6}", m.pitch_mm, m.volume_mm3);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error:?}");
            ExitCode::FAILURE
        }
    }
}
