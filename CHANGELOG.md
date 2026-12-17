# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- GitHub Releases ship only `NativeFirstPerson-v{version}.zip` (no loose `.asi` / `.ini` assets).

## [0.1.1] - 2026-12-16

Same intended ship as `0.1.0`: Windows VISE plugin build with `NativeFirstPerson.asi`, example `NativeFirstPerson.ini`, and `NativeFirstPerson-v0.1.1.zip` release assets.

### Release recovery

The GitHub tag **`v0.1.0` cannot be reused** for publishing: an earlier release was deleted while GitHub immutable releases still reserved the tag name (`gh release create v0.1.0` returns HTTP 422: `tag_name was used by an immutable release`). Ship from **`v0.1.1`** instead (Release workflow → `workflow_dispatch`, tag `v0.1.1`, `force` false).

## [0.1.0] - 2026-12-16

### Added

- Initial public release: VISE plugin for first-person camera toggle and horizontal FOV on supported title builds.
- First-person camera behavior ported from larpcity larp; credit [@reqlay](https://github.com/reqlay).
- Example `NativeFirstPerson.ini` and release workflow artifacts (`NativeFirstPerson.asi`).