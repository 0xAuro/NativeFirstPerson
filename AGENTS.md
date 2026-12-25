# Agent & Contributor Guide

This repository builds `NativeFirstPerson.asi`, an injected Windows DLL plugin for VISE providing first-person camera toggle and independent FOV control. Keep the codebase strict, deterministic, and safe inside a live game process.

## Architecture

- **Pure logic vs. thin hook/FFI glue:** Keep FOV math, state machines, INI parsing/sync, pause-menu logic, feature alerts, and version comparison in pure Rust functions with unit tests. Keep `src/lib.rs`, `src/vise.rs`, `src/hooks.rs`, `src/callhook.rs`, `src/thread_pause.rs`, `src/log.rs`, and `src/button_icons.rs` as thin Win32/hook/VISE glue.
- **Zero-panic runtime:** Never call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `dbg!()` in non-test code (enforced by `[lints.clippy]` in `Cargo.toml`). Handle errors explicitly or fall back cleanly so the plugin never crashes the host process.
- **Hot-path safety:** Never perform heap allocations, blocking locks, disk I/O, or network calls on camera hooks or per-frame render callbacks.

## Unsafe & Lint Discipline

- Every `unsafe` block must be as narrow as possible and carry a `// SAFETY:` comment explaining the upheld invariant (`undocumented_unsafe_blocks = "warn"`, `unsafe_op_in_unsafe_fn = "deny"`).
- `allow_attributes_without_reason = "deny"` is enforced. Do not silence warnings with bare `#[allow(...)]`. Fix the root cause first; if an exception is genuinely unavoidable, use `#[expect(lint_name, reason = "...")]` (or `#[allow(lint_name, reason = "...")]`) with a concrete justification.
- Keep functions small and readable (`cognitive-complexity-threshold = 20`, `too-many-lines-threshold = 100` in `clippy.toml`). Extract cohesive helpers instead of growing monoliths.

## Required Preflight Before Every Commit

Run the single local preflight script and ensure it exits 0:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check.ps1
```

Pass `-Fix` to auto-format with `rustfmt` before re-checking.

## Hygiene & Commit Rules

- Never include game-title or trademark strings, host/runner names or links, or local user filesystem paths (PII) anywhere in tracked files, commit messages, or PR descriptions.
- Never add AI co-author trailers (`Co-Authored-By:` referencing AI tools/providers).
- Use Conventional Commit / PR titles (`feat:`, `fix:`, `chore:`, `docs:`, `refactor:`, `test:`, `style:`).
