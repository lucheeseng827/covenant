//! What reading a contract may hold on the heap, however its anchors and aliases are built.
//!
//! Its own test binary: the allocator below counts every allocation in the process, so no other
//! test may run beside these. They take a lock to run one at a time.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use covenant::spec::Contract;

static HELD: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = HELD.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        HELD.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The most held at once while `f` ran, beyond what was held when it began.
fn peak<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let base = HELD.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let out = f();
    (out, PEAK.load(Ordering::Relaxed).saturating_sub(base))
}

const MIB: usize = 1024 * 1024;

/// A contract-shaped document whose anchors nest: each level is ten aliases of the one before,
/// so the parser records ten times the events at each level to replay them.
fn nested(levels: usize) -> String {
    let mut text = String::from(
        "covenant: 1\nl0: &l0 [\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\"]\n",
    );
    for i in 1..=levels {
        let aliases = vec![format!("*l{}", i - 1); 10].join(",");
        text.push_str(&format!("l{i}: &l{i} [{aliases}]\n"));
    }
    text
}

/// One anchor of many values, aliased many times: what it expands to grows with the square of
/// the file.
fn wide(values: usize, aliases: usize) -> String {
    format!(
        "covenant: 1\nz: &a [{}]\nzz: [{}]\n",
        vec!["x"; values].join(","),
        vec!["*a"; aliases].join(",")
    )
}

#[test]
fn nested_anchors_are_refused_without_holding_much() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let text = nested(9);
    assert!(text.len() < 1024, "{} bytes", text.len());
    let (read, peak) = peak(|| Contract::load(&text, "laughs.yaml").map(|_| ()));
    let err = read.expect_err("a billion laughs is refused").to_string();
    assert!(err.contains("laughs.yaml"), "{err}");
    assert!(peak < 16 * MIB, "held {} MiB at once", peak / MIB);
}

#[test]
fn one_anchor_aliased_many_times_is_refused_without_holding_much() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let text = wide(3_000, 3_000);
    let (read, peak) = peak(|| Contract::load(&text, "wide.yaml").map(|_| ()));
    let err = read
        .expect_err("nine million values are refused")
        .to_string();
    assert!(err.contains("wide.yaml"), "{err}");
    assert!(peak < 16 * MIB, "held {} MiB at once", peak / MIB);
}

/// What the limits leave room for: a contract that uses one anchor in each of its fields reads.
#[test]
fn a_contract_that_reuses_an_anchor_in_every_field_reads() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut text =
        String::from("covenant: 1\nid: wide\nversion: 1.0.0\nmodels:\n  orders:\n    fields:\n");
    text.push_str("      f0: &text {type: string, required: true}\n");
    for i in 1..2_000 {
        text.push_str(&format!("      f{i}: *text\n"));
    }
    let (read, _) = peak(|| Contract::load(&text, "reuse.yaml"));
    let loaded = read.expect("2,000 fields sharing one anchor read");
    assert_eq!(loaded.contract.models["orders"].fields.len(), 2_000);
}
