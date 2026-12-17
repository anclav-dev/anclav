//! What a server says of itself, read strictly (its kernel release, its boot id).

/// Longest accepted kernel boot id (`/proc/sys/kernel/random/boot_id`).
const BOOT_ID_MAX: usize = 64;

/// Parses `(major, minor)` from a Linux `uname -r` release string
/// (e.g. `"6.12.117+deb13-cloud-arm64"` -> `Some((6, 12))`).
pub fn parse_kernel_version(raw: &str) -> Option<(u32, u32)> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return None;
    }
    let (major_str, rest) = trimmed.split_once('.')?;
    if major_str.is_empty() || !major_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minor_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    if minor_len == 0 {
        return None;
    }
    let minor_str = &rest[..minor_len];
    if let Some(next) = rest.as_bytes().get(minor_len)
        && !matches!(next, b'.' | b'-' | b'+')
    {
        return None;
    }
    let major = major_str.parse::<u32>().ok()?;
    let minor = minor_str.parse::<u32>().ok()?;
    Some((major, minor))
}

/// Validates a server kernel `boot_id`: 1–64 ASCII alphanumeric or `-` characters,
/// not starting with `-` (covers standard Linux UUIDs and rejects control/shell bytes).
pub fn parse_boot_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= BOOT_ID_MAX
        && !trimmed.starts_with('-')
        && trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    valid.then(|| trimmed.to_owned())
}
