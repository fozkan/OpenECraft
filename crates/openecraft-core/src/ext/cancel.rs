//! The cancel of the run a check belongs to, for a check that waits for something that can be ended before it is done
//! (a plugin in the sandbox). The functions of checks take no such argument; the run hands it over here.

use std::cell::Cell;

type Asked = *const (dyn Fn() -> bool + Sync);

thread_local! {
    static CANCELLED: Cell<Option<Asked>> = const { Cell::new(None) };
    /// A check asked and was told that the run is cancelled: its result is none.
    static SEEN: Cell<bool> = const { Cell::new(false) };
}

/// Puts back what was there before, also after a panic.
struct Restore(Option<Asked>, bool);

impl Drop for Restore {
    fn drop(&mut self) {
        CANCELLED.set(self.0);
        SEEN.set(self.1);
    }
}

/// Runs `f`, in which [`cancelled`] asks `ask`. True beside the result when it was told yes: the result is not to be used.
pub fn until<R>(ask: &(dyn Fn() -> bool + Sync), f: impl FnOnce() -> R) -> (R, bool) {
    let ask: *const (dyn Fn() -> bool + Sync + '_) = ask;
    // SAFETY: only the lifetime changes. `cancelled` uses the pointer while `f` runs, which `ask` outlives; `Restore` removes it.
    let ask = unsafe { std::mem::transmute::<*const (dyn Fn() -> bool + Sync + '_), Asked>(ask) };
    let _restore = Restore(CANCELLED.replace(Some(ask)), SEEN.replace(false));
    let result = f();
    (result, SEEN.get())
}

/// Whether the run this thread works for is cancelled; never outside of [`until`].
pub fn cancelled() -> bool {
    // SAFETY: set by `until` from a reference that lives until it removes the pointer again.
    let yes = CANCELLED.get().is_some_and(|ask| unsafe { (*ask)() });
    if yes {
        SEEN.set(true);
    }
    yes
}

/// Whether [`cancelled`] said yes in this run.
pub fn seen() -> bool {
    SEEN.get()
}

#[cfg(test)]
mod tests;
