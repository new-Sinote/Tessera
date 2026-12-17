//! Address-bar text normalization.

use url::Url;

/// Turn text typed into the address bar into a navigable URL.
///
/// Absolute `http`, `https`, and `file` URLs are accepted as-is. Bare hosts use
/// `https://`, except loopback/private-network hosts which use `http://` so
/// local development servers work without extra typing.
pub fn parse_address(input: &str) -> Result<Url, &'static str> {
    let text = input.trim();
    if text.is_empty() {
        return Err("address is empty");
    }

    if let Some((scheme, _)) = text.split_once("://") {
        let lower = scheme.to_ascii_lowercase();
        if !matches!(lower.as_str(), "http" | "https" | "file") {
            return Err("unsupported URL scheme");
        }
        return Url::parse(text).map_err(|_| "invalid URL");
    }

    if text.contains(char::is_whitespace) {
        return Err("invalid URL");
    }

    let host_part = text.split('/').next().unwrap_or(text);
    let host_lower = host_part.to_ascii_lowercase();
    let local = host_lower == "localhost"
        || host_lower.starts_with("localhost:")
        || host_lower.starts_with("127.")
        || host_lower.starts_with("[::1]")
        || host_lower.starts_with("10.")
        || host_lower.starts_with("192.168.");

    let candidate = if local {
        format!("http://{text}")
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&candidate).map_err(|_| "invalid URL")?;
    if url.host_str().is_none() {
        return Err("URL has no host");
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_https_and_http_urls_pass_through() {
        assert_eq!(
            parse_address("https://example.com/a?b=1").unwrap().as_str(),
            "https://example.com/a?b=1"
        );
        assert_eq!(
            parse_address("  http://example.com/  ").unwrap().as_str(),
            "http://example.com/"
        );
    }

    #[test]
    fn bare_hosts_default_to_https() {
        assert_eq!(
            parse_address("example.com/path").unwrap().as_str(),
            "https://example.com/path"
        );
        assert_eq!(
            parse_address("servo.org").unwrap().as_str(),
            "https://servo.org/"
        );
    }

    #[test]
    fn loopback_and_private_hosts_default_to_http() {
        assert_eq!(
            parse_address("localhost:8000/x").unwrap().as_str(),
            "http://localhost:8000/x"
        );
        assert_eq!(
            parse_address("127.0.0.1:3000").unwrap().as_str(),
            "http://127.0.0.1:3000/"
        );
        assert_eq!(
            parse_address("192.168.1.10").unwrap().as_str(),
            "http://192.168.1.10/"
        );
    }

    #[test]
    fn file_urls_are_allowed() {
        let url = parse_address("file:///C:/temp/page.html").unwrap();
        assert_eq!(url.scheme(), "file");
    }

    #[test]
    fn empty_whitespace_unsupported_and_malformed_inputs_are_rejected() {
        assert!(parse_address("").is_err());
        assert!(parse_address("   ").is_err());
        assert!(parse_address("not a url").is_err());
        assert!(parse_address("javascript:alert(1)").is_err());
        assert!(parse_address("https://").is_err());
    }
}
