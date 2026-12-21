#![forbid(unsafe_code)]
use solidarcad_contracts::Plate;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let (Some(width), Some(path), None) = (args.next(), args.next(), args.next()) else {
        return Err("solidarcad-step WIDTH_MM OUTPUT.step".into());
    };
    let p = Plate {
        width: width.to_string_lossy().parse()?,
        ..Plate::SAMPLE
    };
    let (body, volume) = solidarcad_step::build(p)?;
    let step = solidarcad_step::step(&body)?;
    let mut file = std::fs::File::create_new(path)?;
    std::io::Write::write_all(&mut file, step.as_bytes())?;
    file.sync_all()?;
    println!("width_mm={} kernel_volume_mm3={volume:.9}", p.width);
    Ok(())
}
