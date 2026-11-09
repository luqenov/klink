use anyhow::{Result, bail};
use std::time::Duration;

// Deliberately no Debug implementation: settings contain credentials.
pub struct Settings {
    pub token: String,
    pub owner_id: Option<u64>,
    pub github_token: Option<String>,
    pub command_prefix: String,
    pub log_level: String,
    pub max_links: usize,
    pub snippet_chars: usize,
    pub snippet_lines: usize,
    pub tweet_chars: usize,
    pub timeout: Duration,
    pub retries: usize,
    pub cooldown: Duration,
    pub dedup: Duration,
}

impl Settings {
    pub fn from_env() -> Result<Self> {
        let file = match dotenvy::from_path_iter(".env") {
            Ok(values) => values
                .collect::<Result<std::collections::HashMap<_, _>, _>>()
                .map_err(|_| anyhow::anyhow!("Invalid .env configuration."))?,
            Err(dotenvy::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                Default::default()
            }
            Err(_) => bail!("Could not read .env configuration."),
        };
        Self::load(|name| std::env::var(name).ok().or_else(|| file.get(name).cloned()))
    }

    pub fn load(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let env = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let Some(token) = env("DISCORD_TOKEN") else {
            bail!(
                "Discord token not found. Set DISCORD_TOKEN in the environment or .env. Legacy config.py must be migrated to .env (see README.md)."
            );
        };
        let owner_id = env("OWNER_ID")
            .map(|v| v.parse::<u64>())
            .transpose()
            .map_err(|_| {
                anyhow::anyhow!("OWNER_ID must be a Discord user ID (unsigned integer).")
            })?;
        let integer = |name, default, minimum| {
            env(name)
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v >= minimum)
                .unwrap_or(default)
        };
        let duration = |name, default, minimum| {
            let value = env(name)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= minimum)
                .unwrap_or(default);
            Duration::try_from_secs_f64(value).unwrap_or(Duration::from_secs_f64(default))
        };
        let mut log_level = env("LOG_LEVEL")
            .unwrap_or_else(|| "INFO".into())
            .to_uppercase();
        if !["DEBUG", "INFO", "WARNING", "ERROR", "CRITICAL"].contains(&log_level.as_str()) {
            log_level = "INFO".into();
        }
        Ok(Self {
            token,
            owner_id,
            github_token: env("GITHUB_TOKEN"),
            command_prefix: env("COMMAND_PREFIX").unwrap_or_else(|| "k.".into()),
            log_level,
            max_links: integer("MAX_LINKS_PER_MESSAGE", 3, 1).min(10),
            snippet_chars: integer("SNIPPET_MAX_CHARS", 1800, 200).min(1900),
            snippet_lines: integer("SNIPPET_MAX_LINES", 400, 1),
            tweet_chars: integer("TWEET_MAX_CHARS", 1500, 200).min(4000),
            timeout: duration("REQUEST_TIMEOUT", 10.0, 1.0),
            retries: integer("REQUEST_RETRIES", 2, 0),
            cooldown: duration("COOLDOWN_SECONDS", 4.0, 0.0),
            dedup: duration("DEDUP_SECONDS", 300.0, 0.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings(pairs: &[(&str, &str)]) -> Result<Settings> {
        Settings::load(|key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        })
    }
    #[test]
    fn defaults_and_missing_token() {
        assert!(settings(&[]).is_err());
        let s = settings(&[("DISCORD_TOKEN", " abc ")]).unwrap();
        assert_eq!(s.token, "abc");
        assert_eq!(s.command_prefix, "k.");
        assert_eq!(s.max_links, 3);
        assert_eq!(s.timeout, Duration::from_secs(10));
    }
    #[test]
    fn invalid_and_bounded_values() {
        let s = settings(&[
            ("DISCORD_TOKEN", "abc"),
            ("MAX_LINKS_PER_MESSAGE", "99"),
            ("REQUEST_TIMEOUT", "NaN"),
            ("COOLDOWN_SECONDS", "inf"),
            ("REQUEST_RETRIES", "0"),
            ("LOG_LEVEL", "loud"),
            ("SNIPPET_MAX_CHARS", "9999"),
        ])
        .unwrap();
        assert_eq!(s.max_links, 10);
        assert_eq!(s.snippet_chars, 1900);
        assert_eq!(s.retries, 0);
        assert_eq!(s.log_level, "INFO");
        assert_eq!(s.timeout, Duration::from_secs(10));
        assert!(settings(&[("DISCORD_TOKEN", "abc"), ("OWNER_ID", "invalid")]).is_err());
    }
}
