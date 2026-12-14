# vps-tui

[![CI](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/vps-tui.svg)](https://crates.io/crates/vps-tui)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue.svg)](../LICENSE)

[English](../README.md) · **Português** · [Español](README.es.md)

Um painel de terminal para os seus servidores Linux: CPU, memória, disco, containers Docker e logs ao vivo, tudo via SSH. **Não instala nada nos servidores**: lê `/proc`, `df` e `docker` pelo mesmo acesso SSH que você já usa.

![vps-tui mostrando quatro servidores, os containers de um deles e os logs ao vivo](dashboard-pt.svg)

![Logs pausados e filtrados por "slow", com os trechos encontrados destacados](logs-pt.svg)

Experimente sem nenhum servidor: `vps-tui --demo`.

## Recursos

- **Vários servidores ao mesmo tempo**, cada um na sua própria task: um servidor fora do ar nunca trava os outros.
- **Reconexão automática** com espera crescente (2 s, 4 s, 8 s… até 60 s) e o motivo na tela. Erros que tentar de novo não resolve (chave recusada, servidor desconhecido) param e esperam você apertar `r`, para um login errado nunca fazer o fail2ban banir o seu IP.
- **Containers Docker** de cada servidor, com o estado em cores.
- **Logs ao vivo** (`docker logs -f`) com as cores da própria aplicação: role para trás, pause e filtre enquanto digita, com os trechos encontrados destacados.
- **Funciona com o SSH que você já tem**: chaves com senha, `ssh-agent` (e Pageant no Windows) e os hosts do `~/.ssh/config`.
- **Seguro por padrão**: só conecta a servidores do `~/.ssh/known_hosts` e avisa em destaque se a chave de um servidor mudou.
- **Inglês, português e espanhol**, pelo idioma do sistema ou escolhido por você.
- **Modo `--check`**: um relatório em texto e um código de saída, para scripts e cron.

## Instalação

**Binário pronto** (Linux, macOS, Windows): baixe da [última release](https://github.com/caiobarbosa-ads/vps-tui/releases/latest), extraia e coloque o `vps-tui` numa pasta do `PATH`.

**Com Cargo** (precisa do [Rust](https://rustup.rs)):

```sh
cargo install vps-tui
```

No Windows, compilar do código também precisa do Visual Studio Build Tools com C++.

## Primeiros passos

1. Conecte uma vez com o `ssh` normal, para a chave do servidor ser conferida e gravada no `~/.ssh/known_hosts`:

   ```sh
   ssh ubuntu@203.0.113.10
   ```

2. Rode `vps-tui`. Na primeira vez ele cria o `~/.config/vps-tui/hosts.toml` (no Windows, `C:\Users\<você>\.config\vps-tui\hosts.toml`), já preenchido com os hosts do seu `~/.ssh/config`, e mostra onde ele está.

3. Ajuste o arquivo se precisar e rode `vps-tui` de novo.

```toml
language = "pt"          # en, pt ou es; padrão: o idioma do sistema

[[hosts]]
name = "vps-primary"     # nome na tela
host = "203.0.113.10"    # IP, nome DNS ou um Host do ~/.ssh/config
port = 22                # opcional, padrão 22
user = "ubuntu"          # opcional se o ~/.ssh/config tiver
key_path = "~/.ssh/id_ed25519"  # opcional: o padrão é o ssh-agent e depois ~/.ssh/id_*
```

O exemplo completo está em [`hosts.example.toml`](../hosts.example.toml). Um `./hosts.toml` na pasta atual tem prioridade sobre o global, e `-c <arquivo>` tem prioridade sobre os dois.

Para ver os containers, o usuário SSH precisa rodar `docker` sem `sudo` (estar no grupo `docker`). O vps-tui nunca usa `sudo`.

## Teclas

| Tecla | Ação |
|---|---|
| `Tab` / `Shift+Tab`, `←` `→` | trocar de painel |
| `↑` `↓` ou `k` `j` | mover, ou rolar os logs |
| `Enter` | servidores → containers → acompanhar logs |
| `PgUp` `PgDn` | rolar os logs uma página |
| `g` / `G` (`Home` / `End`) | linha mais antiga / voltar ao vivo |
| `p` ou `Espaço` | pausar ou continuar os logs |
| `/` | filtrar os logs enquanto digita (`Enter` mantém, `Esc` limpa) |
| `Esc` | limpar o filtro e depois fechar os logs |
| `r` | tentar de novo um servidor que parou num erro |
| `?` | todas as teclas |
| `q` ou `Ctrl+C` | sair |

## Linha de comando

```text
vps-tui [OPÇÕES]

  -c, --config <ARQUIVO>  Arquivo de configuração [padrão: ./hosts.toml ou ~/.config/vps-tui/hosts.toml]
      --check             Conecta uma vez em cada servidor, mostra um relatório e sai
      --demo              Mostra a interface com servidores fictícios, sem conectar em nada
      --lang <IDIOMA>     Idioma da interface [en, pt, es]
```

O `--check` sai com `0` quando todos os servidores responderam e `1` caso contrário:

```text
$ vps-tui --check
✔ vps-primary  CPU 10%  Mem 29%  Disco 34%  Load 0.09  ·  10/10 containers rodando
✖ vps-worker   servidor fora do known_hosts: rode `ssh -p 22 203.0.113.11` uma vez para conferir e gravar a chave
```

## Segurança

- **Sem agente e sem portas abertas.** Só o SSH que você já usa, com comandos que apenas leem.
- **A chave do servidor é sempre conferida** no `~/.ssh/known_hosts`. Servidor desconhecido é recusado, nunca aceito em silêncio; chave trocada é avisada como possível ataque.
- **Nada que vem do servidor entra num comando sem validação.** O nome do container é validado antes do `docker logs`, porque ele vem do servidor e vai para um shell.
- **A senha da chave é pedida uma vez, no terminal,** antes da interface abrir; a chave destravada fica só na memória.
- Achou uma vulnerabilidade? Veja o [SECURITY.md](../.github/SECURITY.md).

## Como funciona

```
src/
├── main.rs            linha de comando e o loop da interface (teclas, eventos, relógio)
├── config.rs          acha, lê e resolve o hosts.toml
├── ssh_config.rs      lê o ~/.ssh/config (Host, HostName, User, Port, IdentityFile)
├── i18n.rs            escolha do idioma e a macro t!(en, pt, es)
├── events.rs          AppEvent (servidor → interface) e HostCommand (interface → servidor)
├── state.rs           AppState e as teclas; sem I/O, todo testado
├── check.rs           --check
├── demo.rs            --demo
├── ssh/
│   ├── mod.rs         uma task por servidor: coleta, acompanha logs, reconecta
│   ├── auth.rs        chaves, senhas e ssh-agent
│   ├── client.rs      conexão russh, known_hosts, exec e fluxos de linhas
│   └── collectors.rs  o comando de coleta e o parser dele
└── ui/                um arquivo por painel, mais a janela de ajuda
```

- **A interface nunca espera a rede.** Cada servidor roda numa task `tokio` própria e manda `AppEvent`s por um canal; o loop da interface só desenha, lê teclas e aplica eventos. Um bug na task de um servidor aparece como erro na linha daquele servidor, não como queda do programa.
- **Uma ida ao servidor por leitura.** A cada 2 segundos, um único comando junta `/proc/loadavg`, `/proc/stat`, `/proc/meminfo`, `df`, `/proc/uptime` e `docker ps`. O uso de CPU é a diferença entre duas leituras do `/proc/stat`.
- **Sessão morta é detectada.** Keepalive SSH a cada 15 s e limite de 15 s por comando: um servidor que some sem fechar a conexão entra em reconexão.

## Limitações

- Só servidores Linux (lê o `/proc`).
- Do `~/.ssh/config` são lidos só `Host`, `HostName`, `User`, `Port` e `IdentityFile`; `Include`, `Match` e `ProxyJump` são ignorados.
- Com muitas chaves no `ssh-agent`, o servidor pode desistir antes da certa (`MaxAuthTries`); defina `key_path` para esse host.

## Contribuindo

Issues e pull requests são bem-vindos; veja o [CONTRIBUTING.md](../.github/CONTRIBUTING.md).

## Rodando os testes

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cargo run -- --demo
cargo test screenshots -- --ignored   # gera de novo as imagens em docs/
```

O CI também roda testes de ponta a ponta contra um servidor SSH de verdade, com Docker: chave do servidor desconhecida e trocada, servidor fora do ar, ssh-agent, chave com senha, containers, logs ao vivo e entradas inválidas ([`ci.yml`](../.github/workflows/ci.yml)).

## Licença

[MIT](../LICENSE)
