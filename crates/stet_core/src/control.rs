//! The cancellation of long operations.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::Error;

/// Cancels an operation from another thread. All clones control the same operation.
#[derive(Clone, Debug, Default)]
pub struct Control {
    is_canceled: Arc<AtomicBool>,
}

impl Control {
    /// Ends the operation as soon as possible.
    pub fn cancel(&self) {
        self.is_canceled.store(true, Ordering::Relaxed);
    }

    /// Returns whether [`Self::cancel`] was called.
    pub fn is_canceled(&self) -> bool {
        self.is_canceled.load(Ordering::Relaxed)
    }

    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.is_canceled() {
            Err(Error::Canceled)
        } else {
            Ok(())
        }
    }
}
