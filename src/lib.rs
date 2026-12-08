#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-systemd-boot: systemd-boot loader configuration.
//!
//! Real implementation over `entries` module: loader.conf +
//! entries/*.conf parsing/rendering, plus loader dir operations
//! (list entries, get/set default, set timeout).
//!
//! Loader dir resolution: `SIGMAOS_LOADER_DIR`, else
//! /boot/loader/entries (+ loader.conf in parent).

pub mod entries;

pub use entries::{
    load_entries, parse_entry, parse_loader_conf, render_entry, render_loader_conf, LoaderConfig,
    LoaderEntry,
};

use std::io;
use std::path::{Path, PathBuf};

/// Root loader dir (`/boot/loader`); entries in `entries/`.
pub fn loader_dir() -> PathBuf {
    std::env::var("SIGMAOS_LOADER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/boot/loader"))
}

/// Entries dir.
pub fn entries_dir() -> PathBuf {
    loader_dir().join("entries")
}

/// loader.conf path.
pub fn loader_conf_path() -> PathBuf {
    loader_dir().join("loader.conf")
}

/// List entries as (id, entry) sorted by id.
pub fn list_entries() -> io::Result<Vec<(String, LoaderEntry)>> {
    let mut v = load_entries(&entries_dir())?;
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

/// Read loader.conf (defaults if missing).
pub fn read_config() -> LoaderConfig {
    std::fs::read_to_string(loader_conf_path())
        .ok()
        .and_then(|t| parse_loader_conf(&t).ok())
        .unwrap_or_default()
}

/// Write loader.conf atomically.
pub fn write_config(cfg: &LoaderConfig) -> io::Result<()> {
    let path = loader_conf_path();
    let tmp = path.with_extension("conf.tmp");
    std::fs::write(&tmp, render_loader_conf(cfg))?;
    std::fs::rename(&tmp, &path)
}

/// Set the default entry id (or "#N" index form passed through).
pub fn set_default(id: &str) -> io::Result<()> {
    let mut cfg = read_config();
    cfg.default = Some(id.to_string());
    write_config(&cfg)
}

/// Set menu timeout seconds; 0 = wait forever? systemd-boot: timeout 0
/// hides menu after default? Actually timeout 0 = no timeout shown?
/// Per bootctl: timeout in seconds, 0 hides menu entirely? Keep pass-through.
pub fn set_timeout(secs: u32) -> io::Result<()> {
    let mut cfg = read_config();
    cfg.timeout = Some(secs);
    write_config(&cfg)
}

/// Write an entry file (id.conf) atomically.
pub fn write_entry(id: &str, entry: &LoaderEntry) -> io::Result<()> {
    if id.contains('/') || id.contains("..") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad entry id"));
    }
    let dir = entries_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{id}.conf"));
    let tmp = dir.join(format!(".{id}.conf.tmp"));
    std::fs::write(&tmp, render_entry(entry))?;
    std::fs::rename(&tmp, &path)
}

/// Remove an entry file.
pub fn remove_entry(id: &str) -> io::Result<()> {
    std::fs::remove_file(entries_dir().join(format!("{id}.conf")))
}

/// Find entry by id.
pub fn find_entry(id: &str) -> io::Result<Option<LoaderEntry>> {
    let path = entries_dir().join(format!("{id}.conf"));
    match std::fs::read_to_string(&path) {
        Ok(t) => parse_entry(&t)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Validate a path stays under loader dir (traversal guard for callers).
pub fn safe_join(base: &Path, name: &str) -> Option<PathBuf> {
    if name.contains("..") || name.starts_with('/') {
        return None;
    }
    Some(base.join(name))
}
