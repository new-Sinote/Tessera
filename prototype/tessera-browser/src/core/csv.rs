//! Minimal RFC-4180-style CSV for credential import/export (F9).
//! Hand-rolled: the file format is passwords, so no new dependency.
//! Fields containing comma, quote, CR, or LF are quoted with doubled
//! internal quotes; parsing accepts CRLF or LF row separators.

/// One credential row: exact origin, username, plaintext password.
/// Plaintext exists only in memory / the export clipboard string —
/// storage always seals first (see `core::vault`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialRecord {
    pub origin: String,
    pub username: String,
    pub password: String,
}

/// Escape one field per RFC 4180: quote only when the field contains
/// a comma, quote, CR, or LF; double internal quotes.
pub fn escape_field(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        let mut out = String::with_capacity(field.len() + 2);
        out.push('"');
        for ch in field.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
        out
    } else {
        field.to_owned()
    }
}

/// Render records as `name,origin,username,password` CSV (CRLF rows).
/// `name` is the origin's last two labels — cosmetic, ignored on parse.
pub fn render_records(records: &[CredentialRecord]) -> String {
    let mut out = String::from("name,origin,username,password\r\n");
    for record in records {
        let name = record
            .origin
            .split("://")
            .nth(1)
            .unwrap_or(&record.origin)
            .split('/')
            .next()
            .unwrap_or(&record.origin);
        out.push_str(&escape_field(name));
        out.push(',');
        out.push_str(&escape_field(&record.origin));
        out.push(',');
        out.push_str(&escape_field(&record.username));
        out.push(',');
        out.push_str(&escape_field(&record.password));
        out.push_str("\r\n");
    }
    out
}

/// Parse CSV records back. Accepts an optional header row, LF or CRLF
/// separators, and quoted fields with doubled quotes. Errors on
/// unterminated quotes, wrong column counts, or empty origins.
pub fn parse_records(text: &str) -> Result<Vec<CredentialRecord>, String> {
    let rows = parse_rows(text)?;
    let mut records = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if index == 0 && is_header(row) {
            continue;
        }
        if row.len() != 4 {
            return Err(format!(
                "row {}: expected 4 columns (name,origin,username,password), got {}",
                index + 1,
                row.len()
            ));
        }
        let origin = row[1].trim().to_owned();
        if origin.is_empty() {
            return Err(format!("row {}: empty origin", index + 1));
        }
        records.push(CredentialRecord {
            origin,
            username: row[2].clone(),
            password: row[3].clone(),
        });
    }
    Ok(records)
}

fn is_header(row: &[String]) -> bool {
    row.len() == 4
        && row[0].eq_ignore_ascii_case("name")
        && row[1].eq_ignore_ascii_case("origin")
        && row[2].eq_ignore_ascii_case("username")
        && row[3].eq_ignore_ascii_case("password")
}

fn parse_rows(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    let mut field_started = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                other => field.push(other),
            }
        } else {
            match ch {
                '"' if !field_started => {
                    in_quotes = true;
                    field_started = true;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    field_started = false;
                    rows.push(std::mem::take(&mut row));
                }
                other => {
                    field.push(other);
                    field_started = true;
                }
            }
        }
    }
    if in_quotes {
        return Err("unterminated quoted field".to_owned());
    }
    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| !(row.len() == 1 && row[0].is_empty()));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(origin: &str, username: &str, password: &str) -> CredentialRecord {
        CredentialRecord {
            origin: origin.to_owned(),
            username: username.to_owned(),
            password: password.to_owned(),
        }
    }

    #[test]
    fn escape_field_quotes_only_when_needed() {
        assert_eq!(escape_field("plain"), "plain");
        assert_eq!(escape_field("a,b"), "\"a,b\"");
        assert_eq!(escape_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(escape_field("line\nbreak"), "\"line\nbreak\"");
        assert_eq!(escape_field(""), "");
    }

    #[test]
    fn render_then_parse_round_trips() {
        let rows = vec![
            rec("https://example.com", "alice", "p@ss,word"),
            rec("https://other.example", "bo\"b", "line1\nline2"),
            rec("http://intranet.local", "", "simple"),
        ];
        let text = render_records(&rows);
        assert!(text.starts_with("name,origin,username,password\r\n"));
        assert_eq!(parse_records(&text).expect("parses"), rows);
    }

    #[test]
    fn parse_accepts_lf_headerless_and_trailing_newline() {
        let text = "\"a,b\",\"https://x.example\",\"u\",\"p\"\n";
        assert_eq!(
            parse_records(text).expect("parses"),
            vec![rec("https://x.example", "u", "p")]
        );
        assert_eq!(parse_records("").expect("empty"), Vec::new());
    }

    #[test]
    fn parse_rejects_unterminated_quote_and_bad_columns() {
        assert!(parse_records("\"unterminated").is_err());
        assert!(parse_records("only,three,cols\r\n").is_err());
        assert!(parse_records("name,origin,username,password\r\nonly,two\r\n").is_err());
    }
}
