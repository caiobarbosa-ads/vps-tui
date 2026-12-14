# vps-tui

[![CI](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/caiobarbosa-ads/vps-tui/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/vps-tui.svg)](https://crates.io/crates/vps-tui)
[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-blue.svg)](../LICENSE)

[English](../README.md) · [Português](README.pt-BR.md) · **Español**

Un panel de terminal para tus servidores Linux: CPU, memoria, disco, contenedores Docker y logs en vivo, todo por SSH. **No instala nada en los servidores**: lee `/proc`, `df` y `docker` con el mismo acceso SSH que ya usas.

![vps-tui mostrando cuatro servidores, los contenedores de uno y sus logs en vivo](dashboard-es.svg)

![Logs en pausa y filtrados por "slow", con las coincidencias resaltadas](logs-es.svg)

Pruébalo sin ningún servidor: `vps-tui --demo`.

## Funciones

- **Muchos servidores a la vez**, cada uno en su propia tarea: un servidor caído nunca congela a los demás.
- **Reconexión automática** con esperas crecientes (2 s, 4 s, 8 s… hasta 60 s) y el motivo en pantalla. Los errores que reintentar no arregla (clave rechazada, servidor desconocido) se detienen y esperan a que pulses `r`, para que un login erróneo nunca haga que fail2ban bloquee tu IP.
- **Contenedores Docker** de cada servidor, con su estado en colores.
- **Logs en vivo** (`docker logs -f`) con los colores de la propia aplicación: desplázate hacia atrás, pausa y filtra mientras escribes, con las coincidencias resaltadas.
- **Funciona con tu SSH de siempre**: claves con contraseña, `ssh-agent` (y Pageant en Windows) y los hosts de `~/.ssh/config`.
- **Seguro por defecto**: solo se conecta a servidores de `~/.ssh/known_hosts` y avisa claramente si la clave de un servidor cambió.
- **Inglés, portugués y español**, según tu sistema o elegido por ti.
- **Modo `--check`**: un informe de texto y un código de salida, para scripts y cron.

## Instalación

**Binario listo** (Linux, macOS, Windows): descárgalo de la [última release](https://github.com/caiobarbosa-ads/vps-tui/releases/latest), extráelo y pon `vps-tui` en una carpeta del `PATH`.

**Con Cargo** (necesita [Rust](https://rustup.rs)):

```sh
cargo install vps-tui
```

En Windows, compilar desde el código también necesita Visual Studio Build Tools con C++.

## Primeros pasos

1. Conéctate una vez con el `ssh` normal, para que la clave del servidor se verifique y se guarde en `~/.ssh/known_hosts`:

   ```sh
   ssh ubuntu@203.0.113.10
   ```

2. Ejecuta `vps-tui`. La primera vez crea `~/.config/vps-tui/hosts.toml` (en Windows, `C:\Users\<tú>\.config\vps-tui\hosts.toml`), ya rellenado con los hosts de tu `~/.ssh/config`, y te dice dónde está.

3. Ajústalo si hace falta y ejecuta `vps-tui` de nuevo.

```toml
language = "es"          # en, pt o es; por defecto: el idioma del sistema

[[hosts]]
name = "vps-primary"     # nombre en pantalla
host = "203.0.113.10"    # IP, nombre DNS o un Host de ~/.ssh/config
port = 22                # opcional, por defecto 22
user = "ubuntu"          # opcional si ~/.ssh/config lo tiene
key_path = "~/.ssh/id_ed25519"  # opcional: por defecto ssh-agent y luego ~/.ssh/id_*
```

El ejemplo completo está en [`hosts.example.toml`](../hosts.example.toml). Un `./hosts.toml` en la carpeta actual tiene prioridad sobre el global, y `-c <archivo>` sobre ambos.

Para ver los contenedores, el usuario SSH debe poder ejecutar `docker` sin `sudo` (estar en el grupo `docker`). vps-tui nunca usa `sudo`.

## Teclas

| Tecla | Acción |
|---|---|
| `Tab` / `Shift+Tab`, `←` `→` | cambiar de panel |
| `↑` `↓` o `k` `j` | mover, o desplazar los logs |
| `Enter` | servidores → contenedores → seguir logs |
| `PgUp` `PgDn` | desplazar los logs una página |
| `g` / `G` (`Home` / `End`) | línea más antigua / volver al vivo |
| `p` o `Espacio` | pausar o reanudar los logs |
| `/` | filtrar los logs mientras escribes (`Enter` lo mantiene, `Esc` lo borra) |
| `Esc` | borrar el filtro y luego cerrar los logs |
| `r` | reintentar un servidor detenido por un error |
| `?` | todas las teclas |
| `q` o `Ctrl+C` | salir |

## Línea de comandos

```text
vps-tui [OPCIONES]

  -c, --config <ARCHIVO>  Archivo de configuración [por defecto: ./hosts.toml o ~/.config/vps-tui/hosts.toml]
      --check             Se conecta una vez a cada servidor, muestra un informe y sale
      --demo              Muestra la interfaz con servidores ficticios, sin conectarse a nada
      --lang <IDIOMA>     Idioma de la interfaz [en, pt, es]
```

`--check` sale con `0` cuando todos los servidores respondieron y con `1` si no:

```text
$ vps-tui --check
✔ vps-primary  CPU 10%  Mem 29%  Disco 34%  Load 0.09  ·  10/10 contenedores en ejecución
✖ vps-worker   servidor fuera de known_hosts: ejecuta `ssh -p 22 203.0.113.11` una vez para verificar y guardar la clave
```

## Seguridad

- **Sin agente ni puertos abiertos.** Solo el SSH que ya usas, con comandos que solo leen.
- **La clave del servidor siempre se verifica** en `~/.ssh/known_hosts`. Un servidor desconocido se rechaza, nunca se acepta en silencio; una clave cambiada se avisa como posible ataque.
- **Nada que viene del servidor entra en un comando sin validar.** El nombre del contenedor se valida antes de `docker logs`, porque viene del servidor y va a un shell.
- **La contraseña de la clave se pide una vez, en la terminal,** antes de abrir la interfaz; la clave desbloqueada queda solo en memoria.
- ¿Encontraste una vulnerabilidad? Mira [SECURITY.md](../.github/SECURITY.md).

## Cómo funciona

```
src/
├── main.rs            línea de comandos y el bucle de la interfaz (teclas, eventos, reloj)
├── config.rs          encuentra, lee y resuelve el hosts.toml
├── ssh_config.rs      lee el ~/.ssh/config (Host, HostName, User, Port, IdentityFile)
├── i18n.rs            elección del idioma y la macro t!(en, pt, es)
├── events.rs          AppEvent (servidor → interfaz) y HostCommand (interfaz → servidor)
├── state.rs           AppState y las teclas; sin I/O, todo probado
├── check.rs           --check
├── demo.rs            --demo
├── ssh/
│   ├── mod.rs         una tarea por servidor: recolecta, sigue los logs, reconecta
│   ├── auth.rs        claves, frases de contraseña y ssh-agent
│   ├── client.rs      conexión russh, known_hosts, exec y flujos de líneas
│   └── collectors.rs  el comando de recolección y su parser
└── ui/                un archivo por panel, más la ventana de ayuda
```

- **La interfaz nunca espera a la red.** Cada servidor corre en su propia tarea `tokio` y envía `AppEvent`s por un canal; el bucle de la interfaz solo dibuja, lee teclas y aplica eventos. Un fallo en la tarea de un servidor aparece como error en la fila de ese servidor, no como un cierre del programa.
- **Un viaje al servidor por lectura.** Cada 2 segundos, un único comando reúne `/proc/loadavg`, `/proc/stat`, `/proc/meminfo`, `df`, `/proc/uptime` y `docker ps`. El uso de CPU es la diferencia entre dos lecturas de `/proc/stat`.
- **Las sesiones muertas se detectan.** Keepalive SSH cada 15 s y un límite de 15 s por comando: un servidor que desaparece sin cerrar la conexión entra en reconexión.

## Límites

- Solo servidores Linux (lee `/proc`).
- De `~/.ssh/config` solo se leen `Host`, `HostName`, `User`, `Port` e `IdentityFile`; `Include`, `Match` y `ProxyJump` se ignoran.
- Con muchas claves en `ssh-agent`, el servidor puede rendirse antes de la correcta (`MaxAuthTries`); define `key_path` para ese host.

## Contribuir

Issues y pull requests son bienvenidos; mira [CONTRIBUTING.md](../.github/CONTRIBUTING.md).

## Ejecutar las pruebas

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
cargo run -- --demo
cargo test screenshots -- --ignored   # vuelve a generar las imágenes de docs/
```

El CI también ejecuta pruebas de extremo a extremo contra un servidor SSH real, con Docker: clave del servidor desconocida y cambiada, servidor caído, ssh-agent, clave con contraseña, contenedores, logs en vivo y entradas inválidas ([`ci.yml`](../.github/workflows/ci.yml)).

## Licencia

[MIT](../LICENSE)
