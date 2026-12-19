//! Renderowanie szablonów dokumentów do pojedynczego PDF przez Typst (w pamięci).
//!
//! Fonty Noto Sans (z polskimi znakami) są osadzone w binarce przez `include_bytes!`.
//! Podpisy PNG trafiają do Typst jako bajty wejściowe (`sys.inputs`), bez plików pośrednich.

use std::collections::HashMap;

use serde_json::{Map, Value};
use typst::foundations::{Bytes, Dict, IntoValue};
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;

use crate::db::Db;
use crate::models::{display_value, Align, Block, Column, ColumnType, PageSize, Template};

static FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
static FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");
static FONT_ITALIC: &[u8] = include_bytes!("../assets/fonts/NotoSans-Italic.ttf");
static FONT_BOLD_ITALIC: &[u8] = include_bytes!("../assets/fonts/NotoSans-BoldItalic.ttf");

/// Bezpieczny literał tekstowy Typst (bez interpretacji markupu).
fn typst_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn clamp_num(value: f64, min: f64, max: f64, default: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default
    }
}

fn mm(value: f64) -> String {
    format!("{:.2}mm", value)
}

fn pt(value: f64) -> String {
    format!("{:.2}pt", value)
}

fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '#'
                | '$'
                | '['
                | ']'
                | '*'
                | '_'
                | '`'
                | '<'
                | '>'
                | '@'
                | '~'
                | '-'
                | '+'
                | '/'
                | '='
                | '\r'
        ) {
            out.push('\\');
            if ch != '\r' {
                out.push(ch);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

struct InlineContext<'a> {
    columns_by_key: &'a HashMap<&'a str, &'a Column>,
    values: &'a Map<String, Value>,
}

fn interpolate_variable(key: &str, ctx: &InlineContext<'_>) -> String {
    let key = key.trim();
    match ctx.columns_by_key.get(key) {
        Some(col) => {
            let value = display_value(col, ctx.values);
            format!("#{}", typst_string(&value))
        }
        None => escape_markup(&format!("{{{{{key}}}}}")),
    }
}

/// Konwertuje fragment Markdown (bold, italic, zmienne `{{key}}`) na znaczniki Typst.
fn markdown_inline(input: &str, ctx: &InlineContext<'_>) -> String {
    let mut out = String::new();
    let mut buf = String::new();
    let mut i = 0usize;
    let bytes_len = input.len();
    let flush = |buf: &mut String, out: &mut String| {
        if !buf.is_empty() {
            out.push_str(&escape_markup(buf));
            buf.clear();
        }
    };
    while i < bytes_len {
        let rest = &input[i..];
        if rest.starts_with("{{") {
            if let Some(end) = rest[2..].find("}}") {
                flush(&mut buf, &mut out);
                let key = &rest[2..2 + end];
                out.push_str(&interpolate_variable(key, ctx));
                i += 2 + end + 2;
                continue;
            }
        }
        if rest.starts_with("**") {
            if let Some(end) = rest[2..].find("**") {
                let inner = &rest[2..2 + end];
                if !inner.is_empty() {
                    flush(&mut buf, &mut out);
                    out.push('*');
                    out.push_str(&markdown_inline(inner, ctx));
                    out.push('*');
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        if rest.starts_with('*') && !rest.starts_with("**") {
            if let Some(end) = rest[1..].find('*') {
                let inner = &rest[1..1 + end];
                if !inner.is_empty() && !inner.starts_with('*') {
                    flush(&mut buf, &mut out);
                    out.push('_');
                    out.push_str(&markdown_inline(inner, ctx));
                    out.push('_');
                    i += 1 + end + 1;
                    continue;
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut buf, &mut out);
    out
}

/// Konwertuje akapit Markdown (nagłówki, listy, pogrubienia, kursywa, zmienne) na Typst.
fn markdown_to_typst(text: &str, ctx: &InlineContext<'_>, base_font_pt: f64) -> String {
    let mut groups: Vec<String> = Vec::new();
    let mut list_items: Vec<String> = Vec::new();
    let mut text_lines: Vec<String> = Vec::new();

    fn flush_list(list: &mut Vec<String>, groups: &mut Vec<String>) {
        if !list.is_empty() {
            groups.push(list.join("\n"));
            list.clear();
        }
    }
    fn flush_text(lines: &mut Vec<String>, groups: &mut Vec<String>) {
        if !lines.is_empty() {
            groups.push(lines.join(" \\\n"));
            lines.clear();
        }
    }
    fn heading(level: usize, content: &str, ctx: &InlineContext<'_>, base: f64) -> String {
        let scale = match level {
            1 => 1.45,
            2 => 1.28,
            _ => 1.12,
        };
        format!(
            "#text(size: {}, weight: \"bold\")[{}]",
            pt(base * scale),
            markdown_inline(content, ctx)
        )
    }

    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push("#line(length: 100%, stroke: 0.5pt + luma(150))".to_string());
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("### ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(3, content.trim(), ctx, base_font_pt));
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("## ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(2, content.trim(), ctx, base_font_pt));
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("# ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(1, content.trim(), ctx, base_font_pt));
            continue;
        }
        if let Some(content) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_text(&mut text_lines, &mut groups);
            list_items.push(format!("- {}", markdown_inline(content.trim(), ctx)));
            continue;
        }
        flush_list(&mut list_items, &mut groups);
        text_lines.push(markdown_inline(trimmed, ctx));
    }
    flush_list(&mut list_items, &mut groups);
    flush_text(&mut text_lines, &mut groups);
    groups.join("\n\n")
}

struct RenderContext<'a> {
    columns_by_id: HashMap<&'a str, &'a Column>,
    columns_by_key: HashMap<&'a str, &'a Column>,
    values: &'a Map<String, Value>,
    signatures: &'a HashMap<String, Vec<u8>>,
    inputs: Dict,
    input_counter: usize,
}

impl<'a> RenderContext<'a> {
    fn register_image(&mut self, png: &[u8]) -> String {
        let key = format!("sig_{}", self.input_counter);
        self.input_counter += 1;
        self.inputs
            .insert(key.clone().into(), Bytes::new(png.to_vec()).into_value());
        key
    }
}

fn align_wrap(align: Align, body: &str) -> String {
    let align_name = match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    };
    format!("#align({align_name})[\n{body}\n]")
}

fn pad_wrap(top_mm: f64, bottom_mm: f64, body: &str) -> String {
    format!(
        "#pad(top: {}, bottom: {})[\n{body}\n]",
        mm(top_mm),
        mm(bottom_mm)
    )
}

fn render_signature_visual(
    column: Option<&Column>,
    caption: &str,
    width_mm: f64,
    ctx: &mut RenderContext<'_>,
    signature_caption_size: f64,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    let blob = column.and_then(|col| {
        if col.col_type == ColumnType::Signature {
            ctx.signatures.get(&col.id)
        } else {
            None
        }
    });
    if let Some(png) = blob {
        let key = ctx.register_image(png);
        lines.push(format!(
            "#image(inputs.at({}), width: {})",
            typst_string(&key),
            mm(width_mm)
        ));
    } else {
        lines.push(format!(
            "#box(width: {})[#line(length: 100%, stroke: (paint: luma(90), thickness: 0.7pt, dash: \"dotted\"))]",
            mm(width_mm)
        ));
    }
    if !caption.trim().is_empty() {
        lines.push("#v(1.2mm)".to_string());
        lines.push(format!(
            "#text(size: {})[#{}]",
            pt(signature_caption_size),
            typst_string(caption.trim())
        ));
    }
    lines.join("\n")
}

fn render_two_col_side(
    column: Option<&Column>,
    caption: &str,
    font_size_pt: f64,
    ctx: &mut RenderContext<'_>,
) -> String {
    let Some(col) = column else {
        return String::new();
    };
    let caption = caption.trim();
    if col.col_type == ColumnType::Signature {
        let effective_caption = if caption.is_empty() { "" } else { caption };
        return render_signature_visual(Some(col), effective_caption, 55.0, ctx, 9.0);
    }
    let value = display_value(col, ctx.values);
    let mut parts: Vec<String> = Vec::new();
    if !caption.is_empty() {
        parts.push(format!(
            "#text(size: 8.5pt, fill: luma(90))[#{}]",
            typst_string(caption)
        ));
        parts.push("#v(0.8mm)".to_string());
    }
    parts.push(format!(
        "#text(size: {})[#{}]",
        pt(font_size_pt),
        typst_string(&value)
    ));
    parts.join("\n")
}

/// Renderuje pojedynczy dokument PDF z szablonu i danych wiersza.
///
/// `signatures`: mapa column_id -> bajty PNG podpisu.
pub fn render_pdf(
    template: &Template,
    columns: &[Column],
    values: &Map<String, Value>,
    signatures: &HashMap<String, Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let mut ctx = RenderContext {
        columns_by_id: columns.iter().map(|c| (c.id.as_str(), c)).collect(),
        columns_by_key: columns.iter().map(|c| (c.key.as_str(), c)).collect(),
        values,
        signatures,
        inputs: Dict::new(),
        input_counter: 0,
    };

    let paper = match template.page_size {
        PageSize::A4 => "a4",
        PageSize::A5 => "a5",
    };
    let mut source = format!(
        "#import sys: inputs\n#set page(paper: \"{paper}\", margin: (x: 20mm, y: 18mm))\n#set text(font: \"Noto Sans\", size: 11pt, lang: \"pl\")\n#set par(leading: 0.65em, spacing: 0.85em)\n#set list(indent: 4mm, body-indent: 2mm)\n\n"
    );

    for block in &template.blocks {
        let rendered = match block {
            Block::Markdown {
                text,
                align,
                margin_top_mm,
                margin_bottom_mm,
                font_size_pt,
                ..
            } => {
                let font = clamp_num(*font_size_pt, 6.0, 48.0, 11.0);
                let inline_ctx = InlineContext {
                    columns_by_key: &ctx.columns_by_key,
                    values,
                };
                let body = markdown_to_typst(text, &inline_ctx, font);
                let body = if body.trim().is_empty() {
                    "[]".to_string()
                } else {
                    format!("#text(size: {})[\n{body}\n]", pt(font))
                };
                pad_wrap(
                    clamp_num(*margin_top_mm, 0.0, 80.0, 0.0),
                    clamp_num(*margin_bottom_mm, 0.0, 80.0, 0.0),
                    &align_wrap(*align, &body),
                )
            }
            Block::Variable {
                column_id,
                label,
                align,
                margin_top_mm,
                margin_bottom_mm,
                font_size_pt,
                ..
            } => {
                let font = clamp_num(*font_size_pt, 6.0, 48.0, 11.0);
                let value = column_id
                    .as_deref()
                    .and_then(|id| ctx.columns_by_id.get(id).copied())
                    .map(|col| display_value(col, ctx.values))
                    .unwrap_or_default();
                let body = format!(
                    "#text(size: {})[#{}{}]",
                    pt(font),
                    typst_string(label),
                    typst_string(&value)
                );
                pad_wrap(
                    clamp_num(*margin_top_mm, 0.0, 80.0, 0.0),
                    clamp_num(*margin_bottom_mm, 0.0, 80.0, 0.0),
                    &align_wrap(*align, &body),
                )
            }
            Block::Signature {
                column_id,
                caption,
                align,
                margin_top_mm,
                margin_bottom_mm,
                width_mm,
                ..
            } => {
                let column = column_id
                    .as_deref()
                    .and_then(|id| ctx.columns_by_id.get(id).copied());
                let width = clamp_num(*width_mm, 15.0, 160.0, 70.0);
                let visual = render_signature_visual(column, caption, width, &mut ctx, 9.0);
                pad_wrap(
                    clamp_num(*margin_top_mm, 0.0, 80.0, 0.0),
                    clamp_num(*margin_bottom_mm, 0.0, 80.0, 0.0),
                    &align_wrap(*align, &visual),
                )
            }
            Block::Spacer { height_mm, .. } => {
                format!("#v({})", mm(clamp_num(*height_mm, 0.0, 250.0, 10.0)))
            }
            Block::Separator {
                margin_top_mm,
                margin_bottom_mm,
                ..
            } => {
                let line = "#line(length: 100%, stroke: 0.5pt + luma(150))";
                pad_wrap(
                    clamp_num(*margin_top_mm, 0.0, 80.0, 0.0),
                    clamp_num(*margin_bottom_mm, 0.0, 80.0, 0.0),
                    &align_wrap(Align::Left, line),
                )
            }
            Block::Columns2 {
                left_column_id,
                right_column_id,
                left_caption,
                right_caption,
                margin_top_mm,
                margin_bottom_mm,
                font_size_pt,
                ..
            } => {
                let font = clamp_num(*font_size_pt, 6.0, 36.0, 11.0);
                let left = render_two_col_side(
                    left_column_id
                        .as_deref()
                        .and_then(|id| ctx.columns_by_id.get(id).copied()),
                    left_caption,
                    font,
                    &mut ctx,
                );
                let right = render_two_col_side(
                    right_column_id
                        .as_deref()
                        .and_then(|id| ctx.columns_by_id.get(id).copied()),
                    right_caption,
                    font,
                    &mut ctx,
                );
                let body = format!("#grid(columns: (1fr, 1fr), column-gutter: 12mm,\n[\n{left}\n],\n[\n{right}\n]\n)");
                pad_wrap(
                    clamp_num(*margin_top_mm, 0.0, 80.0, 0.0),
                    clamp_num(*margin_bottom_mm, 0.0, 80.0, 0.0),
                    &body,
                )
            }
        };
        source.push_str(&rendered);
        source.push_str("\n\n");
    }

    let engine = TypstEngine::builder()
        .main_file(source)
        .fonts([FONT_REGULAR, FONT_BOLD, FONT_ITALIC, FONT_BOLD_ITALIC])
        .build();
    let compiled = engine
        .compile_with_input::<Dict, PagedDocument>(ctx.inputs)
        .output;
    let document = compiled.map_err(|err| format!("Nie udało się wygenerować PDF: {err}"))?;
    let pdf = typst_pdf::pdf(&document, &Default::default())
        .map_err(|diagnostics| format!("Nie udało się wygenerować PDF: {diagnostics:?}"))?;
    Ok(pdf)
}

/// Wczytuje dane z bazy i renderuje PDF dla wskazanego wiersza i szablonu.
pub fn render_record_pdf(db: &Db, record_id: &str, template_id: &str) -> Result<Vec<u8>, String> {
    let template = db.get_template(template_id)?;
    let columns = db.list_columns()?;
    let record = db.get_record(record_id)?;
    let signatures = db
        .signature_blobs(record_id)?
        .into_iter()
        .map(|(column_id, (png, _signed_at))| (column_id, png))
        .collect::<HashMap<_, _>>();
    render_pdf(&template, &columns, &record.values, &signatures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{default_columns, Align, Block, PageSize, Template};
    use serde_json::json;

    fn sample_signature_png() -> Vec<u8> {
        let width = 96u32;
        let height = 32u32;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 8..24 {
            for x in 6..90 {
                let wave = ((x as f32) * 0.25).sin() * 5.0 + 15.0;
                if (y as f32 - wave).abs() < 1.6 {
                    let idx = ((y * width + x) * 4) as usize;
                    pixels[idx] = 20;
                    pixels[idx + 1] = 30;
                    pixels[idx + 2] = 80;
                    pixels[idx + 3] = 255;
                }
            }
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels).unwrap();
        }
        out
    }

    fn sample_template() -> Template {
        Template {
            id: "test".into(),
            name: "Test".into(),
            page_size: PageSize::A4,
            blocks: vec![
                Block::Markdown {
                    id: "m1".into(),
                    text: "# Dzień dobry".into(),
                    align: Align::Center,
                    margin_top_mm: 0.0,
                    margin_bottom_mm: 2.0,
                    font_size_pt: 15.0,
                },
                Block::Spacer {
                    id: "s1".into(),
                    height_mm: 10.0,
                },
                Block::Markdown {
                    id: "m2".into(),
                    text: "**{{imie}} {{nazwisko}}** — *Żółć Gęślą Jaźń*".into(),
                    align: Align::Left,
                    margin_top_mm: 0.0,
                    margin_bottom_mm: 0.0,
                    font_size_pt: 12.0,
                },
                Block::Variable {
                    id: "v1".into(),
                    column_id: Some("ile".into()),
                    label: "Ilość: ".into(),
                    align: Align::Left,
                    margin_top_mm: 0.0,
                    margin_bottom_mm: 0.0,
                    font_size_pt: 11.0,
                },
                Block::Separator {
                    id: "sep".into(),
                    margin_top_mm: 4.0,
                    margin_bottom_mm: 4.0,
                },
                Block::Columns2 {
                    id: "c1".into(),
                    left_column_id: Some("kiedy".into()),
                    right_column_id: Some("podpis".into()),
                    left_caption: "Data".into(),
                    right_caption: "Podpis odbiorcy".into(),
                    margin_top_mm: 0.0,
                    margin_bottom_mm: 0.0,
                    font_size_pt: 11.0,
                },
            ],
            updated_at: String::new(),
        }
    }

    fn sample_values() -> Map<String, Value> {
        let mut values = Map::new();
        values.insert("imie".into(), json!("Jan"));
        values.insert("nazwisko".into(), json!("Żółć Gęślą Jaźń"));
        values.insert("ile".into(), json!(2));
        values.insert("kiedy".into(), json!("2026-12-19"));
        values
    }

    #[test]
    fn pdf_with_markdown_polish_and_embedded_signature() {
        let columns = default_columns();
        let mut signatures = HashMap::new();
        signatures.insert("podpis".to_string(), sample_signature_png());
        let pdf = render_pdf(&sample_template(), &columns, &sample_values(), &signatures)
            .expect("PDF powinien się wygenerować");
        assert!(pdf.starts_with(b"%PDF-"), "nagłówek %PDF");
        assert!(
            pdf.len() > 10_000,
            "PDF nie powinien być pusty (rozmiar: {})",
            pdf.len()
        );
        let tail = String::from_utf8_lossy(&pdf[pdf.len().saturating_sub(64)..]);
        assert!(tail.contains("%%EOF"), "stopka %%EOF w PDF");
    }

    #[test]
    fn pdf_without_signature_uses_dotted_line() {
        let columns = default_columns();
        let pdf = render_pdf(
            &sample_template(),
            &columns,
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF bez podpisu");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 5_000);
    }

    #[test]
    fn pdf_supports_lists_links_and_missing_variables() {
        let mut template = sample_template();
        template.page_size = PageSize::A5;
        template.blocks = vec![
            Block::Markdown {
                id: "m".into(),
                text: "## Lista\n- pierwszy punkt\n- drugi punkt z **{{brak}}**\n\n---\n\n[link](https://example.com) i znaki: # $ % & _ { } ~ ^".into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 0.0,
                font_size_pt: 11.0,
            },
            Block::Signature {
                id: "sig".into(),
                column_id: Some("podpis".into()),
                caption: "Podpis".into(),
                align: Align::Right,
                margin_top_mm: 4.0,
                margin_bottom_mm: 0.0,
                width_mm: 60.0,
            },
        ];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn render_record_pdf_reads_db() {
        let db = Db::open_in_memory().unwrap();
        let rec = db.create_record(None, true).unwrap();
        let tpl = db.list_templates().unwrap().into_iter().next().unwrap();
        let mut vals = Map::new();
        vals.insert("imie".into(), json!("Żaneta"));
        vals.insert("nazwisko".into(), json!("Łęcka"));
        db.update_record(&rec.id, vals).unwrap();
        db.save_signature(
            &rec.id,
            "podpis",
            &sample_signature_png(),
            "2026-12-19T14:30:00Z",
        )
        .unwrap();
        let pdf = render_record_pdf(&db, &rec.id, &tpl.id).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 10_000);
        assert!(render_record_pdf(&db, "nieistnieje", &tpl.id).is_err());
        assert!(render_record_pdf(&db, &rec.id, "nieistnieje").is_err());
    }
}
