# Security policy

Report a vulnerability through [private vulnerability reporting](https://github.com/34dipity/mountkeep/security/advisories/new), not in a public issue.
Include the output of `mountkeep --version`, the macOS version, what you did, and what happened.
Replace the names of your servers, shares, and users.

Fixes target the `main` branch.

## Boundaries

macOS takes a saved password from the Keychain while it mounts a share, and doesn't pass it to `mountkeep`.
`mountkeep` refuses a URL that contains a password.
An error about malformed TOML quotes the faulty line, and the login agent writes its errors to `~/Library/Logs/mountkeep.log`.
Keep passwords out of the configuration file for that reason.

The program mounts what its configuration file lists, so anyone who can write that file chooses the servers.
