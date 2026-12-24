//! A dedicated, one-sheet parameter workbook. Column B holds actual numeric
//! cells or Excel formulas. The CAD snapshot retains the exact expression text.
use super::{
    formula::{FIRST, Grid},
    *,
};
use roxmltree::{Document as Xml, Node, ParsingOptions};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
#[cfg(test)]
mod tests;

const HEAD: [&str; 6] = [
    "Имя",
    "Значение / формула",
    "Ед.",
    "Комментарий",
    "Избр.",
    "ID",
];
const LIMIT: u64 = 8_000_000;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}
fn text(address: &str, s: &str, style: usize) -> String {
    format!(
        r#"<c r="{address}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
        xml(s)
    )
}
fn sheet(rows: &[Variable]) -> Result<String> {
    let mut doc = Design::new("Excel");
    install(rows, &mut doc)?;
    let grid = Grid(
        rows.iter()
            .enumerate()
            .map(|(i, v)| (i + FIRST, v))
            .collect(),
    );
    // A native formula referring to a text-only CAD expression would
    // produce #VALUE! (or a misleading zero in SUM). Keep the whole
    // dependent chain in CAD until its inputs are numeric again.
    let mut formulas: Vec<_> = rows.iter().map(|v| grid.to_excel(v)).collect();
    let mut cad_only: BTreeSet<_> = rows
        .iter()
        .zip(&formulas)
        .filter_map(|(v, s)| s.is_none().then_some(v.name.as_str()))
        .collect();
    if !cad_only.is_empty() {
        let refs: Vec<_> = rows
            .iter()
            .map(|v| expr::references(&decimal(&v.expression)))
            .collect();
        loop {
            let before = cad_only.len();
            for ((v, formula), deps) in rows.iter().zip(&mut formulas).zip(&refs) {
                if formula.is_some() && deps.iter().any(|dep| cad_only.contains(dep.as_str())) {
                    cad_only.insert(&v.name);
                    *formula = None;
                }
            }
            if cad_only.len() == before {
                break;
            }
        }
    }
    let mut out = String::from(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<sheetViews><sheetView workbookViewId="0" showGridLines="0"><pane ySplit="3" topLeftCell="A4" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>
<sheetFormatPr defaultRowHeight="17"/>
<cols><col min="1" max="1" width="26" customWidth="1"/><col min="2" max="2" width="27" customWidth="1"/><col min="3" max="3" width="10" customWidth="1"/><col min="4" max="4" width="44" customWidth="1"/><col min="5" max="6" width="12" customWidth="1"/></cols>
<sheetData><row r="2" ht="26" customHeight="1">"#,
    );
    out += &text(
        "A2",
        if cad_only.is_empty() {
            "Кинетра   /   Параметры модели"
        } else {
            "Кинетра   /   Параметры модели      ·      Оранжевые формулы вычисляются в CAD"
        },
        1,
    );
    out += r#"</row><row r="3" ht="21" customHeight="1">"#;
    for (col, h) in ('A'..='F').zip(HEAD) {
        out += &text(&format!("{col}3"), h, 2);
    }
    out += "</row>";
    for (&(i, v), formula) in grid.0.iter().zip(formulas) {
        let (kind, scale) = expr::unit_info(&v.unit).ok_or("Неизвестная единица")?;
        let value = doc.eval(&v.name, kind)? / scale;
        if !value.is_finite() {
            return Err(format!("{} вне диапазона Excel", v.name).into());
        }
        out += &format!(r#"<row r="{i}">"#);
        out += &text(&format!("A{i}"), &v.name, 3);
        let b = format!("B{i}");
        match formula {
            Some(s) if s.parse::<f64>().is_ok() => {
                out += &format!(r#"<c r="{b}" s="3"><v>{}</v></c>"#, s.parse::<f64>()?)
            }
            Some(s) => out += &format!(r#"<c r="{b}" s="4"><f>{}</f><v>{value}</v></c>"#, xml(&s)),
            // A CAD-only expression must never silently become a constant.
            None => out += &text(&b, &v.expression, 5),
        }
        out += &text(&format!("C{i}"), &v.unit, 3);
        out += &text(&format!("D{i}"), &v.comment, 0);
        out += &format!(
            r#"<c r="E{i}" t="b"><v>{}</v></c><c r="F{i}" s="6"><v>{}</v></c></row>"#,
            u8::from(v.favorite),
            v.id
        );
    }
    out += r#"</sheetData><mergeCells count="1"><mergeCell ref="A2:F2"/></mergeCells></worksheet>"#;
    if out.len() as u64 > LIMIT {
        return Err("Лист Excel превышает 8 МБ".into());
    }
    parse(&out)?;
    Ok(out)
}

fn pack(data: &str, strings: Option<&str>) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut part = |name: &str, body: &str| -> Result<()> {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
        Ok(())
    };
    part(
        "[Content_Types].xml",
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#,
    )?;
    part(
        "_rels/.rels",
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
    )?;
    part(
        "xl/workbook.xml",
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<bookViews><workbookView/></bookViews><sheets><sheet name="Параметры" sheetId="1" r:id="rId1"/></sheets><calcPr calcId="0" calcMode="auto" fullCalcOnLoad="1" iterate="0"/></workbook>"#,
    )?;
    part(
        "xl/_rels/workbook.xml.rels",
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
    )?;
    part("xl/styles.xml", include_str!("styles.xml"))?;
    part("xl/worksheets/sheet1.xml", data)?;
    if let Some(strings) = strings {
        part("xl/sharedStrings.xml", strings)?;
    }
    Ok(zip.finish()?.into_inner())
}
pub(super) fn write(rows: &[Variable]) -> Result<Vec<u8>> {
    pack(&sheet(rows)?, None)
}

fn parse(s: &str) -> Result<Xml<'_>> {
    Ok(Xml::parse_with_options(
        s,
        ParsingOptions {
            nodes_limit: 80_000,
            ..Default::default()
        },
    )?)
}
fn content(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<String> {
    let mut s = String::new();
    zip.by_name(name)?.take(LIMIT + 1).read_to_string(&mut s)?;
    if s.len() as u64 > LIMIT {
        return Err("Лист Excel слишком большой".into());
    }
    Ok(s)
}
fn rich(n: Node<'_, '_>) -> String {
    n.descendants()
        .filter(|n| n.has_tag_name("t"))
        .filter_map(|t| t.text())
        .collect()
}
#[derive(Default)]
struct Row {
    cells: [String; 6],
    formula: Option<String>,
}
fn cells(data: &str, strings: &[String]) -> Result<BTreeMap<usize, Row>> {
    let doc = parse(data)?;
    let mut table = BTreeMap::<usize, Row>::new();
    let mut seen = BTreeSet::new();
    for c in doc.descendants().filter(|c| c.has_tag_name("c")) {
        let address = c.attribute("r").ok_or("У ячейки нет адреса")?;
        let f = c.children().find(|n| n.has_tag_name("f"));
        let value = c
            .children()
            .find(|n| n.has_tag_name("v"))
            .and_then(|n| n.text())
            .unwrap_or_default();
        let data = match c.attribute("t") {
            Some("s") => strings
                .get(value.parse::<usize>()?)
                .ok_or("Нет строки Excel")?
                .clone(),
            Some("inlineStr") => rich(c),
            _ => value.to_owned(),
        };
        if data.is_empty() && f.is_none() {
            continue;
        }
        let col = address
            .chars()
            .next()
            .filter(|c| ('A'..='F').contains(c))
            .ok_or_else(|| format!("{address} вне таблицы параметров"))?;
        let i = address[1..].parse::<usize>()?;
        if i < FIRST - 1 {
            continue;
        }
        if !seen.insert((i, col)) || table.len() > 257 || data.len() > 16384 {
            return Err(format!("Проверьте ячейку {address} и размер таблицы").into());
        }
        let row = table.entry(i).or_default();
        if let Some(f) = f {
            let formula = f
                .text()
                .filter(|_| {
                    col == 'B' && i >= FIRST && f.attribute("t").is_none_or(|t| t == "normal")
                })
                .ok_or_else(|| format!("{address} · нужна обычная формула в столбце B"))?;
            row.formula = Some(formula.into());
        } else {
            row.cells[col as usize - 'A' as usize] = data;
        }
    }
    if table.remove(&(FIRST - 1)).is_none_or(|r| r.cells != HEAD) {
        return Err("Не найдена строка заголовков книги параметров Кинетры".into());
    }
    Ok(table)
}

pub(super) fn read(bytes: &[u8], old: &[Variable]) -> Result<Vec<Variable>> {
    if bytes.len() as u64 > LIMIT {
        return Err("Книга Excel превышает 8 МБ".into());
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    let book = content(&mut zip, "xl/workbook.xml")?;
    let doc = parse(&book)?;
    let mut sheets = doc.descendants().filter(|n| n.has_tag_name("sheet"));
    if sheets.next().and_then(|n| n.attribute("name")) != Some("Параметры")
        || sheets.next().is_some()
    {
        return Err("Ожидается отдельная книга с одним листом «Параметры»".into());
    }
    let mut strings = Vec::new();
    if zip
        .file_names()
        .any(|name| name.is_ok_and(|s| s == "xl/sharedStrings.xml"))
    {
        let s = content(&mut zip, "xl/sharedStrings.xml")?;
        strings = parse(&s)?
            .descendants()
            .filter(|x| x.has_tag_name("si"))
            .map(rich)
            .collect();
    }
    let data = content(&mut zip, "xl/worksheets/sheet1.xml")?;
    let rows = cells(&data, &strings)?;
    let mut vars = Vec::new();
    let mut next = old
        .iter()
        .map(|x| x.id)
        .chain(rows.values().filter_map(|r| r.cells[5].parse().ok()))
        .max()
        .unwrap_or(0);
    for (&i, row) in &rows {
        let [name, b, unit, comment, favorite, id] = &row.cells;
        let id = if id.is_empty() {
            if let Some(prev) = old.iter().find(|v| v.name == *name) {
                prev.id
            } else {
                next = next.checked_add(1).ok_or("Слишком большой ID")?;
                next
            }
        } else {
            id.parse().map_err(|_| format!("F{i} · проверьте ID"))?
        };
        let favorite = match favorite.trim().to_lowercase().as_str() {
            "" | "0" | "false" | "ложь" => false,
            "1" | "true" | "истина" => true,
            _ => return Err(format!("E{i} · укажите 1 или 0").into()),
        };
        if name.trim().is_empty() || b.trim().is_empty() && row.formula.is_none() {
            return Err(format!("Строка {i} · заполните имя и значение").into());
        }
        vars.push(Variable {
            id,
            name: name.trim().into(),
            unit: unit.trim().into(),
            comment: comment.clone(),
            favorite,
            expression: decimal(b),
        });
    }
    let grid = Grid(rows.keys().copied().zip(&vars).collect());
    let mut result = vars.clone();
    for ((&i, row), v) in rows.iter().zip(&mut result) {
        let prev = old.iter().find(|p| p.id == v.id && p.unit == v.unit);
        // Keep the author's exact units, spaces and spelling on a round trip.
        // If a reference was renamed or moved, translate by the *current* row.
        if let Some(f) = &row.formula {
            v.expression = if let Some(p) = prev
                && grid.to_excel(p).as_deref() == Some(f)
            {
                p.expression.clone()
            } else {
                grid.to_cad(v, f).map_err(|e| format!("B{i} · {e}"))?
            };
        } else if let Some(p) = prev
            && let Some(s) = grid.to_excel(p)
            && let (Ok(a), Ok(b)) = (s.parse::<f64>(), v.expression.parse::<f64>())
            && a == b
        {
            v.expression = p.expression.clone();
        }
    }
    install(&result, &mut Design::new("Excel"))?;
    Ok(result)
}
