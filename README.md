# vps-tui

[![CI](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/vps-tui.svg)](https://crates.io/crates/vps-tui)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**English** · [Português](docs/README.pt-BR.md) · [Español](docs/README.es.md)

A terminal dashboard for your Linux servers: CPU, memory, disk, Docker containers and live logs, all over SSH. **Nothing is installed on the servers**: it reads `/proc`, `df` and `docker` through the same SSH access you already use.

![vps-tui showing four servers, the containers of one and its live logs](docs/dashboard-en.svg)

![Logs paused and filtered by "slow", with the matches highlighted](docs/logs-en.svg)

Try it without any server: `vps-tui --demo`.

## Features

- **Many servers at once**, each in its own task: a server that is down never freezes the others.
- **Automatic reconnection** with growing waits (2 s, 4 s, 8 s… up to 60 s) and the reason on screen. Errors that retrying can't fix (rejected key, unknown server) stop and wait for you to press `r`, so a wrong login never gets your IP banned by fail2ban.
- **Docker containers** of each server, with their state in color.
- **Live logs** (`docker logs -f`) in the app's own colors: scroll back, pause, and filter as you type, with the matches highlighted.
- **Your SSH setup just works**: keys with a passphrase, `ssh-agent` (and Pageant on Windows), and the hosts of `~/.ssh/config`.
- **Safe by default**: connects only to servers in `~/.ssh/known_hosts` and warns loudly if a server's key changed.
- **English, Portuguese and Spanish**, picked from your system or set by you.
- **`--check` mode**: one text report and an exit code, for scripts and cron.

## Install

**Prebuilt binary** (Linux, macOS, Windows): download it from the [latest release](https://github.com/caiobarbosa-ads/vps-tui/releases/latest), extract it and put `vps-tui` somewhere in your `PATH`.

**With Cargo** (needs [Rust](https://rustup.rs)):

```sh
cargo install vps-tui
```

On Windows, building from source also needs the Visual Studio Build Tools with C++.

## Getting started

1. Make sure plain `ssh` reaches your server once, so its key is checked and saved in `~/.ssh/known_hosts`:

   ```sh
   ssh ubuntu@203.0.113.10
   ```

2. Run `vps-tui`. On the first run it creates `~/.config/vps-tui/hosts.toml` (on Windows `C:\Users\<you>\.config\vps-tui\hosts.toml`), already filled with the hosts of your `~/.ssh/config`, and tells you where it is.

3. Edit it if needed and run `vps-tui` again.

```toml
# language = "en"        # en, pt or es; default: your system language

[[hosts]]
name = "vps-primary"     # shown on screen
host = "203.0.113.10"    # IP, DNS name or a Host alias of ~/.ssh/config
port = 22                # optional, default 22
user = "ubuntu"          # optional if ~/.ssh/config has it
key_path = "~/.ssh/id_ed25519"  # optional: default is ssh-agent, then ~/.ssh/id_*
```

The full example is in [`hosts.example.toml`](hosts.example.toml). A `./hosts.toml` in the current folder wins over the global one, and `-c <file>` wins over both.

To see containers, the SSH user must be able to run `docker` without `sudo` (be in the `docker` group). vps-tui never uses `sudo`.

## Keys

| Key | Action |
|---|---|
| `Tab` / `Shift+Tab`, `←` `→` | switch panel |
| `↑` `↓` or `k` `j` | move, or scroll the logs |
| `Enter` | servers → containers → follow logs |
| `PgUp` `PgDn` | scroll the logs one page |
| `g` / `G` (`Home` / `End`) | oldest line / back to live |
| `p` or `Space` | pause or resume the logs |
| `/` | filter the logs as you type (`Enter` keeps it, `Esc` clears it) |
| `Esc` | clear the filter, then close the logs |
| `r` | retry a server that stopped on an error |
| `?` | all the keys |
| `q` or `Ctrl+C` | quit |

## Command line

```text
vps-tui [OPTIONS]

  -c, --config <FILE>  Config file [default: ./hosts.toml or ~/.config/vps-tui/hosts.toml]
      --check          Connect to each server once, print a text report and exit
      --demo           Show the interface with fictional servers, without connecting anywhere
      --lang <LANG>    Interface language [en, pt, es]
```

`--check` exits with `0` when every server answered and `1` otherwise:

```text
$ vps-tui --check
✔ vps-primary  CPU 10%  Mem 29%  Disk 34%  Load 0.09  ·  10/10 containers running
✖ vps-worker   server not in known_hosts: run `ssh -p 22 203.0.113.11` once to check and save its key
```

## Security

- **No agent, no open ports.** Only the SSH you already use, running commands that only read.
- **Server keys are always checked** against `~/.ssh/known_hosts`. An unknown server is refused, never trusted silently; a changed key is reported as a possible attack.
- **Nothing from the server goes into a command unchecked.** Container names are validated before `docker logs`, because they come from the server and go into a shell.
- **Passphrases are asked once, in the terminal,** before the interface opens; the unlocked key stays only in memory.
- Found a vulnerability? See [SECURITY.md](.github/SECURITY.md).

## How it works

```
src/
├── main.rs            command line and the UI loop (keys, events, clock)
├── config.rs          finds, reads and resolves hosts.toml
├── ssh_config.rs      reads ~/.ssh/config (Host, HostName, User, Port, IdentityFile)
├── i18n.rs            language choice and the t!(en, pt, es) macro
├── events.rs          AppEvent (host → UI) and HostCommand (UI → host)
├── state.rs           AppState and the keys; no I/O, fully tested
├── check.rs           --check
├── demo.rs            --demo
├── ssh/
│   ├── mod.rs         one task per host: collect, follow logs, reconnect
│   ├── auth.rs        keys, passphrases and ssh-agent
│   ├── client.rs      russh connection, known_hosts, exec and line streams
│   └── collectors.rs  the collect command and its parser
└── ui/                one file per panel, plus the help window
```

- **The UI never waits on the network.** Each server runs in its own `tokio` task and sends `AppEvent`s through a channel; the UI loop only draws, reads keys and applies events. A bug in one server's task shows up as an error on that server's row, not as a crash.
- **One round trip per reading.** Every 2 seconds a single command gathers `/proc/loadavg`, `/proc/stat`, `/proc/meminfo`, `df`, `/proc/uptime` and `docker ps`. CPU usage is the difference between two readings of `/proc/stat`.
- **Dead sessions are noticed.** SSH keepalive every 15 s and a 15 s limit per command: a server that vanishes without closing the connection goes into reconnection.

## Limits

- Linux servers only (it reads `/proc`).
- From `~/.ssh/config` only `Host`, `HostName`, `User`, `Port` and `IdentityFile` are read; `Include`, `Match` and `ProxyJump` are ignored.
- With many keys in `ssh-agent`, a server may give up before the right one (`MaxAuthTries`); set `key_path` for that host.

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](.github/CONTRIBUTING.md).

## Running the tests

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cargo run -- --demo
cargo test screenshots -- --ignored   # regenerates the images in docs/
```

The CI also runs end-to-end tests against a real SSH server with Docker: unknown and changed server keys, a server that is down, ssh-agent, a key with a passphrase, containers, live logs and invalid input ([`ci.yml`](.github/workflows/ci.yml)).

## License

[MIT](LICENSE)
