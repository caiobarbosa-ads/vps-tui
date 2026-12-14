//! Finding, reading and resolving hosts.toml.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::i18n::Lang;
use crate::ssh_config::SshConfig;
use crate::t;

const EXAMPLE: &str = include_str!("../hosts.example.toml");

/// hosts.toml as written by the user.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    language: Option<Lang>,
    #[serde(default)]
    hosts: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    host: String,
    port: Option<u16>,
    user: Option<String>,
    key_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub language: Option<Lang>,
    pub hosts: Vec<HostConfig>,
}

/// A host with everything resolved (hosts.toml first, then ~/.ssh/config).
#[derive(Debug, Clone, PartialEq)]
pub struct HostConfig {
    pub name: String,
    /// Real address to connect to (HostName of the alias, if any).
    pub host: String,
    pub port: u16,
    pub user: String,
    /// `None`: ssh-agent and the default keys in ~/.ssh.
    pub key_path: Option<PathBuf>,
}

pub enum Located {
    Found(PathBuf),
    /// No hosts.toml existed: a template was created at this path.
    CreatedTemplate {
        path: PathBuf,
        imported: usize,
    },
}

/// `~/.config/vps-tui/hosts.toml` on every system (also on Windows, on
/// purpose: `dirs::config_dir` would point to AppData).
pub fn global_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context(t!(
        "could not find the user's home folder",
        "não foi possível descobrir a pasta do usuário",
        "no se pudo encontrar la carpeta del usuario",
    ))?;
    Ok(home.join(".config").join("vps-tui").join("hosts.toml"))
}

/// Looks for `./hosts.toml`, then the global one; with neither, creates the
/// global one from the example plus the hosts found in ~/.ssh/config.
pub fn locate(ssh: &SshConfig) -> Result<Located> {
    let local = PathBuf::from("hosts.toml");
    if local.is_file() {
        return Ok(Located::Found(local));
    }
    let global = global_path()?;
    if global.is_file() {
        return Ok(Located::Found(global));
    }
    let cant_create = |p: &Path| {
        t!(
            format!("could not create {}", p.display()),
            format!("não foi possível criar {}", p.display()),
            format!("no se pudo crear {}", p.display()),
        )
    };
    if let Some(dir) = global.parent() {
        std::fs::create_dir_all(dir).with_context(|| cant_create(dir))?;
    }
    let aliases = ssh.aliases();
    let template = template(&aliases);
    // create_new: never overwrites a file that appeared in the meantime.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&global)
        .and_then(|mut f| f.write_all(template.as_bytes()))
        .with_context(|| cant_create(&global))?;
    Ok(Located::CreatedTemplate {
        path: global,
        imported: aliases.len(),
    })
}

/// The example, commented out, followed by one active block per alias.
fn template(aliases: &[String]) -> String {
    let mut out: String = EXAMPLE
        .lines()
        .map(|l| match l {
            "" => "\n".to_string(),
            l if l.starts_with('#') => format!("{l}\n"),
            l => format!("# {l}\n"),
        })
        .collect();
    if !aliases.is_empty() {
        out.push_str(
            "\n# Imported from ~/.ssh/config: delete the hosts you don't want to monitor.\n",
        );
        for alias in aliases {
            // toml::Value::String quotes and escapes the alias safely.
            let quoted = toml::Value::String(alias.clone());
            out.push_str(&format!("\n[[hosts]]\nname = {quoted}\nhost = {quoted}\n"));
        }
    }
    out
}

pub fn load(path: &Path, ssh: &SshConfig) -> Result<Config> {
    let text = std::fs::read_to_string(path).with_context(|| {
        t!(
            format!("could not read {}", path.display()),
            format!("não foi possível ler {}", path.display()),
            format!("no se pudo leer {}", path.display()),
        )
    })?;
    parse(&text, ssh).with_context(|| {
        t!(
            format!("error in {}", path.display()),
            format!("erro em {}", path.display()),
            format!("error en {}", path.display()),
        )
    })
}

fn parse(text: &str, ssh: &SshConfig) -> Result<Config> {
    let file: File = toml::from_str(text)?;
    if file.hosts.is_empty() {
        bail!(t!(
            "no [[hosts]] configured (uncomment or add a [[hosts]] block)",
            "nenhum [[hosts]] configurado (descomente ou adicione um bloco [[hosts]])",
            "ningún [[hosts]] configurado (descomenta o agrega un bloque [[hosts]])",
        ));
    }
    let hosts = file
        .hosts
        .into_iter()
        .map(|e| resolve(e, ssh))
        .collect::<Result<_>>()?;
    Ok(Config {
        language: file.language,
        hosts,
    })
}

fn resolve(e: Entry, ssh: &SshConfig) -> Result<HostConfig> {
    if e.name.trim().is_empty() || e.host.trim().is_empty() {
        bail!(t!(
            "every [[hosts]] needs name and host filled in",
            "todo [[hosts]] precisa de name e host preenchidos",
            "cada [[hosts]] necesita name y host completos",
        ));
    }
    let from_ssh = ssh.lookup(&e.host);
    let Some(user) = e.user.or(from_ssh.user).filter(|u| !u.trim().is_empty()) else {
        bail!(t!(
            format!(
                "{}: missing user (in hosts.toml or as User in ~/.ssh/config)",
                e.name
            ),
            format!(
                "{}: falta o user (no hosts.toml ou como User no ~/.ssh/config)",
                e.name
            ),
            format!(
                "{}: falta el user (en hosts.toml o como User en ~/.ssh/config)",
                e.name
            ),
        ));
    };
    Ok(HostConfig {
        host: from_ssh.host_name.unwrap_or(e.host),
        port: e.port.or(from_ssh.port).unwrap_or(22),
        user,
        key_path: e
            .key_path
            .or(from_ssh.identity_file)
            .map(|p| expand_tilde(&p)),
        name: e.name,
    })
}

/// Expands a leading `~` to the user's home folder.
pub fn expand_tilde(path: &str) -> PathBuf {
    let rest = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\"));
    match (rest, dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ if path == "~" => dirs::home_dir().unwrap_or_else(|| PathBuf::from(path)),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_ssh() -> SshConfig {
        SshConfig::parse("")
    }

    #[test]
    fn example_file_is_valid() {
        let cfg = parse(EXAMPLE, &no_ssh()).unwrap();
        assert_eq!(cfg.hosts.len(), 2);
        assert_eq!(cfg.hosts[0].port, 22);
        assert_eq!(cfg.hosts[1].key_path, None);
    }

    #[test]
    fn commented_template_is_rejected_with_clear_message() {
        let err = parse(&template(&[]), &no_ssh()).unwrap_err();
        assert!(err.to_string().contains("[[hosts]]"));
    }

    #[test]
    fn template_with_imported_aliases_is_valid() {
        let ssh = SshConfig::parse("Host web\n  HostName 10.0.0.1\n  User deploy\n");
        let cfg = parse(&template(&["web".into()]), &ssh).unwrap();
        assert_eq!(cfg.hosts.len(), 1);
        assert_eq!(cfg.hosts[0].host, "10.0.0.1");
    }

    #[test]
    fn port_defaults_to_22_and_unknown_fields_fail() {
        let cfg = parse("[[hosts]]\nname='a'\nhost='h'\nuser='u'\n", &no_ssh()).unwrap();
        assert_eq!(cfg.hosts[0].port, 22);
        assert!(parse(
            "[[hosts]]\nname='a'\nhost='h'\nuser='u'\npassword='x'\n",
            &no_ssh()
        )
        .is_err());
    }

    #[test]
    fn toml_wins_over_ssh_config_and_alias_resolves() {
        let ssh = SshConfig::parse(
            "Host web\n  HostName 10.0.0.1\n  User deploy\n  Port 2200\n  IdentityFile /k/web\n",
        );
        let cfg = parse("[[hosts]]\nname='w'\nhost='web'\nuser='root'\n", &ssh).unwrap();
        let h = &cfg.hosts[0];
        assert_eq!(
            (h.host.as_str(), h.port, h.user.as_str()),
            ("10.0.0.1", 2200, "root")
        );
        assert_eq!(h.key_path, Some(PathBuf::from("/k/web")));
        assert!(parse("[[hosts]]\nname='x'\nhost='other'\n", &ssh).is_err());
    }

    #[test]
    fn tilde_expansion() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_tilde("~/.ssh/id"), home.join(".ssh/id"));
        assert_eq!(expand_tilde("/abs/key"), PathBuf::from("/abs/key"));
    }
}
