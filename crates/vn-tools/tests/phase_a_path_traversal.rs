//! Phase A P0 regression tests for path traversal and symlink containment in `vn-tools::vfs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use vn_tools::{resolve_safe_relative_path, DiskFs, OverlayFs, VirtualFs};

static NEXT_TMP: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let id = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "vn_tools_phase_a_{tag}_{}_{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn vfs_rejects_traversal_absolute_drive_nul_and_symlink_escape() {
    let base = temp_dir("vfs");
    let project = base.join("project");
    fs::create_dir_all(&project).expect("create project");
    fs::write(project.join("story.json"), b"{}").expect("write story");
    fs::write(base.join("secret.txt"), b"TOP_SECRET").expect("write outside secret");

    let disk = DiskFs;
    let overrides = BTreeMap::new();
    let overlay = OverlayFs::new(&overrides);

    // Valid relative path succeeds.
    assert!(resolve_safe_relative_path(&project, "story.json").is_ok());
    assert!(disk.exists(&project, "story.json"));
    assert_eq!(disk.read_bytes(&project, "story.json").unwrap(), b"{}");

    // Hostile traversal / absolute / drive / NUL paths are all rejected.
    let hostile = [
        "",
        ".",
        "..",
        "../secret.txt",
        "sub/../../secret.txt",
        r"..\secret.txt",
        "/etc/passwd",
        r"\server\share\file",
        r"C:\Windows\win.ini",
        "story.json\0.txt",
    ];

    for bad in hostile {
        assert!(
            resolve_safe_relative_path(&project, bad).is_err(),
            "must reject `{bad:?}`"
        );
        assert!(
            !disk.exists(&project, bad),
            "DiskFs::exists must reject `{bad:?}`"
        );
        assert!(
            disk.read_bytes(&project, bad).is_err(),
            "DiskFs::read_bytes must reject `{bad:?}`"
        );
        assert!(
            !overlay.exists(&project, bad),
            "OverlayFs::exists must reject `{bad:?}`"
        );
        assert!(
            overlay.read_bytes(&project, bad).is_err(),
            "OverlayFs::read_bytes must reject `{bad:?}`"
        );
    }

    // Unix symlink pointing outside project root must also be rejected.
    #[cfg(unix)]
    {
        let link = project.join("escape.json");
        std::os::unix::fs::symlink(base.join("secret.txt"), &link).expect("create symlink");
        assert!(resolve_safe_relative_path(&project, "escape.json").is_err());
        assert!(!disk.exists(&project, "escape.json"));
        assert!(disk.read_bytes(&project, "escape.json").is_err());
    }

    let _ = fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn vfs_rejects_dangling_file_and_dir_symlinks() {
    let base = temp_dir("vfs_dangling");
    let project = base.join("project");
    fs::create_dir_all(&project).expect("create project");

    // 1. Dangling file symlink pointing outside project root.
    let outside_new_file = base.join("created_outside.txt");
    let dangling_file_link = project.join("dangling_file.txt");
    std::os::unix::fs::symlink(&outside_new_file, &dangling_file_link)
        .expect("create dangling file symlink");
    assert!(
        resolve_safe_relative_path(&project, "dangling_file.txt").is_err(),
        "dangling file symlink must be rejected"
    );
    assert!(!outside_new_file.exists());

    // 2. Dangling directory symlink pointing outside project root.
    let outside_new_dir = base.join("nonexistent_outside_dir");
    let dangling_dir_link = project.join("dangling_dir");
    std::os::unix::fs::symlink(&outside_new_dir, &dangling_dir_link)
        .expect("create dangling dir symlink");
    assert!(
        resolve_safe_relative_path(&project, "dangling_dir/nested/file.txt").is_err(),
        "dangling directory symlink prefix must be rejected"
    );

    // 3. Symlink to existing outside directory with not-yet-created child file.
    let outside_existing_dir = base.join("existing_outside_dir");
    fs::create_dir_all(&outside_existing_dir).expect("create outside dir");
    let outside_dir_link = project.join("outside_dir");
    std::os::unix::fs::symlink(&outside_existing_dir, &outside_dir_link)
        .expect("create outside dir symlink");
    assert!(
        resolve_safe_relative_path(&project, "outside_dir/new_file.txt").is_err(),
        "new file under escaping directory symlink must be rejected"
    );

    let _ = fs::remove_dir_all(&base);
}
