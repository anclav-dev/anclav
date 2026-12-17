//! Failures of the data directory's stores the person must act on, as the
//! page's codes: data a newer anclav wrote, settings that cannot be read, and
//! secrets another process is moving.

use anclav_store_fs::{DataFormatError, SecretsBusy, SettingsUnreadable};

use crate::error::{Code, CommandError};

/// The code for an adapter's error, when it is one of these (also inside an
/// `io::Error`, as a lock's holder reports it); `None` for any other.
pub(crate) fn store_code(e: &(dyn std::error::Error + 'static)) -> Option<CommandError> {
    let inner = e
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::get_ref)
        .map(|inner| inner as &(dyn std::error::Error + 'static));
    [Some(e), inner].into_iter().flatten().find_map(code_of)
}

fn code_of(e: &(dyn std::error::Error + 'static)) -> Option<CommandError> {
    if let Some(DataFormatError::Newer { format, own }) = e.downcast_ref::<DataFormatError>() {
        return Some(
            CommandError::new(Code::DataNewer)
                .with("format", format)
                .with("own", own),
        );
    }
    if let Some(unreadable) = e.downcast_ref::<SettingsUnreadable>() {
        return Some(CommandError::new(Code::SettingsUnreadable).with("file", unreadable.path.display()));
    }
    e.is::<SecretsBusy>()
        .then(|| CommandError::new(Code::SecretsBusy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_failures_get_codes_of_their_own_even_inside_an_io_error() {
        let newer = DataFormatError::Newer { format: 2, own: 1 };
        let e = store_code(&newer).unwrap();
        assert_eq!(e.code, Code::DataNewer);
        let held = std::io::Error::other(DataFormatError::Newer { format: 3, own: 1 });
        assert_eq!(store_code(&held).unwrap().code, Code::DataNewer);
        assert_eq!(store_code(&SecretsBusy).unwrap().code, Code::SecretsBusy);
        let other = std::io::Error::other("disk full");
        assert!(store_code(&other).is_none());
    }
}
