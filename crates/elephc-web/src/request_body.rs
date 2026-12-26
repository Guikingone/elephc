//! Purpose:
//! Receives one request body under the server's size limit, for the in-process and the isolated
//! workers.
//!
//! Called from:
//! - `crate::worker` and `crate::isolated_worker`, before the PHP handler runs.
//!
//! Key details:
//! - Without `--max-body-size`, a POST past the default limit follows php's `post_max_size`: the
//!   program runs without the body and is told its length. The excess is read and thrown away as
//!   it arrives, so it takes no memory.
//! - An explicit limit, and any other method, refuse the request: the caller answers 413. php has
//!   no limit for those methods, and running them with an empty body would lose data silently.
//! - Every in-flight collection draws on one worker-wide budget.

use std::sync::atomic::{AtomicUsize, Ordering};

use http_body_util::BodyExt;
use hyper::body::{Body, Bytes};

use crate::session::upload_progress::Tracker;

/// The size limit of request bodies and what happens past it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyLimit {
    /// Bytes a body may hold; `0` means unlimited.
    pub max: usize,
    /// Whether the operator set the limit, which then refuses every longer body.
    pub explicit: bool,
}

impl BodyLimit {
    /// Returns whether a too long body of this method is dropped, as php does, instead of refused.
    fn drops_excess(self, method: &str) -> bool {
        self.max > 0 && !self.explicit && method == "POST"
    }

    /// Returns whether the declared length already tells that the body will be dropped.
    pub(crate) fn will_drop(self, method: &str, declared: Option<&str>) -> bool {
        self.drops_excess(method)
            && declared
                .and_then(|length| length.trim().parse::<u64>().ok())
                .is_some_and(|length| length > self.max as u64)
    }
}

/// A received request body.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ReceivedBody {
    /// The bytes the program sees.
    pub(crate) bytes: Vec<u8>,
    /// The length of a body that was read and dropped for being too long, `0` otherwise.
    pub(crate) dropped: u64,
}

/// Bytes currently buffered by in-flight body collections of this worker process.
static BUFFERED_BODY_BYTES: AtomicUsize = AtomicUsize::new(0);

/// How many maximal request bodies a worker may buffer at the same time.
const BUFFERED_BODIES_PER_WORKER: usize = 16;

/// Returns the bytes a collection reserved to the worker-wide budget when it ends.
struct BodyBudgetGuard(usize);

impl BodyBudgetGuard {
    /// Reserves `extra` bytes of the worker budget (`limit` = 0 means unlimited); false past it.
    fn reserve(&mut self, extra: usize, limit: usize) -> bool {
        let total = BUFFERED_BODY_BYTES.fetch_add(extra, Ordering::Relaxed).saturating_add(extra);
        self.0 += extra;
        limit == 0 || total <= limit
    }

    /// Gives every reserved byte back.
    fn release(&mut self) {
        BUFFERED_BODY_BYTES.fetch_sub(core::mem::take(&mut self.0), Ordering::Relaxed);
    }
}

impl Drop for BodyBudgetGuard {
    /// Releases the reservation, whether the collection finished, failed or was cancelled.
    fn drop(&mut self) {
        self.release();
    }
}

/// Collects a request body into one `Vec` with a single copy, feeding `tracker` when the request
/// is a tracked upload. A body past the limit is dropped or refused (`Err`) as [`BodyLimit`]
/// says, before the over-limit chunk is stored; so many slow clients cannot together buffer an
/// unbounded amount either, since the worker's budget refuses the excess.
pub(crate) async fn receive<B>(
    mut body: B,
    limit: BodyLimit,
    method: &str,
    declared: Option<&str>,
    mut tracker: Option<Tracker>,
) -> Result<ReceivedBody, ()>
where
    B: Body<Data = Bytes> + Unpin,
{
    let budget = limit.max.saturating_mul(BUFFERED_BODIES_PER_WORKER);
    let mut guard = BodyBudgetGuard(0);
    let mut bytes: Vec<u8> = Vec::new();
    let mut received: u64 = 0;
    let mut dropping = limit.will_drop(method, declared);
    while let Some(frame) = body.frame().await {
        let Ok(data) = frame.map_err(|_| ())?.into_data() else {
            continue;
        };
        received = received.saturating_add(data.len() as u64);
        if dropping {
            continue;
        }
        if limit.max > 0 && bytes.len().saturating_add(data.len()) > limit.max {
            if !limit.drops_excess(method) {
                return Err(());
            }
            dropping = true;
            if let Some(mut tracker) = tracker.take() {
                tracker.complete(&bytes);
            }
            bytes = Vec::new();
            guard.release();
            continue;
        }
        if !guard.reserve(data.len(), budget) {
            return Err(());
        }
        bytes.extend_from_slice(&data);
        if let Some(tracker) = tracker.as_mut() {
            tracker.update(&bytes);
        }
    }
    if let Some(mut tracker) = tracker {
        tracker.complete(&bytes);
    }
    Ok(ReceivedBody { bytes, dropped: if dropping { received } else { 0 } })
}

impl ReceivedBody {
    /// php's warning for a POST body past `post_max_size`, empty for a body that was kept.
    pub(crate) fn warning(&self, limit: BodyLimit) -> String {
        if self.dropped == 0 {
            return String::new();
        }
        format!(
            "POST Content-Length of {} bytes exceeds the limit of {} bytes",
            self.dropped, limit.max
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::body::Frame;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    /// Receives `chunks` as one body and returns what the worker would get.
    fn received(
        chunks: &[&'static [u8]],
        limit: BodyLimit,
        method: &str,
        declared: Option<&str>,
    ) -> Result<ReceivedBody, ()> {
        let chunks: Vec<Bytes> = chunks.iter().map(|chunk| Bytes::from_static(chunk)).collect();
        tokio::runtime::Builder::new_current_thread().build().expect("runtime").block_on(receive(
            Chunks(chunks.into_iter()),
            limit,
            method,
            declared,
            None,
        ))
    }

    /// A body whose chunks are all ready.
    struct Chunks(std::vec::IntoIter<Bytes>);

    impl Body for Chunks {
        type Data = Bytes;
        type Error = std::convert::Infallible;

        /// Hands out the next chunk at once.
        fn poll_frame(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
            Poll::Ready(self.0.next().map(|chunk| Ok(Frame::data(chunk))))
        }
    }

    const DEFAULT: BodyLimit = BodyLimit { max: 4, explicit: false };

    /// A body at the limit is kept whole; one byte more drops all of it and counts it.
    #[test]
    fn default_limit_drops_a_longer_post() {
        let whole = ReceivedBody { bytes: b"abcd".to_vec(), dropped: 0 };
        assert_eq!(received(&[b"ab", b"cd"], DEFAULT, "POST", None), Ok(whole));
        for declared in [None, Some("7")] {
            let gone = ReceivedBody { bytes: Vec::new(), dropped: 7 };
            assert_eq!(received(&[b"ab", b"cde", b"fg"], DEFAULT, "POST", declared), Ok(gone));
        }
    }

    /// An explicit limit refuses every method, and the default one refuses what php never limits.
    #[test]
    fn explicit_limit_and_other_methods_are_refused() {
        let explicit = BodyLimit { explicit: true, ..DEFAULT };
        assert_eq!(received(&[b"abcde"], explicit, "POST", Some("5")), Err(()));
        assert_eq!(received(&[b"abcde"], DEFAULT, "PUT", Some("5")), Err(()));
    }

    /// Only a dropped body carries php's warning, which names its whole length.
    #[test]
    fn dropped_body_warns_like_php() {
        let gone = received(&[b"abcdefg"], DEFAULT, "POST", None).expect("dropped");
        assert_eq!(
            gone.warning(DEFAULT),
            "POST Content-Length of 7 bytes exceeds the limit of 4 bytes"
        );
        assert_eq!(received(&[b"ab"], DEFAULT, "POST", None).expect("kept").warning(DEFAULT), "");
    }

    /// Verifies the worker-wide body budget refuses past its limit and gives bytes back.
    #[test]
    fn body_budget_is_shared_and_released() {
        let limit = usize::MAX / 2;
        let mut guard = BodyBudgetGuard(0);
        assert!(guard.reserve(60, limit));
        assert!(guard.reserve(1, 0), "limit 0 is unlimited");
        assert_eq!(guard.0, 61);
        let mut other = BodyBudgetGuard(0);
        assert!(!other.reserve(60, 100), "second reservation exceeds the budget");
        guard.release();
        assert_eq!(guard.0, 0);
    }

    /// `0` removes the limit.
    #[test]
    fn zero_is_unlimited() {
        let limit = BodyLimit { max: 0, explicit: true };
        let whole = ReceivedBody { bytes: b"abcde".to_vec(), dropped: 0 };
        assert_eq!(received(&[b"abcde"], limit, "POST", None), Ok(whole));
    }
}
