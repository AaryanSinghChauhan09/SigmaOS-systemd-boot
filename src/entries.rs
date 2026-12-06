//! systemd-boot loader entries and `loader.conf` rendering/parsing.
//!
//! Mirrors the on-disk layout under `/boot/loader/`:
//! `entries/<id>.conf` per boot option and `loader.conf` for default
//! selection and timeout.

use std::fmt;
use std::path::Path;

/// A `loader/entries/*.conf` boot entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderEntry {
    pub id: String,
    pub title: String,
    pub linux: String,
    pub initrd: Option<String>,
    pub options: String,
}

/// Errors parsing loader configuration files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryError {
    /// A required key (`title` or `linux`) is missing.
    MissingKey(&'static str),
    /// `loader.conf` `timeout` value is not a number.
    BadTimeout(String),
}

impl fmt::Display for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey(k) => write!(f, "missing required key: {k}"),
            Self::BadTimeout(v) => write!(f, "invalid timeout value: {v}"),
        }
    }
}
impl std::error::Error for EntryError {}

/// Parse one `entries/*.conf` file. Unknown keys are ignored, matching
/// systemd-boot's forward-compatible parsing.
pub fn parse_entry(text: &str) -> Result<LoaderEntry, EntryError> {
    let mut title = None;
    let mut linux = None;
    let mut initrd = None;
    let mut options = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        match key {
            "title" => title = Some(value.to_string()),
            "linux" => linux = Some(value.to_string()),
            "initrd" => initrd = Some(value.to_string()),
            "options" => options = value.to_string(),
            _ => {}
        }
    }
    Ok(LoaderEntry {
        id: String::new(), // caller fills from filename
        title: title.ok_or(EntryError::MissingKey("title"))?,
        linux: linux.ok_or(EntryError::MissingKey("linux"))?,
        initrd,
        options,
    })
}

/// Render a [`LoaderEntry`] to `entries/*.conf` format.
pub fn render_entry(e: &LoaderEntry) -> String {
    let mut out = String::new();
    out.push_str(&format!("title   {}\n", e.title));
    out.push_str(&format!("linux   {}\n", e.linux));
    if let Some(initrd) = &e.initrd {
        out.push_str(&format!("initrd  {}\n", initrd));
    }
    if !e.options.is_empty() {
        out.push_str(&format!("options {}\n", e.options));
    }
    out
}

/// `/boot/loader/loader.conf` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderConfig {
    /// Entry id (filename stem) to boot by default, or menu index.
    pub default: Option<String>,
    /// Menu timeout in seconds; `None` hides the menu.
    pub timeout: Option<u32>,
}

impl Default for LoaderConfig {
    fn default() -> Self {
        Self {
            default: None,
            timeout: Some(3),
        }
    }
}

/// Parse `loader.conf`. Lines are `key value` pairs.
pub fn parse_loader_conf(text: &str) -> Result<LoaderConfig, EntryError> {
    let mut cfg = LoaderConfig::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        match key {
            "default" => cfg.default = Some(value.trim().to_string()),
            "timeout" => {
                cfg.timeout = Some(
                    value
                        .trim()
                        .parse()
                        .map_err(|_| EntryError::BadTimeout(value.trim().to_string()))?,
                );
            }
            _ => {}
        }
    }
    Ok(cfg)
}

/// Render [`LoaderConfig`] to `loader.conf` format.
pub fn render_loader_conf(cfg: &LoaderConfig) -> String {
    let mut out = String::new();
    if let Some(d) = &cfg.default {
        out.push_str(&format!("default {d}\n"));
    }
    if let Some(t) = cfg.timeout {
        out.push_str(&format!("timeout {t}\n"));
    }
    out
}

/// Load every `*.conf` entry under `dir`, keyed by filename stem.
pub fn load_entries(dir: &Path) -> std::io::Result<Vec<(String, LoaderEntry)>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    for ent in std::fs::read_dir(dir)?.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".conf") {
            continue;
        }
        let text = std::fs::read_to_string(ent.path())?;
        let mut e = parse_entry(&text).map_err(|err| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{name}: {err}"))
        })?;
        e.id = name.trim_end_matches(".conf").to_string();
        out.push((e.id.clone(), e));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_parse_roundtrip_aaa() {
        // Arrange
        let e = LoaderEntry {
            id: "sigmaos".into(),
            title: "SigmaOS 1.0".into(),
            linux: "/vmlinuz-6.12".into(),
            initrd: Some("/initramfs-6.12.img".into()),
            options: "rw quiet splash".into(),
        };
        // Act
        let text = render_entry(&e);
        let parsed = parse_entry(&text).unwrap();
        // Assert
        assert_eq!(parsed.title, e.title);
        assert_eq!(parsed.linux, e.linux);
        assert_eq!(parsed.initrd, e.initrd);
        assert_eq!(parsed.options, e.options);
    }

    #[test]
    fn parse_entry_requires_title_and_linux_aaa() {
        // Arrange / Act / Assert
        assert!(matches!(
            parse_entry("options rw\n"),
            Err(EntryError::MissingKey("title"))
        ));
        assert!(matches!(
            parse_entry("title X\n"),
            Err(EntryError::MissingKey("linux"))
        ));
    }

    #[test]
    fn loader_conf_roundtrip_aaa() {
        // Arrange
        let cfg = LoaderConfig {
            default: Some("sigmaos".into()),
            timeout: Some(5),
        };
        // Act
        let parsed = parse_loader_conf(&render_loader_conf(&cfg)).unwrap();
        // Assert
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn loader_conf_bad_timeout_aaa() {
        // Arrange / Act / Assert
        assert!(matches!(
            parse_loader_conf("timeout abc\n"),
            Err(EntryError::BadTimeout(_))
        ));
    }
}
