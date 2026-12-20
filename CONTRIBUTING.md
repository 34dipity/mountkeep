# Contributing

Development needs a Mac and [mise](https://mise.jdx.dev), which installs the pinned tools.

```sh
mise install
lefthook install
mise run check
```

`mise run check` covers formatting, lints, the tests that need no server, spelling, and dependencies.
Every pull request runs it on macOS.

Write the failing test first, and give each commit and pull request a [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) title.

## Checks that need Docker

`mise run test:samba` mounts shares from a real Samba server.
Run it on a Mac after a change to `crates/mountkeep/src/macos`, because the hosted checks have no server.

Build the tool image once with `mise run tools:build` before the other three checks.
`mise run kani` proves the rules of the decision core.
`mise run mutants` breaks the code in many small ways and fails if no test notices.
`mise run fuzz` searches for input that crashes a reader.

## Layout

`crates/mountkeep-core` decides what to do and does no I/O.
`crates/mountkeep/src` reads the configuration and reports results, and it builds on any system.
`crates/mountkeep/src/macos` calls macOS.
`docs/adr` explains the decisions.
