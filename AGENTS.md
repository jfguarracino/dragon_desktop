# Dragon Desktop Workspace Rules

## 1. Milestone Discipline & Git Commits
- Execute strictly **one milestone at a time**.
- After every milestone passes all verification checks, write a **short, focused git commit** (concise subject line + 3–5 brief bullet points) and **stop** for review before beginning the next milestone.

## 2. Synchronized Documentation
- Keep `README.md`, `docs/DEVELOPMENT_LOG.md`, and `docs/USER_MANUAL.md` updated in every affected repository across the ecosystem (`dragon_desktop`, `BesOS`, and `Aronnax`).

## 3. Code Quality & Anti-AI-Slop Standards
- **General engineering** (`coding_best_practices.pdf`): Use expressive variable/test names; avoid redundant boolean checks (`== true`/`== false`), repeated work inside loops/conditionals, and premature optimization; keep conditionals flat and ordered by short-circuit cost; never mutate loop variables inside `for` loops; eliminate duplicated logic via shared helpers; refactor early when complexity grows.
- **Idiomatic Rust** (`rust_book.pdf`): Keep binary `main.rs` thin and move testable logic into `lib.rs` / shared workspace crates; default to `Result<T, E>` + `?` rather than `panic!`/`.unwrap()`; isolate FFI/raw-pointer `unsafe` inside minimal safe abstractions with `# Safety` documentation; use `//!` module docs, `///` item docs (`# Errors`, `# Panics`, `# Safety`), Rust 2021 module facades (`<name>.rs` + `<name>/*.rs`), and `thread_local!` over `static mut`; require **0 warnings** under `cargo clippy --workspace --all-targets -- -D warnings`.
- **Clean modular shell scripts** (`abs-guide.pdf`): Use `set -euo pipefail` (or `set -eu` for POSIX `/bin/sh`), double-quoted expansions (`"${var}"`), `local` function variables, named `UPPERCASE` constants, systematic `E_*` exit codes, direct `if cmd` checks (never `cmd; if [ $? -eq 0 ]`), descriptive script/function headers, and pass `bash -n` / `sh -n` (and `shellcheck`).
- **Zero AI slop**:
  - Every `.rs` and `.sh` file must remain strictly **under 500 lines** (enforced by `./scripts/verify-dragon.sh`).
  - No duplicate/near-duplicate utilities, dead code, phantom dependencies, or ceremonial banner/ghost comments restating obvious code.
  - Write meaningful specification, boundary/invalid-input, and regression tests (no "false green" implementation-mirroring filler).
