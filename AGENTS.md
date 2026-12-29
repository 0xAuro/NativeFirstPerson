# Agent & Contributor Guide

This repository builds `NativeFirstPerson.asi`, an injected Windows DLL plugin for VISE providing first-person camera toggle and independent FOV control. Keep the codebase strict, deterministic, and safe inside a live game process.

## Architecture

- **Pure logic vs. thin hook/FFI glue:** Keep FOV math, state machines, INI parsing/sync, pause-menu logic, feature alerts, toast slot coordination, button-icon caching, and version comparison in pure/testable Rust modules (`src/fov.rs`, `src/fov_sync.rs`, `src/firstperson.rs`, `src/pause_menu.rs`, `src/feature_alert.rs`, `src/update_check.rs`, `src/toast_board.rs`, `src/button_icons.rs`, `src/pad_bits.rs`, `src/ui_pause.rs`, `src/ui_toast.rs`, `src/hooks.rs`, `src/game_input.rs`, `src/sony_hid.rs`) with unit tests. Keep `src/lib.rs`, `src/vise.rs`, `src/vise_abi.rs`, `src/mem_probe.rs`, `src/callhook.rs`, `src/thread_pause.rs`, `src/log.rs`, and `src/button_icon_data.rs` as thin Win32/hook/VISE glue or static generated icon masks.
- **Zero-panic runtime:** Never call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `dbg!()` in non-test code (enforced by `[lints.clippy]` in `Cargo.toml`). Handle errors explicitly or fall back cleanly so the plugin never crashes the host process.
- **Hot-path safety:** Never perform heap allocations, blocking locks, disk I/O, or network calls on camera hooks or per-frame render callbacks.

## Unsafe & Lint Discipline

- Every `unsafe` block must be as narrow as possible and carry a `// SAFETY:` comment explaining the upheld invariant (`undocumented_unsafe_blocks = "warn"`, `unsafe_op_in_unsafe_fn = "deny"`).
- `allow_attributes_without_reason = "deny"` is enforced. Do not silence warnings with bare `#[allow(...)]`. Fix the root cause first; if an exception is genuinely unavoidable, use `#[expect(lint_name, reason = "...")]` (or `#[allow(lint_name, reason = "...")]`) with a concrete justification.
- Keep functions small and readable (`cognitive-complexity-threshold = 20`, `too-many-lines-threshold = 100` in `clippy.toml`). Extract cohesive helpers instead of growing monoliths.

## VISE Natives & SDK Grounding

- **Never guess natives or host ABI details:** Do not invent or recall native hashes, parameter counts/types, return types, or VISE host struct layouts/callbacks from memory. Always verify them against the authoritative VISE sources before implementing features or debugging gameplay, camera, input, or UI bugs:
  - Searchable natives browser: `https://vise.website/#natives`
  - Machine-readable native map (`hash`, `NAMESPACE::NAME`, binary-verified `rva`): `https://raw.githubusercontent.com/letilav0/VISE/main/profiles/natives.1.0.2.1.json` (or the latest `natives.*.json` in `letilav0/VISE/profiles/`)
  - Typed C++ native signatures (exact arg/return types): `https://raw.githubusercontent.com/letilav0/VISE/main/sdk/include/vise_natives.hpp`
  - Build profile (symbols, offsets, globals): `https://raw.githubusercontent.com/letilav0/VISE/main/profiles/1.0.2.1.json` (or the latest `<build>.json` in `letilav0/VISE/profiles/`)
  - Host C ABI & built-in host natives: `https://raw.githubusercontent.com/letilav0/VISE/main/sdk/include/vise.h` and `https://raw.githubusercontent.com/letilav0/VISE/main/sdk/include/vise_builtins.hpp`
- **Prefer verified natives over raw RVAs:** When adding a feature or fixing a bug, check whether a documented native (via `invoke_native`) or VISE host API already exposes the needed state or action before introducing new hardcoded binary RVAs or inline hooks.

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
- **Player-friendly release notes (`BEGIN_COMMIT_OVERRIDE`):** Write user-facing changelog entries (`feat:`, `fix:`, `perf:`) in plain, non-technical language describing what regular players actually see or feel (avoid internal function names, hook mechanics, ABI structs, or file paths). Never rely on hand-editing `CHANGELOG.md` on a `release-please` branch because subsequent merges into `main` regenerate and overwrite it. Instead, include a `BEGIN_COMMIT_OVERRIDE` / `END_COMMIT_OVERRIDE` block at the bottom of the PR description (works for both open and already squash-merged PRs, and supports multiple conventional commit lines per PR) so `release-please` keeps the player-friendly wording permanently across future merges.
- **New Feature Alert for major features:** Whenever a PR introduces a major, player-facing feature (not minor tweaks, internal refactors, or routine bug fixes), remember to add a one-time in-game feature alert (`src/feature_alert.rs`) so existing players are notified of the new feature and know how to use or configure it.
