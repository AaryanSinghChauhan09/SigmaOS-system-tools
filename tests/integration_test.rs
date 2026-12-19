// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use system_tools::{dir_size, parse_disk_usage};

#[test]
fn parse_disk_usage_and_dir_size_measure_real_files() {
    // Arrange
    let dir = std::env::temp_dir().join(format!(
        "sigmaos-system-tools-it-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.bin"), vec![0u8; 256]).unwrap();

    // Act
    let (bytes, count) = dir_size(&dir).expect("dir_size");
    let parsed = parse_disk_usage("Archived and active journals take up 1.5G in the file system.");

    // Assert
    assert_eq!(bytes, 256);
    assert_eq!(count, 1);
    assert!(parsed.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}
