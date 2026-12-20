//! Renderowanie szablonów dokumentów do pojedynczego PDF przez Typst (w pamięci).
//!
//! Fonty Noto Sans (z polskimi znakami) są osadzone w binarce przez `include_bytes!`.
//! Podpisy PNG trafiają do Typst jako bajty wejściowe (`sys.inputs`), bez plików pośrednich.

use std::collections::HashMap;
use std::path::Path;

use base64::Engine;
use serde_json::{Map, Value};
use typst::foundations::{Bytes, Dict, IntoValue};
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;

use crate::db::Db;
use crate::models::{
    display_value, Align, Block, Column, ColumnType, Layer, PageMargins, PageSize, Template,
};

static FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSans-Regular.ttf");
static FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/NotoSans-Bold.ttf");
static FONT_ITALIC: &[u8] = include_bytes!("../assets/fonts/NotoSans-Italic.ttf");
static FONT_BOLD_ITALIC: &[u8] = include_bytes!("../assets/fonts/NotoSans-BoldItalic.ttf");
static FONT_LATO_REGULAR: &[u8] = include_bytes!("../assets/fonts/Lato-Regular.ttf");
static FONT_LATO_BOLD: &[u8] = include_bytes!("../assets/fonts/Lato-Bold.ttf");
static FONT_PT_SERIF_REGULAR: &[u8] = include_bytes!("../assets/fonts/PTSerif-Regular.ttf");
static FONT_PT_SERIF_BOLD: &[u8] = include_bytes!("../assets/fonts/PTSerif-Bold.ttf");

/// Domyślna rodzina czcionek dokumentu.
pub const DEFAULT_FONT_FAMILY: &str = "Noto Sans";

/// Maksymalny rozmiar pliku czcionki (10 MB).
pub const MAX_FONT_BYTES: usize = 10 * 1024 * 1024;

/// Wbudowana (offline) rodzina czcionek wraz z plikami TTF osadzonymi w binarce.
pub struct FontFamily {
    pub name: &'static str,
    pub fonts: &'static [&'static [u8]],
}

/// Wbudowane rodziny czcionek obsługujące polskie znaki.
pub const BUILTIN_FONT_FAMILIES: &[FontFamily] = &[
    FontFamily {
        name: "Noto Sans",
        fonts: &[FONT_REGULAR, FONT_BOLD, FONT_ITALIC, FONT_BOLD_ITALIC],
    },
    FontFamily {
        name: "Lato",
        fonts: &[FONT_LATO_REGULAR, FONT_LATO_BOLD],
    },
    FontFamily {
        name: "PT Serif",
        fonts: &[FONT_PT_SERIF_REGULAR, FONT_PT_SERIF_BOLD],
    },
];

/// Czy bajty zaczynają się od nagłówka czcionki TrueType/OpenType/kolekcji.
pub fn is_font_data(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x00, 0x01, 0x00, 0x00])
        || bytes.starts_with(b"OTTO")
        || bytes.starts_with(b"ttcf")
        || bytes.starts_with(b"true")
}

fn is_style_token(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "regular"
            | "bold"
            | "italic"
            | "bolditalic"
            | "light"
            | "medium"
            | "semibold"
            | "extrabold"
            | "black"
            | "thin"
            | "oblique"
    ) || token.chars().all(|c| c.is_ascii_digit())
}

/// Nazwa rodziny z nazwy pliku: bez rozszerzenia i końcowego stylu (Regular/Bold/...).
///
/// shortcut: nazwa z pliku zamiast metadanych fontu, przenieś na ttf-parser gdy
/// pojawią się pliki, których nazwa nie odpowiada rodzinie wewnętrznej.
pub fn family_from_file_name(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name);
    let mut base = stem.replace('_', " ");
    while let Some((head, tail)) = base.trim().rsplit_once(['-', ' ']) {
        if !is_style_token(tail.trim()) {
            break;
        }
        base = head.trim().to_string();
    }
    base.trim().to_string()
}

/// Wczytuje czcionki użytkownika (TTF/OTF) z katalogu; nazwa rodziny z nazwy pliku.
///
/// Nieobsługiwane lub uszkodzone pliki są pomijane, brak katalogu daje pustą listę.
pub fn load_user_fonts(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut fonts: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let supported = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf"));
        if !supported {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let family = family_from_file_name(file_name);
        if family.is_empty() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if bytes.len() > MAX_FONT_BYTES || !is_font_data(&bytes) {
            continue;
        }
        fonts.push((family, bytes));
    }
    fonts.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    fonts.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    fonts
}

/// Waliduje wybraną rodzinę do znanych (wbudowane + użytkownika); fallback Noto Sans.
fn resolve_font_family(selected: Option<&str>, user_fonts: &[(String, Vec<u8>)]) -> String {
    let Some(name) = selected.map(str::trim).filter(|name| !name.is_empty()) else {
        return DEFAULT_FONT_FAMILY.to_string();
    };
    if let Some(family) = BUILTIN_FONT_FAMILIES
        .iter()
        .find(|family| family.name.eq_ignore_ascii_case(name))
    {
        return family.name.to_string();
    }
    if let Some((family, _)) = user_fonts
        .iter()
        .find(|(family, _)| family.eq_ignore_ascii_case(name))
    {
        return family.clone();
    }
    DEFAULT_FONT_FAMILY.to_string()
}

/// Wszystkie fonty silnika Typst: wbudowane + pobrane przez użytkownika.
fn engine_fonts(user_fonts: &[(String, Vec<u8>)]) -> Vec<Bytes> {
    let mut fonts = Vec::new();
    for family in BUILTIN_FONT_FAMILIES {
        for data in family.fonts {
            fonts.push(Bytes::new(data.to_vec()));
        }
    }
    for (_, data) in user_fonts {
        fonts.push(Bytes::new(data.clone()));
    }
    fonts
}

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

/// Treść bloku zmiennej jako jeden literał tekstowy Typst (etykieta + wartość).
fn variable_body(label: &str, value: &str, font: f64) -> String {
    format!(
        "#text(size: {})[#{}]",
        pt(font),
        typst_string(&format!("{label}{value}"))
    )
}

fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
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
        ) {
            out.push('\\');
            out.push(ch);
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

/// Waliduje kolor w formacie #rgb / #rrggbb i zwraca postać #rrggbb dla Typst.
fn typst_hex_color(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#')?;
    let expanded = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    if expanded.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{expanded}"))
    } else {
        None
    }
}

/// Konwertuje fragment Markdown (pogrubienie, kursywa, podkreślenie, przekreślenie,
/// kolor, kod, linki i zmienne `{{key}}`) na znaczniki Typst.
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
        // Pusty fragment pogrubienia (np. "Ilość: **{{ile}}**" bez wartości) nie zostawia "****".
        if rest.starts_with("****") {
            i += 4;
            continue;
        }
        if rest.starts_with("{{") {
            if let Some(end) = rest[2..].find("}}") {
                flush(&mut buf, &mut out);
                let key = &rest[2..2 + end];
                out.push_str(&interpolate_variable(key, ctx));
                i += 2 + end + 2;
                continue;
            }
        }
        // Kolor: {color:#rrggbb}tekst{/color}
        if let Some(spec) = rest.strip_prefix("{color:") {
            if let Some(close) = spec.find('}') {
                if let Some(hex) = typst_hex_color(&spec[..close]) {
                    let body_start = close + 1;
                    if let Some(end) = spec[body_start..].find("{/color}") {
                        let inner = &spec[body_start..body_start + end];
                        flush(&mut buf, &mut out);
                        out.push_str(&format!(
                            "#text(fill: rgb(\"{hex}\"))[{}]",
                            markdown_inline(inner, ctx)
                        ));
                        i += "{color:".len() + close + 1 + end + "{/color}".len();
                        continue;
                    }
                }
            }
        }
        // Przekreślenie: ~~tekst~~
        if rest.starts_with("~~") {
            if let Some(end) = rest[2..].find("~~") {
                let inner = &rest[2..2 + end];
                if !inner.is_empty() {
                    flush(&mut buf, &mut out);
                    out.push_str(&format!("#strike[{}]", markdown_inline(inner, ctx)));
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        // Podkreślenie: ++tekst++ albo <u>tekst</u>
        if rest.starts_with("++") {
            if let Some(end) = rest[2..].find("++") {
                let inner = &rest[2..2 + end];
                if !inner.is_empty() {
                    flush(&mut buf, &mut out);
                    out.push_str(&format!("#underline[{}]", markdown_inline(inner, ctx)));
                    i += 2 + end + 2;
                    continue;
                }
            }
        }
        if let Some(after_open) = rest.strip_prefix("<u>") {
            if let Some(end) = after_open.find("</u>") {
                let inner = &after_open[..end];
                flush(&mut buf, &mut out);
                out.push_str(&format!("#underline[{}]", markdown_inline(inner, ctx)));
                i += 3 + end + 4;
                continue;
            }
        }
        // Kod inline: `kod`
        if rest.starts_with('`') {
            if let Some(end) = rest[1..].find('`') {
                let inner = &rest[1..1 + end];
                if !inner.is_empty() {
                    flush(&mut buf, &mut out);
                    out.push_str(&format!("#raw({})", typst_string(inner)));
                    i += 1 + end + 1;
                    continue;
                }
            }
        }
        // Link: [tekst](https://adres)
        if rest.starts_with('[') {
            if let Some(mid) = rest.find("](") {
                if let Some(end) = rest[mid + 2..].find(')') {
                    let label = &rest[1..mid];
                    let url = &rest[mid + 2..mid + 2 + end];
                    if !label.is_empty() && !url.trim().is_empty() {
                        flush(&mut buf, &mut out);
                        out.push_str(&format!(
                            "#link({})[{}]",
                            typst_string(url.trim()),
                            markdown_inline(label, ctx)
                        ));
                        i += mid + 2 + end + 1;
                        continue;
                    }
                }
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

/// Dzieli wiersz tabeli Markdown na komórki.
fn split_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

/// Czy wiersz to separator tabeli Markdown (|---|---|).
fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') && !trimmed.contains('-') {
        return false;
    }
    let cells = split_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let core = cell.trim().trim_matches(':');
            !core.is_empty() && core.chars().all(|ch| ch == '-')
        })
}

/// Konwertuje tabelę Markdown na tabelę Typst.
fn table_to_typst(rows: &[Vec<String>], ctx: &InlineContext<'_>) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let mut cells = String::new();
    for (row_index, row) in rows.iter().enumerate() {
        let mut row_cells: Vec<String> = Vec::with_capacity(columns);
        for column in 0..columns {
            let content = row.get(column).map(String::as_str).unwrap_or("");
            row_cells.push(format!("[{}]", markdown_inline(content, ctx)));
        }
        let joined = row_cells.join(", ");
        if row_index == 0 {
            cells.push_str(&format!("table.header({joined}), "));
        } else {
            cells.push_str(&joined);
            cells.push_str(", ");
        }
    }
    format!(
        "#table(columns: {columns}, stroke: 0.5pt + luma(150), inset: 5pt, align: left, {cells})"
    )
}

/// Konwertuje treść Markdown (nagłówki, listy, tabele, formatowanie, zmienne) na Typst.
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

    let lines: Vec<&str> = text.lines().collect();
    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index].trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            index += 1;
            continue;
        }
        // Tabela: wiersz nagłówka + separator + wiersze danych.
        if trimmed.starts_with('|')
            && index + 1 < lines.len()
            && is_table_separator(lines[index + 1])
        {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            let mut rows: Vec<Vec<String>> = vec![split_table_row(trimmed)];
            index += 2;
            while index < lines.len() && lines[index].trim().starts_with('|') {
                rows.push(split_table_row(lines[index].trim()));
                index += 1;
            }
            groups.push(table_to_typst(&rows, ctx));
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push("#line(length: 100%, stroke: 0.5pt + luma(150))".to_string());
            index += 1;
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("### ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(3, content.trim(), ctx, base_font_pt));
            index += 1;
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("## ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(2, content.trim(), ctx, base_font_pt));
            index += 1;
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("# ") {
            flush_list(&mut list_items, &mut groups);
            flush_text(&mut text_lines, &mut groups);
            groups.push(heading(1, content.trim(), ctx, base_font_pt));
            index += 1;
            continue;
        }
        if let Some(content) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_text(&mut text_lines, &mut groups);
            list_items.push(format!("- {}", markdown_inline(content.trim(), ctx)));
            index += 1;
            continue;
        }
        // Lista numerowana: "1. tekst"
        if let Some((number, content)) = trimmed.split_once(". ") {
            if !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit()) {
                flush_text(&mut text_lines, &mut groups);
                list_items.push(format!("+ {}", markdown_inline(content.trim(), ctx)));
                index += 1;
                continue;
            }
        }
        flush_list(&mut list_items, &mut groups);
        text_lines.push(markdown_inline(trimmed, ctx));
        index += 1;
    }
    flush_list(&mut list_items, &mut groups);
    flush_text(&mut text_lines, &mut groups);
    groups.join("\n\n")
}

struct RenderContext<'a, 'b> {
    columns_by_id: &'a HashMap<&'a str, &'a Column>,
    columns_by_key: &'a HashMap<&'a str, &'a Column>,
    values: &'a Map<String, Value>,
    signatures: &'a HashMap<String, Vec<u8>>,
    inputs: &'b mut Dict,
    input_counter: &'b mut usize,
}

impl RenderContext<'_, '_> {
    /// Rejestruje bajty obrazu jako wejście Typst i zwraca klucz (\`sig_N\` / \`img_N\`).
    fn register_input(&mut self, prefix: &str, bytes: &[u8]) -> String {
        let key = format!("{prefix}_{}", self.input_counter);
        *self.input_counter += 1;
        self.inputs
            .insert(key.clone().into(), Bytes::new(bytes.to_vec()).into_value());
        key
    }
}

/// Dekoduje data URL obrazu (PNG/JPEG) i sprawdza, czy nagłówek bajtów zgadza się z typem MIME.
fn decode_image_data_url(source: &str) -> Option<Vec<u8>> {
    let (header, payload) = source.trim().split_once(',')?;
    let header = header.strip_prefix("data:")?;
    let mut parts = header.split(';');
    let mime = parts.next()?.trim().to_ascii_lowercase();
    if !parts.any(|part| part.eq_ignore_ascii_case("base64")) {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    let matches = match mime.as_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" | "image/jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        _ => false,
    };
    matches.then_some(bytes)
}

/// Szerokości kolumn Typst: podane mm normalizujemy do procentów szerokości tekstu.
/// Niepełna lista szerokości jest ignorowana - wtedy każda kolumna dostaje \`1fr\`.
fn table_columns(columns: usize, widths: &[f64]) -> String {
    let usable: Vec<f64> = widths
        .iter()
        .take(columns)
        .copied()
        .map(|width| clamp_num(width, 0.0, 500.0, 0.0))
        .collect();
    let total: f64 = usable.iter().sum();
    if usable.len() < columns || total <= 0.0 {
        return vec!["1fr"; columns].join(", ");
    }
    usable
        .iter()
        .map(|width| format!("{:.2}%", width / total * 100.0))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Renderuje tabelę X-kolumnową: pierwszy wiersz jako nagłówek (Markdown + zmienne).
#[allow(clippy::too_many_arguments)]
fn render_table(
    rows: &[Vec<String>],
    column_widths_mm: &[f64],
    header_background: Option<&str>,
    border_color: Option<&str>,
    border_width_pt: f64,
    striped: bool,
    cell_padding_pt: f64,
    font_size_pt: f64,
    ctx: &InlineContext<'_>,
) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let header_fill = header_background.and_then(typst_hex_color);
    let stroke_width = pt(clamp_num(border_width_pt, 0.0, 8.0, 0.5));
    let stroke = match border_color.and_then(typst_hex_color) {
        Some(hex) => format!("{stroke_width} + rgb(\"{hex}\")"),
        None => format!("{stroke_width} + luma(150)"),
    };
    let mut cells = String::new();
    // Nagłówek powtarza się, gdy tabela dzieli się na strony.
    if let Some(header) = rows.first() {
        cells.push_str("table.header(");
        for column in 0..columns {
            let rendered =
                markdown_inline(header.get(column).map(String::as_str).unwrap_or(""), ctx);
            let content = if rendered.trim().is_empty() {
                String::new()
            } else {
                format!("#strong[{rendered}]")
            };
            match &header_fill {
                Some(hex) => {
                    cells.push_str(&format!("table.cell(fill: rgb(\"{hex}\"))[{content}], "))
                }
                None => cells.push_str(&format!("[{content}], ")),
            }
        }
        cells.push_str("), ");
    }
    for (index, row) in rows.iter().skip(1).enumerate() {
        let striped_row = striped && index % 2 == 1;
        for column in 0..columns {
            let rendered = markdown_inline(row.get(column).map(String::as_str).unwrap_or(""), ctx);
            if striped_row {
                cells.push_str(&format!("table.cell(fill: luma(245))[{rendered}], "));
            } else {
                cells.push_str(&format!("[{rendered}], "));
            }
        }
    }
    format!(
        "#text(size: {})[#table(columns: ({}), stroke: {stroke}, inset: {}, align: left, {cells})]",
        pt(clamp_num(font_size_pt, 6.0, 48.0, 11.0)),
        table_columns(columns, column_widths_mm),
        pt(clamp_num(cell_padding_pt, 0.0, 30.0, 5.0)),
    )
}

/// Renderuje obraz z data URL; nieprawidłowe dane dają widoczną notkę zamiast błędu PDF.
fn render_image(
    source: &str,
    width_mm: f64,
    height_mm: Option<f64>,
    keep_aspect: bool,
    ctx: &mut RenderContext<'_, '_>,
) -> String {
    let Some(bytes) = decode_image_data_url(source) else {
        return "#text(fill: rgb(\"#b91c1c\"))[Nieprawidłowy obraz]".to_string();
    };
    let key = ctx.register_input("img", &bytes);
    let width = mm(clamp_num(width_mm, 5.0, 200.0, 70.0));
    // Przy zachowaniu proporcji podajemy tylko szerokość; wysokość łamie proporcje.
    let args = match (keep_aspect, height_mm) {
        (false, Some(height)) => format!(
            "width: {width}, height: {}",
            mm(clamp_num(height, 5.0, 300.0, 70.0))
        ),
        _ => format!("width: {width}"),
    };
    format!("#image(inputs.at({}), {args})", typst_string(&key))
}

fn align_wrap(align: Align, body: &str) -> String {
    let align_name = match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        // Justowanie w Typst ustawia się regułą akapitu, nie przez #align.
        Align::Justify => {
            return format!("#[\n#set par(justify: true)\n#align(left)[\n{body}\n]\n]")
        }
    };
    format!("#align({align_name})[\n{body}\n]")
}

fn pad_wrap(top_mm: f64, bottom_mm: f64, left_mm: f64, right_mm: f64, body: &str) -> String {
    format!(
        "#pad(top: {}, bottom: {}, left: {}, right: {})[\n{body}\n]",
        mm(top_mm),
        mm(bottom_mm),
        mm(left_mm),
        mm(right_mm)
    )
}

/// Argumenty marginesów strony dla `#set page(margin: ...)`.
fn page_margin_typst(margins: &PageMargins) -> String {
    format!(
        "(top: {}, bottom: {}, left: {}, right: {})",
        mm(clamp_num(margins.top_mm, 0.0, 100.0, 18.0)),
        mm(clamp_num(margins.bottom_mm, 0.0, 100.0, 18.0)),
        mm(clamp_num(margins.left_mm, 0.0, 100.0, 20.0)),
        mm(clamp_num(margins.right_mm, 0.0, 100.0, 20.0)),
    )
}

/// Marginesy bloku (góra/dół/lewo/prawo) ograniczone do bezpiecznego zakresu.
fn block_margins(top_mm: f64, bottom_mm: f64, left_mm: f64, right_mm: f64) -> (f64, f64, f64, f64) {
    (
        clamp_num(top_mm, 0.0, 80.0, 0.0),
        clamp_num(bottom_mm, 0.0, 80.0, 0.0),
        clamp_num(left_mm, 0.0, 80.0, 0.0),
        clamp_num(right_mm, 0.0, 80.0, 0.0),
    )
}

fn render_signature_visual(
    column: Option<&Column>,
    caption: &str,
    width_mm: f64,
    ctx: &mut RenderContext<'_, '_>,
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
        let key = ctx.register_input("sig", png);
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
    ctx: &mut RenderContext<'_, '_>,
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

/// Jedna strona dokumentu: dane wiersza i jego podpisy.
struct DocumentPage<'a> {
    values: &'a Map<String, Value>,
    signatures: &'a HashMap<String, Vec<u8>>,
}

/// Renderuje pojedynczy blok szablonu do fragmentu źródła Typst.
fn render_block(block: &Block, mut ctx: &mut RenderContext<'_, '_>) -> String {
    match block {
        Block::Markdown {
            text,
            align,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            font_size_pt,
            color,
            line_height,
            ..
        } => {
            let font = clamp_num(*font_size_pt, 6.0, 48.0, 11.0);
            let inline_ctx = InlineContext {
                columns_by_key: ctx.columns_by_key,
                values: ctx.values,
            };
            let body = markdown_to_typst(text, &inline_ctx, font);
            let body = if body.trim().is_empty() {
                "[]".to_string()
            } else {
                let mut args = format!("size: {}", pt(font));
                if let Some(hex) = color.as_deref().and_then(typst_hex_color) {
                    args.push_str(&format!(", fill: rgb(\"{hex}\")"));
                }
                let leading = 0.65 * clamp_num(*line_height, 0.6, 2.5, 1.0);
                format!("#text({args})[\n#set par(leading: {leading:.2}em)\n{body}\n]")
            };
            let (top, bottom, left, right) = block_margins(
                *margin_top_mm,
                *margin_bottom_mm,
                *margin_left_mm,
                *margin_right_mm,
            );
            pad_wrap(top, bottom, left, right, &align_wrap(*align, &body))
        }
        Block::Variable {
            column_id,
            label,
            align,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            font_size_pt,
            ..
        } => {
            let font = clamp_num(*font_size_pt, 6.0, 48.0, 11.0);
            let value = column_id
                .as_deref()
                .and_then(|id| ctx.columns_by_id.get(id).copied())
                .map(|col| display_value(col, ctx.values))
                .unwrap_or_default();
            let body = variable_body(label, &value, font);
            let (top, bottom, left, right) = block_margins(
                *margin_top_mm,
                *margin_bottom_mm,
                *margin_left_mm,
                *margin_right_mm,
            );
            pad_wrap(top, bottom, left, right, &align_wrap(*align, &body))
        }
        Block::Signature {
            column_id,
            caption,
            align,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            width_mm,
            ..
        } => {
            let column = column_id
                .as_deref()
                .and_then(|id| ctx.columns_by_id.get(id).copied());
            let width = clamp_num(*width_mm, 15.0, 160.0, 70.0);
            let visual = render_signature_visual(column, caption, width, &mut ctx, 9.0);
            let (top, bottom, left, right) = block_margins(
                *margin_top_mm,
                *margin_bottom_mm,
                *margin_left_mm,
                *margin_right_mm,
            );
            pad_wrap(top, bottom, left, right, &align_wrap(*align, &visual))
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
                0.0,
                0.0,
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
            margin_left_mm,
            margin_right_mm,
            font_size_pt,
            align,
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
            let body = format!(
                "#grid(columns: (1fr, 1fr), column-gutter: 12mm,\n[\n{left}\n],\n[\n{right}\n]\n)"
            );
            let (top, bottom, pad_left, pad_right) = block_margins(
                *margin_top_mm,
                *margin_bottom_mm,
                *margin_left_mm,
                *margin_right_mm,
            );
            pad_wrap(top, bottom, pad_left, pad_right, &align_wrap(*align, &body))
        }
        Block::Columns {
            columns,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            font_size_pt,
            gap_mm,
            align,
            ..
        } => {
            // Limit bezpieczeństwa: maksymalnie 12 kolumn, nadmiar obcinamy.
            let slots: Vec<_> = columns.iter().take(12).collect();
            if slots.is_empty() {
                String::new()
            } else {
                let font = clamp_num(*font_size_pt, 6.0, 36.0, 11.0);
                let mut cells: Vec<String> = Vec::with_capacity(slots.len());
                for slot in slots {
                    let column = slot
                        .column_id
                        .as_deref()
                        .and_then(|id| ctx.columns_by_id.get(id).copied());
                    let content = match column {
                        Some(column) => {
                            render_two_col_side(Some(column), &slot.caption, font, &mut ctx)
                        }
                        None if !slot.caption.trim().is_empty() => format!(
                            "#text(size: 8.5pt, fill: luma(90))[#{}]",
                            typst_string(slot.caption.trim())
                        ),
                        None => String::new(),
                    };
                    cells.push(format!("[\n{content}\n]"));
                }
                let column_spec = vec!["1fr"; cells.len()].join(", ");
                let gutter = mm(clamp_num(*gap_mm, 0.0, 60.0, 12.0));
                let body = format!(
                    "#grid(columns: ({column_spec}), column-gutter: {gutter},\n{}\n)",
                    cells.join(",\n")
                );
                let (top, bottom, left, right) = block_margins(
                    *margin_top_mm,
                    *margin_bottom_mm,
                    *margin_left_mm,
                    *margin_right_mm,
                );
                pad_wrap(top, bottom, left, right, &align_wrap(*align, &body))
            }
        }
        Block::Table {
            rows,
            column_widths_mm,
            header_background,
            border_color,
            border_width_pt,
            striped,
            cell_padding_pt,
            font_size_pt,
            align,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            ..
        } => {
            let inline_ctx = InlineContext {
                columns_by_key: ctx.columns_by_key,
                values: ctx.values,
            };
            let table = render_table(
                rows,
                column_widths_mm,
                header_background.as_deref(),
                border_color.as_deref(),
                *border_width_pt,
                *striped,
                *cell_padding_pt,
                *font_size_pt,
                &inline_ctx,
            );
            if table.is_empty() {
                String::new()
            } else {
                let (top, bottom, left, right) = block_margins(
                    *margin_top_mm,
                    *margin_bottom_mm,
                    *margin_left_mm,
                    *margin_right_mm,
                );
                pad_wrap(top, bottom, left, right, &align_wrap(*align, &table))
            }
        }
        Block::Image {
            source,
            width_mm,
            height_mm,
            keep_aspect,
            align,
            margin_top_mm,
            margin_bottom_mm,
            margin_left_mm,
            margin_right_mm,
            ..
        } => {
            let image = render_image(source, *width_mm, *height_mm, *keep_aspect, ctx);
            let (top, bottom, left, right) = block_margins(
                *margin_top_mm,
                *margin_bottom_mm,
                *margin_left_mm,
                *margin_right_mm,
            );
            pad_wrap(top, bottom, left, right, &align_wrap(*align, &image))
        }
        Block::Absolute {
            x_mm, y_mm, child, ..
        } => {
            let inner = render_block(child, ctx);
            format!(
                "#place(dx: {}, dy: {})[{}]",
                mm(clamp_num(*x_mm, -500.0, 500.0, 0.0)),
                mm(clamp_num(*y_mm, -500.0, 500.0, 0.0)),
                inner
            )
        }
    }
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
    render_pdf_pages(
        template,
        columns,
        &[DocumentPage { values, signatures }],
        None,
    )
}

/// Renderuje wielostronicowy PDF: jeden wiersz danych na stronę (z podziałem strony).
fn render_pdf_pages(
    template: &Template,
    columns: &[Column],
    pages: &[DocumentPage<'_>],
    fonts_dir: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let columns_by_id: HashMap<&str, &Column> =
        columns.iter().map(|c| (c.id.as_str(), c)).collect();
    let columns_by_key: HashMap<&str, &Column> =
        columns.iter().map(|c| (c.key.as_str(), c)).collect();
    let mut inputs = Dict::new();
    let mut input_counter = 0usize;

    let paper = match template.page_size {
        PageSize::A4 => "a4",
        PageSize::A5 => "a5",
    };
    let page_margins = page_margin_typst(&template.margins);
    let user_fonts = fonts_dir.map(load_user_fonts).unwrap_or_default();
    let font_family = resolve_font_family(template.font_family.as_deref(), &user_fonts);
    let font = typst_string(&font_family);
    let mut source = format!(
        "#import sys: inputs\n#set page(paper: \"{paper}\", margin: {page_margins})\n#set text(font: {font}, size: 11pt, lang: \"pl\")\n#set par(leading: 0.65em, spacing: 0.85em)\n#set list(indent: 4mm, body-indent: 2mm)\n\n"
    );

    for (page_index, page) in pages.iter().enumerate() {
        if page_index > 0 {
            source.push_str("#pagebreak()\n");
        }
        let mut ctx = RenderContext {
            columns_by_id: &columns_by_id,
            columns_by_key: &columns_by_key,
            values: page.values,
            signatures: page.signatures,
            inputs: &mut inputs,
            input_counter: &mut input_counter,
        };
        let mut below = String::new();
        let mut above = String::new();
        let mut flow = String::new();
        for block in &template.blocks {
            let rendered = render_block(block, &mut ctx);
            if rendered.is_empty() {
                continue;
            }
            // Warstwa Below ląduje przed treścią (pod tekstem), Above po niej (nad tekstem).
            let target = match block {
                Block::Absolute {
                    layer: Layer::Below,
                    ..
                } => &mut below,
                Block::Absolute {
                    layer: Layer::Above,
                    ..
                } => &mut above,
                _ => &mut flow,
            };
            target.push_str(&rendered);
            target.push_str("\n\n");
        }
        // Kolejność malowania: warstwa Below, treść strony, warstwa Above.
        source.push_str(&below);
        source.push_str(&flow);
        source.push_str(&above);
    }

    let engine = TypstEngine::builder()
        .main_file(source)
        .fonts(engine_fonts(&user_fonts))
        .build();
    let compiled = engine
        .compile_with_input::<Dict, PagedDocument>(inputs)
        .output;
    let document = compiled.map_err(|err| format!("Nie udało się wygenerować PDF: {err}"))?;
    let pdf = typst_pdf::pdf(&document, &Default::default())
        .map_err(|diagnostics| format!("Nie udało się wygenerować PDF: {diagnostics:?}"))?;
    Ok(pdf)
}

/// Wynik renderowania dokumentu: bajty PDF i liczba wierszy (stron).
pub struct RenderedDocument {
    pub pdf: Vec<u8>,
    pub rows: usize,
}

/// Wczytuje dane z bazy i renderuje PDF: jeden wiersz (\`record_id\`) albo wszystkie wiersze.
pub fn render_records_pdf(
    db: &Db,
    template_id: &str,
    record_id: Option<&str>,
    fonts_dir: Option<&Path>,
) -> Result<RenderedDocument, String> {
    let template = db.get_template(template_id)?;
    let columns = db.list_columns()?;
    let records = match record_id {
        Some(id) => vec![db.get_record(id)?],
        None => db.list_records()?,
    };
    if records.is_empty() {
        return Err("Brak wierszy do wygenerowania dokumentu.".to_string());
    }
    let rows = records.len();
    let mut data: Vec<(Map<String, Value>, HashMap<String, Vec<u8>>)> = Vec::with_capacity(rows);
    for record in records {
        let signatures = db
            .signature_blobs(&record.id)?
            .into_iter()
            .map(|(column_id, (png, _signed_at))| (column_id, png))
            .collect::<HashMap<_, _>>();
        data.push((record.values, signatures));
    }
    let pages: Vec<DocumentPage<'_>> = data
        .iter()
        .map(|(values, signatures)| DocumentPage { values, signatures })
        .collect();
    let pdf = render_pdf_pages(&template, &columns, &pages, fonts_dir)?;
    Ok(RenderedDocument { pdf, rows })
}

/// Wczytuje dane z bazy i renderuje PDF dla wskazanego wiersza i szablonu.
pub fn render_record_pdf(
    db: &Db,
    record_id: &str,
    template_id: &str,
    fonts_dir: Option<&Path>,
) -> Result<Vec<u8>, String> {
    Ok(render_records_pdf(db, template_id, Some(record_id), fonts_dir)?.pdf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{default_columns, Align, Block, ColumnSlot, Layer, PageSize, Template};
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
                    margin_left_mm: 0.0,
                    margin_right_mm: 0.0,
                    font_size_pt: 15.0,
                    color: None,
                    line_height: 1.0,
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
                    margin_left_mm: 0.0,
                    margin_right_mm: 0.0,
                    font_size_pt: 12.0,
                    color: Some("#1d4ed8".into()),
                    line_height: 1.25,
                },
                Block::Variable {
                    id: "v1".into(),
                    column_id: Some("ile".into()),
                    label: "Ilość: ".into(),
                    align: Align::Left,
                    margin_top_mm: 0.0,
                    margin_bottom_mm: 0.0,
                    margin_left_mm: 0.0,
                    margin_right_mm: 0.0,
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
                    margin_left_mm: 0.0,
                    margin_right_mm: 0.0,
                    font_size_pt: 11.0,
                    align: Align::Left,
                },
            ],
            margins: PageMargins::default(),
            font_family: None,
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
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            },
            Block::Signature {
                id: "sig".into(),
                column_id: Some("podpis".into()),
                caption: "Podpis".into(),
                align: Align::Right,
                margin_top_mm: 4.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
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
        let pdf = render_record_pdf(&db, &rec.id, &tpl.id, None).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 10_000);
        assert!(render_record_pdf(&db, "nieistnieje", &tpl.id, None).is_err());
        assert!(render_record_pdf(&db, &rec.id, "nieistnieje", None).is_err());
    }

    fn inline_ctx<'a>(
        columns: &'a [Column],
        values: &'a Map<String, Value>,
    ) -> (HashMap<&'a str, &'a Column>, &'a Map<String, Value>) {
        (
            columns.iter().map(|c| (c.key.as_str(), c)).collect(),
            values,
        )
    }

    #[test]
    fn inline_conversion_keeps_polish_characters_and_new_markup() {
        let columns = default_columns();
        let values = Map::new();
        let (by_key, values) = inline_ctx(&columns, &values);
        let ctx = InlineContext {
            columns_by_key: &by_key,
            values,
        };
        assert_eq!(markdown_inline("Żółć Gęślą Jaźń", &ctx), "Żółć Gęślą Jaźń");
        assert_eq!(markdown_inline("**ĄĆĘŁŃÓŚŹŻ**", &ctx), "*ĄĆĘŁŃÓŚŹŻ*");
        assert_eq!(markdown_inline("~~stare~~", &ctx), "#strike[stare]");
        assert_eq!(markdown_inline("++nowe++", &ctx), "#underline[nowe]");
        assert_eq!(markdown_inline("<u>tag</u>", &ctx), "#underline[tag]");
        assert_eq!(
            markdown_inline("{color:#f00}czerwony{/color}", &ctx),
            "#text(fill: rgb(\"#ff0000\"))[czerwony]"
        );
        assert_eq!(
            markdown_inline("[opis](https://example.com)", &ctx),
            "#link(\"https://example.com\")[opis]"
        );
        assert_eq!(markdown_inline("`kod`", &ctx), "#raw(\"kod\")");
    }

    #[test]
    fn markdown_table_becomes_typst_table() {
        let columns = default_columns();
        let values = Map::new();
        let (by_key, values) = inline_ctx(&columns, &values);
        let ctx = InlineContext {
            columns_by_key: &by_key,
            values,
        };
        let out = markdown_to_typst(
            "| Imię | Ilość |\n| --- | --- |\n| Żółć | 2 |\n| Gęślą | 3 |",
            &ctx,
            11.0,
        );
        assert!(out.contains("#table(columns: 2"), "{out}");
        assert!(out.contains("table.header([Imię], [Ilość])"), "{out}");
        assert!(out.contains("[Żółć], [2],"), "{out}");
        assert!(out.contains("[Gęślą], [3],"), "{out}");
    }

    #[test]
    fn rich_markdown_block_renders_pdf() {
        let mut template = sample_template();
        template.blocks = vec![Block::Markdown {
            id: "rich".into(),
            text: "| Imię | Ilość |\n| --- | --- |\n| Żółć | 2 |\n\n++podkreślenie++ i ~~przekreślenie~~ i {color:#c0392b}czerwony{/color} oraz <u>tag</u> i `kod`\n\n1. pierwszy\n2. drugi".into(),
            align: Align::Left,
            margin_top_mm: 0.0,
            margin_bottom_mm: 0.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
            font_size_pt: 11.0,
            color: Some("#111827".into()),
            line_height: 1.25,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 3_000);
    }

    #[test]
    fn multi_record_document_has_one_page_per_row() {
        let db = Db::open_in_memory().unwrap();
        let r1 = db.create_record(None, true).unwrap();
        let _r2 = db.create_record(None, true).unwrap();
        let mut vals = Map::new();
        vals.insert("imie".into(), json!("Łucja"));
        vals.insert("nazwisko".into(), json!("Żółć"));
        db.update_record(&r1.id, vals).unwrap();
        let tpl = db.list_templates().unwrap().into_iter().next().unwrap();
        let single = render_records_pdf(&db, &tpl.id, Some(&r1.id), None).unwrap();
        let all = render_records_pdf(&db, &tpl.id, None, None).unwrap();
        assert_eq!(single.rows, 1);
        assert_eq!(all.rows, 2);
        assert!(all.pdf.starts_with(b"%PDF-"));
        assert!(
            all.pdf.len() > single.pdf.len(),
            "dokument z 2 wierszy powinien być większy (2 strony): {} vs {}",
            all.pdf.len(),
            single.pdf.len()
        );
    }

    #[test]
    fn escape_markup_skips_carriage_return_without_dangling_backslash() {
        assert_eq!(escape_markup("a\rb#c"), "ab\\#c");
    }

    #[test]
    fn variable_block_emits_single_typst_string() {
        assert_eq!(
            variable_body("Ilość: ", "2", 11.0),
            "#text(size: 11.00pt)[#\"Ilość: 2\"]"
        );
        let mut template = sample_template();
        template.blocks = vec![Block::Variable {
            id: "v1".into(),
            column_id: Some("ile".into()),
            label: "Ilość: ".into(),
            align: Align::Left,
            margin_top_mm: 0.0,
            margin_bottom_mm: 0.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
            font_size_pt: 11.0,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z blokiem zmiennej");
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn pdf_table_block_with_polish_cells_and_variables() {
        let mut template = sample_template();
        template.blocks = vec![Block::Table {
            id: "t1".into(),
            rows: vec![
                vec!["Imię".into(), "Nazwisko".into(), "Ilość".into()],
                vec!["Żółć".into(), "Gęślą **{{imie}}**".into(), "{{ile}}".into()],
                vec!["Łęcka".into(), "Jaźń".into(), "3".into()],
            ],
            column_widths_mm: vec![60.0, 70.0, 40.0],
            header_background: Some("#e5e7eb".into()),
            border_color: Some("#111827".into()),
            border_width_pt: 0.5,
            striped: true,
            cell_padding_pt: 4.0,
            font_size_pt: 10.0,
            align: Align::Center,
            margin_top_mm: 2.0,
            margin_bottom_mm: 2.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z tabelą X-kolumnową");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 3_000, "PDF tabeli nie powinien być pusty");
    }

    #[test]
    fn pdf_image_block_from_png_data_url() {
        let data_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(sample_signature_png())
        );
        let mut template = sample_template();
        template.blocks = vec![Block::Image {
            id: "img1".into(),
            source: data_url,
            width_mm: 50.0,
            height_mm: Some(20.0),
            keep_aspect: false,
            align: Align::Center,
            margin_top_mm: 0.0,
            margin_bottom_mm: 2.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z obrazem PNG");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 2_000);

        // Uszkodzony data URL nie wywraca renderowania.
        template.blocks = vec![Block::Image {
            id: "img2".into(),
            source: "data:image/png;base64,AAAA".into(),
            width_mm: 40.0,
            height_mm: None,
            keep_aspect: true,
            align: Align::Left,
            margin_top_mm: 0.0,
            margin_bottom_mm: 0.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z nieprawidłowym obrazem");
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn pdf_absolute_blocks_in_below_and_above_layers() {
        let child = |id: &str, text: &str| {
            Box::new(Block::Markdown {
                id: id.into(),
                text: text.into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            })
        };
        let mut template = sample_template();
        template.blocks = vec![
            Block::Absolute {
                id: "warstwa-dolna".into(),
                x_mm: 10.0,
                y_mm: 15.0,
                layer: Layer::Below,
                child: child("dolna", "Pod tekstem: **Żółć**"),
            },
            Block::Markdown {
                id: "tresc".into(),
                text: "Treść strony".into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            },
            Block::Absolute {
                id: "warstwa-gorna".into(),
                x_mm: 20.0,
                y_mm: 240.0,
                layer: Layer::Above,
                child: child("gorna", "Nad tekstem: {{nazwisko}}"),
            },
        ];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z elementami Absolute");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 3_000);
    }

    #[test]
    fn pdf_columns_block_with_three_and_five_columns() {
        let ids = ["imie", "nazwisko", "ile", "kiedy", "podpis"];
        for count in [3usize, 5] {
            let mut template = sample_template();
            template.blocks = vec![Block::Columns {
                id: "kolumny".into(),
                columns: (0..count)
                    .map(|index| ColumnSlot {
                        column_id: Some(ids[index].to_string()),
                        caption: format!("Kolumna {}", index + 1),
                    })
                    .collect(),
                margin_top_mm: 2.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 10.0,
                gap_mm: 4.0,
                align: Align::Left,
            }];
            let mut signatures = HashMap::new();
            signatures.insert("podpis".to_string(), sample_signature_png());
            let pdf = render_pdf(&template, &default_columns(), &sample_values(), &signatures)
                .unwrap_or_else(|err| panic!("PDF {count} kolumn: {err}"));
            assert!(pdf.starts_with(b"%PDF-"));
            assert!(
                pdf.len() > 3_000,
                "PDF {count} kolumn nie powinien być pusty (rozmiar: {})",
                pdf.len()
            );
        }
    }

    #[test]
    fn pdf_justified_paragraph() {
        let out = align_wrap(Align::Justify, "Treść akapitu");
        assert!(out.contains("#set par(justify: true)"), "{out}");
        assert!(out.contains("#align(left)"), "{out}");

        let mut template = sample_template();
        template.blocks = vec![Block::Markdown {
            id: "justowany".into(),
            text: "Żółć gęślą jaźń. Łódź ćma źdźbło. ".repeat(12),
            align: Align::Justify,
            margin_top_mm: 0.0,
            margin_bottom_mm: 0.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
            font_size_pt: 11.0,
            color: None,
            line_height: 1.2,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z justowanym akapitem");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 3_000);
    }

    #[test]
    fn pdf_custom_page_margins_and_block_indent() {
        let margins = PageMargins {
            top_mm: 10.0,
            bottom_mm: 12.0,
            left_mm: 5.0,
            right_mm: 7.0,
        };
        let page_margins = page_margin_typst(&margins);
        assert!(page_margins.contains("top: 10.00mm"), "{page_margins}");
        assert!(page_margins.contains("bottom: 12.00mm"), "{page_margins}");
        assert!(page_margins.contains("left: 5.00mm"), "{page_margins}");
        assert!(page_margins.contains("right: 7.00mm"), "{page_margins}");

        let pad = pad_wrap(1.0, 2.0, 8.0, 4.0, "Treść");
        assert!(pad.contains("left: 8.00mm"), "{pad}");
        assert!(pad.contains("right: 4.00mm"), "{pad}");

        let mut template = sample_template();
        template.margins = margins;
        template.blocks = vec![Block::Markdown {
            id: "wciecie".into(),
            text: "Akapit z wcięciem poziomym oraz polskimi znakami: Żółć Gęślą Jaźń.".into(),
            align: Align::Justify,
            margin_top_mm: 1.0,
            margin_bottom_mm: 1.0,
            margin_left_mm: 8.0,
            margin_right_mm: 4.0,
            font_size_pt: 11.0,
            color: None,
            line_height: 1.0,
        }];
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .expect("PDF z niestandardowymi marginesami");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.len() > 3_000);
    }

    #[test]
    fn columns_block_json_uses_defaults() {
        let block: Block =
            serde_json::from_value(json!({ "kind": "columns", "id": "c1" })).unwrap();
        match block {
            Block::Columns {
                columns,
                margin_top_mm,
                margin_bottom_mm,
                font_size_pt,
                gap_mm,
                align,
                ..
            } => {
                assert!(columns.is_empty());
                assert_eq!(margin_top_mm, 0.0);
                assert_eq!(margin_bottom_mm, 0.0);
                assert_eq!(font_size_pt, 11.0);
                assert_eq!(gap_mm, 12.0);
                assert_eq!(align, Align::Left);
            }
            other => panic!("oczekiwano columns, jest: {other:?}"),
        }
    }

    fn font_template(font_family: Option<&str>) -> Template {
        let mut template = sample_template();
        template.font_family = font_family.map(str::to_string);
        template.blocks = vec![Block::Markdown {
            id: "m".into(),
            text: "Zażółć gęślą jaźń: ąćęłńóśźż ĄĆĘŁŃÓŚŹŻ".into(),
            align: Align::Left,
            margin_top_mm: 0.0,
            margin_bottom_mm: 0.0,
            margin_left_mm: 0.0,
            margin_right_mm: 0.0,
            font_size_pt: 11.0,
            color: None,
            line_height: 1.0,
        }];
        template
    }

    #[test]
    fn pdf_renders_every_builtin_font_family_with_polish_characters() {
        for family in BUILTIN_FONT_FAMILIES {
            let template = font_template(Some(family.name));
            let pdf = render_pdf(
                &template,
                &default_columns(),
                &sample_values(),
                &HashMap::new(),
            )
            .unwrap_or_else(|err| panic!("{}: {err}", family.name));
            assert!(pdf.starts_with(b"%PDF-"), "{}: nagłówek %PDF", family.name);
            assert!(pdf.len() > 5_000, "{}: pusty PDF", family.name);
        }
    }

    #[test]
    fn unknown_font_family_falls_back_to_noto_sans() {
        let template = font_template(Some("Nieistniejąca Rodzina"));
        let pdf = render_pdf(
            &template,
            &default_columns(),
            &sample_values(),
            &HashMap::new(),
        )
        .unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(
            resolve_font_family(Some("Nieistniejąca Rodzina"), &[]),
            DEFAULT_FONT_FAMILY
        );
        assert_eq!(resolve_font_family(None, &[]), DEFAULT_FONT_FAMILY);
    }

    #[test]
    fn font_data_validation_rejects_garbage_and_accepts_headers() {
        assert!(is_font_data(&[0x00, 0x01, 0x00, 0x00, 0x00]));
        assert!(is_font_data(b"OTTO...."));
        assert!(is_font_data(b"ttcf...."));
        assert!(is_font_data(b"true...."));
        assert!(!is_font_data(b"\x89PNG\r\n\x1a\n"));
        assert!(!is_font_data(b"<html>"));
        assert!(!is_font_data(&[]));
    }

    #[test]
    fn user_fonts_load_from_directory_with_family_from_file_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Moja Czcionka-Bold.ttf"), FONT_LATO_REGULAR).unwrap();
        std::fs::write(dir.path().join("Zepsuta.ttf"), b"nie font").unwrap();
        std::fs::write(dir.path().join("notatka.txt"), b"tekst").unwrap();
        let fonts = load_user_fonts(dir.path());
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].0, "Moja Czcionka");
        assert_eq!(fonts[0].1, FONT_LATO_REGULAR);
        assert!(load_user_fonts(&dir.path().join("brak")).is_empty());
        assert_eq!(family_from_file_name("Lato-Regular.ttf"), "Lato");
        assert_eq!(
            family_from_file_name("PT_Serif_Bold_Italic.otf"),
            "PT Serif"
        );
        assert_eq!(family_from_file_name("NotoSans-BoldItalic.ttf"), "NotoSans");
    }

    #[test]
    fn old_template_json_deserializes_with_defaults() {
        let legacy = json!({
            "name": "Stary szablon",
            "pageSize": "a4",
            "blocks": [
                { "kind": "markdown", "id": "m1", "text": "Stara treść" },
                { "kind": "table", "id": "t1", "rows": [["A", "B"], ["1", "2"]] },
                { "kind": "image", "id": "i1", "source": "" },
                {
                    "kind": "absolute",
                    "id": "a1",
                    "child": { "kind": "markdown", "id": "m2", "text": "Dziecko" }
                }
            ]
        });
        let template: Template = serde_json::from_value(legacy).expect("stary JSON szablonu");
        assert_eq!(template.page_size, PageSize::A4);
        assert_eq!(template.blocks.len(), 4);
        match &template.blocks[1] {
            Block::Table {
                column_widths_mm,
                border_width_pt,
                striped,
                cell_padding_pt,
                font_size_pt,
                ..
            } => {
                assert!(column_widths_mm.is_empty());
                assert_eq!(*border_width_pt, 0.5);
                assert!(!striped);
                assert_eq!(*cell_padding_pt, 5.0);
                assert_eq!(*font_size_pt, 11.0);
            }
            other => panic!("oczekiwano tabeli, jest: {other:?}"),
        }
        match &template.blocks[2] {
            Block::Image {
                width_mm,
                height_mm,
                keep_aspect,
                ..
            } => {
                assert_eq!(*width_mm, 70.0);
                assert!(height_mm.is_none());
                assert!(*keep_aspect);
            }
            other => panic!("oczekiwano obrazu, jest: {other:?}"),
        }
        match &template.blocks[3] {
            Block::Absolute {
                x_mm, y_mm, layer, ..
            } => {
                assert_eq!(*x_mm, 0.0);
                assert_eq!(*y_mm, 0.0);
                assert_eq!(*layer, Layer::Above);
            }
            other => panic!("oczekiwano absolute, jest: {other:?}"),
        }
    }
}
