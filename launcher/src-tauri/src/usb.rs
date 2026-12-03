//! Game folders on USB drives. The system mounts USB filesystems read-only
//! under /media/usb/ (usb-automount in the image); a thread here notices
//! drives coming and going and tells the UI which game folders they hold.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::library;

pub const MOUNT_ROOT: &str = "/media/usb";
const POLL: Duration = Duration::from_secs(2);
/// How deep below the drive's root game folders are searched for.
const MAX_DEPTH: usize = 3;
/// Bounds the search on drives full of other files.
const MAX_DIRS: usize = 4000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbGame {
    /// Absolute path of the game folder; what the import command takes.
    pub path: String,
    /// Folder name it gets in the library.
    pub folder: String,
    pub title: String,
    pub title_id: Option<String>,
    /// A game with this folder name or title ID is in the library already.
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub name: String,
    pub label: String,
    pub mount_point: String,
    pub games: Vec<UsbGame>,
}

#[derive(Default)]
pub struct Drives(pub Mutex<Vec<Drive>>);

/// Undo the octal escapes of /proc/self/mountinfo (`\040` for a space).
fn unescape_octal(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let value = bytes
            .get(i + 1..i + 4)
            .filter(|_| bytes[i] == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match value {
            Some(value) => {
                out.push(value);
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

/// Mount points below `root`, from the text of /proc/self/mountinfo.
pub fn mount_points(mountinfo: &str, root: &str) -> Vec<String> {
    let prefix = format!("{root}/");
    let mut points: Vec<String> = mountinfo
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(unescape_octal)
        .filter(|point| point.starts_with(&prefix))
        .collect();
    points.sort();
    points.dedup();
    points
}

/// Undo udev's `\x20` escapes in /dev/disk/by-label names.
fn unescape_hex(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 2..i + 4)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (
            bytes[i],
            bytes.get(i + 1),
            hex.and_then(|h| u8::from_str_radix(h, 16).ok()),
        ) {
            (b'\\', Some(b'x'), Some(value)) => {
                out.push(value);
                i += 4;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn label_of(device: &str) -> Option<String> {
    fs::read_dir("/dev/disk/by-label")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let target = fs::read_link(entry.path()).ok()?;
            if target.file_name()?.to_str()? != device {
                return None;
            }
            Some(unescape_hex(entry.file_name().to_str()?))
        })
}

/// Game folders at most `MAX_DEPTH` levels below `root`. Symlinks are not
/// followed, hidden folders are skipped, and a game folder is not searched.
pub fn find_games(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0)];
    let mut visited = 0;
    while let Some((dir, depth)) = queue.pop() {
        visited += 1;
        if visited > MAX_DIRS {
            break;
        }
        if library::is_game_folder(&dir) {
            found.push(dir);
            continue;
        }
        if depth == MAX_DEPTH {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if !hidden && entry.file_type().is_ok_and(|t| t.is_dir()) {
                queue.push((entry.path(), depth + 1));
            }
        }
    }
    found.sort();
    found
}

/// The library folder name for a game folder on a drive.
fn folder_name(path: &Path, title_id: Option<&str>, label: &str) -> String {
    let base = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    // A game at the root of the drive has no folder name of its own.
    let base = base.filter(|_| path.parent().is_some_and(|p| p != Path::new(MOUNT_ROOT)));
    let name = base
        .or(title_id.map(str::to_string))
        .unwrap_or_else(|| label.to_string());
    let name = name.trim_start_matches('.').trim().to_string();
    if library::valid_folder_name(&name) {
        name
    } else {
        "Imported game".to_string()
    }
}

pub fn describe_drive(mount_point: &str, library_dir: &Path) -> Drive {
    let name = Path::new(mount_point)
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let label = label_of(&name).unwrap_or_else(|| format!("USB drive ({name})"));
    let installed_ids: Vec<String> = library::scan(library_dir)
        .into_iter()
        .filter_map(|game| game.title_id)
        .collect();
    let games = find_games(Path::new(mount_point))
        .into_iter()
        .map(|path| {
            let (title, title_id) = library::describe(
                &path,
                &path.file_name().unwrap_or_default().to_string_lossy(),
            );
            let folder = folder_name(&path, title_id.as_deref(), &label);
            let installed = library_dir.join(&folder).exists()
                || title_id
                    .as_ref()
                    .is_some_and(|id| installed_ids.contains(id));
            UsbGame {
                path: path.to_string_lossy().into_owned(),
                folder,
                title,
                title_id,
                installed,
            }
        })
        .collect();
    Drive {
        name,
        label,
        mount_point: mount_point.to_string(),
        games,
    }
}

fn current_mounts() -> Vec<String> {
    mount_points(
        &fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(),
        MOUNT_ROOT,
    )
}

/// Rescan the drives now, e.g. after an import changed what is installed.
pub fn refresh(app: &AppHandle) {
    let library_dir = library::games_dir();
    let drives: Vec<Drive> = current_mounts()
        .iter()
        .map(|point| describe_drive(point, &library_dir))
        .collect();
    let state = app.state::<Drives>();
    let mut current = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if *current != drives {
        *current = drives.clone();
        drop(current);
        let _ = app.emit("usb-drives", drives);
    }
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        let mut known = Vec::new();
        loop {
            let mounts = current_mounts();
            if mounts != known {
                // A fresh mount may still be settling; one poll later is fine.
                refresh(&app);
                known = mounts;
            }
            thread::sleep(POLL);
        }
    });
}

#[tauri::command]
pub fn usb_drives(drives: tauri::State<'_, Drives>) -> Vec<Drive> {
    drives.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{make_game, Scratch};

    #[test]
    fn reads_usb_mount_points() {
        let mountinfo = "\
22 1 0:21 / / rw,relatime - overlay overlay rw
98 22 8:17 / /media/usb/sdb1 ro,nosuid,nodev,noexec - vfat /dev/sdb1 ro
99 22 8:33 / /media/usb/my\\040stick ro - exfat /dev/sdc1 ro
100 22 8:49 / /media/usbother ro - vfat /dev/sdd1 ro
";
        assert_eq!(
            mount_points(mountinfo, MOUNT_ROOT),
            ["/media/usb/my stick", "/media/usb/sdb1"]
        );
        assert!(mount_points("", MOUNT_ROOT).is_empty());
        assert_eq!(unescape_octal("a\\040b\\777\\0"), "a b\\777\\0");
    }

    #[test]
    fn unescapes_labels() {
        assert_eq!(unescape_hex("MY\\x20GAMES"), "MY GAMES");
        assert_eq!(unescape_hex("plain\\x2"), "plain\\x2");
    }

    #[test]
    fn finds_game_folders_on_a_drive() {
        let drive = Scratch::new("usb-drive");
        let root = &drive.0;
        make_game(root, "Games/First", Some("First Game"), false);
        make_game(root, "Second", None, false);
        make_game(root, "a/b/c/too-deep", None, false);
        make_game(root, ".hidden/game", None, false);
        make_game(root, "Games/First/nested", None, false);

        let found = find_games(root);
        let names: Vec<_> = found
            .iter()
            .map(|p| p.strip_prefix(root).unwrap().to_owned())
            .collect();
        assert_eq!(
            names,
            [PathBuf::from("Games/First"), PathBuf::from("Second")]
        );

        let library = Scratch::new("usb-library");
        make_game(&library.0, "Second", None, false);
        let drive = describe_drive(&root.to_string_lossy(), &library.0);
        assert_eq!(drive.games.len(), 2);
        let first = &drive.games[0];
        assert_eq!(
            (first.folder.as_str(), first.title.as_str()),
            ("First", "First Game")
        );
        assert!(!first.installed);
        // Same folder name as a library game.
        assert!(drive.games[1].installed);
    }

    #[test]
    fn names_games_at_the_drive_root() {
        assert_eq!(
            folder_name(Path::new("/media/usb/sdb1"), Some("CUSA1"), "STICK"),
            "CUSA1"
        );
        assert_eq!(
            folder_name(Path::new("/media/usb/sdb1"), None, "STICK"),
            "STICK"
        );
        assert_eq!(
            folder_name(Path::new("/media/usb/sdb1/Game"), None, "x"),
            "Game"
        );
        assert_eq!(
            folder_name(Path::new("/media/usb/sdb1/.."), None, "..."),
            "Imported game"
        );
    }
}
