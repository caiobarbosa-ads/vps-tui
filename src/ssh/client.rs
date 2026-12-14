//! SSH connection: key authentication and the known_hosts check.

use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{self, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::ChannelMsg;
use tokio::io::AsyncReadExt;

use super::auth::{self, Credential};
use crate::config::HostConfig;
use crate::t;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// A log line without a line break longer than this is cut (protects memory).
const MAX_LINE_BYTES: usize = 64 * 1024;

/// Problems with the user's own keys, found before connecting.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyError {
    Load { path: String, reason: String },
    Encrypted(String),
    NoCredentials,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::Load { path, reason } => t!(
                format!("could not read the key {path}: {reason}"),
                format!("não foi possível ler a chave {path}: {reason}"),
                format!("no se pudo leer la clave {path}: {reason}"),
            ),
            Self::Encrypted(path) => t!(
                format!("the key {path} has a passphrase: add it to ssh-agent or type the passphrase when vps-tui starts"),
                format!("a chave {path} tem senha: adicione ao ssh-agent ou digite a senha ao abrir o vps-tui"),
                format!("la clave {path} tiene contraseña: agrégala al ssh-agent o escribe la contraseña al abrir vps-tui"),
            ),
            Self::NoCredentials => t!(
                "no key: set key_path, start ssh-agent or create ~/.ssh/id_ed25519".to_string(),
                "nenhuma chave: defina key_path, ligue o ssh-agent ou crie ~/.ssh/id_ed25519".to_string(),
                "ninguna clave: define key_path, inicia ssh-agent o crea ~/.ssh/id_ed25519".to_string(),
            ),
        };
        f.write_str(&msg)
    }
}

#[derive(Debug)]
pub enum SshError {
    Timeout,
    UnknownHostKey { host: String, port: u16 },
    HostKeyChanged { line: usize },
    HostCertificate,
    AuthRejected,
    Key(KeyError),
    Agent(String),
    Keys(keys::Error),
    Ssh(russh::Error),
}

impl fmt::Display for SshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::Timeout => t!("timed out", "tempo esgotado", "tiempo agotado").to_string(),
            Self::UnknownHostKey { host, port } => t!(
                format!("server not in known_hosts: run `ssh -p {port} {host}` once to check and save its key"),
                format!("servidor fora do known_hosts: rode `ssh -p {port} {host}` uma vez para conferir e gravar a chave"),
                format!("servidor fuera de known_hosts: ejecuta `ssh -p {port} {host}` una vez para verificar y guardar la clave"),
            ),
            Self::HostKeyChanged { line } => t!(
                format!("THE SERVER KEY CHANGED (known_hosts, line {line}): this may be an attack; check before removing the line"),
                format!("A CHAVE DO SERVIDOR MUDOU (known_hosts, linha {line}): pode ser ataque; confira antes de apagar a linha"),
                format!("LA CLAVE DEL SERVIDOR CAMBIÓ (known_hosts, línea {line}): puede ser un ataque; verifica antes de borrar la línea"),
            ),
            Self::HostCertificate => t!(
                "the server uses an SSH certificate, not supported yet",
                "o servidor usa certificado SSH, que o vps-tui ainda não aceita",
                "el servidor usa un certificado SSH, que vps-tui todavía no acepta",
            )
            .to_string(),
            Self::AuthRejected => t!(
                "the server rejected all keys (check user and key_path)",
                "o servidor recusou todas as chaves (confira user e key_path)",
                "el servidor rechazó todas las claves (revisa user y key_path)",
            )
            .to_string(),
            Self::Key(e) => e.to_string(),
            Self::Agent(e) => format!("ssh-agent: {e}"),
            Self::Keys(e) => e.to_string(),
            Self::Ssh(e) => e.to_string(),
        };
        f.write_str(&msg)
    }
}

impl std::error::Error for SshError {}

impl From<keys::Error> for SshError {
    fn from(e: keys::Error) -> Self {
        Self::Keys(e)
    }
}

impl From<russh::Error> for SshError {
    fn from(e: russh::Error) -> Self {
        Self::Ssh(e)
    }
}

impl SshError {
    /// Errors that trying again won't fix. Retrying a rejected login may
    /// also get your IP banned by the server's fail2ban.
    pub fn is_permanent(&self) -> bool {
        matches!(
            self,
            Self::UnknownHostKey { .. }
                | Self::HostKeyChanged { .. }
                | Self::HostCertificate
                | Self::AuthRejected
                | Self::Key(_)
                | Self::Keys(_)
        )
    }
}

/// Accepts the server only if its key is in ~/.ssh/known_hosts.
struct KnownHostsCheck {
    host: String,
    port: u16,
}

impl client::Handler for KnownHostsCheck {
    type Error = SshError;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, SshError> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Err(SshError::HostCertificate);
        };
        match keys::check_known_hosts(&self.host, self.port, key) {
            Ok(true) => Ok(true),
            Ok(false) => Err(SshError::UnknownHostKey {
                host: self.host.clone(),
                port: self.port,
            }),
            Err(keys::Error::KeyChanged { line }) => Err(SshError::HostKeyChanged { line }),
            Err(e) => Err(e.into()),
        }
    }
}

pub struct SshClient {
    handle: Handle<KnownHostsCheck>,
}

impl SshClient {
    pub async fn connect(cfg: &HostConfig, creds: &[Credential]) -> Result<Self, SshError> {
        let config = Arc::new(client::Config {
            // keepalive drops the session in ~45 s if the server vanishes without closing TCP
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        });
        let handler = KnownHostsCheck {
            host: cfg.host.clone(),
            port: cfg.port,
        };
        let session = async {
            let mut handle =
                client::connect(config, (cfg.host.as_str(), cfg.port), handler).await?;
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            // Like OpenSSH: try each key in order until the server accepts one.
            for cred in creds {
                let ok = match cred {
                    Credential::Key(key) => handle
                        .authenticate_publickey(
                            cfg.user.clone(),
                            PrivateKeyWithHashAlg::new(key.clone(), hash),
                        )
                        .await?
                        .success(),
                    Credential::Agent(public) => {
                        let Some(mut agent) = auth::connect_agent().await else {
                            continue;
                        };
                        handle
                            .authenticate_publickey_with(
                                cfg.user.clone(),
                                public.clone(),
                                hash,
                                &mut agent,
                            )
                            .await
                            .map_err(|e| SshError::Agent(e.to_string()))?
                            .success()
                    }
                };
                if ok {
                    return Ok(Self { handle });
                }
            }
            Err(SshError::AuthRejected)
        };
        tokio::time::timeout(CONNECT_TIMEOUT, session)
            .await
            .map_err(|_| SshError::Timeout)?
    }

    /// Runs a command and returns its whole stdout.
    pub async fn exec(&self, cmd: &str) -> Result<String, SshError> {
        let mut channel = self.handle.channel_open_session().await?;
        channel.exec(true, cmd).await?;
        let mut out = Vec::new();
        while let Some(msg) = channel.wait().await {
            if let ChannelMsg::Data { data } = msg {
                out.extend_from_slice(&data);
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Runs a command and hands stdout line by line to `on_line` until the
    /// command ends or `on_line` returns `false`.
    pub async fn stream_lines<F, Fut>(&self, cmd: &str, mut on_line: F) -> Result<(), SshError>
    where
        F: FnMut(String) -> Fut,
        Fut: Future<Output = bool>,
    {
        let channel = self.handle.channel_open_session().await?;
        channel.exec(true, cmd).await?;
        // A plain Channel stays open when dropped; the stream closes it. When the
        // user closes or switches the logs, `docker logs -f` ends on the server.
        let mut stream = channel.into_stream();
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = stream.read(&mut chunk).await.map_err(russh::Error::from)?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                if !on_line(to_line(&line)).await {
                    return Ok(());
                }
            }
            if buf.len() > MAX_LINE_BYTES {
                if !on_line(to_line(&buf)).await {
                    return Ok(());
                }
                buf.clear();
            }
        }
        if !buf.is_empty() {
            on_line(to_line(&buf)).await;
        }
        Ok(())
    }
}

fn to_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_string()
}
