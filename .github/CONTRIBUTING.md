# Contributing

Thanks for helping! Bug reports, ideas and pull requests are all welcome.

## Before a pull request

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

CI runs the same on Linux, macOS and Windows, plus an end-to-end test against a real `sshd`.

- Try your change with `cargo run -- --demo`; no server needed.
- If it changes the screen, regenerate the images: `cargo test screenshots -- --ignored`.
- Interface text goes through `t!("English", "Português", "Español")`; if you don't speak one of them, write English in its place and say so in the PR.

## Rules of the code

- **The UI never does I/O.** Network and SSH live only in `src/ssh/`; the UI gets `AppEvent`s and sends `HostCommand`s back. `state.rs` has no I/O and is where key handling is tested.
- **One server's problem never affects the others.** Errors become a status on that server's row.
- **Nothing from a server goes into a command unchecked.** See `collectors::logs_command`.
- **Never accept an unknown server key.**
- Never commit a real `hosts.toml`, keys or IPs; use `hosts.example.toml` with addresses like `203.0.113.x`.
