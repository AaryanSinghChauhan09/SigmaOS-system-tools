#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-system-tools — system maintenance toolkit CLI.

use std::path::PathBuf;
use std::process::ExitCode;
use system_tools as lib;

fn usage() -> ! {
    eprintln!("usage: sigmaos-system-tools <cmd> [args]");
    eprintln!("  du <path> [top]       recursive size + largest children");
    eprintln!("  journal               journal disk usage");
    eprintln!("  caches                package cache sizes");
    eprintln!("  logs [dir]            largest files in log dir");
    eprintln!("  clean [max]           cleanup plan (dry-run commands)");
    std::process::exit(2);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }
    match args[0].as_str() {
        "du" if args.len() >= 2 => {
            let root = PathBuf::from(&args[1]);
            let top: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
            match lib::dir_size(&root) {
                Ok((bytes, files)) => {
                    println!("{}  {} files", lib::human(bytes), files);
                    for (p, b, f) in lib::largest_children(&root, top) {
                        println!("{:>10} {:>6} files  {}", lib::human(b), f, p.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "journal" => match lib::journal_usage() {
            Some(b) => {
                println!("{}", lib::human(b));
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("journalctl unavailable or failed");
                ExitCode::FAILURE
            }
        },
        "caches" => {
            let cs = lib::scan_caches();
            if cs.is_empty() {
                println!("no package caches found");
            }
            for (mgr, path, bytes, files) in &cs {
                println!(
                    "{:<8} {:>10} {:>6} files  {}",
                    mgr,
                    lib::human(*bytes),
                    files,
                    path.display()
                );
            }
            ExitCode::SUCCESS
        }
        "logs" => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/var/log"));
            for e in lib::inventory(&dir).iter().take(20) {
                println!(
                    "{:>10} {:>6}d  {}",
                    lib::human(e.size),
                    e.age_days.unwrap_or(-1),
                    e.path.display()
                );
            }
            ExitCode::SUCCESS
        }
        "clean" => {
            let max = args.get(1).map(String::as_str).unwrap_or("100M");
            let plan = lib::cleanup_plan(max);
            let mut total = 0u64;
            for c in &plan {
                total += c.bytes;
                println!("{:<8} {:>10}  {}", c.kind, lib::human(c.bytes), c.target);
                if let Some(cmd) = &c.command {
                    println!("         → {cmd}");
                }
            }
            println!("total reclaimable estimate: {}", lib::human(total));
            eprintln!("dry-run: commands shown, nothing executed");
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}
