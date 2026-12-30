//! Work on many items with all processors.

use std::{
    panic,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use crate::{Control, Error};

/// Calls `action` for each item, and returns the results in the order of the items.
///
/// The threads take the items in their order.
///
/// # Errors
///
/// Returns [`Error::Canceled`] after a cancellation.
pub(crate) fn map<T: Sync, R: Send>(
    items: &[T],
    control: &Control,
    action: impl Fn(&T) -> R + Sync,
) -> Result<Vec<R>, Error> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut results = Vec::new();
        while !control.is_canceled() {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                break;
            };
            results.push((index, action(item)));
        }
        results
    };
    let threads = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(items.len());
    let mut results = thread::scope(|scope| {
        let handles = (0..threads).map(|_| scope.spawn(work)).collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect::<Vec<_>>()
    });
    control.check()?;
    results.sort_unstable_by_key(|(index, _)| *index);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order() {
        let items = (0..1000).collect::<Vec<_>>();
        let results = map(&items, &Control::default(), |item| item * 2).unwrap();
        assert_eq!(
            results,
            items.iter().map(|item| item * 2).collect::<Vec<_>>()
        );
        assert!(
            map(&[0; 0], &Control::default(), |item| *item)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn stops_after_a_cancellation() {
        let control = Control::default();
        let calls = AtomicUsize::new(0);
        let result = map(&[0; 10_000], &control, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            control.cancel();
        });
        assert!(matches!(result, Err(Error::Canceled)));
        assert!(calls.into_inner() < 10_000);
    }
}
