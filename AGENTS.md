# AGENTS.md: dbc-parse

<!-- gen-agents-md v1 managed: begin (regenerate with scripts/gen-agents-md.py) -->
Generated 2026-12-09 from engineering-standards/estate.yml.

**What this is**: DBC signal layout parser.

| Registry | |
|---|---|
| area | data |
| status | support |
| crates.io | `dbc-parse` |
| site | <https://dbc-parse.wyattau.com/> |
| docs tier | k |

**Canon**: validation ladder and invariants live in engineering-standards/
AGENTS.md; fleet rules in ~/.config/opencode/instructions/; key pattern
in the estate-keys skill. Dogfood before writing: `gh search code --owner WyattAu`.
<!-- gen-agents-md v1 managed: end -->

<!-- hand-authored: preserved on regeneration -->
## Hard rules

- (repo-specific rules; what would break if an agent ignored them?)

## Known traps

- (lessons that cost real debugging time)
<!-- end hand-authored -->

## Where the truth lives

| Concern | File |
|---|---|
| Contract, hard rules, known traps | `AGENTS.md` |
| DBC parser implementation | `src/parser.rs` |
| Message/signal model | `src/model.rs` |
| DBC string encoding rules | `src/string.rs` |
| Parse acceptance tests | `tests/parse.rs` |
| Property-based tests | `tests/properties.rs` |
| Security posture | `SECURITY.md` |
