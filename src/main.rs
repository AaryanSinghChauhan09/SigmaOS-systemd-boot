#![forbid(unsafe_code)]
//! SigmaOS-systemd-boot — systemd-boot loader CLI.
//!
//! Commands:
//!   list                  list entries + loader.conf
//!   show <id>             show one entry
//!   add <id> <title> <linux> [initrd] [options...]
//!   remove <id>           delete entry
//!   default <id>          set default entry
//!   timeout <secs>        set menu timeout
//!   config                show loader.conf
//!
//! Env: SIGMAOS_LOADER_DIR.

use std::process::ExitCode;

use systemd_boot::LoaderEntry;
use systemd_boot::{
    entries_dir, find_entry, list_entries, loader_conf_path, read_config, remove_entry,
    set_default, set_timeout, write_entry,
};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-systemd-boot: {msg}");
    ExitCode::from(1)
}

fn usage() -> ExitCode {
    eprintln!("usage: sigmaos-systemd-boot <list|show|add|remove|default|timeout|config> ...");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return usage();
    };
    match cmd.as_str() {
        "list" => {
            let cfg = read_config();
            println!(
                "loader.conf: {} (default={:?} timeout={:?})",
                loader_conf_path().display(),
                cfg.default,
                cfg.timeout
            );
            match list_entries() {
                Ok(v) => {
                    if v.is_empty() {
                        println!("no entries in {}", entries_dir().display());
                    }
                    for (id, e) in v {
                        let mark = if Some(&id) == cfg.default.as_ref() {
                            "*"
                        } else {
                            " "
                        };
                        println!("{mark} {id}\t{}\t{}", e.title, e.linux);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "show" => {
            let Some(id) = args.get(1) else {
                return usage();
            };
            match find_entry(id) {
                Ok(Some(e)) => {
                    println!("id: {}", e.id);
                    println!("title: {}", e.title);
                    println!("linux: {}", e.linux);
                    println!("initrd: {:?}", e.initrd);
                    println!("options: {}", e.options);
                    ExitCode::SUCCESS
                }
                Ok(None) => fail(format!("no entry {id}")),
                Err(e) => fail(e),
            }
        }
        "add" => {
            if args.len() < 4 {
                return usage();
            }
            let (id, title, linux) = (&args[1], &args[2], &args[3]);
            let initrd = args.get(4).filter(|s| !s.starts_with('-')).cloned();
            let options = args
                .iter()
                .skip(if initrd.is_some() { 5 } else { 4 })
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let e = LoaderEntry {
                id: id.clone(),
                title: title.clone(),
                linux: linux.clone(),
                initrd,
                options,
            };
            match write_entry(id, &e) {
                Ok(()) => {
                    println!(
                        "wrote {}.conf",
                        entries_dir().join(format!("{id}.conf")).display()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "remove" => {
            let Some(id) = args.get(1) else {
                return usage();
            };
            match remove_entry(id) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        "default" => {
            let Some(id) = args.get(1) else {
                return usage();
            };
            match set_default(id) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        "timeout" => {
            let Some(s) = args.get(1) else { return usage() };
            match s.parse::<u32>() {
                Ok(n) => match set_timeout(n) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => fail(e),
                },
                Err(_) => fail("timeout must be a number"),
            }
        }
        "config" => {
            println!(
                "{}",
                std::fs::read_to_string(loader_conf_path()).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}
