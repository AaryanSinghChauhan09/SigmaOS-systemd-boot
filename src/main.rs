//! SigmaOS-systemd-boot — CLI over the persistent boot store.
//!
//! Commands:
//!   boot add <id> <name> [kind] [detail]
//!   boot list
//!   event add <id> <subject> [detail] [timestamp]
//!   event list
//!   stats
//!
//! Store location: `--store PATH`, `$SIGMAOS_SYSTEMD_BOOT_STORE`, else
//! `$XDG_STATE_HOME/sigmaos/systemd-boot.db` (default `~/.local/state/...`).

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use systemd_boot::{Boot, Event, SystemdBoot};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("systemd-boot: {msg}");
    ExitCode::FAILURE
}

fn usage() -> ! {
    eprintln!(
        "usage: systemd-boot [--store PATH] <command>\n\
         \n\
         commands:\n\
         \x20 boot add <id> <name> [kind] [detail]\n\
         \x20 boot list\n\
         \x20 event add <id> <subject> [detail] [timestamp]\n\
         \x20 event list\n\
         \x20 stats"
    );
    std::process::exit(2);
}

fn store_path(args: &[String]) -> Result<(PathBuf, Vec<String>), ExitCode> {
    let mut path = std::env::var("SIGMAOS_SYSTEMD_BOOT_STORE")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            std::env::var("XDG_STATE_HOME")
                .ok()
                .map(|d| PathBuf::from(d).join("sigmaos/systemd-boot.db"))
        })
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local/state/sigmaos/systemd-boot.db"))
        })
        .unwrap_or_else(|| PathBuf::from("systemd-boot.db"));
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--store" {
            match it.next() {
                Some(p) => path = PathBuf::from(p),
                None => return Err(fail("--store requires a path")),
            }
        } else {
            rest.push(a.clone());
        }
    }
    Ok((path, rest))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        usage();
    }
    let (path, rest) = match store_path(&args) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let mut store = match SystemdBoot::load_from(&path) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot load {}: {e}", path.display())),
    };
    let (cmd, rest) = match rest.split_first() {
        Some((c, sub)) => (c.as_str(), sub),
        None => usage(),
    };

    let mut dirty = false;
    match cmd {
        "boot" => match rest.first().map(String::as_str) {
            Some("add") => {
                let (id, name) = match (rest.get(1), rest.get(2)) {
                    (Some(i), Some(n)) => (i.clone(), n.clone()),
                    _ => usage(),
                };
                let kind = rest.get(3).cloned().unwrap_or_else(|| "default".into());
                let detail = rest.get(4).cloned().unwrap_or_default();
                match store.add_boot(Boot {
                    id,
                    name,
                    kind,
                    detail,
                }) {
                    Ok(()) => dirty = true,
                    Err(e) => return fail(e),
                }
            }
            Some("list") => {
                for m in store.boots() {
                    println!("{}\t{}\t{}\t{}", m.id, m.name, m.kind, m.detail);
                }
            }
            _ => usage(),
        },
        "event" => match rest.first().map(String::as_str) {
            Some("add") => {
                let (id, subject) = match (rest.get(1), rest.get(2)) {
                    (Some(i), Some(s)) => (i.clone(), s.clone()),
                    _ => usage(),
                };
                let detail = rest.get(3).cloned().unwrap_or_default();
                let timestamp = match rest.get(4) {
                    Some(t) => match t.parse::<u64>() {
                        Ok(v) => v,
                        Err(_) => return fail(format!("invalid timestamp: {t}")),
                    },
                    None => now(),
                };
                match store.add_event(Event {
                    id,
                    subject,
                    detail,
                    timestamp,
                }) {
                    Ok(()) => dirty = true,
                    Err(e) => return fail(e),
                }
            }
            Some("list") => {
                for e in store.events() {
                    println!("{}\t{}\t{}\t{}", e.id, e.subject, e.timestamp, e.detail);
                }
            }
            _ => usage(),
        },
        "entry" => {
            // Operates on loader/entries/*.conf under --dir (default
            // /boot/loader). Does not touch the item store.
            let dir_idx = rest.iter().position(|a| a.as_str() == "--dir");
            let dir = dir_idx
                .and_then(|i| rest.get(i + 1))
                .map(PathBuf::from)
                .or_else(|| std::env::var("SIGMAOS_LOADER_DIR").ok().map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("/boot/loader"));
            let positional: Vec<&String> = rest
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != dir_idx && Some(*i) != dir_idx.map(|d| d + 1))
                .map(|(_, a)| a)
                .collect();
            match positional.first().map(|s| s.as_str()) {
                Some("add") => {
                    // entry add <id> <title> <linux> [initrd] [options]
                    if positional.len() < 4 {
                        return fail("usage: entry add <id> <title> <linux> [initrd] [options]");
                    }
                    let id = positional[1].clone();
                    if id.contains(['/', '\\', '\0']) || id.ends_with(".conf") {
                        return fail(format!("invalid entry id: {id}"));
                    }
                    let entry = systemd_boot::entries::LoaderEntry {
                        id: id.clone(),
                        title: positional[2].clone(),
                        linux: positional[3].clone(),
                        initrd: positional
                            .get(4)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        options: positional.get(5).map(|s| s.to_string()).unwrap_or_default(),
                    };
                    let entries_dir = dir.join("entries");
                    if let Err(e) = std::fs::create_dir_all(&entries_dir) {
                        return fail(format!("cannot create {}: {e}", entries_dir.display()));
                    }
                    let path = entries_dir.join(format!("{id}.conf"));
                    match std::fs::write(&path, systemd_boot::entries::render_entry(&entry)) {
                        Ok(()) => println!("wrote {}", path.display()),
                        Err(e) => return fail(format!("cannot write {}: {e}", path.display())),
                    }
                }
                Some("list") => match systemd_boot::entries::load_entries(&dir.join("entries")) {
                    Ok(entries) => {
                        for (id, e) in entries {
                            println!("{id}\t{}\t{}", e.title, e.linux);
                        }
                    }
                    Err(e) => return fail(format!("cannot list entries: {e}")),
                },
                Some("render") => {
                    if positional.len() != 2 {
                        return fail("usage: entry render <id>");
                    }
                    let path = dir.join("entries").join(format!("{}.conf", positional[1]));
                    match std::fs::read_to_string(&path) {
                        Ok(text) => print!("{text}"),
                        Err(e) => return fail(format!("cannot read {}: {e}", path.display())),
                    }
                }
                _ => usage(),
            }
        }
        "config" => {
            // Operates on loader.conf under --dir (default /boot/loader).
            let dir_idx = rest.iter().position(|a| a.as_str() == "--dir");
            let dir = dir_idx
                .and_then(|i| rest.get(i + 1))
                .map(PathBuf::from)
                .or_else(|| std::env::var("SIGMAOS_LOADER_DIR").ok().map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("/boot/loader"));
            let positional: Vec<&String> = rest
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != dir_idx && Some(*i) != dir_idx.map(|d| d + 1))
                .map(|(_, a)| a)
                .collect();
            let conf_path = dir.join("loader.conf");
            let load_conf =
                |path: &std::path::Path| -> Result<systemd_boot::entries::LoaderConfig, String> {
                    match std::fs::read_to_string(path) {
                        Ok(text) => systemd_boot::entries::parse_loader_conf(&text)
                            .map_err(|e| e.to_string()),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            Ok(systemd_boot::entries::LoaderConfig::default())
                        }
                        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
                    }
                };
            match positional.first().map(|s| s.as_str()) {
                Some("show") => match load_conf(&conf_path) {
                    Ok(cfg) => {
                        if let Some(d) = &cfg.default {
                            println!("default {d}");
                        }
                        if let Some(t) = cfg.timeout {
                            println!("timeout {t}");
                        }
                    }
                    Err(e) => return fail(e),
                },
                Some("set-default") => {
                    if positional.len() != 2 {
                        return fail("usage: config set-default <id>");
                    }
                    match load_conf(&conf_path) {
                        Ok(mut cfg) => {
                            cfg.default = Some(positional[1].clone());
                            match std::fs::create_dir_all(&dir).and_then(|_| {
                                std::fs::write(
                                    &conf_path,
                                    systemd_boot::entries::render_loader_conf(&cfg),
                                )
                            }) {
                                Ok(()) => println!("default set to {}", positional[1]),
                                Err(e) => {
                                    return fail(format!(
                                        "cannot write {}: {e}",
                                        conf_path.display()
                                    ))
                                }
                            }
                        }
                        Err(e) => return fail(e),
                    }
                }
                Some("set-timeout") => {
                    if positional.len() != 2 {
                        return fail("usage: config set-timeout <seconds>");
                    }
                    let secs: u32 = match positional[1].parse() {
                        Ok(v) => v,
                        Err(_) => return fail(format!("invalid timeout: {}", positional[1])),
                    };
                    match load_conf(&conf_path) {
                        Ok(mut cfg) => {
                            cfg.timeout = Some(secs);
                            match std::fs::create_dir_all(&dir).and_then(|_| {
                                std::fs::write(
                                    &conf_path,
                                    systemd_boot::entries::render_loader_conf(&cfg),
                                )
                            }) {
                                Ok(()) => println!("timeout set to {secs}"),
                                Err(e) => {
                                    return fail(format!(
                                        "cannot write {}: {e}",
                                        conf_path.display()
                                    ))
                                }
                            }
                        }
                        Err(e) => return fail(e),
                    }
                }
                _ => usage(),
            }
        }
        "stats" => {
            println!("boots: {}", store.boot_count());
            println!("events: {}", store.event_count());
        }
        _ => usage(),
    }

    if dirty {
        if let Err(e) = store.save_to(&path) {
            return fail(format!("cannot save {}: {e}", path.display()));
        }
    }
    ExitCode::SUCCESS
}
