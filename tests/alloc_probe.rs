//! Allocation probe for the parser: counts heap allocations for parsing a
//! generated DBC corpus (audit 2026-12-09 wave 2 evidence).
//!
//! Runs identically against the pre-interner and post-interner trees; the
//! printed ALLOCS line is the measured claim, not an assertion.
#![allow(unsafe_code)] // probe-only counting allocator; the library stays unsafe-free
#![allow(clippy::expect_used)] // test assertions (house convention: tests/parse.rs:4)

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: pure delegation to System with a counter increment.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        // SAFETY: delegation to the system allocator with the same layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the pointer/layout pair came from System.alloc above.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn gen_dbc(messages: usize, signals_per: usize) -> String {
    let mut s = String::from("VERSION \"probe\"\n\nBU_: ECU_A ECU_B Sensor\n\n");
    for m in 0..messages {
        s.push_str(&format!("BO_ {} Msg_{m}: 8 ECU_A\n", 1000 + m));
        for sg in 0..signals_per {
            s.push_str(&format!(
                " SG_ Sig_{m}_{sg} : {sg}|8@1+ (1,0) [0|255] \"unit\" ECU_B,Sensor\n"
            ));
        }
        s.push('\n');
    }
    s
}

#[test]
fn parse_allocations() {
    let input = gen_dbc(500, 8);
    ALLOCS.store(0, Relaxed);
    let dbc = dbc_parse::Dbc::parse(&input).expect("generated corpus parses");
    let allocs = ALLOCS.load(Relaxed);
    println!(
        "ALLOCS={allocs} messages={} signals={} input_bytes={}",
        dbc.messages.len(),
        dbc.messages.iter().map(|m| m.signals.len()).sum::<usize>(),
        input.len()
    );
}
