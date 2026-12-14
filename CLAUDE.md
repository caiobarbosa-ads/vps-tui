# vps-tui

TUI em Rust para monitorar VPS Linux, containers Docker e logs via SSH, sem agente nos servidores. Repositório público (portfólio) e uso diário via `cargo install --path .`.

## Regras do projeto

- **Segredos nunca no Git.** `hosts.toml`, chaves (`*.pem`, `*.key`, `id_ed25519*`, `id_rsa*`), `.env` e `acessos.md` estão no `.gitignore`. Só `hosts.example.toml`, com IPs de documentação (`203.0.113.x`, RFC 5737), é versionado. Confira `git status` antes de cada commit.
- **Credenciais do projeto** (token do GitHub e outras) ficam no `acessos.md` da raiz, uma seção por conta. Nunca mostrar os valores no chat nem copiá-los para arquivos versionados.
- **Raiz limpa:** só `Cargo.toml`, `Cargo.lock`, `README.md`, `LICENSE`, `CLAUDE.md`, `.gitignore`, `.github/` e `hosts.example.toml` (mais o `acessos.md`, ignorado). Código em `src/`; READMEs traduzidos e imagens em `docs/`; `SECURITY.md`, `CONTRIBUTING.md` e modelos em `.github/`.
- **A UI nunca faz I/O.** Rede e SSH só nas tasks de `src/ssh/`; a UI recebe `AppEvent` por `mpsc` e manda `HostCommand` de volta. `state.rs` não tem I/O.
- **Um host com problema não afeta os outros:** erro na sessão vira `HostStatus::Reconnecting` com backoff (2 s até 60 s); erro permanente (chave recusada, known_hosts) vira `HostStatus::Failed` e só tenta de novo com `r`, para não acionar o fail2ban. Pânico numa task de host é capturado (`catch_unwind`) e vira `Failed`.
- **Nada vindo do servidor entra num comando sem validação** (ver `collectors::logs_command`).
- **Chave do servidor:** só conecta se estiver no `~/.ssh/known_hosts`; nunca aceitar chave desconhecida automaticamente.
- **Interface em três idiomas** (en, pt, es): todo texto visível passa por `t!(en, pt, es)` de `src/i18n.rs`. Precedência: `--lang`, `language` do `hosts.toml`, idioma do sistema, inglês. Código, comentários e README principal em inglês (repositório público).
- **Prints do README** saem do código real: `cargo test screenshots -- --ignored` desenha o estado do `--demo` em SVG (`src/ui/screenshots.rs`). Mudou a tela, gere de novo.

## Decisões técnicas

- `russh` 0.66 com `russh::keys`: o crate `russh-keys` parou na 0.49 (jan/2025) e foi incorporado ao `russh`. Misturar os dois não compila (tipos de chave diferentes).
- `russh` com `ring` em vez do `aws-lc` padrão: o `aws-lc-sys` exige NASM para compilar no Windows.
- Feature `key-encryption` do `russh`: decifra chave com senha. A senha é pedida com `rpassword` antes de abrir a TUI (`ssh/auth.rs`); se o `ssh-agent` já tem a mesma chave pública, usa o agent e não pede.
- `~/.ssh/config` lido por parser próprio e mínimo (`ssh_config.rs`: Host, HostName, User, Port, IdentityFile; o primeiro valor vale, como no OpenSSH). Nenhum crate cobria isso sem trazer dependências demais.
- Release: tag `vX.Y.Z` dispara `.github/workflows/release.yml` (binários Linux musl, macOS e Windows com sha256). O CI tem teste de ponta a ponta contra um sshd em container (chave desconhecida, chave trocada e login).
- `ratatui::init` / `ratatui::restore` cuidam do raw mode, da tela alternativa e do hook de pânico; `ui::RestoreOnDrop` cobre as saídas normais e por erro.

## Comandos

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cargo run            # usa ./hosts.toml ou ~/.config/vps-tui/hosts.toml
cargo run -- --demo  # sem servidor
cargo run -- --check # relatório em texto, só leitura
cargo install --path .
```
