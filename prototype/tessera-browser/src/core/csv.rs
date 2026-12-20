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
///
/// F23 import formats (auto-detected from the header row):
/// - Tessera native / Chrome / Edge: `name,url|origin,username,password`
/// - Firefox: `url,username,password,httpRealm,formSubmitURL,...`
///   (first four columns used; realm rows without a URL are skipped)
/// - Bitwarden: `folder,type,name,notes,fields,reprompt,login_uri,
///   login_username,login_password,...` (login rows only)
/// - 1Password: `Title,Url,Username,Password,...` (rows without a URL skipped)
///
/// Non-login rows (notes, cards) in manager exports are skipped, not
/// errors — they have no origin to seal a credential under.
pub fn parse_records(text: &str) -> Result<Vec<CredentialRecord>, String> {
    let rows = parse_rows(text)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    // Column map (origin, username, password); None = skip row.
    let has_header = is_any_header(&rows[0]);
    let (first_data, cols) = if has_header {
        (1, header_columns(&rows[0]))
    } else {
        // Headerless: native 4-column shape (name,origin,username,password).
        (0, Some((1, 2, 3)))
    };
    let Some((origin_col, user_col, pass_col)) = cols else {
        return Err(
            "unrecognized CSV header: expected Tessera/Chrome (name,origin,username,password), \
             Firefox (url,username,password), Bitwarden (…,login_uri,…), or \
             1Password (Title,Url,Username,Password)"
                .to_owned(),
        );
    };
    let width = origin_col.max(user_col).max(pass_col) + 1;
    let mut records = Vec::new();
    for (index, row) in rows.iter().enumerate().skip(first_data) {
        if row.len() < width {
            // Headerless rows short of the 4-column shape are
            // skipped (manager exports vary); under a recognized
            // header a short row means truncation — error loudly.
            if has_header {
                return Err(format!(
                    "row {}: expected at least {width} columns, got {}",
                    index + 1,
                    row.len()
                ));
            }
            continue;
        }
        let origin = row[origin_col].trim().to_owned();
        if origin.is_empty() || !origin.contains("://") {
            continue;
        }
        records.push(CredentialRecord {
            origin,
            username: row[user_col].clone(),
            password: row[pass_col].clone(),
        });
    }
    Ok(records)
}

/// Map a header row to (origin, username, password) column indexes
/// for every supported import format. None = unrecognized header.
fn header_columns(header: &[String]) -> Option<(usize, usize, usize)> {
    let find = |name: &str| {
        header
            .iter()
            .position(|cell| cell.trim().eq_ignore_ascii_case(name))
    };
    // Bitwarden first: it also contains uri/username/password-ish names.
    if let (Some(uri), Some(user), Some(pass)) = (
        find("login_uri"),
        find("login_username"),
        find("login_password"),
    ) {
        return Some((uri, user, pass));
    }
    // 1Password: Title,Url,Username,Password
    if let (Some(url), Some(user), Some(pass)) = (find("url"), find("username"), find("password")) {
        return Some((url, user, pass));
    }
    // Tessera native: name,origin,username,password
    if let (Some(origin), Some(user), Some(pass)) =
        (find("origin"), find("username"), find("password"))
    {
        return Some((origin, user, pass));
    }
    // Firefox: url,username,password,... (position-based first three)
    if header.len() >= 3
        && header[0].trim().eq_ignore_ascii_case("url")
        && header[1].trim().eq_ignore_ascii_case("username")
        && header[2].trim().eq_ignore_ascii_case("password")
    {
        return Some((0, 1, 2));
    }
    None
}

fn is_any_header(row: &[String]) -> bool {
    header_columns(row).is_some() || is_header(row)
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
    fn import_detects_bitwarden_and_1password_formats() {
        // F23: Bitwarden export (folder,type,name,notes,fields,...,
        // login_uri,login_username,login_password,...) — login rows
        // only; notes/secure-note rows are skipped, not errors.
        let bitwarden = "folder,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\r\n\
,login,Example,bob's site,,0,https://example.com,alice,hunter2,\r\n\
,,Secure note,secret text,,0,,,,\r\n";
        assert_eq!(
            parse_records(bitwarden).expect("bitwarden parses"),
            vec![rec("https://example.com", "alice", "hunter2")]
        );
        // 1Password export (Title,Url,Username,Password,Notes,...):
        // rows without a URL are skipped.
        let onepassword = "Title,Url,Username,Password,Notes,Tags\r\n\
Example,https://example.com,alice,hunter2,,\r\n\
No URL item,,alice,hunter2,,\r\n";
        assert_eq!(
            parse_records(onepassword).expect("1password parses"),
            vec![rec("https://example.com", "alice", "hunter2")]
        );
        // Chrome/Edge/Firefox shape (name,url,username,password) and
        // the native Tessera shape keep working.
        let chrome = "name,url,username,password\r\nExample,https://example.com,alice,hunter2\r\n";
        assert_eq!(
            parse_records(chrome).expect("chrome parses"),
            vec![rec("https://example.com", "alice", "hunter2")]
        );
    }

    #[test]
    fn parse_rejects_unterminated_quote_and_bad_columns() {
        assert!(parse_records("\"unterminated").is_err());
        // F23: headerless short rows are skipped (manager exports
        // vary row widths); a recognized header with a short data
        // row is still an error so truncation is never silent.
        assert_eq!(
            parse_records("only,three,cols\r\n").expect("skipped"),
            Vec::new()
        );
        assert!(parse_records("name,origin,username,password\r\nonly,two\r\n").is_err());
    }
}
