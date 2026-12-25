use super::*;
use std::cell::Cell;

/// A module with `oec_alloc` giving address 1024 and the function `body` as `oec_request` (address in local 0, length in 1).
fn module(before: &str, body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module {before} (memory (export "memory") 1)
            (func (export "oec_alloc") (param i32) (result i32) (i32.const 1024))
            (func (export "oec_request") (param i32 i32) (result i64) {body}))"#
    ))
    .unwrap()
}

/// The address and the length of the request as the answer.
const ECHO: &str = "(i64.or (i64.shl (i64.extend_i32_u (local.get 0)) (i64.const 32)) (i64.extend_i32_u (local.get 1)))";

const ENDLESS: &str = "(loop $l (br $l)) (unreachable)";

fn small() -> Limits {
    Limits { module: 64 << 10, memory: 1 << 20, fuel: 50_000_000 }
}

fn refused(wasm: &[u8]) -> Error {
    Sandbox::open(wasm, small()).err().expect("the module is refused")
}

fn ask(body: &str, request: &[u8]) -> Result<Vec<u8>, Error> {
    Sandbox::open(&module("", body), small()).unwrap().ask(request, &|| false)
}

#[test]
fn a_module_answers_a_request() {
    assert_eq!(ask(ECHO, "{\"method\":\"describe\", \"ü\":1}".as_bytes()).unwrap(), "{\"method\":\"describe\", \"ü\":1}".as_bytes());
    assert_eq!(ask(ECHO, b"").unwrap(), b"");
}

#[test]
fn a_module_that_wants_files_or_the_network_is_refused_by_name() {
    let files = r#"(import "wasi_snapshot_preview1" "path_open" (func (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
                   (import "wasi_snapshot_preview1" "fd_read" (func (param i32 i32 i32 i32) (result i32)))"#;
    assert_eq!(refused(&module(files, ECHO)), Error::Imports(vec!["wasi_snapshot_preview1.path_open".into(), "wasi_snapshot_preview1.fd_read".into()]));
    let network = r#"(import "wasi_snapshot_preview1" "sock_send" (func (param i32 i32 i32 i32 i32) (result i32)))"#;
    assert_eq!(refused(&module(network, ECHO)), Error::Imports(vec!["wasi_snapshot_preview1.sock_send".into()]));
}

#[test]
fn no_other_import_is_let_through_either() {
    for import in [
        r#"(import "wasi_snapshot_preview1" "clock_time_get" (func (param i32 i64 i32) (result i32)))"#,
        r#"(import "wasi_snapshot_preview1" "random_get" (func (param i32 i32) (result i32)))"#,
        r#"(import "env" "anything" (global i32))"#,
        r#"(import "env" "table" (table 1 funcref))"#,
    ] {
        assert!(matches!(refused(&module(import, ECHO)), Error::Imports(names) if names.len() == 1), "{import}");
    }
}

#[test]
fn an_endless_loop_ends_with_the_fuel() {
    assert_eq!(ask(ENDLESS, b"x"), Err(Error::Fuel));
    // Also in the function that runs before any request.
    let start = module("(func $s (loop $l (br $l))) (start $s)", ECHO);
    assert_eq!(refused(&start), Error::Fuel);
}

#[test]
fn a_request_has_the_fuel_it_is_given() {
    let sandbox = Sandbox::open(&module("", ENDLESS), Limits { fuel: u64::MAX, ..small() }).unwrap();
    let portions = Cell::new(0);
    let asked = || {
        portions.set(portions.get() + 1);
        false
    };
    assert_eq!(sandbox.ask_within(b"x", 3 * PORTION, &asked), Err(Error::Fuel));
    assert_eq!(portions.get(), 3);
}

#[test]
fn a_cancelled_request_ends_long_before_its_fuel() {
    let sandbox = Sandbox::open(&module("", ENDLESS), Limits { fuel: u64::MAX, ..small() }).unwrap();
    let asked = Cell::new(0);
    let cancelled = || {
        asked.set(asked.get() + 1);
        asked.get() == 3
    };
    assert_eq!(sandbox.ask(b"x", &cancelled), Err(Error::Cancelled));
    assert_eq!(asked.get(), 3);
}

#[test]
fn a_request_goes_on_after_a_portion_of_fuel() {
    // Counts to 2,000,000 (more than one portion) and answers with the request.
    let count = format!("(local $n i32) (loop $l (local.set $n (i32.add (local.get $n) (i32.const 1))) (br_if $l (i32.lt_u (local.get $n) (i32.const 2000000)))) {ECHO}");
    let sandbox = Sandbox::open(&module("", &count), small()).unwrap();
    let portions = Cell::new(0);
    let cancelled = || {
        portions.set(portions.get() + 1);
        false
    };
    assert_eq!(sandbox.ask(b"abc", &cancelled).unwrap(), b"abc");
    assert!(portions.get() > 0, "it ran in one portion");
}

#[test]
fn more_memory_than_the_limit_is_refused() {
    // One page of 64 KiB is there, the limit is 16.
    let grow = |pages: u32| format!("(drop (memory.grow (i32.const {pages}))) {ECHO}");
    assert_eq!(ask(&grow(15), b"x").unwrap(), b"x");
    assert_eq!(ask(&grow(16), b"x"), Err(Error::Memory));
    // A request that cannot fit is not even started, a module that starts with too much is refused.
    assert_eq!(ask(ECHO, &vec![0; (1 << 20) + 1]), Err(Error::Memory));
    let large = wat::parse_str(r#"(module (memory (export "memory") 17))"#).unwrap();
    assert_eq!(refused(&large), Error::Memory);
}

#[test]
fn endless_recursion_and_a_panic_stop_the_request_only() {
    let recursion = wat::parse_str(
        r#"(module (memory (export "memory") 1)
            (func (export "oec_alloc") (param i32) (result i32) (i32.const 0))
            (func $f (export "oec_request") (param i32 i32) (result i64) (i64.add (call $f (local.get 0) (local.get 1)) (i64.const 1))))"#,
    )
    .unwrap();
    let sandbox = Sandbox::open(&recursion, small()).unwrap();
    assert!(matches!(sandbox.ask(b"x", &|| false), Err(Error::Stopped(_))));
    // Panics when the request is empty.
    let sandbox = Sandbox::open(&module("", &format!("(if (i32.eqz (local.get 1)) (then (unreachable))) {ECHO}")), small()).unwrap();
    assert!(matches!(sandbox.ask(b"", &|| false), Err(Error::Stopped(_))));
    assert_eq!(sandbox.ask(b"x", &|| false).unwrap(), b"x");
}

#[test]
fn a_request_leaves_nothing_for_the_next() {
    // Counts the requests in its memory and answers with the counter.
    let count = "(i32.store8 (i32.const 0) (i32.add (i32.load8_u (i32.const 0)) (i32.const 1))) (i64.const 1)";
    let sandbox = Sandbox::open(&module("", count), small()).unwrap();
    assert_eq!(sandbox.ask(b"x", &|| false).unwrap(), [1]);
    assert_eq!(sandbox.ask(b"x", &|| false).unwrap(), [1]);
}

#[test]
fn a_module_without_the_interface_is_refused() {
    let wat = |text: &str| wat::parse_str(text).unwrap();
    assert_eq!(refused(&wat("(module)")), Error::Interface("memory"));
    assert_eq!(refused(&wat(r#"(module (memory (export "memory") 1))"#)), Error::Interface("oec_alloc"));
    let other_type = r#"(module (memory (export "memory") 1) (func (export "oec_alloc") (param i32) (result i32) (i32.const 0)) (func (export "oec_request") (param i32) (result i64) (i64.const 0)))"#;
    assert_eq!(refused(&wat(other_type)), Error::Interface("oec_request"));
    assert!(matches!(refused(b"not a module"), Error::Invalid(_)));
    assert_eq!(refused(&vec![0; (64 << 10) + 1]), Error::TooLarge);
}

#[test]
fn an_answer_outside_the_memory_is_an_error() {
    // 2 bytes from the last address, then the largest address and length.
    assert_eq!(ask("(i64.const 0xffff00000002)", b"x"), Err(Error::Interface("oec_request")));
    assert_eq!(ask("(i64.const -1)", b"x"), Err(Error::Interface("oec_request")));
}

#[test]
fn a_sandbox_is_asked_from_several_threads() {
    let sandbox = Sandbox::open(&module("", ECHO), small()).unwrap();
    std::thread::scope(|s| {
        for n in 0..4u8 {
            let sandbox = &sandbox;
            s.spawn(move || assert_eq!(sandbox.ask(&[n; 100], &|| false).unwrap(), [n; 100]));
        }
    });
}

/// Grows its memory page by page, as many pages as the request is long, and answers with the request.
fn growing() -> String {
    format!("(local $n i32) (local.set $n (local.get 1)) (block $e (loop $l (br_if $e (i32.eqz (local.get $n))) (if (i32.eq (memory.grow (i32.const 1)) (i32.const -1)) (then (unreachable))) (local.set $n (i32.sub (local.get $n) (i32.const 1))) (br $l))) {ECHO}")
}

/// Portions around and far below the fuel a page of memory costs: the growth then falls on the end of one.
const TINY: [u64; 8] = [1, 7, 100, 500, 1_000, 1_023, 1_500, 5_000];

#[test]
fn memory_grows_where_a_portion_of_fuel_ends_up_to_the_limit_and_no_further() {
    // One page of 64 KiB is there, the limit is 16.
    for portion in TINY {
        let mut sandbox = Sandbox::open(&module("", &growing()), small()).unwrap();
        sandbox.portion = portion;
        for pages in 0..=20 {
            let request = vec![b'x'; pages];
            let expected = if pages <= 15 { Ok(request.clone()) } else { Err(Error::Memory) };
            assert_eq!(sandbox.ask(&request, &|| false), expected, "{pages} pages in portions of {portion}");
        }
    }
}

#[test]
fn a_growth_the_fuel_does_not_reach_for_is_no_lack_of_memory() {
    let mut sandbox = Sandbox::open(&module("", &growing()), Limits { fuel: 5_000, ..small() }).unwrap();
    for portion in TINY {
        sandbox.portion = portion;
        assert_eq!(sandbox.ask(&[b'x'; 15], &|| false), Err(Error::Fuel), "in portions of {portion}");
    }
}

#[test]
fn a_module_with_a_maximum_of_its_own_is_told_that_it_is_reached() {
    let own = wat::parse_str(
        r#"(module (memory (export "memory") 1 2)
            (func (export "oec_alloc") (param i32) (result i32) (i32.const 0))
            (func (export "oec_request") (param i32 i32) (result i64) (i32.store (i32.const 0) (memory.grow (i32.const 5))) (i64.const 4)))"#,
    )
    .unwrap();
    assert_eq!(Sandbox::open(&own, small()).unwrap().ask(b"", &|| false).unwrap(), (-1i32).to_le_bytes());
}
