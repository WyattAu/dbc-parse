//! Criterion bench: DBC parse and signal decode hot paths.
//!
//! `parse_motohawk`/`parse_multiplex` cover the checked-in toy fixtures;
//! `parse_generated_5k` covers dataset scale: a synthetic but realistic
//! database (~500 messages × 10 signals = 5000 signals, plus per-message
//! `VAL_` tables and `BA_` attributes) generated deterministically at
//! bench startup — generation runs once, outside the measured loop.

// Test/bench file: criterion_group! generates undocumented items, and bench
// bodies unwrap known-good fixtures by design.
#![allow(
    missing_docs,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing
)]

use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;
use std::string::String;

const MOTOHAWK: &str = include_str!("../tests/files/motohawk.dbc");
const MULTIPLEX: &str = include_str!("../tests/files/multiplex.dbc");

/// Dataset-scale dimensions: ~500 messages × 10 signals = 5000 signals —
/// the size of a mid-size production powertrain DBC.
const GENERATED_MESSAGES: u32 = 500;
const SIGNALS_PER_MESSAGE: u32 = 10;

/// Deterministic LCG (Park–Miller) so the generated file is byte-identical
/// across runs and machines — no RNG dependency.
struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .checked_mul(48_271)
            .expect("no overflow within the bench's iteration count")
            % 0x7FFF_FFFF;
        // Denominator chosen so the remainder fits u32 for all seeds.
        #[allow(clippy::cast_possible_truncation)]
        {
            self.0 as u32
        }
    }
}

/// Generates a realistic DBC text: `GENERATED_MESSAGES` CAN-FD messages
/// (dlc 16, 128 bits) with `SIGNALS_PER_MESSAGE` byte-aligned Intel-layout
/// signals each (widths 16/8…/8, total 80 bits), varying scaling, units,
/// receiver lists, plus a `VAL_` table and a `BA_` cycle-time attribute
/// per message. Deterministic for a fixed seed.
fn generated_dbc() -> String {
    let mut rng = Lcg(20_261_209);
    let mut out = String::with_capacity(1 << 20);
    out.push_str("VERSION \"generated-bench\"\n\nNS_ :\n\tCM_\n\tBA_DEF_\n\tBA_\n\tVAL_\n\nBS_:\n\nBU_: BCM1 ENG1 ABS1 Vector__XXX\n\n");
    for m in 0..GENERATED_MESSAGES {
        // Standard 11-bit ids, spread like a real bus segment map.
        let id = 0x100 + m;
        let dlc = 16;
        out.push_str(&std::format!("BO_ {id} MSG_{m}: {dlc} ENG1\n"));
        // Byte-aligned Intel layout: one 16-bit signal + nine 8-bit
        // signals = 80 bits, inside the 128-bit payload.
        let mut start_bit = 0;
        for s in 0..SIGNALS_PER_MESSAGE {
            let scale = match rng.next_u32() % 4 {
                0 => 0.01,
                1 => 0.1,
                2 => 1.0,
                _ => 0.001,
            };
            let offset = f64::from(rng.next_u32() % 1000) / 10.0;
            let width: u8 = if s == 0 { 16 } else { 8 };
            let unit = match s % 4 {
                0 => "km/h",
                1 => "degC",
                2 => "kPa",
                _ => "-",
            };
            let receivers = match s % 3 {
                0 => "BCM1,ABS1",
                1 => "BCM1",
                _ => "Vector__XXX",
            };
            let min = format!("{offset:.2}");
            let max = format!("{:.2}", offset + f64::from(width) * scale * 100.0);
            out.push_str(&std::format!(
                " SG_ SIG_{m}_{s} : {start_bit}|{width}@1+ ({scale},{offset}) [{min}|{max}] \"{unit}\" {receivers}\n"
            ));
            start_bit += u16::from(width);
        }
        out.push_str(&std::format!(
            "VAL_ {id} SIG_{m}_0 0 \"Off\" 1 \"On\" 2 \"Error\" ;\n"
        ));
        out.push_str(&std::format!(
            "BA_ \"GenMsgCycleTime\" BO_ {id} {};\n",
            10 + rng.next_u32() % 1000
        ));
    }
    out
}

fn bench_parse(c: &mut Criterion) {
    c.bench_function("parse_motohawk", |b| {
        b.iter(|| Dbc::parse(black_box(MOTOHAWK)).unwrap());
    });
    c.bench_function("parse_multiplex", |b| {
        b.iter(|| Dbc::parse(black_box(MULTIPLEX)).unwrap());
    });
    // Dataset scale: build the ~0.5 MB input once, measure only `parse`.
    let generated = generated_dbc();
    c.bench_function("parse_generated_5k", |b| {
        b.iter(|| Dbc::parse(black_box(&generated)).unwrap());
    });
}

fn bench_decode(c: &mut Criterion) {
    let dbc = Dbc::parse(MOTOHAWK).unwrap();
    let message = &dbc.messages[0];
    let payload = [0x01, 0xA1, 0x02, 0x1A, 0xF8, 0x80, 0x00, 0x00];
    c.bench_function("unpack_motohawk", |b| {
        b.iter(|| message.unpack(black_box(&payload)));
    });
}

use dbc_parse::Dbc;

criterion_group!(benches, bench_parse, bench_decode);
criterion_main!(benches);
