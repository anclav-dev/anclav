//! What a file's first bytes say it is, for a preview: text (UTF-8, no NUL) or
//! one of four image types by their signatures. Never by the name.

/// An image the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageType {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    Text,
    Image(ImageType),
    /// Nothing to show.
    None,
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";
const GIF87: &[u8] = b"GIF87a";
const GIF89: &[u8] = b"GIF89a";
const RIFF: &[u8] = b"RIFF";
const WEBP: &[u8] = b"WEBP";
/// Where `WEBP` stands in a RIFF file.
const WEBP_AT: usize = 8;

/// What the start of a file is.
pub fn sniff(head: &[u8]) -> Preview {
    let image = if head.starts_with(PNG) {
        Some(ImageType::Png)
    } else if head.starts_with(JPEG) {
        Some(ImageType::Jpeg)
    } else if head.starts_with(GIF87) || head.starts_with(GIF89) {
        Some(ImageType::Gif)
    } else if head.starts_with(RIFF) && head.get(WEBP_AT..WEBP_AT + WEBP.len()) == Some(WEBP) {
        Some(ImageType::Webp)
    } else {
        None
    };
    match image {
        Some(t) => Preview::Image(t),
        None if text_prefix(head).is_some() => Preview::Text,
        None => Preview::None,
    }
}

/// The text of `bytes`: UTF-8 without NUL, but for a character cut at their end
/// (a part of a file), which is left for the next part. None when not text.
pub fn text_prefix(bytes: &[u8]) -> Option<&str> {
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    (!text.contains('\0')).then_some(text)
}
