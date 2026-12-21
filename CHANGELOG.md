# Changelog

## Unreleased

### Added

- replace model stubs with real maintenance toolkit (2026-12-08, `2e0bad2`)
- Add persistent store and CLI over the component model (2026-12-06, `adb5522`)
- sigmaos-update prefers sigmaos-pacman for -Syu (2026-12-04, `dad02e6`)
- sigmaos-pkgmgr routes through sigmaos-pacman (2026-12-04, `eb097c7`)

### Fixed

- fail on download error instead of writing fake theme (2026-12-07, `8e04d67`)

### Changed

- sigmaos-agent: drop 'local' in top-level case branches (2026-12-07, `993063b`)
- sigmaos-local-ai: drop curl|sh ollama install fallback (2026-12-07, `0c10ff9`)
- sigmaos-theme-install: validate theme names in remove/preview (2026-12-07, `959cc97`)
- sigmaos-tpm+screenrecord: mktemp/XDG_RUNTIME_DIR for ctx+pid files (no predictable /tmp) (2026-12-07, `85dfc82`)
- sigmaos-snapshot: sanitize desc in snap_name (path traversal); quote btrfs args (2026-12-07, `e48d82d`)
- add set -u and guard positional args (2026-12-07, `3351b1d`)
- Update wiki: Standardize format with AAA pattern, principles, architecture (2026-11-22, `4aa0f5f`)
