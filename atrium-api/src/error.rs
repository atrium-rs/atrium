#![doc = "Error types."]
use thiserror::Error;

/// Error type for this crate.
#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    IpldCoreSerde(#[from] ipld_core::serde::SerdeError),
    #[error(transparent)]
    SerdeJson(#[from] serde_json::Error),
    #[error("not allowed in ATProtocol")]
    NotAllowed,
}

// `serde_json::Error` can hold an `io::Error`, which is not unwind safe, so `Error` would not be
// either. Unwind safety is advisory, and an error value has no invariant that a panic could leave
// broken, so it is asserted here, as `anyhow::Error` does.
impl std::panic::UnwindSafe for Error {}
impl std::panic::RefUnwindSafe for Error {}

/// Type alias to use this library's [`Error`](enum@crate::error::Error) type in a [`Result`](core::result::Result).
pub type Result<T> = core::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::Error;
    use std::panic::{RefUnwindSafe, UnwindSafe};

    #[test]
    fn error_is_send_sync_and_unwind_safe() {
        fn assert_traits<T: Send + Sync + UnwindSafe + RefUnwindSafe>() {}
        assert_traits::<Error>();
    }
}
