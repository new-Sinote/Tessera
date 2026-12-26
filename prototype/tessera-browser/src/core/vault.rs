//! R6 credential vault: DPAPI-sealed secret storage plus lock-state core.
//!
//! On Windows, sealing/unsealing uses per-user DPAPI (`CryptProtectData` /
//! `CryptUnprotectData`, crypt32 via the `Win32_Security_Cryptography`
//! feature) inside the scoped, SAFETY-commented `platform` module below;
//! non-Windows builds fail closed with [`VaultError::Unavailable`] rather
//! than falling back to plaintext. The crate root keeps
//! `#![deny(unsafe_code)]` and allows `unsafe` only for that DPAPI module.
//! Sealed settings keys and saved sign-ins use this vault in production;
//! credential reads also pass the shell's Windows Hello / lock gate.
//!
//! Sealed blob layout (all integers little-endian):
//!
//! ```text
//! offset  size  field
//! 0       8     magic: SEALED_MAGIC ("TSVAULT1")
//! 8       4     version: u32 (SEALED_VERSION)
//! 12      4     nonce length: u32 (NONCE_LEN bytes follow; currently a
//!               zero placeholder, reserved for a future AEAD widening)
//! 16      N     nonce placeholder bytes (all zero today; ignored on
//!               decode beyond its length)
//! 16+N    rest  ciphertext (DPAPI output)
//! ```

use std::fmt;

/// Magic prefix of every sealed blob.
pub const SEALED_MAGIC: &[u8; 8] = b"TSVAULT1";
/// Current sealed-blob format version.
pub const SEALED_VERSION: u32 = 1;
/// Placeholder nonce/salt length carried in the blob header. The bytes
/// stay zero until a real cipher is added; DPAPI itself needs none.
pub const NONCE_LEN: usize = 16;

/// Vault lock state (S2 auto-lock). The vault is *locked* by
/// default; [`VaultLock::unlock`] requires explicit user action and
/// [`VaultLock::lock`] is forced on workstation lock / idle timeout.
/// While locked, credential reads must re-consent (Hello) — the
/// shell consults this before any `unseal_secret` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultState {
    Locked,
    Unlocked,
}

/// Auto-lock state machine (S2). Pure; tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultLock {
    state: VaultState,
    /// Unix-ms of last successful unlock / activity refresh.
    last_activity_ms: i64,
    /// Idle timeout in ms; 0 = never auto-lock on idle.
    idle_timeout_ms: i64,
}

impl Default for VaultLock {
    fn default() -> Self {
        Self::new(0)
    }
}

impl VaultLock {
    pub fn new(idle_timeout_ms: i64) -> Self {
        Self {
            state: VaultState::Locked,
            last_activity_ms: 0,
            idle_timeout_ms: idle_timeout_ms.max(0),
        }
    }

    pub fn state(&self) -> VaultState {
        self.state
    }

    pub fn is_locked(&self) -> bool {
        self.state == VaultState::Locked
    }

    pub fn unlock(&mut self, now_ms: i64) {
        self.state = VaultState::Unlocked;
        self.last_activity_ms = now_ms;
    }

    pub fn lock(&mut self) {
        self.state = VaultState::Locked;
    }

    /// Refresh activity (successful vault use); no-op while locked.
    pub fn touch(&mut self, now_ms: i64) {
        if self.state == VaultState::Unlocked {
            self.last_activity_ms = now_ms;
        }
    }

    /// True when idle timeout has elapsed (S2). Pure: 0 = disabled.
    pub fn idle_expired(&self, now_ms: i64) -> bool {
        self.state == VaultState::Unlocked
            && self.idle_timeout_ms > 0
            && now_ms.saturating_sub(self.last_activity_ms) >= self.idle_timeout_ms
    }

    /// Apply idle policy; returns true if this call locked the vault.
    pub fn apply_idle(&mut self, now_ms: i64) -> bool {
        if self.idle_expired(now_ms) {
            self.lock();
            true
        } else {
            false
        }
    }

    /// Workstation-lock event (S2): always locks, regardless of idle.
    pub fn on_workstation_lock(&mut self) -> bool {
        let was = self.state == VaultState::Unlocked;
        self.lock();
        was
    }
}

/// Errors from the vault core. Carries no secret material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// Sealing backend unavailable (non-Windows, DPAPI failure, or
    /// input the backend refuses, such as an empty plaintext).
    Unavailable,
    /// Hex input has an odd number of digits.
    InvalidHexOddLength,
    /// Hex input contains a non-hex byte at `index`.
    InvalidHexCharacter { index: usize, byte: u8 },
    /// Blob is too short, has the wrong magic, or a bad nonce length.
    InvalidBlob,
    /// Blob/struct version is not [`SEALED_VERSION`].
    UnsupportedVersion(u32),
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("credential vault sealing backend unavailable"),
            Self::InvalidHexOddLength => f.write_str("hex input has odd length"),
            Self::InvalidHexCharacter { index, byte } => {
                write!(f, "invalid hex byte 0x{byte:02x} at index {index}")
            }
            Self::InvalidBlob => f.write_str("invalid sealed blob"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported sealed version {version}")
            }
        }
    }
}

impl std::error::Error for VaultError {}

/// A sealed secret: format version plus opaque ciphertext. On Windows
/// `ciphertext` holds `CryptProtectData` output produced by
/// [`seal_secret`]; non-Windows calls return [`VaultError::Unavailable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedSecret {
    pub version: u32,
    pub ciphertext: Vec<u8>,
}

impl SealedSecret {
    /// Encodes to the blob layout documented at the top of this module.
    pub fn to_blob(&self) -> Vec<u8> {
        let mut blob = Vec::with_capacity(16 + NONCE_LEN + self.ciphertext.len());
        blob.extend_from_slice(SEALED_MAGIC);
        blob.extend_from_slice(&self.version.to_le_bytes());
        blob.extend_from_slice(&(NONCE_LEN as u32).to_le_bytes());
        blob.resize(blob.len() + NONCE_LEN, 0);
        blob.extend_from_slice(&self.ciphertext);
        blob
    }

    /// Decodes a blob produced by [`SealedSecret::to_blob`]. The
    /// placeholder nonce bytes are skipped, not interpreted.
    pub fn from_blob(blob: &[u8]) -> Result<Self, VaultError> {
        let header = blob.get(..16).ok_or(VaultError::InvalidBlob)?;
        if header.get(..8) != Some(SEALED_MAGIC.as_slice()) {
            return Err(VaultError::InvalidBlob);
        }
        let version = u32::from_le_bytes(
            header
                .get(8..12)
                .ok_or(VaultError::InvalidBlob)?
                .try_into()
                .map_err(|_| VaultError::InvalidBlob)?,
        );
        if version != SEALED_VERSION {
            return Err(VaultError::UnsupportedVersion(version));
        }
        let nonce_len = u32::from_le_bytes(
            header
                .get(12..16)
                .ok_or(VaultError::InvalidBlob)?
                .try_into()
                .map_err(|_| VaultError::InvalidBlob)?,
        );
        if nonce_len as usize != NONCE_LEN {
            return Err(VaultError::InvalidBlob);
        }
        let ciphertext = blob.get(16 + NONCE_LEN..).ok_or(VaultError::InvalidBlob)?;
        Ok(Self {
            version,
            ciphertext: ciphertext.to_vec(),
        })
    }
}

/// Sealing backend abstraction. Implementations must fail closed:
/// return [`VaultError::Unavailable`] (or a backend error) instead of
/// ever storing plaintext.
pub trait Sealer {
    fn seal(&self, plaintext: &[u8]) -> Result<SealedSecret, VaultError>;
    fn unseal(&self, sealed: &SealedSecret) -> Result<Vec<u8>, VaultError>;
}

/// Backend that always fails closed. Used on non-Windows platforms;
/// Windows production paths use `platform::DpapiSealer`.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableSealer;

impl Sealer for UnavailableSealer {
    fn seal(&self, _plaintext: &[u8]) -> Result<SealedSecret, VaultError> {
        Err(VaultError::Unavailable)
    }

    fn unseal(&self, sealed: &SealedSecret) -> Result<Vec<u8>, VaultError> {
        if sealed.version != SEALED_VERSION {
            return Err(VaultError::UnsupportedVersion(sealed.version));
        }
        Err(VaultError::Unavailable)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod platform {
    //! Windows DPAPI backend (R6 step 3): per-user sealing via
    //! `CryptProtectData` / `CryptUnprotectData` (crypt32,
    //! `Win32_Security_Cryptography`). Per-user scope only: no other
    // user/machine can unseal; same-user processes can (see the vault
    //! threat model, `docs/knowledge-base/17_CREDENTIAL_VAULT_THREAT_MODEL.md`).
    //!
    //! SAFETY: input blobs are views over caller-owned buffers that
    //! outlive the call; `CRYPTPROTECT_UI_FORBIDDEN` suppresses any
    //! DPAPI UI; the BOOL result is checked; output bytes are copied
    //! before `LocalFree` releases the DPAPI-allocated buffers on
    //! every path; failure paths return [`VaultError::Unavailable`]
    //! (never plaintext) and leak nothing.
    use std::ptr;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    /// Fill `buf` with OS CSPRNG bytes (F3 seal key). Returns false on
    /// failure so callers can fall back explicitly.
    pub fn random_bytes(buf: &mut [u8]) -> bool {
        // SAFETY: BCryptGenRandom writes buf.len() bytes into buf;
        // NULL alg selects the system-preferred RNG (documented).
        let status = unsafe {
            windows_sys::Win32::Security::Cryptography::BCryptGenRandom(
                ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                windows_sys::Win32::Security::Cryptography::BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        status == 0
    }

    use super::{SealedSecret, Sealer, VaultError, SEALED_VERSION};

    /// DPAPI sealer for the current Windows user profile.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct DpapiSealer;

    impl DpapiSealer {
        fn run(
            plaintext: Option<&[u8]>,
            sealed: Option<&SealedSecret>,
        ) -> Result<Vec<u8>, VaultError> {
            // Build borrowed input views (never owned by DPAPI: input
            // blobs are const views DPAPI reads synchronously).
            let (input_ptr, input_len): (*const u8, u32) = match (plaintext, sealed) {
                (Some(bytes), None) => (bytes.as_ptr(), bytes.len() as u32),
                (None, Some(secret)) => {
                    (secret.ciphertext.as_ptr(), secret.ciphertext.len() as u32)
                }
                _ => return Err(VaultError::Unavailable),
            };
            let in_blob = CRYPT_INTEGER_BLOB {
                cbData: input_len,
                pbData: input_ptr.cast_mut(),
            };
            let mut out_blob = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            // SAFETY: see module docs. `in_blob` views caller buffers
            // alive for the call; `out_blob` is filled by DPAPI with a
            // LocalAlloc buffer we copy out and free below.
            let ok = unsafe {
                if plaintext.is_some() {
                    CryptProtectData(
                        &raw const in_blob,
                        ptr::null(),
                        ptr::null(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        CRYPTPROTECT_UI_FORBIDDEN,
                        &mut out_blob,
                    )
                } else {
                    CryptUnprotectData(
                        &raw const in_blob,
                        ptr::null_mut(),
                        ptr::null(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        CRYPTPROTECT_UI_FORBIDDEN,
                        &mut out_blob,
                    )
                }
            };
            if ok == 0 || out_blob.pbData.is_null() {
                if !out_blob.pbData.is_null() {
                    // SAFETY: DPAPI owns this buffer until LocalFree.
                    unsafe {
                        let _ = LocalFree(out_blob.pbData.cast::<core::ffi::c_void>());
                    }
                }
                return Err(VaultError::Unavailable);
            }
            // SAFETY: DPAPI returned `cbData` valid bytes at `pbData`.
            let copied = unsafe {
                std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
            };
            // SAFETY: buffer came from CryptProtectData; LocalFree frees it.
            unsafe {
                let _ = LocalFree(out_blob.pbData.cast::<core::ffi::c_void>());
            }
            Ok(copied)
        }
    }

    impl Sealer for DpapiSealer {
        fn seal(&self, plaintext: &[u8]) -> Result<SealedSecret, VaultError> {
            if plaintext.is_empty() {
                return Err(VaultError::Unavailable);
            }
            Ok(SealedSecret {
                version: SEALED_VERSION,
                ciphertext: Self::run(Some(plaintext), None)?,
            })
        }

        fn unseal(&self, sealed: &SealedSecret) -> Result<Vec<u8>, VaultError> {
            if sealed.version != SEALED_VERSION {
                return Err(VaultError::UnsupportedVersion(sealed.version));
            }
            Self::run(None, Some(sealed))
        }
    }

    /// Windows Hello user-consent gate (R6 step 1). Returns true only
    /// when the user completed verification. Availability failures are
    /// a hard false (fail closed): callers must not reveal secrets on
    /// unavailability. Blocking wait on the async operation — call
    /// from the UI thread only for short, user-initiated prompts.
    pub fn hello_consent() -> bool {
        match windows::Security::Credentials::UI::UserConsentVerifier::CheckAvailabilityAsync() {
            Ok(op) => match op.get() {
                Ok(
                    windows::Security::Credentials::UI::UserConsentVerifierAvailability::Available,
                ) => {}
                _ => return false,
            },
            Err(_) => return false,
        }
        let message = windows::core::HSTRING::from(
            "Confirm your identity to use saved credentials in Tessera",
        );
        match windows::Security::Credentials::UI::UserConsentVerifier::RequestVerificationAsync(
            &message,
        ) {
            Ok(op) => matches!(
                op.get(),
                Ok(windows::Security::Credentials::UI::UserConsentVerificationResult::Verified)
            ),
            Err(_) => false,
        }
    }
}

/// Fill `buf` with OS CSPRNG bytes (F3 seal key). False = unavailable.
pub fn random_bytes(buf: &mut [u8]) -> bool {
    #[cfg(windows)]
    {
        platform::random_bytes(buf)
    }
    #[cfg(not(windows))]
    {
        let _ = buf;
        false
    }
}

/// F9 password alphabet: letters, digits, and common symbols.
/// No quotes, backslash, comma, or whitespace — generated passwords
/// survive forms, shells, and CSV without escaping surprises.
pub const PASSWORD_ALPHABET: &[u8] =
    b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%^&*()-_=+";
/// Minimum generated length (shorter requests clamp up).
pub const PASSWORD_MIN_LEN: usize = 8;
/// Maximum generated length (longer requests clamp down).
pub const PASSWORD_MAX_LEN: usize = 64;

/// Generate a password of `length` characters (clamped to
/// [`PASSWORD_MIN_LEN`]..=[`PASSWORD_MAX_LEN`]) from OS CSPRNG bytes
/// with rejection sampling (no modulo bias). `None` when the CSPRNG
/// is unavailable — callers fail closed, never a weaker fallback.
pub fn generate_password(length: usize) -> Option<SecretBytes> {
    let length = length.clamp(PASSWORD_MIN_LEN, PASSWORD_MAX_LEN);
    let alphabet_len = PASSWORD_ALPHABET.len();
    let limit = 256 - (256 % alphabet_len);
    let mut out = Vec::with_capacity(length);
    let mut chunk = [0u8; 64];
    while out.len() < length {
        if !random_bytes(&mut chunk) {
            return None;
        }
        for byte in chunk {
            if usize::from(byte) < limit && out.len() < length {
                out.push(PASSWORD_ALPHABET[byte as usize % alphabet_len]);
            }
        }
    }
    Some(SecretBytes::new(out))
}

/// Seals `plaintext` for the current user profile (Windows: DPAPI;
/// other platforms fail closed). Callers must not fall back to storing
/// plaintext when this errors.
pub fn seal_secret(plaintext: &[u8]) -> Result<SealedSecret, VaultError> {
    #[cfg(windows)]
    {
        use Sealer as _;
        platform::DpapiSealer.seal(plaintext)
    }
    #[cfg(not(windows))]
    {
        let _ = plaintext;
        Err(VaultError::Unavailable)
    }
}

/// Unseals a secret produced by [`seal_secret`]. Version is validated
/// before the backend is consulted, so an unsupported blob reports
/// [`VaultError::UnsupportedVersion`] even while unsealing is
/// unavailable.
pub fn unseal_secret(sealed: &SealedSecret) -> Result<Vec<u8>, VaultError> {
    #[cfg(windows)]
    {
        use Sealer as _;
        platform::DpapiSealer.unseal(sealed)
    }
    #[cfg(not(windows))]
    {
        UnavailableSealer.unseal(sealed)
    }
}

/// Secret bytes wiped on drop (best-effort: fills with zero in safe
/// Rust; the compiler is still free to have copied the bytes during
/// ordinary moves). `Debug` is redacted so secrets never reach logs.
#[derive(Default)]
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Zeroes the backing bytes in place.
    pub fn wipe(&mut self) {
        self.0.fill(0);
    }
}

impl From<Vec<u8>> for SecretBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl From<&[u8]> for SecretBytes {
    fn from(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretBytes")
            .field("len", &self.0.len())
            .finish_non_exhaustive()
    }
}

impl Drop for SecretBytes {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// Lowercase hex encoding, two digits per byte. Empty in, empty out.
pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Decodes hex (either case). Empty input yields an empty vector; odd
/// length and non-hex bytes are errors. No `0x` prefix is accepted.
pub fn from_hex(input: &str) -> Result<Vec<u8>, VaultError> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(VaultError::InvalidHexOddLength);
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let high = hex_value(bytes[index]).ok_or(VaultError::InvalidHexCharacter {
            index,
            byte: bytes[index],
        })?;
        let low = hex_value(bytes[index + 1]).ok_or(VaultError::InvalidHexCharacter {
            index: index + 1,
            byte: bytes[index + 1],
        })?;
        out.push((high << 4) | low);
        index += 2;
    }
    Ok(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Normalized `scheme://host[:port]` origin for http/https URLs:
/// scheme and host lowercased, userinfo/path/query/fragment dropped,
/// default port (80/http, 443/https) omitted, non-default port kept.
/// Returns `None` for non-http(s) schemes, missing scheme, or a
/// malformed authority. ASCII hosts only (IDN must already be
/// punycoded); a trailing root dot on the host is stripped.
pub fn origin_of(url: &str) -> Option<String> {
    if url.bytes().any(|byte| byte <= b' ') {
        return None;
    }
    let (scheme_raw, rest) = url.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    let default_port: u16 = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;

    let (host, port, bracketed) = if let Some(after_bracket) = hostport.strip_prefix('[') {
        let (inside, tail) = after_bracket.split_once(']')?;
        if inside.is_empty()
            || !inside
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'%'))
        {
            return None;
        }
        let port = match tail.strip_prefix(':') {
            Some(digits) => Some(parse_port(digits)?),
            None if tail.is_empty() => None,
            None => return None,
        };
        (inside.to_ascii_lowercase(), port, true)
    } else {
        let (host_part, port) = match hostport.split_once(':') {
            Some((host, digits)) => {
                if host.contains(':') {
                    return None;
                }
                (host, Some(parse_port(digits)?))
            }
            None => (hostport, None),
        };
        let host = host_part.trim_end_matches('.').to_ascii_lowercase();
        if !valid_host(&host) {
            return None;
        }
        (host, port, false)
    };

    let host_out = if bracketed { format!("[{host}]") } else { host };
    match port {
        Some(port) if port != default_port => Some(format!("{scheme}://{host_out}:{port}")),
        _ => Some(format!("{scheme}://{host_out}")),
    }
}

fn parse_port(digits: &str) -> Option<u16> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u16>().ok().filter(|port| *port != 0)
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

/// Autofill candidate rule (R6 step 4): a saved credential stored
/// under `saved_origin` may fill at `page_url` only on an exact-origin
/// match. Non-HTTPS pages never fill unless the saved origin itself
/// is that exact http origin (explicitly saved there). Pure.
pub fn autofill_allowed(saved_origin: &str, page_url: &str) -> bool {
    let Some(page_origin) = origin_of(page_url) else {
        return false;
    };
    if page_origin != saved_origin {
        return false;
    }
    // Exact match already implies the scheme; http only fills when
    // the credential was explicitly saved for that http origin.
    true
}

/// True when both URLs have origins and they are equal. Subdomains do
/// not match their parent, and default-port spellings collapse.
pub fn same_origin(a: &str, b: &str) -> bool {
    match (origin_of(a), origin_of(b)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(to_hex(&[]), "");
        assert_eq!(from_hex(""), Ok(vec![]));
        let bytes = [0x00u8, 0xff, 0xab, 0x10];
        assert_eq!(to_hex(&bytes), "00ffab10");
        assert_eq!(from_hex("00ffab10"), Ok(bytes.to_vec()));
        assert_eq!(from_hex("00FFAB10"), Ok(bytes.to_vec()));
    }

    #[test]
    fn hex_rejects_odd_length_and_bad_chars() {
        assert_eq!(from_hex("abc"), Err(VaultError::InvalidHexOddLength));
        assert_eq!(
            from_hex("0g"),
            Err(VaultError::InvalidHexCharacter {
                index: 1,
                byte: b'g'
            })
        );
        assert_eq!(
            from_hex("zz"),
            Err(VaultError::InvalidHexCharacter {
                index: 0,
                byte: b'z'
            })
        );
    }

    #[test]
    fn secret_bytes_wipe_zeroes_contents() {
        let mut secret = SecretBytes::new(b"hunter2".to_vec());
        assert_eq!(secret.len(), 7);
        assert!(!secret.is_empty());
        secret.wipe();
        assert_eq!(secret.as_slice(), &[0u8; 7]);
        let copied: SecretBytes = b"abc".as_slice().into();
        assert_eq!(copied.as_slice(), b"abc");
        assert!(SecretBytes::default().is_empty());
    }

    #[test]
    fn sealing_fails_closed_on_bad_version_and_garbage() {
        let sealed = SealedSecret {
            version: SEALED_VERSION,
            ciphertext: vec![1, 2, 3],
        };
        // Garbage ciphertext never unseals (DPAPI rejects it; off
        // Windows the backend is unavailable) — either way, no plaintext.
        assert!(unseal_secret(&sealed).is_err());
        let future = SealedSecret {
            version: SEALED_VERSION + 1,
            ciphertext: vec![1],
        };
        assert_eq!(
            unseal_secret(&future),
            Err(VaultError::UnsupportedVersion(SEALED_VERSION + 1))
        );
    }

    #[cfg(windows)]
    #[test]
    fn vault_lock_idle_and_workstation_lock() {
        // S2: starts locked; unlock+touch refreshes; idle expiry
        // requires the timeout; workstation lock always locks.
        let mut lock = VaultLock::new(1_000);
        assert!(lock.is_locked());
        assert!(!lock.idle_expired(10_000), "locked: never idle-expired");
        lock.touch(500); // no-op while locked
        lock.unlock(1_000);
        assert!(!lock.is_locked());
        assert!(!lock.idle_expired(1_999));
        assert!(lock.idle_expired(2_000));
        lock.touch(1_500);
        assert!(!lock.idle_expired(2_499));
        assert!(lock.apply_idle(2_500), "idle apply locks");
        assert!(lock.is_locked());
        assert!(!lock.apply_idle(9_999), "already locked: nothing to do");
        lock.unlock(3_000);
        assert!(lock.on_workstation_lock());
        assert!(lock.is_locked());
        assert!(!lock.on_workstation_lock(), "second lock reports false");
        // Zero timeout disables idle locking entirely.
        let mut never = VaultLock::new(0);
        never.unlock(0);
        assert!(!never.idle_expired(i64::MAX / 2));
    }

    #[test]
    fn dpapi_round_trip_on_current_user() {
        let sealed = seal_secret(b"hunter2").expect("dpapi seals");
        assert_eq!(sealed.version, SEALED_VERSION);
        assert!(!sealed.ciphertext.is_empty());
        let opened = unseal_secret(&sealed).expect("dpapi unseals");
        assert_eq!(opened, b"hunter2");
        // Tampered ciphertext fails closed.
        let mut tampered = sealed.clone();
        if let Some(first) = tampered.ciphertext.first_mut() {
            *first ^= 0xff;
        }
        assert!(unseal_secret(&tampered).is_err());
    }

    #[test]
    fn sealed_blob_round_trips_and_rejects_garbage() {
        let sealed = SealedSecret {
            version: SEALED_VERSION,
            ciphertext: vec![9, 8, 7],
        };
        let blob = sealed.to_blob();
        assert_eq!(blob.get(..8), Some(SEALED_MAGIC.as_slice()));
        assert_eq!(SealedSecret::from_blob(&blob), Ok(sealed));
        assert_eq!(SealedSecret::from_blob(&[]), Err(VaultError::InvalidBlob));
        assert_eq!(
            SealedSecret::from_blob(&blob[..10]),
            Err(VaultError::InvalidBlob)
        );
        let mut bad_magic = blob.clone();
        bad_magic[0] = b'X';
        assert_eq!(
            SealedSecret::from_blob(&bad_magic),
            Err(VaultError::InvalidBlob)
        );
        let mut future = blob;
        future[8] = 2;
        assert_eq!(
            SealedSecret::from_blob(&future),
            Err(VaultError::UnsupportedVersion(2))
        );
    }

    #[cfg(windows)]
    #[test]
    fn generate_password_length_charset_and_uniqueness() {
        // F9: CSPRNG generation — clamped length, alphabet-only
        // characters, and (practically) never a repeat.
        let a = generate_password(20).expect("csprng available");
        assert_eq!(a.len(), 20);
        assert!(
            a.as_slice()
                .iter()
                .all(|byte| PASSWORD_ALPHABET.contains(byte)),
            "generated password escapes the alphabet"
        );
        let b = generate_password(20).expect("csprng available");
        assert_ne!(a.as_slice(), b.as_slice());
        assert_eq!(
            generate_password(4).expect("clamps").len(),
            PASSWORD_MIN_LEN
        );
        assert_eq!(
            generate_password(4096).expect("clamps").len(),
            PASSWORD_MAX_LEN
        );
    }

    #[test]
    fn origin_normalizes_case_userinfo_and_default_ports() {
        assert_eq!(
            origin_of("HTTPS://User@Example.COM.:443/path?q=1#frag"),
            Some("https://example.com".to_owned())
        );
        assert_eq!(
            origin_of("http://example.com:80/"),
            Some("http://example.com".to_owned())
        );
        assert_eq!(
            origin_of("http://example.com:8080/a"),
            Some("http://example.com:8080".to_owned())
        );
        assert_eq!(
            origin_of("https://[2001:DB8::1]:443/"),
            Some("https://[2001:db8::1]".to_owned())
        );
        assert!(same_origin(
            "https://example.com/a",
            "https://EXAMPLE.com:443/b"
        ));
        assert!(!same_origin(
            "https://example.com/",
            "https://sub.example.com/"
        ));
        assert!(!same_origin("http://example.com/", "https://example.com/"));
    }

    #[test]
    fn autofill_is_exact_origin_only() {
        assert!(autofill_allowed(
            "https://example.com",
            "https://example.com/login?next=/home"
        ));
        assert!(autofill_allowed(
            "https://example.com",
            "https://EXAMPLE.com:443/form"
        ));
        assert!(!autofill_allowed(
            "https://example.com",
            "https://sub.example.com/login"
        ));
        assert!(!autofill_allowed(
            "https://example.com",
            "http://example.com/login"
        ));
        assert!(!autofill_allowed(
            "https://example.com",
            "https://example.com.evil.test/login"
        ));
        assert!(!autofill_allowed("https://example.com", "about:blank"));
        // Explicitly-saved http origin fills only at that http origin.
        assert!(autofill_allowed(
            "http://intranet.local",
            "http://intranet.local/login"
        ));
        assert!(!autofill_allowed(
            "http://intranet.local",
            "https://intranet.local/login"
        ));
    }

    #[test]
    fn origin_rejects_non_http_and_malformed_urls() {
        for url in [
            "ftp://example.com/",
            "file:///etc/passwd",
            "tessera://newtab",
            "data:text/html,hi",
            "example.com/no-scheme",
            "https://",
            "https://example.com:notaport/",
            "https://exa mple.com/",
        ] {
            assert_eq!(origin_of(url), None, "{url}");
            assert!(!same_origin(url, url), "{url}");
        }
    }
}
