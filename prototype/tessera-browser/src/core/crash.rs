//! Crash-report payload policy (S8).
//!
//! Owner decision (2026-12-20): crash reports are **local-only**.
//! There is no upload server, no upload transport, and nothing in
//! this module may send a payload anywhere. Crashpad dumps stay on
//! this machine. The redaction/preview helpers remain as a local
//! inspection policy if a future owner decision changes S8, but
//! `can_upload` is permanently false under the current decision.

/// One field of a crash-report payload preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadField {
    pub key: &'static str,
    pub value: String,
    /// True when the value was redacted before display.
    pub redacted: bool,
}

/// Redact anything URL-shaped or credential-shaped (S8: no URLs or
/// credentials by default). Pure; tested. Covers `key=value`,
/// `key: value`, bare `scheme://…` URLs, and password-ish tokens.
pub fn redact(text: &str) -> String {
    // Bare URLs first (scheme://rest until whitespace/delimiter).
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = find_url_end(&text[i..]) {
            out.push_str("[url redacted]");
            i += end;
        } else {
            // Push one char (UTF-8 safe via char_indices stride).
            let ch_len = utf8_len(bytes[i]);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    // Credential-shaped assignments: password=…, token: …, secret=…
    redact_assignments(&out)
}

fn find_url_end(s: &str) -> Option<usize> {
    for scheme in ["https://", "http://", "ftp://", "tessera://"] {
        if let Some(pos) = s.find(scheme) {
            if pos == 0 {
                let end = s
                    .char_indices()
                    .skip_while(|(_, c)| !c.is_whitespace() && *c != '"' && *c != '\'' && *c != ')')
                    .map(|(idx, _)| idx)
                    .next()
                    .unwrap_or(s.len());
                return Some(end.max(1));
            }
        }
    }
    None
}

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
    .min(4)
}

fn redact_assignments(text: &str) -> String {
    const KEYS: &[&str] = &[
        "password", "passwd", "pwd", "secret", "token", "apikey", "api_key",
    ];
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut rest_lower = lower.as_str();
    loop {
        let mut best: Option<(usize, usize)> = None; // (key start, value start)
        for key in KEYS {
            if let Some(pos) = rest_lower.find(key) {
                // value starts after the next '=' or ':'
                let after = &rest_lower[pos + key.len()..];
                if let Some(sep) = after.find(['=', ':']) {
                    let vstart = pos + key.len() + sep + 1;
                    if best.is_none_or(|(bs, _)| pos < bs) {
                        best = Some((pos, vstart));
                    }
                }
            }
        }
        match best {
            None => {
                out.push_str(rest);
                break;
            }
            Some((_kstart, vstart)) => {
                out.push_str(&rest[..vstart]);
                out.push_str("[redacted]");
                // Skip the value token (until whitespace). The value
                // may start with spaces after ':' — trim them first
                // so the credential itself is consumed, not leaked.
                let tail_full = &rest[vstart..];
                let lead = tail_full.len() - tail_full.trim_start().len();
                let tail = &tail_full[lead..];
                let skip = tail
                    .char_indices()
                    .find(|(_, c)| c.is_whitespace())
                    .map(|(idx, _)| idx)
                    .unwrap_or(tail.len());
                rest = &tail[skip..];
                rest_lower = &rest_lower[vstart + lead + skip..];
            }
        }
    }
    out
}

/// Build a redacted local-inspection preview. `raw_fields` are the
/// unfiltered (key, value) pairs; the returned preview redacts
/// every value. Pure; tested. This preview is never uploaded.
pub fn build_preview(raw_fields: &[(String, String)]) -> Vec<PayloadField> {
    raw_fields
        .iter()
        .map(|(key, value)| {
            let redacted = redact(value);
            PayloadField {
                key: Box::leak(key.clone().into_boxed_str()) as &'static str,
                value: redacted.clone(),
                redacted: redacted != *value,
            }
        })
        .collect()
}

/// May this payload leave the machine? Under the S8 owner decision
/// (local-only, no upload server), the answer is always no,
/// regardless of opt-in or approval flags. The parameters remain
/// so existing callers/tests keep compiling while the boundary is
/// impossible to cross accidentally.
pub fn can_upload(_opted_in: bool, _user_approved: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_redaction_and_upload_gates() {
        // S8: URLs and credentials never survive into a preview;
        // upload needs opt-in + approval + a server (absent today).
        assert_eq!(
            redact("see https://example.com/a?x=1 end"),
            "see [url redacted] end"
        );
        assert_eq!(redact("password=hunter2 ok"), "password=[redacted] ok");
        assert_eq!(redact("token: abc123"), "token:[redacted]");
        assert_eq!(redact("plain text"), "plain text");
        assert_eq!(redact("café https://x.test/ünïcode"), "café [url redacted]");

        let preview = build_preview(&[
            ("url".into(), "https://secret.example/login".into()),
            ("crash".into(), "access violation at 0x0".into()),
        ]);
        assert_eq!(preview[0].value, "[url redacted]");
        assert!(preview[0].redacted);
        assert_eq!(preview[1].value, "access violation at 0x0");
        assert!(!preview[1].redacted);

        assert!(!can_upload(false, true));
        assert!(!can_upload(true, false));
        assert!(
            !can_upload(true, true),
            "S8 local-only decision: upload is always false"
        );
    }
}
