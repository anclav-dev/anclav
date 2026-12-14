//! A body as it was before its content coding (gzip, deflate, br, zstd), read up
//! to a cap. Done off the network's thread, by whoever keeps the journal.

use std::io::Read;

/// `bytes` decoded by `coding` (the `Content-Encoding` header, codings in the
/// order applied), at most `cap` of it; true when cut there. A coding not known,
/// or bytes that do not decode, give the bytes as they came.
pub fn decode(coding: Option<&str>, bytes: &[u8], cap: usize) -> (Vec<u8>, bool) {
    let codings: Vec<String> = coding
        .unwrap_or("")
        .split(',')
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty() && c != "identity")
        .collect();
    let mut body = bytes.to_vec();
    let mut cut = false;
    for c in codings.iter().rev() {
        let reader: Box<dyn Read + '_> = match c.as_str() {
            "gzip" | "x-gzip" => Box::new(flate2::read::MultiGzDecoder::new(body.as_slice())),
            "deflate" => Box::new(flate2::read::ZlibDecoder::new(body.as_slice())),
            "br" => Box::new(brotli_decompressor::Decompressor::new(body.as_slice(), 4096)),
            "zstd" => match ruzstd::decoding::StreamingDecoder::new(body.as_slice()) {
                Ok(d) => Box::new(d),
                Err(_) => return (bytes.to_vec(), false),
            },
            _ => return (bytes.to_vec(), false),
        };
        let mut out = Vec::new();
        let limit = u64::try_from(cap).unwrap_or(u64::MAX) + 1;
        // A stream cut short (a broken answer) still gives what came.
        let read = reader.take(limit).read_to_end(&mut out);
        if read.is_err() && out.is_empty() {
            return (bytes.to_vec(), false);
        }
        if out.len() > cap {
            out.truncate(cap);
            cut = true;
        }
        body = out;
    }
    (body, cut)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn gzip_and_deflate_decode_and_unknown_codings_pass_as_they_are() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(b"{\"a\":1}").unwrap();
        let gz = gz.finish().unwrap();
        assert_eq!(decode(Some("gzip"), &gz, 100), (b"{\"a\":1}".to_vec(), false));
        assert_eq!(decode(Some("gzip"), &gz, 3), (b"{\"a".to_vec(), true));
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(b"hi").unwrap();
        assert_eq!(decode(Some("deflate"), &z.finish().unwrap(), 10).0, b"hi");
        assert_eq!(decode(Some("snappy"), b"raw", 10).0, b"raw");
        assert_eq!(decode(None, b"raw", 10).0, b"raw");
    }

    #[test]
    fn zstd_decodes() {
        // `printf hello | zstd -c | xxd -i`
        let z = [
            0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x58, 0x29, 0x00, 0x00, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0xa3, 0x6d,
            0x9f, 0x88,
        ];
        assert_eq!(decode(Some("zstd"), &z, 10).0, b"hello");
    }
}
