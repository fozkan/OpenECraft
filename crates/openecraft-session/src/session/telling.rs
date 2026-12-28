//! What the host of a folder tells its guests, beside the window (roadmap 3.14).
//!
//! A guest hears of a step only once its line is on the disk and, on a share, the lease was still held after that
//! (`share::Hosting::confirm`): it acts on it. The window asks for the flush and goes on; a job waits for it, checks the
//! lease, and publishes the lines and answers the requests in the order they were given ([`Telling`]).
//!
//! What waits here is in the journal, or about to be: a crash loses nothing a guest was told. A host that goes tells
//! what waits first ([`Telling::finish`]).

use openecraft_core::engine::Txn;
use openecraft_core::store::journal::Flushing;
use openecraft_core::store::local::{Answer, Reply, Teller};
use openecraft_jobs::Runner;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Something to tell.
pub(super) enum Word {
    /// The transactions of these lines, the last line of the journal being `seq`: the guests read the files again where
    /// they could not be flushed or the lease not be checked.
    Lines { lines: Vec<(u64, Txn)>, flush: Flushing, seq: u64 },
    /// The guests read the files again for what the host has up to this line.
    Reset(u64),
    /// The answer to a request. One that says a step was applied waits for its flush, and is not given where the lease
    /// cannot be checked then: the guest sends the step again, to this host or the next one. A journal that cannot write
    /// keeps the line in memory and the folds write the change: applied all the same.
    Answer { reply: Reply, answer: Answer, flush: Option<Flushing> },
}

impl Word {
    fn tell(self, teller: &Teller) {
        match self {
            Word::Lines { lines, flush, seq } => {
                if !flush.wait() || teller.confirm().is_err() {
                    return teller.reset(seq);
                }
                for (seq, txn) in &lines {
                    teller.publish(*seq, txn);
                }
            }
            Word::Reset(seq) => teller.reset(seq),
            Word::Answer { reply, answer, flush } => {
                if let Some(flush) = flush {
                    flush.wait();
                    if teller.confirm().is_err() {
                        return;
                    }
                }
                reply.answer(answer);
            }
        }
    }
}

#[derive(Default)]
struct Queue {
    waiting: Mutex<VecDeque<(Teller, Word)>>,
    /// Held while words are told: one thread at a time, in their order.
    turn: Mutex<()>,
    /// A job was started and has not looked into `waiting` yet.
    started: AtomicBool,
}

impl Queue {
    fn tell(&self) {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        self.started.store(false, Ordering::SeqCst);
        loop {
            let next = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
            let Some((teller, word)) = next else { return };
            word.tell(&teller);
        }
    }
}

/// The words the guests are still to hear, oldest first.
#[derive(Default)]
pub(super) struct Telling {
    queue: Arc<Queue>,
}

impl Telling {
    /// Tells `word` after those before it, in a job of `runner`.
    pub(super) fn tell(&self, runner: &Runner, teller: Teller, word: Word) {
        self.queue.waiting.lock().unwrap_or_else(PoisonError::into_inner).push_back((teller, word));
        if !self.queue.started.swap(true, Ordering::SeqCst) {
            let queue = Arc::clone(&self.queue);
            runner.start::<_, ()>("", move |_| queue.tell());
        }
    }

    /// Whether everything was told.
    pub(super) fn is_over(&self) -> bool {
        self.queue.waiting.lock().unwrap_or_else(PoisonError::into_inner).is_empty() && self.queue.turn.try_lock().is_ok()
    }

    /// Tells what waits and waits for it: before the host goes.
    pub(super) fn finish(&self) {
        self.queue.tell();
    }
}
