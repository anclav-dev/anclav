//! A size as a person types it: a number with a unit («1.5G», «70000 MB»,
//! «512 MiB»). The command line takes it so; the app's field reads the same
//! words (`web/src/shared/size-words.ts`).

use thiserror::Error;

const MIB_PER_GIB: f64 = 1024.0;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SizeTextError {
    #[error("not a size: write a number and a unit, like 1.5G or 768M")]
    NotASize,
    #[error("the unit is M (MB, MiB) or G (GB, GiB): {0:?} is neither")]
    Unit(String),
    #[error("a size needs a unit: {0}M or {0}G")]
    NoUnit(String),
    #[error("too large a size")]
    TooLarge,
}

/// The size in whole MiB: a decimal point or comma is allowed, a unit is
/// required (a bare number could mean either), and a size that is not a whole
/// number of MiB is rounded to the nearest one: disks and memory are kept in MiB.
pub fn parse_size_mib(text: &str) -> Result<u32, SizeTextError> {
    let text = text.trim();
    let number_len = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(number_len);
    let digits = number.replace(',', ".");
    let value: f64 = digits.parse().map_err(|_| SizeTextError::NotASize)?;
    let factor = match unit.trim().to_ascii_lowercase().as_str() {
        "" => return Err(SizeTextError::NoUnit(number.to_owned())),
        "m" | "mb" | "mib" => 1.0,
        "g" | "gb" | "gib" => MIB_PER_GIB,
        other => return Err(SizeTextError::Unit(other.to_owned())),
    };
    let mib = (value * factor).round();
    if mib >= f64::from(u32::MAX) {
        return Err(SizeTextError::TooLarge);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a rounded value in 0..u32::MAX"
    )]
    Ok(mib as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_with_a_unit_is_mib_whatever_the_spelling() {
        for (text, mib) in [
            ("512M", 512),
            ("512 mb", 512),
            ("512MiB", 512),
            ("1.5G", 1536),
            ("1,5 GB", 1536),
            (" 2gib ", 2048),
            ("70000M", 70000),
            ("0.3G", 307),
        ] {
            assert_eq!(parse_size_mib(text), Ok(mib), "{text}");
        }
    }

    #[test]
    fn what_is_not_a_size_says_why() {
        assert_eq!(parse_size_mib(""), Err(SizeTextError::NotASize));
        assert_eq!(parse_size_mib("G"), Err(SizeTextError::NotASize));
        assert_eq!(parse_size_mib("1.2.3G"), Err(SizeTextError::NotASize));
        assert_eq!(parse_size_mib("64"), Err(SizeTextError::NoUnit("64".into())));
        assert_eq!(parse_size_mib("5 T"), Err(SizeTextError::Unit("t".into())));
        assert_eq!(parse_size_mib("99999999999G"), Err(SizeTextError::TooLarge));
    }
}
