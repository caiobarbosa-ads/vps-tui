//! Credentials, prepared once before the interface opens: keys from disk
//! (asking for the passphrase in the terminal if needed) and ssh-agent keys.

use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{self, PrivateKey, PublicKey};

use super::client::KeyError;
use crate::config::HostConfig;
use crate::t;

/// Wrong passphrase attempts before giving up on a key.
const PASSPHRASE_TRIES: usize = 3;
/// Keys OpenSSH tries when no IdentityFile is set, in the same order.
const DEFAULT_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

#[derive(Clone)]
pub enum Credential {
    Key(Arc<PrivateKey>),
    /// The agent holds the private part and signs for us.
    Agent(PublicKey),
}

pub type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

/// One credential list per host, in the order of `hosts`. A host whose
/// key could not be read gets the error, shown in its row.
pub async fn prepare(hosts: &[HostConfig]) -> Vec<Result<Arc<[Credential]>, KeyError>> {
    let agent_keys = match connect_agent().await {
        Some(mut agent) => agent
            .request_identities()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| match id {
                keys::agent::AgentIdentity::PublicKey { key, .. } => Some(key),
                _ => None,
            })
            .collect(),
        None => Vec::new(),
    };
    // The same key file is read (and its passphrase asked) only once.
    let mut cache: HashMap<PathBuf, Result<Credential, KeyError>> = HashMap::new();
    let mut load = |path: &Path| {
        cache
            .entry(path.to_path_buf())
            .or_insert_with(|| load_key(path, &agent_keys))
            .clone()
    };

    hosts
        .iter()
        .map(|h| match &h.key_path {
            Some(path) => load(path).map(|c| Arc::from([c])),
            None => {
                let ssh_dir = dirs::home_dir().unwrap_or_default().join(".ssh");
                let mut creds: Vec<Credential> =
                    agent_keys.iter().cloned().map(Credential::Agent).collect();
                creds.extend(
                    DEFAULT_KEYS
                        .iter()
                        .map(|k| ssh_dir.join(k))
                        .filter(|p| p.is_file())
                        .filter_map(|p| load(&p).ok()),
                );
                if creds.is_empty() {
                    Err(KeyError::NoCredentials)
                } else {
                    Ok(creds.into())
                }
            }
        })
        .collect()
}

fn load_key(path: &Path, agent_keys: &[PublicKey]) -> Result<Credential, KeyError> {
    let load_err = |reason: &dyn std::fmt::Display| KeyError::Load {
        path: path.display().to_string(),
        reason: reason.to_string(),
    };
    let text = std::fs::read_to_string(path).map_err(|e| load_err(&e))?;
    match keys::decode_secret_key(&text, None) {
        Ok(key) => return Ok(Credential::Key(Arc::new(key))),
        Err(keys::Error::KeyIsEncrypted) => {}
        Err(e) => return Err(load_err(&e)),
    }
    // OpenSSH format keeps the public part unencrypted: if the agent already
    // holds this key, use it and don't ask for the passphrase.
    if let Ok(private) = PrivateKey::from_openssh(&text) {
        let public = private.public_key();
        if let Some(k) = agent_keys
            .iter()
            .find(|k| k.key_data() == public.key_data())
        {
            return Ok(Credential::Agent(k.clone()));
        }
    }
    if !std::io::stdin().is_terminal() {
        return Err(KeyError::Encrypted(path.display().to_string()));
    }
    for _ in 0..PASSPHRASE_TRIES {
        let prompt = t!(
            format!("Passphrase for {}: ", path.display()),
            format!("Senha da chave {}: ", path.display()),
            format!("Contraseña de la clave {}: ", path.display()),
        );
        let pass = rpassword::prompt_password(prompt).map_err(|e| load_err(&e))?;
        match keys::decode_secret_key(&text, Some(&pass)) {
            Ok(key) => return Ok(Credential::Key(Arc::new(key))),
            Err(_) => eprintln!(
                "{}",
                t!(
                    "Wrong passphrase.",
                    "Senha incorreta.",
                    "Contraseña incorrecta."
                )
            ),
        }
    }
    Err(KeyError::Encrypted(path.display().to_string()))
}

/// ssh-agent: SSH_AUTH_SOCK on Unix; on Windows the OpenSSH agent pipe
/// (or SSH_AUTH_SOCK, if set), then Pageant. `None` if there is no agent.
pub async fn connect_agent() -> Option<Agent> {
    #[cfg(unix)]
    {
        AgentClient::connect_env().await.ok().map(|a| a.dynamic())
    }
    #[cfg(windows)]
    {
        let pipe = std::env::var("SSH_AUTH_SOCK")
            .unwrap_or_else(|_| r"\\.\pipe\openssh-ssh-agent".to_string());
        if let Ok(a) = AgentClient::connect_named_pipe(pipe).await {
            return Some(a.dynamic());
        }
        AgentClient::connect_pageant()
            .await
            .ok()
            .map(|a| a.dynamic())
    }
}
