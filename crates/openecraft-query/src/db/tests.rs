use super::*;

const LOW: Durability = Durability::Low;
const HIGH: Durability = Durability::High;

fn x(db: &Db, name: &'static str) -> Result<u64, Error> {
    Ok(*db.input::<_, u64>(name, &())?)
}

fn sum(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(x(db, "a")? + x(db, "b")?)
}
const SUM: Query<u64, u64> = Query { name: "sum", run: sum };

fn parity(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(x(db, "a")? % 2)
}
const PARITY: Query<u64, u64> = Query { name: "parity", run: parity };

fn label(db: &Db, _: u64) -> Result<String, Error> {
    Ok(format!("parity {}", db.get(&PARITY, 0)?))
}
const LABEL: Query<u64, String> = Query { name: "label", run: label };

fn base(db: &Db, _: u64) -> Result<u64, Error> {
    x(db, "a")
}
const BASE: Query<u64, u64> = Query { name: "base", run: base };
fn left(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&BASE, 0)? + 1)
}
const LEFT: Query<u64, u64> = Query { name: "left", run: left };
fn right(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&BASE, 0)? * 2)
}
const RIGHT: Query<u64, u64> = Query { name: "right", run: right };
fn top(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&LEFT, 0)? + *db.get(&RIGHT, 0)?)
}
const TOP: Query<u64, u64> = Query { name: "top", run: top };

fn db_ab() -> Db {
    let mut db = Db::new();
    db.set_input("a", &(), 1u64, LOW);
    db.set_input("b", &(), 2u64, LOW);
    db
}

#[test]
fn reads_are_recorded_and_results_cached() {
    let mut db = db_ab();
    assert_eq!(*db.get(&SUM, 0).unwrap(), 3);
    assert_eq!(*db.get(&SUM, 0).unwrap(), 3);
    assert_eq!(db.recomputed("sum"), 1);
    db.set_input("b", &(), 5u64, LOW);
    assert_eq!(*db.get(&SUM, 0).unwrap(), 6);
    assert_eq!(db.recomputed("sum"), 2);
}

#[test]
fn an_equal_input_and_an_unread_input_recompute_nothing() {
    let mut db = db_ab();
    db.set_input("other", &(), 1u64, LOW);
    db.get(&PARITY, 0).unwrap();
    let rev = db.revision();
    db.set_input("a", &(), 1u64, LOW);
    assert_eq!(db.revision(), rev);
    db.set_input("other", &(), 2u64, LOW);
    db.set_input("b", &(), 9u64, LOW);
    db.get(&PARITY, 0).unwrap();
    assert_eq!(db.recomputed("parity"), 1);
}

#[test]
fn an_equal_result_stops_the_chain() {
    let mut db = db_ab();
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 1");
    db.set_input("a", &(), 3u64, LOW);
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 1");
    assert_eq!((db.recomputed("parity"), db.recomputed("label")), (2, 1));
    db.set_input("a", &(), 4u64, LOW);
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 0");
    assert_eq!((db.recomputed("parity"), db.recomputed("label")), (3, 2));
}

#[test]
fn a_diamond_computes_each_query_once_per_edit() {
    let mut db = db_ab();
    assert_eq!(*db.get(&TOP, 0).unwrap(), 4);
    db.set_input("a", &(), 10u64, LOW);
    assert_eq!(*db.get(&TOP, 0).unwrap(), 31);
    for name in ["base", "left", "right", "top"] {
        assert_eq!(db.recomputed(name), 2, "{name}");
    }
}

#[test]
fn reads_that_changed_with_the_data_are_followed() {
    fn pick(db: &Db, _: u64) -> Result<u64, Error> {
        x(db, if x(db, "flag")? == 0 { "a" } else { "b" })
    }
    const PICK: Query<u64, u64> = Query { name: "pick", run: pick };
    let mut db = db_ab();
    db.set_input("flag", &(), 0u64, LOW);
    assert_eq!(*db.get(&PICK, 0).unwrap(), 1);
    db.set_input("b", &(), 7u64, LOW);
    db.get(&PICK, 0).unwrap();
    assert_eq!(db.recomputed("pick"), 1);
    db.set_input("flag", &(), 1u64, LOW);
    assert_eq!(*db.get(&PICK, 0).unwrap(), 7);
    db.set_input("a", &(), 5u64, LOW);
    db.get(&PICK, 0).unwrap();
    assert_eq!(db.recomputed("pick"), 2);
}

#[test]
fn arguments_are_separate_queries() {
    fn times(db: &Db, n: u64) -> Result<u64, Error> {
        Ok(x(db, "a")? * n)
    }
    const TIMES: Query<u64, u64> = Query { name: "times", run: times };
    let db = db_ab();
    assert_eq!((*db.get(&TIMES, 2).unwrap(), *db.get(&TIMES, 3).unwrap()), (2, 3));
    assert_eq!(db.recomputed("times"), 2);
}

#[test]
fn a_cycle_is_an_error() {
    fn ping(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&PONG, 0)?)
    }
    fn pong(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&PING, 0)?)
    }
    const PING: Query<u64, u64> = Query { name: "ping", run: ping };
    const PONG: Query<u64, u64> = Query { name: "pong", run: pong };
    let db = Db::new();
    assert_eq!(db.get(&PING, 0), Err(Error::Cycle(vec!["ping", "pong"])));
    // nothing half computed stays, the engine is usable
    assert_eq!(db.get(&PONG, 0), Err(Error::Cycle(vec!["pong", "ping"])));
}

#[test]
fn a_missing_input_is_an_error() {
    let db = Db::new();
    assert_eq!(db.get(&SUM, 0), Err(Error::MissingInput("a")));
}

#[test]
fn durable_results_are_not_checked_after_a_volatile_edit() {
    fn rules(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&BASE_HIGH, 0)? + 1)
    }
    fn base_high(db: &Db, _: u64) -> Result<u64, Error> {
        x(db, "lib")
    }
    const RULES: Query<u64, u64> = Query { name: "rules", run: rules };
    const BASE_HIGH: Query<u64, u64> = Query { name: "base_high", run: base_high };
    let mut db = db_ab();
    db.set_input("lib", &(), 1u64, HIGH);
    db.get(&RULES, 0).unwrap();
    db.get(&SUM, 0).unwrap();

    db.set_input("a", &(), 5u64, LOW);
    let before = db.checked();
    db.get(&RULES, 0).unwrap();
    assert_eq!(db.checked(), before, "no read of the durable result was compared");
    db.get(&SUM, 0).unwrap();
    assert!(db.checked() > before, "the volatile one was");

    db.set_input("lib", &(), 2u64, HIGH);
    assert_eq!(*db.get(&RULES, 0).unwrap(), 3);
    assert_eq!(db.recomputed("rules"), 2);
}

#[test]
fn a_result_reading_a_volatile_input_is_volatile() {
    fn mixed(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(x(db, "lib")? + x(db, "a")?)
    }
    const MIXED: Query<u64, u64> = Query { name: "mixed", run: mixed };
    let mut db = db_ab();
    db.set_input("lib", &(), 1u64, HIGH);
    db.get(&MIXED, 0).unwrap();
    db.set_input("a", &(), 5u64, LOW);
    assert_eq!(*db.get(&MIXED, 0).unwrap(), 6);
}

#[test]
fn cancelling_stops_the_evaluation_and_keeps_the_cache_usable() {
    let mut db = db_ab();
    db.get(&SUM, 0).unwrap();
    let token = db.cancel_token();
    db.set_input("a", &(), 5u64, LOW);
    token.cancel();
    assert_eq!(db.get(&SUM, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(*db.get(&SUM, 0).unwrap(), 7);
}

#[test]
fn a_query_that_is_cancelled_while_running_leaves_no_result() {
    fn stopper(db: &Db, _: u64) -> Result<u64, Error> {
        db.cancel_token().cancel();
        Ok(*db.get(&BASE, 0)?)
    }
    const STOPPER: Query<u64, u64> = Query { name: "stopper", run: stopper };
    let mut db = db_ab();
    assert_eq!(db.get(&STOPPER, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(db.get(&STOPPER, 0), Err(Error::Cancelled));
    assert_eq!(db.recomputed("stopper"), 2, "not kept as a result");
}

#[test]
fn a_query_that_swallows_a_cancelled_child_keeps_no_result() {
    fn swallow(db: &Db, _: u64) -> Result<u64, Error> {
        db.cancel_token().cancel();
        Ok(db.get(&BASE, 0).map(|v| *v).unwrap_or(99))
    }
    const SWALLOW: Query<u64, u64> = Query { name: "swallow", run: swallow };
    let mut db = db_ab();
    assert_eq!(db.get(&SWALLOW, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(db.get(&SWALLOW, 0), Err(Error::Cancelled));
    assert_eq!(db.recomputed("swallow"), 2);
}

#[test]
fn an_input_that_drops_its_durability_invalidates_readers() {
    let mut db = Db::new();
    db.set_input("a", &(), 1u64, HIGH);
    assert_eq!(*db.get(&BASE, 0).unwrap(), 1);
    db.set_input("a", &(), 2u64, LOW);
    assert_eq!(*db.get(&BASE, 0).unwrap(), 2);
}

#[test]
fn a_failed_read_is_a_dependency() {
    fn optional(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(x(db, "late").unwrap_or(0))
    }
    const OPTIONAL: Query<u64, u64> = Query { name: "optional", run: optional };
    let mut db = Db::new();
    assert_eq!(*db.get(&OPTIONAL, 0).unwrap(), 0);
    db.set_input("late", &(), 7u64, HIGH);
    assert_eq!(*db.get(&OPTIONAL, 0).unwrap(), 7);
}

/// Random graphs: every query reads a few earlier nodes, chosen by the value of an
/// earlier one (so reads change with the data), and returns a small number (so equal
/// results occur). After random edits the incremental values equal a fresh database.
#[test]
fn incremental_equals_full_recompute_on_random_graphs() {
    const INPUTS: u64 = 6;
    const QUERIES: u64 = 24;

    fn node(db: &Db, n: u64) -> Result<u64, Error> {
        if n < INPUTS {
            return Ok(*db.input::<_, u64>("in", &n)?);
        }
        Ok(*db.get(&NODE, n)?)
    }
    fn body(db: &Db, n: u64) -> Result<u64, Error> {
        let first = node(db, n * 7 % n)?;
        let mut acc = first;
        for k in 0..(first % 3) + 1 {
            acc = (acc * 31 + node(db, (n * 13 + k * 5 + first) % n)?) % 5;
        }
        Ok(acc % 4)
    }
    const NODE: Query<u64, u64> = Query { name: "node", run: body };

    fn all(db: &Db) -> Vec<u64> {
        (INPUTS..INPUTS + QUERIES).map(|n| node(db, n).unwrap()).collect()
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut values: Vec<u64> = (0..INPUTS).map(|_| next() % 4).collect();
    let mut db = Db::new();
    for (i, v) in values.iter().enumerate() {
        db.set_input("in", &(i as u64), *v, if i < 2 { HIGH } else { LOW });
    }
    for _ in 0..300 {
        let i = (next() % INPUTS) as usize;
        values[i] = next() % 4;
        db.set_input("in", &(i as u64), values[i], if i < 2 { HIGH } else { LOW });
        let mut fresh = Db::new();
        for (j, v) in values.iter().enumerate() {
            fresh.set_input("in", &(j as u64), *v, LOW);
        }
        assert_eq!(all(&db), all(&fresh));
    }
    assert!(db.recomputed("node") < 300 * QUERIES as usize, "incremental work stayed below full work");
}

fn item(db: &Db, n: u64) -> Result<u64, Error> {
    Ok(*db.input::<_, u64>("item", &n)? * 10)
}
const ITEM: Query<u64, u64> = Query { name: "item_x10", run: item };
fn shown(db: &Db, n: u64) -> Result<u64, Error> {
    Ok(*db.get(&ITEM, n)? + 1)
}
const SHOWN: Query<u64, u64> = Query { name: "shown", run: shown };
fn items(db: &Db, _: u64) -> Result<u64, Error> {
    let mut total = 0;
    for n in db.input::<_, Vec<u64>>("items", &())?.iter() {
        total += *db.get(&ITEM, *n)?;
    }
    Ok(total)
}
const ITEMS: Query<u64, u64> = Query { name: "items", run: items };

fn db_items(keys: &[u64]) -> Db {
    let mut db = Db::new();
    for &n in keys {
        db.set_input("item", &n, n, LOW);
    }
    db.set_input("items", &(), keys.to_vec(), LOW);
    db
}

#[test]
fn removing_an_input_drops_its_readers_and_theirs() {
    let mut db = db_items(&[1, 2, 3]);
    for n in [1, 2, 3] {
        db.get(&SHOWN, n).unwrap();
    }
    assert_eq!(*db.get(&ITEMS, 0).unwrap(), 60);
    assert_eq!((db.inputs(), db.memos()), (4, 7));
    db.set_input("items", &(), vec![1u64, 3], LOW);
    db.remove_input("item", &2u64);
    // `item(2)`, `shown(2)` and the sum that read it are gone.
    assert_eq!((db.inputs(), db.memos()), (3, 4));
    assert_eq!(*db.get(&ITEMS, 0).unwrap(), 40);
    assert_eq!(*db.get(&SHOWN, 3).unwrap(), 31);
    assert_eq!((db.recomputed("item_x10"), db.recomputed("shown")), (3, 3), "the results of the other keys are kept");
}

#[test]
fn removing_inputs_raises_the_revision_once_and_an_absent_one_not_at_all() {
    let mut db = db_items(&[1, 2, 3]);
    let rev = db.revision();
    db.remove_inputs("item", [&1u64, &2, &9]);
    assert_eq!((db.revision(), db.inputs()), (Revision(rev.0 + 1), 2));
    db.remove_input("item", &9u64);
    db.remove_input("other", &());
    assert_eq!(db.revision(), Revision(rev.0 + 1));
}

#[test]
fn a_removed_input_is_missing_even_for_a_durable_result() {
    fn lib(db: &Db, _: u64) -> Result<u64, Error> {
        x(db, "lib")
    }
    const LIB: Query<u64, u64> = Query { name: "lib", run: lib };
    let mut db = Db::new();
    db.set_input("lib", &(), 1u64, HIGH);
    db.set_input("other", &(), 1u64, HIGH);
    assert_eq!(*db.get(&LIB, 0).unwrap(), 1);
    db.remove_input("lib", &());
    assert_eq!(db.get(&LIB, 0), Err(Error::MissingInput("lib")));
    db.set_input("lib", &(), 1u64, HIGH);
    assert_eq!(*db.get(&LIB, 0).unwrap(), 1);
    assert_eq!(db.recomputed("lib"), 3);
}

#[test]
fn a_key_that_comes_back_is_computed_from_its_new_value() {
    let mut db = db_items(&[1, 2]);
    assert_eq!(*db.get(&SHOWN, 2).unwrap(), 21);
    assert_eq!(*db.get(&ITEMS, 0).unwrap(), 30);
    db.remove_input("item", &2u64);
    db.set_input("item", &2u64, 5u64, LOW);
    assert_eq!(*db.get(&SHOWN, 2).unwrap(), 51);
    assert_eq!(*db.get(&ITEMS, 0).unwrap(), 60);
    // The same value again is a new input too: computed, never taken from before.
    db.remove_input("item", &2u64);
    db.set_input("item", &2u64, 5u64, LOW);
    assert_eq!(*db.get(&SHOWN, 2).unwrap(), 51);
    assert_eq!(db.recomputed("shown"), 3);
}

#[test]
fn a_copy_keeps_what_the_original_removes() {
    let mut db = db_items(&[1, 2]);
    db.get(&ITEMS, 0).unwrap();
    let copy = db.clone();
    db.remove_input("item", &2u64);
    assert_eq!((copy.inputs(), copy.memos()), (3, 3));
    assert_eq!(*copy.get(&ITEMS, 0).unwrap(), 30);
    assert_eq!((db.inputs(), db.memos()), (2, 1));
}

fn double(db: &Db, i: u64) -> Result<u64, Error> {
    Ok(*db.input::<u64, u64>("one", &i)? * 2)
}
const DOUBLE: Query<u64, u64> = Query { name: "double", run: double };
fn total(db: &Db, n: u64) -> Result<u64, Error> {
    (0..n).map(|i| db.get(&DOUBLE, i).map(|v| *v)).sum()
}
const TOTAL: Query<u64, u64> = Query { name: "total", run: total };

/// A copy is made for every edit: it shares what is held, and an edit copies only the parts it writes, although all
/// results are found up to date again.
#[test]
fn an_edit_after_a_copy_copies_the_parts_it_changes_only() {
    const N: u64 = 1_000;
    let mut db = Db::new();
    (0..N).for_each(|i| db.set_input("one", &i, i, LOW));
    let before = *db.get(&TOTAL, N).unwrap();
    let copy = db.clone();
    let apart = |db: &Db| {
        let (a, b) = (db.0.borrow(), copy.0.borrow());
        (a.inputs.apart(&b.inputs), a.memos.at.apart(&b.memos.at), a.memos.held.apart(&b.memos.held))
    };
    let blocks = (N as usize + 1).div_ceil(crate::shared::BLOCK);
    assert_eq!(apart(&db), (0, 0, (blocks, 0)));

    let (ran, checked) = (db.recomputed("double"), db.checked());
    db.set_input("one", &500u64, 700u64, LOW);
    assert_eq!(*db.get(&TOTAL, N).unwrap(), before + 400);
    assert_eq!(db.recomputed("double") - ran, 1);
    assert!(db.checked() - checked > N as usize / 2, "the other results are checked");
    let (inputs, places, (_, held)) = apart(&db);
    assert!((inputs, places) == (1, 0) && held <= 2, "{inputs} parts of the inputs, {places} of the places and {held} blocks copied");

    // The value comes out as before with the same reads: the result is not written.
    let mut db = copy.clone();
    db.set_input("a", &(), 3u64, LOW);
    db.set_input("b", &(), 0u64, LOW);
    db.get(&LABEL, 0).unwrap();
    let copy = db.clone();
    db.set_input("a", &(), 5u64, LOW);
    let ran = db.recomputed("parity");
    db.get(&LABEL, 0).unwrap();
    assert_eq!(db.recomputed("parity") - ran, 1);
    assert_eq!(db.0.borrow().memos.held.apart(&copy.0.borrow().memos.held).1, 0);
}

/// Copies and originals edited in turn hold what a database of their own inputs would.
#[test]
fn copies_that_share_their_parts_never_see_the_edits_of_each_other() {
    const N: u64 = 100;
    let mut dbs = vec![Db::new()];
    (0..N).for_each(|i| dbs[0].set_input("one", &i, i, LOW));
    let mut held: Vec<Vec<u64>> = vec![(0..N).collect()];
    let mut n = 7u64;
    for step in 0..300 {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let (at, i) = ((n >> 40) as usize % dbs.len(), (n >> 20) % N);
        if step % 20 == 0 && dbs.len() < 6 {
            let copy = dbs[at].clone();
            dbs.push(copy);
            held.push(held[at].clone());
        }
        if step % 7 == 0 {
            // Gone with the results that read it, and new again.
            dbs[at].remove_input("one", &i);
        }
        dbs[at].set_input("one", &i, step, LOW);
        held[at][i as usize] = step;
        for (db, held) in dbs.iter().zip(&held) {
            assert_eq!(*db.get(&TOTAL, N).unwrap(), held.iter().sum::<u64>() * 2, "step {step}");
            assert_eq!((db.inputs(), db.memos()), (N as usize, N as usize + 1), "step {step}");
        }
    }
}

/// Random removals and returns of keys: the values equal a fresh database of the keys
/// that are there, and nothing is held for a key that is gone.
#[test]
fn incremental_with_removals_equals_a_fresh_database() {
    const KEYS: u64 = 12;
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut live: BTreeMap<u64, u64> = (0..KEYS).map(|n| (n, n)).collect();
    let mut db = db_items(&live.keys().copied().collect::<Vec<_>>());
    let ask = |db: &Db, live: &BTreeMap<u64, u64>| -> Vec<u64> {
        let mut out = vec![*db.get(&ITEMS, 0).unwrap()];
        out.extend(live.keys().map(|n| *db.get(&SHOWN, *n).unwrap()));
        out
    };
    for _ in 0..200 {
        let n = next() % KEYS;
        if live.remove(&n).is_some() && next() % 2 == 0 {
            db.remove_input("item", &n);
        } else {
            let v = next() % 4;
            live.insert(n, v);
            db.set_input("item", &n, v, LOW);
        }
        let keys: Vec<u64> = live.keys().copied().collect();
        db.set_input("items", &(), keys.clone(), LOW);
        let mut fresh = Db::new();
        for (k, v) in &live {
            fresh.set_input("item", k, *v, LOW);
        }
        fresh.set_input("items", &(), keys, LOW);
        assert_eq!(ask(&db, &live), ask(&fresh, &live));
        assert_eq!((db.inputs(), db.memos()), (fresh.inputs(), fresh.memos()));
    }
}

#[test]
fn a_result_not_asked_for_goes_after_the_turns_kept_and_comes_back_equal() {
    let mut db = db_items(&[1, 2]);
    assert_eq!((*db.get(&SHOWN, 1).unwrap(), *db.get(&SHOWN, 2).unwrap()), (11, 21));
    let mut gone = Vec::new();
    for turn in 1..=8u64 {
        gone.push(db.turn(4));
        db.set_input("item", &1u64, 10 + turn, LOW);
        db.get(&SHOWN, 1).unwrap();
    }
    // `shown` and `item_x10` of 2, at the second count of four turns; those of 1 stay.
    assert_eq!(gone, [0, 0, 0, 0, 0, 0, 0, 2]);
    assert_eq!((db.inputs(), db.memos()), (3, 2));
    let runs = db.recomputed("shown");
    assert_eq!(*db.get(&SHOWN, 2).unwrap(), 21);
    assert_eq!(db.recomputed("shown"), runs + 1);
}

#[test]
fn what_a_result_in_use_read_stays_even_if_only_its_reader_is_asked_for() {
    fn lib(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.input::<_, u64>("lib", &())? + 1)
    }
    const LIB: Query<u64, u64> = Query { name: "lib_read", run: lib };
    fn user(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&LIB, 0)? * 2)
    }
    const USER: Query<u64, u64> = Query { name: "lib_user", run: user };
    let mut db = Db::new();
    db.set_input("lib", &(), 1u64, Durability::High);
    for turn in 0..20u64 {
        // The edits are of an input neither read: durability spares looking at `lib_read`.
        db.set_input("page", &(), turn, LOW);
        assert_eq!(*db.get(&USER, 0).unwrap(), 4);
        assert_eq!(db.turn(3), 0);
    }
    assert_eq!((db.recomputed("lib_read"), db.recomputed("lib_user")), (1, 1));
}

#[test]
fn turns_without_an_edit_keep_what_is_asked_for() {
    let mut db = db_items(&[1]);
    for _ in 0..10 {
        db.get(&SHOWN, 1).unwrap();
        assert_eq!(db.turn(2), 0);
    }
    assert_eq!(db.recomputed("shown"), 1);
}

#[test]
fn the_sizes_count_inputs_results_and_reads_by_name() {
    let db = db_items(&[1, 2]);
    db.get(&ITEMS, 0).unwrap();
    db.get(&SHOWN, 1).unwrap();
    let sizes: Vec<_> = db.sizes().iter().map(|s| (s.name, s.inputs, s.results, s.reads)).collect();
    assert_eq!(sizes, [("item", 2, 0, 0), ("item_x10", 0, 2, 2), ("items", 1, 1, 3), ("shown", 0, 1, 1)]);
}

/// Random edits with some of the results asked for in every turn: the values equal those of a fresh
/// database whether they were dropped or not, and what is held stays below what was ever asked for.
#[test]
fn incremental_with_turns_equals_a_fresh_database() {
    const KEYS: u64 = 40;
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut values: Vec<u64> = (0..KEYS).collect();
    let mut db = Db::new();
    for (k, v) in values.iter().enumerate() {
        db.set_input("item", &(k as u64), *v, LOW);
    }
    let mut dropped = 0;
    for turn in 0..400u64 {
        dropped += db.turn(5);
        let (k, v) = (next() % KEYS, next() % 4);
        values[k as usize] = v;
        db.set_input("item", &k, v, LOW);
        // Ten keys in view, others every 50 turns.
        let first = turn / 50 * 7 % KEYS;
        for k in (first..first + 10).map(|k| k % KEYS) {
            assert_eq!(*db.get(&SHOWN, k).unwrap(), values[k as usize] * 10 + 1);
        }
        if turn % 50 > 10 {
            assert!(db.memos() <= 20, "{} results held in turn {turn}", db.memos());
        }
    }
    assert!(dropped > 0);
}

/// A result kept from an earlier run is not computed until something it read changes.
#[test]
fn a_seeded_result_is_taken_until_a_read_changes() {
    let mut db = db_ab();
    let reads = [Key::new("a", &()), Key::new("b", &())];
    assert!(db.seed(&SUM, 0, 3, &reads));
    assert!(!db.seed(&SUM, 0, 9, &reads), "a result there stays");
    assert_eq!((*db.get(&SUM, 0).unwrap(), db.recomputed("sum")), (3, 0));
    db.set_input("c", &(), 7u64, LOW);
    assert_eq!((*db.get(&SUM, 0).unwrap(), db.recomputed("sum")), (3, 0));
    db.set_input("a", &(), 4u64, LOW);
    assert_eq!((*db.get(&SUM, 0).unwrap(), db.recomputed("sum")), (6, 1));
}

/// A seed names reads the database has; another is refused, and the query runs.
#[test]
fn a_seed_with_an_unknown_or_outdated_read_is_refused() {
    let mut db = db_ab();
    assert!(!db.seed(&PARITY, 0, 1, &[Key::new("sum", &0u64)]), "no such result yet");
    assert_eq!(*db.get(&SUM, 0).unwrap(), 3);
    db.set_input("a", &(), 2u64, LOW);
    assert!(!db.seed(&PARITY, 0, 1, &[Key::new("sum", &0u64)]), "of an earlier revision");
    assert_eq!(*db.get(&SUM, 0).unwrap(), 4);
    assert!(db.seed(&PARITY, 0, 0, &[Key::new("sum", &0u64)]));
    db.set_input("a", &(), 3u64, LOW);
    assert_eq!((*db.get(&PARITY, 0).unwrap(), db.recomputed("parity")), (1, 1));
}
