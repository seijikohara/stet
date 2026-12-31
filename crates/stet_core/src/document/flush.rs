//! Waiting until a disk contains the content of a file.

use std::{fs::File, io};

use rustix::io::{Errno, retry_on_intr};

/// Waits until the disk contains the content of a file, also after a power failure.
///
/// Some network volumes cannot empty the memory of their disk. For such a volume, the function
/// waits until the server has the content.
///
/// # Errors
///
/// Returns an error if the volume cannot store the content.
pub(super) fn flush(file: &File) -> io::Result<()> {
    flush_with(
        || file.sync_all(),
        || Ok(retry_on_intr(|| rustix::fs::fsync(file))?),
    )
}

/// Calls `complete`, which also empties the memory of the disk. If the volume does not support
/// the function, for example with many SMB servers, this function calls `simple`.
fn flush_with(
    complete: impl FnOnce() -> io::Result<()>,
    simple: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    match complete() {
        Err(error) if is_unsupported(&error) => simple(),
        result => result,
    }
}

fn is_unsupported(error: &io::Error) -> bool {
    // The file system of WebDAV returns `ENOTTY`.
    matches!(
        Errno::from_io_error(error),
        Some(Errno::NOTSUP | Errno::OPNOTSUPP | Errno::NOTTY)
    )
}

#[cfg(test)]
mod tests {
    use std::io::{Seek as _, Write as _};

    use super::*;

    #[test]
    fn a_volume_without_the_complete_function_uses_the_simple_function() {
        for code in [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOTTY] {
            let complete = || Err(io::Error::from(code));
            flush_with(complete, || Ok(())).unwrap();
            let failure = || Err(io::Error::from(Errno::IO));
            let error = flush_with(complete, failure).unwrap_err();
            assert_eq!(Errno::from_io_error(&error), Some(Errno::IO), "{code:?}");
        }
    }

    #[test]
    fn another_failure_of_the_complete_function_stays() {
        let simple = || -> io::Result<()> { panic!("the simple function") };
        flush_with(|| Ok(()), simple).unwrap();
        for code in [Errno::IO, Errno::NOSPC, Errno::DQUOT, Errno::INVAL] {
            let error = flush_with(|| Err(io::Error::from(code)), simple).unwrap_err();
            assert_eq!(Errno::from_io_error(&error), Some(code));
        }
    }

    #[test]
    fn a_file_of_a_local_volume_keeps_its_content() {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"content").unwrap();
        flush(&file).unwrap();
        file.rewind().unwrap();
        assert_eq!(io::read_to_string(&file).unwrap(), "content");
    }
}
