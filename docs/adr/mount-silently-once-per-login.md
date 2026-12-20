---
date: 2026-12-20
---

# Mount without dialogs, once per login

## Status

Accepted

## Context

A restart drops Server Message Block (SMB) mounts, and apps miss their files.
The server may sit behind a tunnel that also starts at login.
`osascript` and `open` read the saved password, but each failed attempt opens a dialog.

## Decision

`mountkeep` calls `NetFSMountURLSync` with the `NoUI` option after a TCP probe.
The pure function `ensure` waits for an unreachable server and stops at refused credentials, a missing share, or five other failures.
macOS reports a timeout for a missing guest share, so it counts as another failure.
The mount table decides success, and only the expected mount point counts.
The LaunchAgent runs `mountkeep mount --wait` once per login, so an ejected share stays ejected.

## Alternatives

`autofs` needs root, and a login item tries once.
A resident watcher can't tell an ejected share from a dropped one.

## Consequences

A share that drops during a session needs `mountkeep mount`.
The log shows a refused password.

## Confirmation

Kani checks these rules in `crates/mountkeep-core/src/proofs.rs`.
`mise run mutants` finds rules that no test guards, and `mise run test:samba` mounts from a real server.
`mise run test:keychain` mounts a real share with the saved password.
