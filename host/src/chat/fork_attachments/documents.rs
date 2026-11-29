use super::prefix;
use anyhow::{Result, ensure};
use calamine::{Reader as _, Xls, Xlsx};
use quick_xml::{Reader, events::Event};
use std::{
    borrow::Cow,
    fmt::Write as _,
    io::{Cursor, Read as _},
};

const PAGES: usize = 50;
const SHEETS: usize = 32;
const ROWS: usize = 40;
const COLUMNS: usize = 24;
const EXPANDED: u64 = 48 * 1024 * 1024;

pub(super) fn extract(format: &str, data: &[u8]) -> Result<Option<String>> {
    let text = match format {
        "md" | "txt" => {
            let (text, encoding) = decode(data)?;
            format!("[Codificação: {encoding}]\n{}", prefix(&text, super::MAX_TEXT + 1))
        }
        "csv" => csv(data)?,
        "xls" => workbook(Xls::new(Cursor::new(data))?)?,
        "xlsx" => {
            let mut package = office_zip(data)?;
            let mut remaining = EXPANDED;
            for i in 0..package.len() {
                let part = package.by_index(i)?;
                let read = std::io::copy(&mut part.take(remaining + 1), &mut std::io::sink())?;
                ensure!(read <= remaining, "pacote Office grande demais");
                remaining -= read;
            }
            workbook(Xlsx::new(Cursor::new(data))?)?
        }
        "docx" => docx(data)?,
        _ => anyhow::bail!("formato não preparado"),
    };
    Ok(Some(text))
}

fn decode(data: &[u8]) -> Result<(Cow<'_, str>, &str)> {
    let (encoding, bytes) = if let Some((encoding, bom)) = encoding_rs::Encoding::for_bom(data) {
        (encoding, &data[bom..])
    } else if std::str::from_utf8(data).is_ok() {
        (encoding_rs::UTF_8, data)
    } else {
        let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
        detector.feed(data, true);
        (detector.guess(None, chardetng::Utf8Detection::Allow), data)
    };
    let text = encoding
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or_else(|| anyhow::anyhow!("codificação inválida"))?;
    ensure!(!text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')), "texto binário");
    Ok((text, encoding.name()))
}

pub(super) fn pdf(data: &[u8]) -> Result<(Option<String>, Vec<u32>)> {
    let document =
        lopdf::Document::load_mem_with_options(data, lopdf::LoadOptions::with_max_decompressed_size(8 * 1024 * 1024))?;
    ensure!(!document.is_encrypted(), "PDF protegido");
    let pages = document.get_pages();
    ensure!(!pages.is_empty(), "PDF sem páginas");
    let mut any_text = false;
    let mut text = String::new();
    let mut scans = Vec::new();
    for page in pages.keys().take(PAGES) {
        let extracted = match document.extract_text_with_limit(&[*page], 8 * 1024 * 1024) {
            Err(_) if text.len() >= super::MAX_TEXT => continue,
            result => result?,
        };
        any_text |= !extracted.trim().is_empty();
        if extracted.trim().is_empty() && scans.len() < 3 {
            scans.push(*page);
        }
        if text.len() < super::MAX_TEXT {
            let _ = writeln!(text, "## Página {page}\n{}", prefix(extracted.trim(), 8 * 1024));
        }
        if text.len() >= super::MAX_TEXT && scans.len() == 3 {
            break;
        }
    }
    if pages.len() > PAGES {
        let _ = writeln!(text, "[Limite de {PAGES} páginas; total: {}]", pages.len());
    }
    if !any_text && pages.len() > PAGES {
        text.push_str("[Nenhum texto extraível nas páginas verificadas.]");
        return Ok((Some(text), scans));
    }
    Ok((any_text.then_some(text), scans))
}

fn office_zip(data: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>> {
    let mut file = zip::ZipArchive::new(Cursor::new(data))?;
    ensure!(file.len() <= 2048, "pacote Office com partes demais");
    let mut total = 0;
    for i in 0..file.len() {
        let part = file.by_index_raw(i)?;
        total = part.size().checked_add(total).ok_or_else(|| anyhow::anyhow!("pacote Office grande demais"))?;
        ensure!(total <= EXPANDED, "pacote Office grande demais");
    }
    Ok(file)
}

fn cell(value: &str) -> String {
    prefix(value, 192).replace('\\', "\\\\").replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn table(output: &mut String, rows: &[Vec<String>], width: usize) {
    if width == 0 {
        return;
    }
    for (i, row) in rows.iter().enumerate() {
        if output.len() >= super::MAX_TEXT {
            break;
        }
        output.push('|');
        for col in 0..width {
            let _ = write!(output, " {} |", row.get(col).map_or("", String::as_str));
        }
        output.push('\n');
        if i == 0 {
            output.push('|');
            for _ in 0..width {
                output.push_str(" --- |");
            }
            output.push('\n');
        }
    }
}

fn csv(data: &[u8]) -> Result<String> {
    let (text, encoding) = decode(data)?;
    let read = |separator| {
        csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(separator).from_reader(text.as_bytes())
    };
    let separator = b"\t;,"
        .iter()
        .copied()
        .max_by_key(|&sep| read(sep).records().next().and_then(Result::ok).map_or(0, |r| r.len()))
        .unwrap_or(b',');
    let mut rows = Vec::new();
    let mut total = 0;
    let mut width = 0;
    for record in read(separator).records() {
        let record = record?;
        total += 1;
        if rows.len() < ROWS {
            width = width.max(record.len());
            rows.push(record.iter().take(COLUMNS).map(cell).collect());
        }
    }
    let mut output = format!("## CSV ({encoding}) — {total} linhas; até {ROWS} linhas e {COLUMNS} colunas na prévia\n");
    table(&mut output, &rows, width.min(COLUMNS));
    Ok(output)
}

fn workbook<RS: std::io::Read + std::io::Seek, W: calamine::Reader<RS>>(mut book: W) -> Result<String>
where
    W::Error: std::error::Error + Send + Sync + 'static,
{
    let names = book.sheet_names();
    let mut output = format!(
        "Planilha com {} aba(s); até {SHEETS} abas, {ROWS} linhas e {COLUMNS} colunas na prévia.\n",
        names.len()
    );
    for name in names.iter().take(SHEETS) {
        let sheet = book.worksheet_range(name)?;
        let (height, width) = sheet.get_size();
        let _ = writeln!(output, "\n## {} — {height} linhas, {width} colunas", cell(name));
        let rows: Vec<Vec<String>> = sheet
            .rows()
            .take(ROWS)
            .map(|row| row.iter().take(COLUMNS).map(|v| cell(&v.to_string())).collect())
            .collect();
        table(&mut output, &rows, width.min(COLUMNS));
        if output.len() >= super::MAX_TEXT {
            break;
        }
    }
    Ok(output)
}

fn docx(data: &[u8]) -> Result<String> {
    let mut package = office_zip(data)?;
    let document = package.by_name("word/document.xml")?;
    let mut xml = Vec::new();
    document.take(EXPANDED + 1).read_to_end(&mut xml)?;
    ensure!(xml.len() as u64 <= EXPANDED, "documento grande demais");
    let (xml, _) = decode(&xml)?;
    let mut reader = Reader::from_str(&xml);
    let mut output = String::new();
    let mut paragraph = String::new();
    let mut heading = 0;
    let mut in_text = false;
    let mut body = false;
    let mut seen_body = false;
    let mut nesting = 0;
    let mut rows = Vec::<Vec<String>>::new();
    let mut row = Vec::new();
    let mut current_cell = String::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) => match e.local_name().as_ref() {
                "body" => {
                    body = true;
                    seen_body = true;
                }
                "tbl" if body => nesting += 1,
                "t" if body => in_text = true,
                _ => {}
            },
            Event::Empty(e) if body => match e.local_name().as_ref() {
                "pStyle" => {
                    if let Some(style) = e.attributes().flatten().find(|a| a.key.local_name().as_ref() == "val")
                        && let Some(level) = style.value.strip_prefix("Heading").and_then(|v| v.parse().ok())
                        && (1..=6).contains(&level)
                    {
                        heading = level;
                    }
                }
                "tab" => paragraph.push('\t'),
                "br" | "cr" => paragraph.push('\n'),
                _ => {}
            },
            Event::Text(e) if in_text && paragraph.len() < super::MAX_TEXT => {
                paragraph.push_str(prefix(&e, super::MAX_TEXT - paragraph.len()));
            }
            Event::CData(e) if in_text && paragraph.len() < super::MAX_TEXT => {
                paragraph.push_str(prefix(&e, super::MAX_TEXT - paragraph.len()));
            }
            Event::GeneralRef(e) if in_text && paragraph.len() < super::MAX_TEXT => {
                if let Some(character) = e.resolve_char_ref()? {
                    paragraph.push(character);
                } else if let Some(character) = quick_xml::escape::resolve_xml_entity(&e) {
                    paragraph.push_str(character);
                }
            }
            Event::End(e) if body => match e.local_name().as_ref() {
                "body" => body = false,
                "t" => in_text = false,
                "p" => {
                    if nesting == 0 {
                        if heading > 0 {
                            let _ = write!(output, "{} ", "#".repeat(heading));
                        }
                        let _ = writeln!(output, "{paragraph}\n");
                    } else if current_cell.len() < 192 {
                        current_cell.push_str(prefix(&paragraph, 192 - current_cell.len()));
                        current_cell.push(' ');
                    }
                    paragraph.clear();
                    heading = 0;
                }
                "tc" if nesting == 1 => {
                    if row.len() < COLUMNS {
                        row.push(cell(current_cell.trim()));
                    }
                    current_cell.clear();
                }
                "tr" if nesting == 1 => {
                    if rows.len() < ROWS {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                "tbl" if nesting > 0 => {
                    nesting -= 1;
                    if nesting == 0 {
                        table(&mut output, &rows, rows.iter().map(Vec::len).max().unwrap_or(0));
                        output.push('\n');
                        rows.clear();
                    }
                }
                _ => {}
            },
            Event::DocType(_) => anyhow::bail!("DTD recusada"),
            Event::Eof => {
                ensure!(!body, "documento incompleto");
                break;
            }
            _ => {}
        }
        if output.len() >= super::MAX_TEXT {
            break;
        }
    }
    ensure!(seen_body, "documento sem corpo");
    Ok(output)
}
