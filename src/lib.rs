#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! system-tools — system maintenance toolkit.
//!
//! Real implementation inspired by `du(1)`, `journalctl --disk-usage`,
//! `apt-get clean` and distro maintenance scripts:
//! - Recursive directory size walker (no symlink follow, hardlink-aware
//!   optional) producing per-entry totals.
//! - Journal disk usage via `journalctl --disk-usage`.
//! - Package cache scan (/var/cache/apt, /var/cache/dnf, pacman cache).
//! - /var/log inventory: size, mtime, age — rotated-log candidates.
//! - Cleanup plan: journal vacuum target, cache purge, stale logs —
//!   rendered as commands (dry-run by default).
//!
//! Env: SIGMAOS_JOURNALCTL (default "journalctl"), SIGMAOS_PROC ("/proc").

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn journalctl_bin() -> String {
    std::env::var("SIGMAOS_JOURNALCTL").unwrap_or_else(|_| "journalctl".into())
}

/// Bytes in a directory tree (files only, symlinks not followed).
/// Returns (total_bytes, file_count). Errors on individual entries are
/// skipped (permission-denied dirs etc.).
pub fn dir_size(root: &Path) -> std::io::Result<(u64, u64)> {
    let mut total = 0u64;
    let mut count = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                if let Ok(m) = ent.metadata() {
                    total += m.len();
                    count += 1;
                }
            }
        }
    }
    Ok((total, count))
}

/// Largest immediate children of a directory by total size.
pub fn largest_children(dir: &Path, top: usize) -> Vec<(PathBuf, u64, u64)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_dir() {
            continue;
        }
        if let Ok((bytes, files)) = dir_size(&p) {
            out.push((p, bytes, files));
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.1));
    out.truncate(top);
    out
}

/// One file in a directory inventory.
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_unix: Option<i64>,
    pub age_days: Option<i64>,
}

/// Inventory regular files directly inside a dir (non-recursive).
pub fn inventory(dir: &Path) -> Vec<FileEntry> {
    let now = now_unix();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(ft) = ent.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let Ok(m) = ent.metadata() else { continue };
        let mtime = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        out.push(FileEntry {
            path: p,
            size: m.len(),
            mtime_unix: mtime,
            age_days: match (mtime, now) {
                (Some(m), Some(n)) => Some((n - m) / 86400),
                _ => None,
            },
        });
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.size));
    out
}

pub fn now_unix() -> Option<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// Parse `journalctl --disk-usage` output → bytes.
/// Formats seen: "Archived and active journals take up 659.4M in the
/// file system.", "... take up 1.2G ...", "Vacuuming done, freed 0B".
pub fn parse_disk_usage(text: &str) -> Option<u64> {
    let t = text.trim();
    // find "take up <num><unit>"
    let idx = t.find("take up ")? + "take up ".len();
    let rest = &t[idx..];
    let num_end = rest
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    let num: f64 = rest[..num_end].trim().parse().ok()?;
    let unit = rest[num_end..].chars().next()?;
    let mult = match unit {
        'B' => 1.0,
        'K' | 'k' => 1024.0,
        'M' => 1024.0 * 1024.0,
        'G' => 1024.0 * 1024.0 * 1024.0,
        'T' => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((num * mult) as u64)
}

/// Live journal disk usage in bytes.
pub fn journal_usage() -> Option<u64> {
    let out = Command::new(journalctl_bin())
        .args(["--disk-usage"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_disk_usage(&String::from_utf8_lossy(&out.stdout))
}

/// Well-known package cache dirs with their package manager.
pub fn cache_dirs() -> Vec<(&'static str, PathBuf)> {
    vec![
        ("apt", PathBuf::from("/var/cache/apt")),
        ("dnf", PathBuf::from("/var/cache/dnf")),
        ("pacman", PathBuf::from("/var/cache/pacman/pkg")),
        ("zypper", PathBuf::from("/var/cache/zypp")),
    ]
}

/// Scan existing package caches → (mgr, path, bytes, files).
pub fn scan_caches() -> Vec<(&'static str, PathBuf, u64, u64)> {
    cache_dirs()
        .into_iter()
        .filter(|(_, p)| p.exists())
        .filter_map(|(mgr, p)| dir_size(&p).ok().map(|(b, f)| (mgr, p, b, f)))
        .collect()
}

/// A cleanup candidate with estimated reclaimable bytes.
#[derive(Debug, Clone)]
pub struct CleanCandidate {
    pub kind: &'static str,
    pub target: String,
    pub bytes: u64,
    /// command that would reclaim it (None = informational)
    pub command: Option<String>,
}

/// Build a cleanup plan from live scans.
pub fn cleanup_plan(journal_max: &str) -> Vec<CleanCandidate> {
    let mut out = Vec::new();
    if let Some(b) = journal_usage() {
        out.push(CleanCandidate {
            kind: "journal",
            target: format!("{b} bytes"),
            bytes: b,
            command: Some(format!("journalctl --vacuum-size={journal_max}")),
        });
    }
    for (mgr, path, bytes, _) in scan_caches() {
        let cmd = match mgr {
            "apt" => "apt-get clean".to_string(),
            "dnf" => "dnf clean all".to_string(),
            "pacman" => "paccache -r".to_string(),
            "zypper" => "zypper clean".to_string(),
            _ => String::new(),
        };
        out.push(CleanCandidate {
            kind: "pkgcache",
            target: path.display().to_string(),
            bytes,
            command: Some(cmd),
        });
    }
    // rotated/compressed logs older than 90 days in /var/log
    if let Ok(files) = fs::read_dir("/var/log") {
        let mut stale = 0u64;
        let mut stale_bytes = 0u64;
        for ent in files.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            // *.gz, *.1, *.old rotated artifacts
            let numeric_ext = name.contains('.')
                && name
                    .rsplit('.')
                    .next()
                    .is_some_and(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_digit()));
            let rotated = name.ends_with(".gz") || numeric_ext || name.ends_with(".old");
            if !rotated {
                continue;
            }
            if let Ok(m) = ent.metadata() {
                let age = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| now_unix().unwrap_or(0) - d.as_secs() as i64)
                    .unwrap_or(0);
                if age > 90 * 86400 {
                    stale += 1;
                    stale_bytes += m.len();
                }
            }
        }
        if stale > 0 {
            out.push(CleanCandidate {
                kind: "oldlogs",
                target: format!("{stale} rotated files"),
                bytes: stale_bytes,
                command: Some("find /var/log -name '*.gz' -mtime +90 -delete".into()),
            });
        }
    }
    out
}

/// Human-readable bytes.
pub fn human(b: u64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b}B")
    } else {
        format!("{v:.1}{}", U[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_size_counts() {
        let tmp = std::env::temp_dir().join("sig-tools-du");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("sub")).unwrap();
        fs::write(tmp.join("a"), vec![0u8; 100]).unwrap();
        fs::write(tmp.join("sub/b"), vec![0u8; 50]).unwrap();
        let (bytes, files) = dir_size(&tmp).unwrap();
        assert_eq!(bytes, 150);
        assert_eq!(files, 2);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dir_size_skips_symlinks() {
        let tmp = std::env::temp_dir().join("sig-tools-du2");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("real"), vec![0u8; 10]).unwrap();
        std::os::unix::fs::symlink(tmp.join("real"), tmp.join("link")).unwrap();
        let (bytes, files) = dir_size(&tmp).unwrap();
        assert_eq!(bytes, 10);
        assert_eq!(files, 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_usage_formats() {
        assert_eq!(
            parse_disk_usage("Archived and active journals take up 659.4M in the file system."),
            Some((659.4 * 1024.0 * 1024.0) as u64)
        );
        assert_eq!(
            parse_disk_usage("take up 1.5G here"),
            Some((1.5 * 1024.0 * 1024.0 * 1024.0) as u64)
        );
        assert_eq!(parse_disk_usage("no numbers"), None);
    }

    #[test]
    fn inventory_sorts_by_size() {
        let tmp = std::env::temp_dir().join("sig-tools-inv");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("small"), vec![0u8; 1]).unwrap();
        fs::write(tmp.join("big"), vec![0u8; 1000]).unwrap();
        let inv = inventory(&tmp);
        assert_eq!(inv[0].path.file_name().unwrap(), "big");
        assert!(inv[0].age_days.is_some());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn human_bytes() {
        assert_eq!(human(500), "500B");
        assert_eq!(human(2048), "2.0KiB");
        assert_eq!(human(5 * 1024 * 1024), "5.0MiB");
    }
}
