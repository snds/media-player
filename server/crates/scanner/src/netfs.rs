//! Tells whether a folder is on a network filesystem, where change events can't be trusted
//! (SRV-042). An SMB or NFS server doesn't tell a client about changes other machines make, so a
//! watcher on such a share hears only some of them. Those folders aren't watched; the periodic
//! reconcile finds their changes instead.
//!
//! How each system is asked: Linux reads the mount table in `/proc/self/mountinfo`, which also
//! works inside a container; macOS asks `statfs` for the filesystem's name; Windows can only tell
//! a `\\server\share` path, so a share mapped to a drive letter looks local there.

use std::path::Path;

/// Whether `path` is on a network filesystem. `false` when that can't be told.
pub fn is_network_folder(path: &Path) -> bool {
    imp::is_network(path)
}

/// Filesystem names, as Linux's mount table and macOS's `statfs` give them, that reach another
/// machine. FUSE filesystems count only when they're known network ones, because local ones
/// (mergerfs, NTFS drivers) report their own changes. Windows doesn't name filesystems this way.
#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
const NETWORK_TYPES: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "afpfs",
    "webdav",
    "davfs",
    "ncpfs",
    "9p",
    "ceph",
    "glusterfs",
    "afs",
    "coda",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.s3fs",
    "fuse.davfs2",
];

#[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
fn is_network_type(name: &str) -> bool {
    NETWORK_TYPES.contains(&name.to_ascii_lowercase().as_str())
}

/// The filesystem type of the mount that holds `path`, from the text of `/proc/self/mountinfo`.
/// `path` must be absolute and resolved. Each line reads
/// `id parent major:minor root mount-point options [optional...] - type source super-options`,
/// with spaces and some other characters in the mount point written as `\ooo`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn mount_type_from_mountinfo<'a>(mountinfo: &'a str, path: &Path) -> Option<&'a str> {
    let mut best: Option<(usize, &str)> = None;
    for line in mountinfo.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let Some(mount_point) = left.split(' ').nth(4) else {
            continue;
        };
        let Some(fs_type) = right.split(' ').next() else {
            continue;
        };
        let mount_point = unescape_mount_point(mount_point);
        if path.starts_with(&mount_point) {
            let depth = Path::new(&mount_point).components().count();
            // A later mount on the same point hides an earlier one, so ties go to the later.
            if best.is_none_or(|(d, _)| depth >= d) {
                best = Some((depth, fs_type));
            }
        }
    }
    best.map(|(_, fs_type)| fs_type)
}

/// Undoes the kernel's `\ooo` octal escapes in a mount point.
fn unescape_mount_point(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'\\')
            .then(|| bytes.get(i + 1..i + 4))
            .flatten()
            .filter(|digits| digits.iter().all(|b| (b'0'..=b'7').contains(b)))
            .and_then(|digits| {
                let value = digits.iter().fold(0u32, |n, b| n * 8 + u32::from(b - b'0'));
                u8::try_from(value).ok()
            });
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "linux")]
mod imp {
    use std::path::Path;

    pub fn is_network(path: &Path) -> bool {
        let Ok(resolved) = std::fs::canonicalize(path) else {
            return false;
        };
        let Ok(mountinfo) = std::fs::read_to_string("/proc/self/mountinfo") else {
            return false;
        };
        super::mount_type_from_mountinfo(&mountinfo, &resolved).is_some_and(super::is_network_type)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;

    pub fn is_network(path: &Path) -> bool {
        let Ok(info) = rustix::fs::statfs(path) else {
            return false;
        };
        let name: Vec<u8> = info
            .f_fstypename
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8)
            .collect();
        std::str::from_utf8(&name).is_ok_and(super::is_network_type)
    }
}

#[cfg(windows)]
mod imp {
    use std::path::{Component, Path, Prefix};

    pub fn is_network(path: &Path) -> bool {
        matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..))
        )
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    use std::path::Path;

    pub fn is_network(_path: &Path) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_network_folder, is_network_type, mount_type_from_mountinfo};

    const MOUNTINFO: &str = "\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
40 22 0:35 / /mnt/media rw,relatime shared:20 - cifs //nas/media rw,vers=3.0
41 22 0:36 / /mnt/nfs\\040films rw,relatime - nfs4 nas:/films rw
42 40 8:2 / /mnt/media/local rw,relatime - ext4 /dev/sdb1 rw
43 22 0:37 / /mnt/pool rw - fuse.mergerfs pool rw
";

    #[test]
    fn the_deepest_mount_holding_a_path_gives_its_type() {
        let at = |p: &str| mount_type_from_mountinfo(MOUNTINFO, Path::new(p));
        assert_eq!(at("/home/sam/Films"), Some("ext4"));
        assert_eq!(at("/mnt/media/Films/a.mkv"), Some("cifs"));
        assert_eq!(at("/mnt/media/local/Films"), Some("ext4"));
        assert_eq!(at("/mnt/nfs films/x"), Some("nfs4"));
        // A path that only shares the start of a mount point's name isn't on it.
        assert_eq!(at("/mnt/mediaX"), Some("ext4"));
        assert_eq!(at("/mnt/pool/Shows"), Some("fuse.mergerfs"));
    }

    #[test]
    fn shares_count_as_network_and_local_filesystems_do_not() {
        for name in [
            "cifs",
            "smb3",
            "nfs",
            "nfs4",
            "smbfs",
            "afpfs",
            "webdav",
            "fuse.sshfs",
        ] {
            assert!(is_network_type(name), "{name}");
        }
        for name in [
            "ext4",
            "xfs",
            "btrfs",
            "zfs",
            "apfs",
            "hfs",
            "ntfs",
            "fuse.mergerfs",
            "tmpfs",
        ] {
            assert!(!is_network_type(name), "{name}");
        }
    }

    #[test]
    fn a_temporary_folder_is_local() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_network_folder(dir.path()));
    }
}
