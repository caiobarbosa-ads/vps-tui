//! Minimal reader for `~/.ssh/config`: HostName, User, Port and IdentityFile.
//!
//! Like OpenSSH, the first value found for each option wins, and `Host`
//! patterns accept `*`, `?` and `!negation`.
//! shortcut: `Include`, `Match` and `%` tokens are ignored; add them if users ask.

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Entry {
    pub host_name: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
}

struct Block {
    patterns: Vec<String>,
    options: Vec<(String, String)>,
}

pub struct SshConfig {
    blocks: Vec<Block>,
}

impl SshConfig {
    /// Reads `~/.ssh/config`; a missing or unreadable file is just empty.
    pub fn load() -> Self {
        let text = dirs::home_dir()
            .and_then(|h| std::fs::read_to_string(h.join(".ssh").join("config")).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Self {
        // Options before the first `Host` apply to every host.
        let mut blocks = vec![Block {
            patterns: vec!["*".into()],
            options: Vec::new(),
        }];
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // "Key value", "Key=value" or "Key = value".
            let (key, value) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
                Some((k, v)) => (
                    k,
                    v.trim_start_matches(|c: char| c.is_whitespace() || c == '='),
                ),
                None => continue,
            };
            let value = value.trim().trim_matches('"').to_string();
            match key.to_ascii_lowercase().as_str() {
                "host" => blocks.push(Block {
                    patterns: value.split_whitespace().map(String::from).collect(),
                    options: Vec::new(),
                }),
                // A Match block never matches here, so its options are skipped.
                "match" => blocks.push(Block {
                    patterns: Vec::new(),
                    options: Vec::new(),
                }),
                key => blocks
                    .last_mut()
                    .expect("there is always a block")
                    .options
                    .push((key.to_string(), value)),
            }
        }
        Self { blocks }
    }

    pub fn lookup(&self, alias: &str) -> Entry {
        let mut e = Entry::default();
        for block in self
            .blocks
            .iter()
            .filter(|b| host_matches(&b.patterns, alias))
        {
            for (key, value) in &block.options {
                match key.as_str() {
                    "hostname" if e.host_name.is_none() => e.host_name = Some(value.clone()),
                    "user" if e.user.is_none() => e.user = Some(value.clone()),
                    "port" if e.port.is_none() => e.port = value.parse().ok(),
                    "identityfile" if e.identity_file.is_none() => {
                        e.identity_file = Some(value.clone())
                    }
                    _ => {}
                }
            }
        }
        e
    }

    /// Concrete host aliases (no wildcards), in file order.
    pub fn aliases(&self) -> Vec<String> {
        self.blocks
            .iter()
            .flat_map(|b| &b.patterns)
            .filter(|p| !p.contains(['*', '?', '!']))
            .cloned()
            .collect()
    }
}

fn host_matches(patterns: &[String], host: &str) -> bool {
    let mut matched = false;
    for p in patterns {
        if let Some(negated) = p.strip_prefix('!') {
            if glob(negated, host) {
                return false;
            }
        } else if glob(p, host) {
            matched = true;
        }
    }
    matched
}

/// `*` = any sequence, `?` = one character. Case-insensitive, like OpenSSH.
fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "
User fallback-user

Host web prod-*
    HostName 10.0.0.5
    Port=2222
    IdentityFile ~/.ssh/web_key

Host !prod-db prod-*
    HostName 10.0.0.9

Host *
    User everyone
    IdentityFile ~/.ssh/default

Match host something
    User ignored
";

    #[test]
    fn first_value_wins_and_patterns_match() {
        let cfg = SshConfig::parse(SAMPLE);
        let web = cfg.lookup("web");
        assert_eq!(web.host_name.as_deref(), Some("10.0.0.5"));
        assert_eq!(web.port, Some(2222));
        assert_eq!(web.user.as_deref(), Some("fallback-user"));
        assert_eq!(web.identity_file.as_deref(), Some("~/.ssh/web_key"));

        assert_eq!(
            cfg.lookup("PROD-api").host_name.as_deref(),
            Some("10.0.0.5")
        );
        assert_eq!(
            cfg.lookup("other").identity_file.as_deref(),
            Some("~/.ssh/default")
        );
        assert_eq!(cfg.lookup("other").host_name, None);
        assert_eq!(cfg.aliases(), ["web"]);
    }

    #[test]
    fn negation_and_globs() {
        assert!(glob("prod-*", "prod-db"));
        assert!(glob("w?b", "web"));
        assert!(!glob("w?b", "weeb"));
        assert!(glob("*", ""));
        let pats = ["!prod-db".to_string(), "prod-*".to_string()];
        assert!(!host_matches(&pats, "prod-db"));
        assert!(host_matches(&pats, "prod-api"));
    }
}
