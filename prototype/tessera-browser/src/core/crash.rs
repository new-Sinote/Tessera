//! Crash-report payload policy (S8).
//!
//! Crash reporting is opt-in and off by default. Local dumps always
//! stay on this machine first. Before anything could leave, the
//! user sees the exact payload (preview) with URLs and credentials
//! redacted — this module is the pure policy half: what a payload
//! contains, what is redacted, and whether upload is allowed.
//! No upload transport is wired today (there is no report server),
//! so `can_upload` is structurally false until one exists.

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

/// Build the redacted preview the user approves before any upload.
/// `raw_fields` are the unfiltered (key, value) pairs; the returned
/// preview redacts every value. Pure; tested.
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

/// May this payload leave the machine right now? (S8 gates, all
/// required): crash reporting opted in, user approved this exact
/// preview, and a report server exists. The server check makes
/// this structurally false today — there is nowhere to send to,
/// and local dumps are the whole story until one is built.
pub fn can_upload(opted_in: bool, user_approved: bool) -> bool {
    const REPORT_SERVER: Option<&str> = None;
    opted_in && user_approved && REPORT_SERVER.is_some()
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
            "no server wired: structurally no upload"
        );
    }
}
