//! Interned-identifier storage for parsed databases: one owned arena
//! blob, addressed by compact [`Sym`] handles.
//!
//! Model fields hold [`Sym`]s instead of owned `String`s, so parsing
//! performs no per-token allocation: each identifier is appended once to
//! a single blob (duplicates deduplicated through an open-addressed
//! hash index) and every read resolves through [`Interner::resolve`] or
//! the model's `name(dbc)`-style accessors.
//!
//! A [`Sym`] is meaningful only for the [`Interner`] that produced it —
//! it is an index into its own database's arena. The parser interns in
//! file order, so two parses of the same text produce equal interners,
//! keeping [`Sym`]-carrying models `PartialEq`-comparable.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// A handle to a string interned in a database's [`Interner`].
///
/// Opaque and cheap: `Copy` (cloning AST nodes clones handles, not
/// strings), `Eq`/`Hash`/`Ord` compare handles, and interning equal
/// strings yields equal handles. Resolve through the owning database —
/// [`crate::Dbc::string`] or the model's per-field accessors — or
/// directly with [`Interner::resolve`].
///
/// [`Default`] is the `u32::MAX` sentinel, which resolves to the empty
/// string on every interner; real interned handles are always in range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sym(u32);

impl Default for Sym {
    /// The sentinel handle: resolves to `""` on every interner.
    fn default() -> Self {
        Self(u32::MAX)
    }
}

/// The identifier arena of a parsed database: every interned string,
/// stored once in a single owned blob.
///
/// Spans address the blob with `u32` offsets; [`crate::Dbc::parse`]
/// rejects sources over `u32::MAX` bytes ([`crate::DbcError::
/// InputTooLarge`]) so span arithmetic cannot truncate on any supported
/// target (32-bit embedded targets cannot address such inputs at all).
///
/// Deduplication runs through an open-addressed hash index (one probe
/// on average at the ¾ load factor), so interning is O(word) with no
/// per-token allocation. Fields are private: intern through
/// [`Interner::intern`], read back through [`Interner::resolve`].
#[derive(Clone, Default, PartialEq)]
pub struct Interner {
    /// Every interned string, back to back, in first-intern order.
    blob: String,
    /// `(start, len)` byte spans into `blob`, indexed by sym value.
    spans: Vec<(u32, u32)>,
    /// Dedup index: the slot's sym value, or [`EMPTY`].
    slots: Vec<u32>,
    /// The occupied slot's `FxHash-64` (`0` marks an empty slot; real
    /// hashes are forced non-zero by [`fxhash`]).
    hashes: Vec<u64>,
}

/// Index slot sentinel: no string here.
const EMPTY: u32 = u32::MAX;

/// FxHash-64 (the rustc fast hash: rotate-xor-multiply per word) —
/// dependency-free and fast over short identifier byte runs.
fn fxhash(bytes: &[u8]) -> u64 {
    const SEED: u64 = 0x51_7c_c1_b7_27_22_04_db;
    let mut hash = SEED;
    let mut words = bytes.chunks_exact(8);
    for word in &mut words {
        // Assemble the word little-endian; identifiers are ASCII in
        // practice, so endianness only affects hash quality.
        let w = word
            .iter()
            .enumerate()
            .fold(0u64, |acc, (i, &b)| acc | u64::from(b) << (8 * i));
        hash = (hash.rotate_left(5) ^ w).wrapping_mul(SEED);
    }
    for &byte in words.remainder() {
        hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(SEED);
    }
    // `0` marks an empty slot in `hashes`; remap the (rare) genuine
    // zero hash so real entries never collide with it.
    if hash == 0 {
        SEED
    } else {
        hash
    }
}

impl Interner {
    /// Interns `s` and returns its handle. Deduplicates: interning an
    /// equal string again returns the same [`Sym`].
    pub fn intern(&mut self, s: &str) -> Sym {
        let hash = fxhash(s.as_bytes());
        if self.slots.len() >= 4 {
            // Table phase: grow first (the tiny phase can hand over a
            // 100%-full table, where the probe below would never see an
            // empty slot), then probe, then append + index.
            if (self.spans.len() + 1) * 4 > self.slots.len() * 3 {
                self.grow();
            }
            if let Some(taken) = self.find(hash, s) {
                return Sym(taken);
            }
            let sym = self.append(s);
            self.place(hash, sym);
            return Sym(sym);
        }
        // Tiny phase (< 4 syms): linear scan, no table yet.
        for (&taken, &hash_slot) in self.slots.iter().zip(&self.hashes) {
            if hash_slot == hash && self.span_is(taken, s) {
                return Sym(taken);
            }
        }
        let sym = self.append(s);
        self.slots.push(sym);
        self.hashes.push(hash);
        Sym(sym)
    }

    /// The interned string for `sym`. Resolution is total: a [`Sym`]
    /// from a *different* interner (or the [`Default`] sentinel) reads
    /// as `""` rather than panicking or index-violating.
    #[must_use]
    pub fn resolve(&self, sym: Sym) -> &str {
        let (start, len) = self.spans.get(sym.0 as usize).copied().unwrap_or_default();
        let (start, len) = (start as usize, len as usize);
        // Intern-recorded spans are char-boundary-aligned whole strings;
        // `get` keeps resolution total.
        self.blob.get(start..start + len).unwrap_or_default()
    }

    /// Number of interned strings (distinct syms).
    #[must_use]
    pub fn len(&self) -> usize {
        self.spans.len()
    }

    /// `true` when nothing has been interned yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Content-confirmed lookup over the open-addressed index. Probe
    /// spans are valid by construction (the index only ever stores
    /// interned syms); `get` keeps the compare total, per the
    /// crate-wide deny on slicing.
    fn find(&self, hash: u64, s: &str) -> Option<u32> {
        let mask = self.slots.len() - 1;
        let mut slot = (hash as usize) & mask;
        // Bounds: `slot = x & mask` is always < slots.len(), and
        // `hashes`/`slots` are kept length-equal (place/grow maintain it).
        #[allow(clippy::indexing_slicing)]
        while self.hashes[slot] != 0 {
            #[allow(clippy::indexing_slicing)]
            if self.hashes[slot] == hash {
                #[allow(clippy::indexing_slicing)]
                let taken = self.slots[slot];
                if self.span_is(taken, s) {
                    return Some(taken);
                }
            }
            slot = (slot + 1) & mask;
        }
        None
    }

    /// `true` when `sym`'s span holds exactly `s`.
    fn span_is(&self, sym: u32, s: &str) -> bool {
        let (start, len) = self.spans.get(sym as usize).copied().unwrap_or_default();
        let (start, len) = (start as usize, len as usize);
        self.blob.get(start..start + len) == Some(s)
    }

    /// Appends `s` to the blob and returns its new sym value.
    fn append(&mut self, s: &str) -> u32 {
        let start = self.blob.len();
        self.blob.push_str(s);
        let len = self.blob.len() - start;
        // `parse` guards sources at `u32::MAX` bytes, so spans and sym
        // values fit u32 on every supported target (`usize` is 32-bit
        // there; on 64-bit hosts the values are bounded by the source).
        #[allow(clippy::cast_possible_truncation)]
        let (start, len) = (start as u32, len as u32);
        #[allow(clippy::cast_possible_truncation)]
        let sym = self.spans.len() as u32;
        self.spans.push((start, len));
        sym
    }

    /// Inserts `sym` (already appended) at its hash slot.
    fn place(&mut self, hash: u64, sym: u32) {
        let mask = self.slots.len() - 1;
        let mut slot = (hash as usize) & mask;
        // Bounds: `slot = x & mask` is always < slots.len(); the tables
        // are length-equal (grow re-places both from a fresh pair).
        #[allow(clippy::indexing_slicing)]
        while self.hashes[slot] != 0 {
            slot = (slot + 1) & mask;
        }
        #[allow(clippy::indexing_slicing)]
        {
            self.slots[slot] = sym;
            self.hashes[slot] = hash;
        }
    }

    /// Doubles the index and re-places every interned string.
    fn grow(&mut self) {
        let len = (self.slots.len() * 2).max(8);
        self.slots = alloc::vec![EMPTY; len];
        self.hashes = alloc::vec![0; len];
        for index in 0..self.spans.len() {
            let (start, len) = self.spans.get(index).copied().unwrap_or_default();
            let (start, len) = (start as usize, len as usize);
            let s = self.blob.get(start..start + len).unwrap_or_default();
            let hash = fxhash(s.as_bytes());
            #[allow(clippy::cast_possible_truncation)]
            let sym = index as u32;
            self.place(hash, sym);
        }
    }
}

// The blob is the payload this impl exists to summarize; printing it
// would put megabytes into every model `Debug` output.
#[allow(clippy::missing_fields_in_debug)]
impl fmt::Debug for Interner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Interner")
            .field("symbols", &self.spans.len())
            .field("bytes", &self.blob.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    // Tests exercise the sentinel path and unwrap known-good results.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use super::*;

    #[test]
    fn interns_and_dedups() {
        let mut interner = Interner::default();
        let first = interner.intern("EngineSpeed");
        let second = interner.intern("RackPos");
        let dup = interner.intern("EngineSpeed");
        assert_eq!(first, dup);
        assert_ne!(first, second);
        assert_eq!(interner.resolve(first), "EngineSpeed");
        assert_eq!(interner.resolve(second), "RackPos");
        assert_eq!(interner.len(), 2);
        let greek = interner.intern("γ-bearing");
        assert_eq!(interner.resolve(greek), "γ-bearing");
    }

    #[test]
    fn dedup_survives_table_growth() {
        // Grow well past the tiny phase and several rehashes, mixing
        // duplicates through the sequence.
        let mut interner = Interner::default();
        let mut firsts = alloc::vec::Vec::new();
        for i in 0..200 {
            let s = alloc::format!("SIG_{i:04}_name");
            let sym = interner.intern(&s);
            assert_eq!(interner.resolve(sym), s);
            firsts.push(sym);
        }
        assert_eq!(interner.len(), 200);
        for (i, &sym) in firsts.iter().enumerate() {
            let s = alloc::format!("SIG_{i:04}_name");
            assert_eq!(interner.intern(&s), sym);
        }
        assert_eq!(interner.len(), 200);
        // Hashes that fold to zero are remapped, never mistaken for an
        // empty slot:
        assert_eq!(interner.intern("\u{0}"), interner.intern("\u{0}"));
    }

    #[test]
    fn resolution_is_total() {
        let interner = Interner::default();
        // Sentinel and foreign handles read as empty, never panic:
        assert_eq!(interner.resolve(Sym::default()), "");
        assert_eq!(interner.resolve(Sym(7)), "");
        assert!(interner.is_empty());
    }
}
