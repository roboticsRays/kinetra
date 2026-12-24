use super::*;
use std::fs;

fn rows() -> Vec<Variable> {
    let mut a = Variable::length(7, "Width", "18 mm");
    a.comment = "Ширина < 30 & 40".into();
    a.favorite = true;
    vec![
        a,
        Variable::length(8, "Gap", "4.5"),
        Variable::length(11, "Total", "Width + Gap"),
    ]
}

// Integration test for the native Excel writer (shared strings and formula
// serialization). Only a newly generated disposable workbook is passed in.
#[cfg(windows)]
#[test]
#[ignore = "Requires desktop Excel"]
fn xlsx_desktop_excel_roundtrip() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let model = temp.path().join("Plate.sldrcad");
    let doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-parameters.sldrcad"
    ))?;
    let mut vars = doc.variables.clone();
    vars.push(Variable::length(3, "Total", "W + H"));
    doc.reparameterize(vars)?.create_model(&model)?;
    let output=std::process::Command::new("powershell.exe")
        .env("KINETRA_TEST_BOOK",model.with_extension("parameters.xlsx"))
        .args(["-NoProfile", "-NonInteractive", "-Command",r#"
            $ErrorActionPreference = 'Stop'
            $app = New-Object -ComObject Excel.Application
            try {
                $app.Visible = $false
                $app.DisplayAlerts = $false
                $app.EnableEvents = $false
                $app.AutomationSecurity = 3
                $book = $app.Workbooks.Open($env:KINETRA_TEST_BOOK, 0, $false)
                $sheet = $book.Worksheets.Item(1)
                $app.CalculateFullRebuild()
                if ($sheet.Range('B6').Formula -ne '=B4+B5' -or $sheet.Range('B6').Value2 -ne 120) { throw 'Wrong initial sum' }
                $sheet.Range('B4').Value2 = [double]100
                $app.CalculateFullRebuild()
                if ($sheet.Range('B6').Value2 -ne 150) { throw 'Formula did not update' }
                $sheet.Range('B5').Formula = '=$B$4/2+5'
                $app.CalculateFullRebuild()
                if ($sheet.Range('B6').Value2 -ne 155) { throw 'Wrong result after editing the formula' }
                $book.Save()
            } finally {
                if ($book) { $book.Close($false) }
                $app.Quit()
                [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($app)
            }
        "#]).output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let changed = File::load(model.to_str().unwrap())?;
    assert_eq!(number(&changed.variables, "Total"), 155.);
    assert!((changed.parts[0].volume - 55000.).abs() < 1e-4);
    Ok(())
}

fn number(vars: &[Variable], name: &str) -> f64 {
    let mut doc = Design::new("Проверка");
    install(vars, &mut doc).unwrap();
    doc.eval(name, Kind::Length).unwrap()
}
#[test]
fn xlsx_three_hole_example() -> Result<()> {
    let doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/parameter-formulas.sldrcad"
    ))?;
    let pi = std::f64::consts::PI;
    let area = 110. * 55. - pi * (36. + 64. + 196.);
    assert!(
        (doc.parts[0].volume - area * 11.).abs() < 1e-4,
        "{}",
        doc.parts[0].volume
    );
    let mut vars = doc.variables.clone();
    vars[5].expression = "14".into();
    let changed = doc.reparameterize(vars)?;
    let area = 110. * 55. - pi * (49. + 64. + 225.);
    assert!((changed.parts[0].volume - area * 11.).abs() < 1e-4);
    if let Some(folder) = std::env::var_os("KINETRA_PARAMETER_EXAMPLE") {
        let path = std::path::Path::new(&folder).join("Пластина.sldrcad");
        doc.create_model(&path)?;
        assert_eq!(File::load(path.to_str().unwrap())?.variables.len(), 7);
    }
    Ok(())
}

#[test]
fn xlsx_native_formulas_and_actual_excel_cells() -> Result<()> {
    let vars = rows();
    let data = sheet(&vars)?;
    assert!(data.contains("<f>B4+B5</f><v>22.5</v>"), "{data}");
    assert!(read(&write(&vars)?, &vars)? == vars);
    let s=data.replace(&text("A4","Width",3),r#"<c r="A4" t="s"><v>0</v></c>"#)
        .replace("<v>18</v>","<v>20</v>")
        .replace("<f>B4+B5</f>","<f>SUM($B$4:B5)*2</f>")
        .replace("<v>22.5</v>","<v>999</v>")
        .replace("</sheetData>",r#"<row r="7"><c r="A7" t="inlineStr"><is><t>Half</t></is></c><c r="B7"><f>B6/2</f></c><c r="C7" t="inlineStr"><is><t>mm</t></is></c></row></sheetData>"#);
    let bytes = pack(&s, Some(r#"<sst><si><t>Span</t></si></sst>"#))?;
    let result = read(&bytes, &vars)?;
    assert_eq!(result[0].name, "Span");
    assert_eq!(result[0].id, 7);
    assert_eq!(result[3].id, 12);
    assert_eq!(result[2].expression, "(Span+Gap)*2");
    assert_eq!(number(&result, "Half"), 24.5);
    assert_eq!(number(&read(&write(&result)?, &[])?, "Total"), 49.);
    Ok(())
}

#[test]
fn xlsx_rejects_bad_cells_and_does_not_evaluate_external_formulas() -> Result<()> {
    let vars = rows();
    let data = sheet(&vars)?;
    for bad in [
        "B6+1",
        "B4/0",
        "B2",
        "C4",
        "A1!B4",
        "B99",
        "[Other]Sheet1!B4",
        "HYPERLINK(1)",
        "B4:B9999",
        "SUM(B4:B5000)",
        "B4+#REF!",
        "",
    ] {
        let input = pack(&data.replace("B4+B5", bad), None)?;
        assert!(read(&input, &vars).is_err(), "accepted {bad}");
    }
    for (before, after) in [
        ("<v>18</v>", ""),
        (">Gap<", ">Width<"),
        ("<v>11</v>", "<v>7</v>"),
    ] {
        assert!(read(&pack(&data.replace(before, after), None)?, &vars).is_err());
    }
    assert!(read(b"not an xlsx", &vars).is_err());
    Ok(())
}

#[test]
fn xlsx_cad_specific_expressions_remain_live() -> Result<()> {
    let mut vars = rows();
    vars[2].expression = "Width + 2 cm".into();
    vars.push(Variable::length(12, "Span", "Total / 2"));
    assert!(!sheet(&vars)?.contains("<f>B6/2</f>"));
    let b = write(&vars)?;
    let result = read(&b, &[])?;
    assert_eq!(result[2].expression, "Width + 2 cm");
    assert_eq!(number(&result, "Total"), 38.);
    let basic = Grid(
        vars.iter()
            .enumerate()
            .map(|(i, v)| (i + FIRST, v))
            .collect(),
    );
    for (s, value) in [
        ("AVERAGE(B4:B5)", 11.25),
        ("MAX(B4,B5)", 18.),
        ("SQRT(B4^2)", 18.),
        ("ROUND(B5,0)", 5.),
        ("2^3^2", 64.),
        ("-2^2", 4.),
    ] {
        let mut v = vars.clone();
        v[2].expression = basic.to_cad(&v[2], s)?;
        assert_eq!(number(&v, "Total"), value, "{s}");
    }
    Ok(())
}

#[test]
fn xlsx_degrees_and_unicode() -> Result<()> {
    let mut angle = Variable::length(11, "Угол", "30 deg");
    angle.unit = "deg".into();
    let mut vars = vec![
        angle,
        Variable::length(12, "Длина", "20"),
        Variable::length(13, "Высота", "Длина*sin(Угол)"),
    ];
    assert!(sheet(&vars)?.contains("<f>B5*SIN(RADIANS(B4))</f>"));
    vars = read(&write(&vars)?, &[])?;
    assert!((number(&vars, "Высота") - 10.).abs() < 1e-8);
    Ok(())
}

#[test]
fn xlsx_rebuilds_real_geometry_tracks_conflicts_and_recovers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Деталь.sldrcad");
    let book = path.with_extension("parameters.xlsx");
    let mut e = Editor::new(Studio::new(build(Plate::SAMPLE)?));
    e.doc = File::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/sketch-parameters.sldrcad"
    ))?;
    e.path = path.display().to_string();
    e.file(1)?;
    let original = fs::read(&path)?;
    assert!(book.is_file());
    assert_eq!(e.doc.variables[0].expression, "80 mm");
    assert!((e.doc.parts[0].volume - 25600.).abs() < 1e-4);
    let template = sheet(&e.doc.variables)?;
    let edit = template
        .replace("<v>80</v>", "<v>100</v>")
        .replace("<f>B4/2</f>", "<f>B4/2+5</f>");
    let external = pack(&edit, None)?;
    fs::write(&book, &external)?;
    assert!(e.file(3).is_err());
    assert_eq!(fs::read(&book)?, external);
    assert_eq!(fs::read(&path)?, original);
    let reopened = File::load(&e.path)?;
    assert!((reopened.parts[0].volume - 55000.).abs() < 1e-4);
    e.reload_parameters()?;
    assert_eq!(e.doc.parts[0].spec.depth, 10.);
    assert!((e.doc.parts[0].volume - 55000.).abs() < 1e-4);
    e.travel(false);
    assert_eq!(e.doc.parts[0].spec.depth, 8.);
    e.travel(true);
    e.file(3)?;
    assert_eq!(fs::read(&book)?, external);
    let mut vars = e.doc.variables.clone();
    vars[0].name = "Span".into();
    vars[0].expression = "60".into();
    e.change(e.doc.reparameterize(vars)?);
    e.file(3)?;
    let saved = fs::read(&book)?;
    let rows = read(&saved, &[])?;
    assert_eq!(rows[1].expression, "Span/2+5");
    assert_eq!(number(&rows, "H"), 35.);
    let reload = File::load(&e.path)?;
    assert!((reload.parts[0].volume - 12600.).abs() < 1e-4);
    fs::write(&book, pack(&edit.replace("B4/2+5", "B5+1"), None)?)?;
    assert!(e.reload_parameters().is_err());
    assert_eq!(e.doc.parts[0].spec.depth, 6.);
    assert!(e.file(3).is_err());
    fs::rename(&book, dir.path().join("bad.xlsx"))?;
    assert_eq!(File::load(&e.path)?.parts[0].spec.depth, 6.);
    Ok(())
}
