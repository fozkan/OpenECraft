use super::*;
use std::sync::mpsc::{channel, Receiver, Sender};

fn threads() -> Runner {
    Runner::new(|work| drop(std::thread::spawn(work)), || {})
}

/// Waits for the end of a job without a sleep: the runner's notify wakes the test.
fn runner_with_wake() -> (Runner, Receiver<()>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    (Runner::new(|work| drop(std::thread::spawn(work)), move || { let _ = tx.lock().unwrap().send(()); }), rx)
}

fn wait_for<T, P>(h: &Handle<T, P>, wake: &Receiver<()>) -> Outcome<T> {
    loop {
        if let Some(o) = h.take() {
            return o;
        }
        wake.recv().expect("the job ends");
    }
}

/// A job that reports step by step, each step waiting for a go on its channel.
fn stepper(runner: &Runner, steps: usize) -> (Handle<usize, usize>, Sender<()>, Receiver<()>) {
    let (go_tx, go_rx) = channel::<()>();
    let (seen_tx, seen_rx) = channel::<()>();
    let h = runner.start("stepping", move |ctx: &Ctx<usize>| {
        for i in 0..steps {
            if ctx.cancelled() {
                return i;
            }
            ctx.progress((i + 1) as f32 / steps as f32, &format!("step {}", i + 1));
            ctx.partial(i);
            seen_tx.send(()).unwrap();
            go_rx.recv().unwrap();
        }
        steps
    });
    (h, go_tx, seen_rx)
}

#[test]
fn progress_and_partial_results_are_seen_while_the_job_runs() {
    let runner = threads();
    let (h, go, seen) = stepper(&runner, 3);
    seen.recv().unwrap();
    assert_eq!(h.progress(), Progress { fraction: 1.0 / 3.0, label: "step 1".into() });
    assert_eq!(h.take_partials(), vec![0]);
    assert!(h.take().is_none(), "the job is still running");
    go.send(()).unwrap();
    seen.recv().unwrap();
    assert_eq!(h.progress().label, "step 2");
    assert_eq!(h.take_partials(), vec![1]);
    assert!(h.take_partials().is_empty(), "partial results are taken once");
    go.send(()).unwrap();
    seen.recv().unwrap();
    go.send(()).unwrap();
    // The job ends: wait on the channel closing instead of sleeping.
    assert!(seen.recv().is_err());
    assert_eq!(h.progress().fraction, 1.0);
    assert_eq!(h.take_partials(), vec![2]);
}

#[test]
fn cancelling_stops_the_job_at_its_next_check() {
    let (runner, wake) = runner_with_wake();
    let (h, go, seen) = stepper(&runner, 100);
    seen.recv().unwrap();
    h.cancel();
    assert!(h.is_cancelled());
    go.send(()).unwrap();
    assert_eq!(wait_for(&h, &wake), Outcome::Cancelled);
    // It did one step only: the other 99 never ran.
    assert_eq!(h.take_partials(), vec![0]);
    assert!(seen.recv().is_err());
}

#[test]
fn check_leaves_a_job_with_the_question_mark() {
    let runner = Runner::inline();
    let h = runner.start("checking", |ctx: &Ctx| -> Result<u32, Cancelled> {
        let mut n = 0;
        loop {
            ctx.check()?;
            n += 1;
            if n == 5 {
                return Ok(n);
            }
        }
    });
    assert_eq!(h.take(), Some(Outcome::Done(Ok(5))));
}

#[test]
fn a_panic_is_an_outcome() {
    let (runner, wake) = runner_with_wake();
    let h = runner.start("failing", |_: &Ctx| -> u32 { panic!("broken file") });
    assert_eq!(wait_for(&h, &wake), Outcome::Failed("broken file".into()));
    let formatted = runner.start("failing", |_: &Ctx| -> u32 { panic!("{} broken", 2) });
    assert_eq!(wait_for(&formatted, &wake), Outcome::Failed("2 broken".into()));
}

#[test]
fn a_panic_after_a_cancel_is_still_a_failure() {
    let (runner, wake) = runner_with_wake();
    let (go, wait) = channel::<()>();
    let h = runner.start("failing", move |_: &Ctx| -> u32 {
        wait.recv().unwrap();
        panic!("broken after cancel")
    });
    h.cancel();
    go.send(()).unwrap();
    assert_eq!(wait_for(&h, &wake), Outcome::Failed("broken after cancel".into()));
}

#[test]
fn the_outcome_is_taken_once() {
    let runner = Runner::inline();
    let h = runner.start("adding", |_: &Ctx| 2 + 3);
    assert_eq!(h.label, "adding");
    assert_eq!(h.take(), Some(Outcome::Done(5)));
    assert!(h.take().is_none());
}

#[test]
fn a_newer_job_of_the_key_cancels_the_older() {
    let (runner, wake) = runner_with_wake();
    let mut slots: Slots<u64, String, u8> = Slots::default();
    let (go_tx, go_rx) = channel::<()>();
    let (started_tx, started_rx) = channel::<()>();
    slots.start(&runner, 1, "revision 1", move |ctx| {
        started_tx.send(()).unwrap();
        go_rx.recv().unwrap();
        ctx.partial(1);
        "old".to_string()
    });
    started_rx.recv().unwrap();
    assert!(!slots.get(&1).unwrap().is_cancelled());
    // Revision 2 under the same key.
    slots.start(&runner, 1, "revision 2", |_| "new".to_string());
    assert_eq!(slots.len(), 1);
    go_tx.send(()).unwrap();
    // The newer job's outcome is the only one the slot gives.
    let mut got = Vec::new();
    while got.is_empty() {
        wake.recv().unwrap();
        got = slots.finished();
    }
    assert_eq!(got, vec![(1, Outcome::Done("new".to_string()))]);
    assert!(slots.is_empty());
}

#[test]
fn the_older_job_sees_the_cancel_when_replaced() {
    let (runner, wake) = runner_with_wake();
    let mut slots: Slots<&str, u32> = Slots::default();
    let (ready_tx, ready_rx) = channel::<()>();
    let (go_tx, go_rx) = channel::<()>();
    let (flag_tx, flag_rx) = channel::<bool>();
    slots.start(&runner, "layout", "old", move |ctx| {
        ready_tx.send(()).unwrap();
        go_rx.recv().unwrap();
        flag_tx.send(ctx.cancelled()).unwrap();
        1
    });
    ready_rx.recv().unwrap();
    slots.start(&runner, "layout", "new", |_| 2);
    go_tx.send(()).unwrap();
    assert!(flag_rx.recv().unwrap(), "the older job is told to stop");
    while slots.finished().is_empty() {
        wake.recv().unwrap();
    }
}

#[test]
fn another_key_is_left_alone_and_a_key_can_be_cancelled() {
    let runner = Runner::inline();
    let mut slots: Slots<&str, u32> = Slots::default();
    slots.start(&runner, "a", "a", |_| 1);
    slots.start(&runner, "b", "b", |_| 2);
    assert!(!slots.get(&"a").unwrap().is_cancelled());
    slots.cancel(&"a");
    assert!(slots.get(&"a").is_none());
    assert_eq!(slots.finished(), vec![("b", Outcome::Done(2))]);
}

#[test]
fn without_threads_the_job_runs_at_once_with_the_same_results() {
    let notified = Arc::new(Mutex::new(0));
    let n = notified.clone();
    let runner = Runner::new(|work| work(), move || *n.lock().unwrap() += 1);
    let h = runner.start("inline", |ctx: &Ctx<u32>| {
        for i in 0..3 {
            ctx.progress((i + 1) as f32 / 3.0, "working");
            ctx.partial(i);
        }
        "done"
    });
    assert_eq!(h.progress().fraction, 1.0);
    assert_eq!(h.take_partials(), vec![0, 1, 2]);
    assert_eq!(h.take(), Some(Outcome::Done("done")));
    // Six reports and the end.
    assert_eq!(*notified.lock().unwrap(), 7);
}

#[test]
fn a_job_cancelled_before_it_runs_does_not_run_its_loop() {
    // A spawner that keeps the work until told, as a browser that runs jobs in slices.
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    let runner = Runner::new(move |work| q.lock().unwrap().push(work), || {});
    let h = runner.start("queued", |ctx: &Ctx<u32>| {
        let mut steps = 0;
        while !ctx.cancelled() && steps < 10 {
            steps += 1;
        }
        steps
    });
    assert!(h.take().is_none());
    h.cancel();
    let work = queue.lock().unwrap().pop().unwrap();
    work();
    assert_eq!(h.take(), Some(Outcome::Cancelled));
}

#[test]
fn the_progress_is_kept_between_zero_and_one() {
    let runner = Runner::inline();
    let h = runner.start("clamped", |ctx: &Ctx| ctx.progress(7.0, "over"));
    assert_eq!(h.progress(), Progress { fraction: 1.0, label: "over".into() });
}

#[test]
fn a_wait_ends_with_the_job_and_leaves_its_outcome() {
    let (go, wait) = channel::<()>();
    let h: Handle<u32> = threads().start("waited for", move |_| {
        wait.recv().unwrap();
        7
    });
    assert!(!h.is_over());
    go.send(()).unwrap();
    h.wait();
    assert!(h.is_over());
    assert_eq!(h.take(), Some(Outcome::Done(7)));
    h.wait();
    let failed: Handle<()> = threads().start("fails", |_| panic!("no"));
    failed.wait();
    assert_eq!(failed.take(), Some(Outcome::Failed("no".into())));
}
