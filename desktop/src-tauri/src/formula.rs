//! Prosty ewaluator formuł dla kolumn typu „formuła” (podstawy jak w arkuszu).
//!
//! Składnia:
//! - `{{klucz}}` — wartość kolumny w bieżącym wierszu,
//! - liczby, tekst w cudzysłowach, `+ - * / ( )`,
//! - `SUM({{k}})`, `AVG({{k}})`, `MIN({{k}})`, `MAX({{k}})`, `COUNT({{k}})` — agregaty po wszystkich wierszach,
//! - `ROUND(wyrażenie, cyfry)`.
//!
//! Przykłady: `{{ile}} * 2`, `SUM({{ile}})`, `{{imie}} + " " + {{nazwisko}}`, `ROUND({{ile}} / 3, 2)`.

use serde_json::{Map, Value};

use crate::models::Column;

/// Kontekst obliczenia: kolumny, wartości bieżącego wiersza i wszystkie wiersze (dla agregatów).
pub struct FormulaContext<'a> {
    pub columns: &'a [Column],
    pub row_values: &'a Map<String, Value>,
    pub all_rows: &'a [Map<String, Value>],
}

#[derive(Debug, Clone, PartialEq)]
enum FormulaValue {
    Number(f64),
    Text(String),
    Empty,
}

impl FormulaValue {
    fn as_number(&self) -> f64 {
        match self {
            FormulaValue::Number(n) => *n,
            FormulaValue::Text(text) => text.trim().replace(',', ".").parse().unwrap_or(0.0),
            FormulaValue::Empty => 0.0,
        }
    }

    fn as_text(&self) -> String {
        match self {
            FormulaValue::Number(n) => format_number(*n),
            FormulaValue::Text(text) => text.clone(),
            FormulaValue::Empty => String::new(),
        }
    }

    fn into_json(self) -> Value {
        match self {
            FormulaValue::Number(n) => {
                if n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_992.0 {
                    Value::Number(serde_json::Number::from(n as i64))
                } else {
                    serde_json::Number::from_f64(n)
                        .map(Value::Number)
                        .unwrap_or(Value::Null)
                }
            }
            FormulaValue::Text(text) => Value::String(text),
            FormulaValue::Empty => Value::Null,
        }
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let text = format!("{n:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    Reference(String),
    Identifier(String),
    Plus,
    Minus,
    Star,
    Slash,
    Comma,
    LeftParen,
    RightParen,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            c if c.is_whitespace() => i += 1,
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LeftParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RightParen);
                i += 1;
            }
            '"' => {
                let mut j = i + 1;
                let mut text = String::new();
                while j < chars.len() && chars[j] != '"' {
                    text.push(chars[j]);
                    j += 1;
                }
                if j >= chars.len() {
                    return Err("Nie zamknięty tekst w formule.".to_string());
                }
                tokens.push(Token::Text(text));
                i = j + 1;
            }
            '{' if i + 1 < chars.len() && chars[i + 1] == '{' => {
                let mut j = i + 2;
                let mut key = String::new();
                while j + 1 < chars.len() && !(chars[j] == '}' && chars[j + 1] == '}') {
                    key.push(chars[j]);
                    j += 1;
                }
                if j + 1 >= chars.len() {
                    return Err("Nie zamknięta zmienna {{...}} w formule.".to_string());
                }
                tokens.push(Token::Reference(key.trim().to_string()));
                i = j + 2;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let mut j = i;
                let mut text = String::new();
                while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                    text.push(chars[j]);
                    j += 1;
                }
                let number: f64 = text
                    .parse()
                    .map_err(|_| format!("Nieprawidłowa liczba w formule: {text}"))?;
                tokens.push(Token::Number(number));
                i = j;
            }
            c if c.is_alphabetic() || c == '_' => {
                let mut j = i;
                let mut text = String::new();
                while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                    text.push(chars[j]);
                    j += 1;
                }
                tokens.push(Token::Identifier(text.to_uppercase()));
                i = j;
            }
            other => return Err(format!("Nieznany znak w formule: {other}")),
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    ctx: &'a FormulaContext<'a>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        match self.next() {
            Some(token) if &token == expected => Ok(()),
            _ => Err("Nieprawidłowa składnia formuły: brak nawiasu.".to_string()),
        }
    }

    fn parse_expression(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_term()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => Token::Plus,
                Some(Token::Minus) => Token::Minus,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_term()?;
            left = match op {
                Token::Plus => match (left, right) {
                    (FormulaValue::Text(a), b) => FormulaValue::Text(a + &b.as_text()),
                    (a, FormulaValue::Text(b)) => FormulaValue::Text(a.as_text() + &b),
                    (a, b) => FormulaValue::Number(a.as_number() + b.as_number()),
                },
                Token::Minus => FormulaValue::Number(left.as_number() - right.as_number()),
                _ => unreachable!(),
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<FormulaValue, String> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => Token::Star,
                Some(Token::Slash) => Token::Slash,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_factor()?;
            left = match op {
                Token::Star => FormulaValue::Number(left.as_number() * right.as_number()),
                Token::Slash => {
                    let divisor = right.as_number();
                    if divisor == 0.0 {
                        return Err("Dzielenie przez zero w formule.".to_string());
                    }
                    FormulaValue::Number(left.as_number() / divisor)
                }
                _ => unreachable!(),
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<FormulaValue, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(FormulaValue::Number(n)),
            Some(Token::Text(text)) => Ok(FormulaValue::Text(text)),
            Some(Token::Reference(key)) => Ok(self.reference(&key)),
            Some(Token::Minus) => Ok(FormulaValue::Number(-self.parse_factor()?.as_number())),
            Some(Token::LeftParen) => {
                let value = self.parse_expression()?;
                self.expect(&Token::RightParen)?;
                Ok(value)
            }
            Some(Token::Identifier(name)) => {
                self.expect(&Token::LeftParen)?;
                match name.as_str() {
                    "SUM" | "AVG" | "MIN" | "MAX" | "COUNT" => {
                        let key = match self.next() {
                            Some(Token::Reference(key)) => key,
                            _ => {
                                return Err(format!(
                                    "Funkcja {name} wymaga kolumny, np. {name}({{{{ile}}}})."
                                ))
                            }
                        };
                        self.expect(&Token::RightParen)?;
                        Ok(self.aggregate(&name, &key))
                    }
                    "ROUND" => {
                        let value = self.parse_expression()?.as_number();
                        let digits = if matches!(self.peek(), Some(Token::Comma)) {
                            self.pos += 1;
                            self.parse_expression()?.as_number().round() as i32
                        } else {
                            0
                        };
                        self.expect(&Token::RightParen)?;
                        let factor = 10f64.powi(digits.clamp(-10, 10));
                        Ok(FormulaValue::Number((value * factor).round() / factor))
                    }
                    other => Err(format!("Nieznana funkcja w formule: {other}")),
                }
            }
            _ => Err("Nieprawidłowa formuła: brak wartości.".to_string()),
        }
    }

    fn reference(&self, key: &str) -> FormulaValue {
        let Some(column) = self
            .ctx
            .columns
            .iter()
            .find(|column| column.key == key || column.id == key)
        else {
            return FormulaValue::Empty;
        };
        match self.ctx.row_values.get(&column.id) {
            None | Some(Value::Null) => FormulaValue::Empty,
            Some(Value::Number(n)) => n
                .as_f64()
                .map(FormulaValue::Number)
                .unwrap_or(FormulaValue::Empty),
            Some(Value::Bool(b)) => FormulaValue::Number(if *b { 1.0 } else { 0.0 }),
            Some(Value::String(text)) => match text.trim().replace(',', ".").parse::<f64>() {
                Ok(number) => FormulaValue::Number(number),
                Err(_) => FormulaValue::Text(text.clone()),
            },
            Some(other) => FormulaValue::Text(other.to_string()),
        }
    }

    fn aggregate(&self, name: &str, key: &str) -> FormulaValue {
        let Some(column) = self
            .ctx
            .columns
            .iter()
            .find(|column| column.key == key || column.id == key)
        else {
            return FormulaValue::Empty;
        };
        let mut numbers: Vec<f64> = Vec::new();
        let mut non_empty = 0usize;
        for row in self.ctx.all_rows {
            match row.get(&column.id) {
                None | Some(Value::Null) => {}
                Some(Value::Number(n)) => {
                    non_empty += 1;
                    if let Some(value) = n.as_f64() {
                        numbers.push(value);
                    }
                }
                Some(Value::String(text)) => {
                    non_empty += 1;
                    if let Ok(value) = text.trim().replace(',', ".").parse::<f64>() {
                        numbers.push(value);
                    }
                }
                Some(Value::Bool(b)) => {
                    non_empty += 1;
                    numbers.push(if *b { 1.0 } else { 0.0 });
                }
                Some(_) => non_empty += 1,
            }
        }
        match name {
            "SUM" => FormulaValue::Number(numbers.iter().sum()),
            "AVG" => {
                if numbers.is_empty() {
                    FormulaValue::Empty
                } else {
                    FormulaValue::Number(numbers.iter().sum::<f64>() / numbers.len() as f64)
                }
            }
            "MIN" => numbers
                .iter()
                .copied()
                .reduce(f64::min)
                .map(FormulaValue::Number)
                .unwrap_or(FormulaValue::Empty),
            "MAX" => numbers
                .iter()
                .copied()
                .reduce(f64::max)
                .map(FormulaValue::Number)
                .unwrap_or(FormulaValue::Empty),
            "COUNT" => FormulaValue::Number(non_empty as f64),
            _ => FormulaValue::Empty,
        }
    }
}

/// Oblicza formułę w kontekście wiersza i wszystkich wierszy.
pub fn evaluate(formula: &str, ctx: &FormulaContext<'_>) -> Result<Value, String> {
    let tokens = tokenize(formula)?;
    if tokens.is_empty() {
        return Ok(Value::Null);
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        ctx,
    };
    let value = parser.parse_expression()?;
    if parser.pos != tokens.len() {
        return Err("Nieprawidłowa formuła: nieoczekiwane znaki na końcu.".to_string());
    }
    Ok(value.into_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::default_columns;
    use serde_json::json;

    fn ctx<'a>(
        columns: &'a [Column],
        row: &'a Map<String, Value>,
        all: &'a [Map<String, Value>],
    ) -> FormulaContext<'a> {
        FormulaContext {
            columns,
            row_values: row,
            all_rows: all,
        }
    }

    fn row(pairs: &[(&str, Value)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn arithmetic_and_references() {
        let columns = default_columns();
        let rows = vec![row(&[("ile", json!(3))]), row(&[("ile", json!(5))])];
        let c = ctx(&columns, &rows[0], &rows);
        assert_eq!(evaluate("{{ile}} * 2", &c).unwrap(), json!(6));
        assert_eq!(evaluate("({{ile}} + 1) * 2", &c).unwrap(), json!(8));
        assert_eq!(evaluate("{{ile}} / 2", &c).unwrap(), json!(1.5));
        assert_eq!(evaluate("-{{ile}} + 10", &c).unwrap(), json!(7));
        assert_eq!(evaluate("2 + 2 * 2", &c).unwrap(), json!(6));
    }

    #[test]
    fn aggregates_over_all_rows() {
        let columns = default_columns();
        let rows = vec![
            row(&[("ile", json!(2))]),
            row(&[("ile", json!(3))]),
            row(&[("ile", json!(7))]),
        ];
        let c = ctx(&columns, &rows[0], &rows);
        assert_eq!(evaluate("SUM({{ile}})", &c).unwrap(), json!(12));
        assert_eq!(evaluate("AVG({{ile}})", &c).unwrap(), json!(4));
        assert_eq!(evaluate("MIN({{ile}})", &c).unwrap(), json!(2));
        assert_eq!(evaluate("MAX({{ile}})", &c).unwrap(), json!(7));
        assert_eq!(evaluate("COUNT({{ile}})", &c).unwrap(), json!(3));
        assert_eq!(
            evaluate("SUM({{ile}}) / COUNT({{ile}})", &c).unwrap(),
            json!(4)
        );
    }

    #[test]
    fn text_concatenation_and_polish_characters() {
        let columns = default_columns();
        let rows = vec![row(&[
            ("imie", json!("Łucja")),
            ("nazwisko", json!("Żółć")),
        ])];
        let c = ctx(&columns, &rows[0], &rows);
        assert_eq!(
            evaluate(r#"{{imie}} + " " + {{nazwisko}}"#, &c).unwrap(),
            json!("Łucja Żółć")
        );
        assert_eq!(
            evaluate(r#""Podpis: " + {{imie}}"#, &c).unwrap(),
            json!("Podpis: Łucja")
        );
    }

    #[test]
    fn rounding_and_edge_cases() {
        let columns = default_columns();
        let rows = vec![row(&[("ile", json!(10))])];
        let c = ctx(&columns, &rows[0], &rows);
        assert_eq!(evaluate("ROUND({{ile}} / 3, 2)", &c).unwrap(), json!(3.33));
        assert_eq!(evaluate("ROUND({{ile}} / 4)", &c).unwrap(), json!(3));
        assert_eq!(evaluate("{{brak}}", &c).unwrap(), Value::Null);
        assert_eq!(evaluate("{{brak}} + 2", &c).unwrap(), json!(2));
        assert_eq!(evaluate("", &c).unwrap(), Value::Null);
        assert!(evaluate("{{ile}} / 0", &c)
            .unwrap_err()
            .contains("Dzielenie przez zero"));
        assert!(evaluate("NIEZNANA(1)", &c)
            .unwrap_err()
            .contains("Nieznana funkcja"));
        assert!(evaluate("SUM(1)", &c).is_err());
        assert!(evaluate("1 +", &c).is_err());
    }
}
