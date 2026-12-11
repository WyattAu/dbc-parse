# Changelog

All notable changes to this project will be documented in this file.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning:
[SemVer](https://semver.org/).

## [0.2.0]: 2026-12-09

Breaking release: interned identifiers (audit 2026-12-09 wave 2). The
AST's identifier fields hold `Sym` handles into one arena per database
instead of owned `String`s — parsing no longer allocates a `String` per
identifier token.

### Changed

- **Breaking AST**: identifier fields are interned handles now:
  `Node::name`, `Message::name`/`sender`, `Signal::name`/`receivers`,
  `ValueTable::name`/`signal`, `Attribute::name`,
  `AttributeObject::Node`/`Signal { signal }`, and
  `ExtendedMux::signal`/`selector` hold `Sym`/`Vec<Sym>`. Read them back
  through the new `name(&dbc)`-style accessors (returning `&str`) or
  `Dbc::string`. Quoted-string payload fields (`version`, `unit`,
  `ValueTable::entries` labels, `AttributeValue::Str`) stay owned
  `String`s.
- **Breaking error**: `DbcError::InputTooLarge { len }` rejects sources
  over `u32::MAX` bytes — arena spans are `u32`-addressed; no realistic
  DBC approaches the bound.
- Databases stay constructible by hand: `Interner` (with
  `intern`/`resolve`) and `Sym` are public, and `Dbc` carries a public
  `interner` field. `Sym` is meaningful only for the interner that
  produced it; resolution is total (foreign handles read as `""`).

### Performance

- `parse_generated_5k` (500 messages × 10 signals): identifier
  interning removes the per-token `String` allocation for signal names,
  receiver lists, senders, `VAL_` signal names, and `BA_` attributes,
  and dedups repeats (units of measure, `Vector__XXX`) into one arena
  blob: 25.1 ms → 16.0 ms (−36 %) on the same machine, back to back.

[0.2.0]: https://github.com/WyattAu/dbc-parse/releases/tag/v0.2.0

## [0.1.0]: 2026-10-03

Initial release: L0 leaf, zero estate deps, zero runtime deps, `no_std` +
`alloc`.

### Added

- **Parser**: `Dbc::parse` over the Vector DBC grammar: `VERSION`, `NS_`,
  `BS_`, `BU_`, `BO_` (extended ids via bit 31), `SG_` with `M`/`m<N>`/
  `m<N>M` multiplexing, `CM_` (multi-line `""`-escaped strings), `VAL_`,
  `VAL_TABLE_`, `BA_`, and `SG_MUL_VAL_` extended multiplexing; unknown
  vendor keywords are skipped, malformed known constructs are typed
  `DbcError::Syntax` errors with line numbers.
- **Model**: `Dbc`, `Message` (`unpack` with multiplexor filtering),
  `Signal` (`decode_raw`/`encode_raw` with scale/offset, sign extension,
  range/width/buffer checks), `Node`, `ValueTable`, `Attribute`,
  `ExtendedMux`, plus a self-contained range-validated `CanId` (L0 crates
  carry no estate deps, so no `can-core` dependency).
- **Bit coding**: Motorola (big-endian, sawtooth) and Intel
  (little-endian, linear) extraction/insertion: cross-verified against
  cantools 44.1.0 golden vectors on embedded real-world DBC files.
- **Gates**: 500-case proptest battery (Intel + Motorola encode/decode
  round-trips, decode/parse totality), cargo-fuzz target `dbc_parse` with
  committed corpus, miri, embedded (`thumbv7em-none-eabihf`), tier-a
  shared CI pinned to engineering-standards `main`.

[0.1.0]: https://github.com/WyattAu/dbc-parse/releases/tag/v0.1.0
