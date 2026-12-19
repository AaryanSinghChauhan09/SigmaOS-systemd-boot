// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

use systemd_boot::entries_dir;

#[test]
fn entries_dir_points_under_loader_dir() {
    // Arrange & Act
    let dir = entries_dir();

    // Assert
    assert!(dir.ends_with("entries"));
}
