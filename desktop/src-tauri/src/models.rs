//! Modele domenowe współdzielone przez backend, bazę i frontend.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Typ kolumny tabeli.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColumnType {
    Text,
    Number,
    Date,
    Datetime,
    Boolean,
    Signature,
    Formula,
}

impl ColumnType {
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnType::Text => "text",
            ColumnType::Number => "number",
            ColumnType::Date => "date",
            ColumnType::Datetime => "datetime",
            ColumnType::Boolean => "boolean",
            ColumnType::Signature => "signature",
            ColumnType::Formula => "formula",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "text" => Ok(ColumnType::Text),
            "number" => Ok(ColumnType::Number),
            "date" => Ok(ColumnType::Date),
            "datetime" => Ok(ColumnType::Datetime),
            "boolean" => Ok(ColumnType::Boolean),
            "signature" => Ok(ColumnType::Signature),
            "formula" => Ok(ColumnType::Formula),
            other => Err(format!("Nieznany typ kolumny: {other}")),
        }
    }
}

/// Kolumna tabeli danych.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: String,
    pub key: String,
    pub label: String,
    pub col_type: ColumnType,
    pub position: i64,
    pub required: bool,
    /// Formuła dla kolumn typu \`formula\` (np. \`{{ile}} * 2\` albo \`SUM({{ile}})\`).
    #[serde(default)]
    pub formula: Option<String>,
    /// Identyfikator tabeli (katalogu), do której należy kolumna.
    #[serde(default)]
    pub table_id: String,
}

/// Zapisany podpis (PNG) w wierszu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInfo {
    pub record_id: String,
    pub column_id: String,
    pub signed_at: String,
    /// Obraz PNG zakodowany jako `data:image/png;base64,...` (do podglądu w UI).
    pub data_url: String,
}

/// Wiersz tabeli wraz z podpisami.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    /// Wartości komórek: identyfikator kolumny -> wartość JSON (string/number/bool).
    pub values: Map<String, Value>,
    /// Podpisy: identyfikator kolumny -> informacje o podpisie.
    pub signatures: std::collections::HashMap<String, SignatureInfo>,
    /// Wiersz oznaczony jako ukończony (pozostaje w tabeli, tylko wyciszony w UI).
    #[serde(default)]
    pub done: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Wyrównanie zawartości bloku dokumentu.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// Warstwa elementu swobodnie pozycjonowanego względem treści strony.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    /// Nad treścią dokumentu (rysowany po tekście).
    #[default]
    Above,
    /// Pod treścią dokumentu (rysowany przed tekstem).
    Below,
}

fn default_font_size() -> f64 {
    11.0
}

fn default_sig_width() -> f64 {
    70.0
}

fn default_spacer_height() -> f64 {
    10.0
}

fn default_line_height() -> f64 {
    1.0
}

fn default_border_width() -> f64 {
    0.5
}

fn default_cell_padding() -> f64 {
    5.0
}

fn default_image_width() -> f64 {
    70.0
}

fn default_keep_aspect() -> bool {
    true
}

fn default_gap_mm() -> f64 {
    12.0
}

fn default_margin_top() -> f64 {
    18.0
}

fn default_margin_bottom() -> f64 {
    18.0
}

fn default_margin_left() -> f64 {
    20.0
}

fn default_margin_right() -> f64 {
    20.0
}

/// Marginesy strony dokumentu w mm.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PageMargins {
    #[serde(default = "default_margin_top")]
    pub top_mm: f64,
    #[serde(default = "default_margin_bottom")]
    pub bottom_mm: f64,
    #[serde(default = "default_margin_left")]
    pub left_mm: f64,
    #[serde(default = "default_margin_right")]
    pub right_mm: f64,
}

impl Default for PageMargins {
    fn default() -> Self {
        Self {
            top_mm: default_margin_top(),
            bottom_mm: default_margin_bottom(),
            left_mm: default_margin_left(),
            right_mm: default_margin_right(),
        }
    }
}

/// Kolumna bloku układu: opcjonalne źródło danych i podpis.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnSlot {
    #[serde(default)]
    pub column_id: Option<String>,
    #[serde(default)]
    pub caption: String,
}

/// Blok szablonu dokumentu (kreator drag & drop).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Block {
    Markdown {
        id: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
        #[serde(default = "default_font_size")]
        font_size_pt: f64,
        /// Kolor tekstu w formacie \`#rrggbb\` (brak = domyślny kolor dokumentu).
        #[serde(default)]
        color: Option<String>,
        /// Interlinia jako mnożnik (1.0 = domyślna).
        #[serde(default = "default_line_height")]
        line_height: f64,
    },
    Variable {
        id: String,
        #[serde(default)]
        column_id: Option<String>,
        #[serde(default)]
        label: String,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
        #[serde(default = "default_font_size")]
        font_size_pt: f64,
    },
    Signature {
        id: String,
        #[serde(default)]
        column_id: Option<String>,
        #[serde(default)]
        caption: String,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
        #[serde(default = "default_sig_width")]
        width_mm: f64,
    },
    Spacer {
        id: String,
        #[serde(default = "default_spacer_height")]
        height_mm: f64,
    },
    Separator {
        id: String,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
    },
    Columns2 {
        id: String,
        #[serde(default)]
        left_column_id: Option<String>,
        #[serde(default)]
        right_column_id: Option<String>,
        #[serde(default)]
        left_caption: String,
        #[serde(default)]
        right_caption: String,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
        #[serde(default = "default_font_size")]
        font_size_pt: f64,
        #[serde(default)]
        align: Align,
    },
    /// Układ dowolnej liczby kolumn (1..12) z odstępem i wspólnym rozmiarem fontu.
    Columns {
        id: String,
        #[serde(default)]
        columns: Vec<ColumnSlot>,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
        #[serde(default = "default_font_size")]
        font_size_pt: f64,
        #[serde(default = "default_gap_mm")]
        gap_mm: f64,
        #[serde(default)]
        align: Align,
    },
    /// Tabela X-kolumnowa. Pierwszy wiersz to nagłówek, komórki obsługują Markdown i \`{{zmienne}}\`.
    Table {
        id: String,
        /// Wiersze tabeli (pierwszy wiersz = nagłówek).
        #[serde(default)]
        rows: Vec<Vec<String>>,
        /// Szerokości kolumn w mm (pusta = równe szerokości).
        #[serde(default)]
        column_widths_mm: Vec<f64>,
        /// Tło nagłówka \`#rrggbb\` (brak = bez wypełnienia).
        #[serde(default)]
        header_background: Option<String>,
        /// Kolor obramowania \`#rrggbb\` (brak = domyślna szarość).
        #[serde(default)]
        border_color: Option<String>,
        #[serde(default = "default_border_width")]
        border_width_pt: f64,
        /// Naprzemienne tło wierszy danych.
        #[serde(default)]
        striped: bool,
        #[serde(default = "default_cell_padding")]
        cell_padding_pt: f64,
        #[serde(default = "default_font_size")]
        font_size_pt: f64,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
    },
    /// Obraz wgrywany z komputera (data URL PNG/JPEG).
    Image {
        id: String,
        /// \`data:image/png;base64,...\` albo \`data:image/jpeg;base64,...\`.
        #[serde(default)]
        source: String,
        #[serde(default = "default_image_width")]
        width_mm: f64,
        /// Wysokość w mm (brak = zachowaj proporcje szerokości).
        #[serde(default)]
        height_mm: Option<f64>,
        #[serde(default = "default_keep_aspect")]
        keep_aspect: bool,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        margin_top_mm: f64,
        #[serde(default)]
        margin_bottom_mm: f64,
        #[serde(default)]
        margin_left_mm: f64,
        #[serde(default)]
        margin_right_mm: f64,
    },
    /// Element swobodnie pozycjonowany względem treści strony (warstwa pod lub nad tekstem).
    Absolute {
        id: String,
        #[serde(default)]
        x_mm: f64,
        #[serde(default)]
        y_mm: f64,
        #[serde(default)]
        layer: Layer,
        /// Zawartość elementu (dowolny blok).
        child: Box<Block>,
    },
}

impl Block {
    /// Identyfikator bloku. Dla \`Absolute\` zwracamy id samego bloku (nie id dziecka),
    /// bo element pozycjonowany jest adresowany niezależnie od swojej zawartości.
    pub fn id(&self) -> &str {
        match self {
            Block::Markdown { id, .. }
            | Block::Variable { id, .. }
            | Block::Signature { id, .. }
            | Block::Spacer { id, .. }
            | Block::Separator { id, .. }
            | Block::Columns2 { id, .. }
            | Block::Columns { id, .. }
            | Block::Table { id, .. }
            | Block::Image { id, .. }
            | Block::Absolute { id, .. } => id,
        }
    }
}

/// Rozmiar strony dokumentu.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PageSize {
    A4,
    A5,
}

/// Szablon dokumentu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub page_size: PageSize,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub margins: PageMargins,
    /// Rodzina czcionki dokumentu (brak = „Noto Sans”).
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

/// Wyświetlana reprezentacja wartości komórki (PDF, eksport, podgląd).
pub fn display_value(col: &Column, values: &Map<String, Value>) -> String {
    let Some(value) = values.get(&col.id) else {
        return String::new();
    };
    match value {
        Value::Null => String::new(),
        Value::String(s) => match col.col_type {
            ColumnType::Datetime => s.replace('T', " "),
            _ => s.clone(),
        },
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.abs() < 1e15 {
                    format!("{}", f as i64)
                } else {
                    format!("{f}")
                }
            } else {
                n.to_string()
            }
        }
        Value::Bool(b) => match col.col_type {
            ColumnType::Boolean => {
                if *b {
                    "tak".to_string()
                } else {
                    "nie".to_string()
                }
            }
            _ => b.to_string(),
        },
        other => other.to_string(),
    }
}

/// Zamienia polskie znaki i znaki specjalne etykiety na klucz-kolumny (slug).
pub fn slugify_label(label: &str) -> String {
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in label.trim().chars() {
        let mapped: Option<char> = match ch.to_lowercase().next().unwrap_or(ch) {
            'ą' => Some('a'),
            'ć' => Some('c'),
            'ę' => Some('e'),
            'ł' => Some('l'),
            'ń' => Some('n'),
            'ó' => Some('o'),
            'ś' => Some('s'),
            'ź' | 'ż' => Some('z'),
            c if c.is_ascii_alphanumeric() => Some(c),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                last_underscore = false;
            }
            None => {
                if !out.is_empty() && !last_underscore {
                    out.push('_');
                    last_underscore = true;
                }
            }
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "kolumna".to_string()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("k_{trimmed}")
    } else {
        trimmed
    }
}

/// Katalog (tabela danych) - wiele niezależnych tabel w jednej bazie.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Domyślne kolumny tworzone przy pierwszym uruchomieniu.
pub fn default_columns() -> Vec<Column> {
    vec![
        Column {
            id: "imie".into(),
            key: "imie".into(),
            label: "Imię".into(),
            col_type: ColumnType::Text,
            position: 0,
            required: false,
            formula: None,
            table_id: String::new(),
        },
        Column {
            id: "nazwisko".into(),
            key: "nazwisko".into(),
            label: "Nazwisko".into(),
            col_type: ColumnType::Text,
            position: 1,
            required: false,
            formula: None,
            table_id: String::new(),
        },
        Column {
            id: "ile".into(),
            key: "ile".into(),
            label: "Ile".into(),
            col_type: ColumnType::Number,
            position: 2,
            required: false,
            formula: None,
            table_id: String::new(),
        },
        Column {
            id: "kiedy".into(),
            key: "kiedy".into(),
            label: "Kiedy".into(),
            col_type: ColumnType::Date,
            position: 3,
            required: false,
            formula: None,
            table_id: String::new(),
        },
        Column {
            id: "podpis".into(),
            key: "podpis".into(),
            label: "Podpis".into(),
            col_type: ColumnType::Signature,
            position: 4,
            required: false,
            formula: None,
            table_id: String::new(),
        },
    ]
}

/// Domyślny szablon „Potwierdzenie wydania opłatka”.
pub fn default_template() -> Template {
    Template {
        id: "potwierdzenie-wydania-oplatka".into(),
        name: "Potwierdzenie wydania opłatka".into(),
        page_size: PageSize::A4,
        font_family: None,
        blocks: vec![
            Block::Markdown {
                id: "blok-tytul".into(),
                text: "# Potwierdzenie wydania opłatka".into(),
                align: Align::Center,
                margin_top_mm: 0.0,
                margin_bottom_mm: 4.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 16.0,
                color: None,
                line_height: 1.0,
            },
            Block::Markdown {
                id: "blok-tresc".into(),
                text: "Ja, niżej podpisany(a), potwierdzam odbiór opłatka.".into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 2.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            },
            Block::Markdown {
                id: "blok-osoba".into(),
                text: "Imię i nazwisko: **{{imie}} {{nazwisko}}**".into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            },
            Block::Markdown {
                id: "blok-ilosc".into(),
                text: "Ilość: **{{ile}}** szt.".into(),
                align: Align::Left,
                margin_top_mm: 0.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                color: None,
                line_height: 1.0,
            },
            Block::Spacer {
                id: "blok-odstep".into(),
                height_mm: 14.0,
            },
            Block::Columns2 {
                id: "blok-kolumny".into(),
                left_column_id: Some("kiedy".into()),
                right_column_id: Some("podpis".into()),
                left_caption: "Data wydania".into(),
                right_caption: "Podpis odbiorcy".into(),
                margin_top_mm: 2.0,
                margin_bottom_mm: 0.0,
                margin_left_mm: 0.0,
                margin_right_mm: 0.0,
                font_size_pt: 11.0,
                align: Align::Left,
            },
        ],
        margins: PageMargins::default(),
        updated_at: String::new(),
    }
}
