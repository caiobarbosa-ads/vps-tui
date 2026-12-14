mod check;
mod config;
mod demo;
mod events;
mod i18n;
mod ssh;
mod ssh_config;
mod state;
mod ui;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{Event, EventStream, KeyEventKind};
use futures::StreamExt;
use tokio::sync::mpsc;

use config::Located;
use events::{AppEvent, HostCommand};
use i18n::Lang;
use ssh_config::SshConfig;
use state::{Action, AppState};

/// Monitor Linux servers, Docker containers and live logs over SSH, with nothing installed on the servers.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Config file [default: ./hosts.toml or ~/.config/vps-tui/hosts.toml]
    #[arg(short, long, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Connect to each server once, print a text report and exit
    #[arg(long)]
    check: bool,

    /// Show the interface with fictional servers, without connecting anywhere
    #[arg(long, conflicts_with_all = ["config", "check"])]
    demo: bool,

    /// Interface language [default: language in hosts.toml, then the system language]
    #[arg(long, value_enum)]
    lang: Option<Lang>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // Until hosts.toml is read, errors use the flag or the system language.
    i18n::set(cli.lang.or_else(i18n::system).unwrap_or(Lang::En));

    if cli.demo {
        let cfg = demo::config();
        return run_tui(cfg, |id, _, tx, cmds| {
            tokio::spawn(demo::run_host(id, tx, cmds));
        })
        .await;
    }

    let ssh = SshConfig::load();
    let path = match cli.config {
        Some(path) => path,
        None => match config::locate(&ssh)? {
            Located::Found(path) => path,
            Located::CreatedTemplate { path, imported } => {
                print_template_created(&path, imported);
                std::process::exit(2);
            }
        },
    };
    let cfg = config::load(&path, &ssh)?;
    if let (None, Some(lang)) = (cli.lang, cfg.language) {
        i18n::set(lang);
    }

    // Before the interface: a passphrase prompt needs the normal terminal.
    let creds = ssh::auth::prepare(&cfg.hosts).await;
    if cli.check {
        let ok = check::run(&cfg, &creds).await;
        std::process::exit(if ok { 0 } else { 1 });
    }
    let mut creds = creds.into_iter();
    run_tui(cfg, move |id, host, tx, cmds| {
        let creds = creds.next().expect("one credential list per host");
        tokio::spawn(ssh::run_host(id, host.clone(), creds, tx, cmds));
    })
    .await
}

fn print_template_created(path: &std::path::Path, imported: usize) {
    let path = path.display();
    let msg = match imported {
        0 => t!(
            format!("No hosts.toml found.\n\nI created a commented template at:\n  {path}\n\nOpen it, uncomment a [[hosts]] block and fill in name, host and user.\nThen run `vps-tui` again."),
            format!("Nenhum hosts.toml encontrado.\n\nCriei um modelo comentado em:\n  {path}\n\nAbra o arquivo, tire o # de um bloco [[hosts]] e preencha name, host e user.\nDepois rode `vps-tui` de novo."),
            format!("No se encontró hosts.toml.\n\nCreé una plantilla comentada en:\n  {path}\n\nÁbrela, quita el # de un bloque [[hosts]] y completa name, host y user.\nLuego ejecuta `vps-tui` de nuevo."),
        ),
        n => t!(
            format!("No hosts.toml found.\n\nI created one at:\n  {path}\nwith {n} host(s) imported from ~/.ssh/config. Remove the ones you don't want and run `vps-tui` again."),
            format!("Nenhum hosts.toml encontrado.\n\nCriei um em:\n  {path}\ncom {n} servidor(es) importado(s) do ~/.ssh/config. Apague os que não quiser e rode `vps-tui` de novo."),
            format!("No se encontró hosts.toml.\n\nCreé uno en:\n  {path}\ncon {n} servidor(es) importado(s) de ~/.ssh/config. Borra los que no quieras y ejecuta `vps-tui` de nuevo."),
        ),
    };
    let known_hosts = t!(
        "Before the first run, connect once with `ssh user@host` to save the server key in ~/.ssh/known_hosts.",
        "Antes do primeiro uso, conecte uma vez com `ssh user@host` para gravar a chave do servidor no ~/.ssh/known_hosts.",
        "Antes del primer uso, conéctate una vez con `ssh user@host` para guardar la clave del servidor en ~/.ssh/known_hosts.",
    );
    eprintln!("{msg}\n\n{known_hosts}");
}

/// `spawn` starts the task of one host (real SSH or demo), which talks to
/// the UI only through the two channels.
async fn run_tui(
    cfg: config::Config,
    mut spawn: impl FnMut(
        usize,
        &config::HostConfig,
        mpsc::Sender<AppEvent>,
        mpsc::Receiver<HostCommand>,
    ),
) -> Result<()> {
    let (tx, mut events) = mpsc::channel(1024);
    let mut commands = Vec::new();
    for (id, host) in cfg.hosts.iter().enumerate() {
        let (cmd_tx, cmd_rx) = mpsc::channel(16);
        commands.push(cmd_tx);
        spawn(id, host, tx.clone(), cmd_rx);
    }
    drop(tx);

    let mut state = AppState::new(&cfg);
    let mut terminal = ratatui::try_init()?;
    let _restore = ui::RestoreOnDrop;
    // ratatui's hook restores the terminal on a panic. A panic in a host task
    // is caught and shown in that host's row, so only the UI thread may
    // restore the terminal (and print over it).
    let restore_and_report = std::panic::take_hook();
    let ui_thread = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == ui_thread {
            restore_and_report(info);
        }
    }));
    let mut keys = EventStream::new();
    // Redraws every second so the reconnect countdown moves.
    let mut tick = tokio::time::interval(Duration::from_secs(1));

    loop {
        terminal.draw(|f| ui::draw(f, &state))?;
        tokio::select! {
            Some(event) = events.recv() => {
                state.apply(event);
                // Drains the queue before drawing: a burst of logs = a single frame.
                while let Ok(event) = events.try_recv() {
                    state.apply(event);
                }
            }
            key = keys.next() => match key {
                Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => match state.on_key(k) {
                    Some(Action::Quit) => break,
                    Some(Action::Send(cmds)) => {
                        for (host, cmd) in cmds {
                            // Queue full only if the host is stuck; the next key tries again.
                            let _ = commands[host].try_send(cmd);
                        }
                    }
                    None => {}
                },
                Some(Err(e)) => return Err(e.into()),
                None => break,
                _ => {}
            },
            _ = tick.tick() => {}
        }
    }
    Ok(())
}
