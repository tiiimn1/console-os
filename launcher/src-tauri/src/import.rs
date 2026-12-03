//! Copy a game folder from a USB drive into the library, with progress and
//! cancel. The copy goes to `~/games/.<folder>.partial` and is renamed into
//! place only when complete, so the library never shows half a game.
//! Plain folders only: nothing is unpacked or decrypted.

use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{library, usb};

const CHUNK: usize = 1 << 20;
const PROGRESS_EVERY: Duration = Duration::from_millis(150);
/// Left free after the import, for saves, shader caches and logs.
const RESERVE: u64 = 256 << 20;

#[derive(Default)]
pub struct Importer {
    running: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    title: String,
    copied: u64,
    total: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Finished {
    title: String,
    /// The new library folder on success.
    game_id: Option<String>,
    cancelled: bool,
    error: Option<String>,
}

#[derive(Debug)]
pub enum Failure {
    Cancelled,
    Error(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure::Error(error.to_string())
    }
}

/// Bytes free for an unprivileged user on the filesystem of `path`.
pub fn free_space(path: &Path) -> io::Result<u64> {
    let c_path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c_path is a valid C string and stat a valid out pointer.
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// Total size of the regular files below `dir`; symlinks are not followed.
pub fn tree_size(dir: &Path) -> io::Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            total += tree_size(&entry.path())?;
        } else if kind.is_file() {
            total += entry.metadata()?.len();
        }
    }
    Ok(total)
}

pub struct Copy<'a> {
    pub cancel: &'a AtomicBool,
    pub copied: u64,
    pub on_progress: &'a mut dyn FnMut(u64),
    last_report: Instant,
}

impl<'a> Copy<'a> {
    pub fn new(cancel: &'a AtomicBool, on_progress: &'a mut dyn FnMut(u64)) -> Self {
        Self {
            cancel,
            copied: 0,
            on_progress,
            last_report: Instant::now(),
        }
    }

    fn check(&self) -> Result<(), Failure> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Copy directories and regular files; symlinks and special files are
    /// skipped (a game folder has none).
    pub fn tree(&mut self, from: &Path, to: &Path) -> Result<(), Failure> {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            self.check()?;
            let entry = entry?;
            let kind = entry.file_type()?;
            let target = to.join(entry.file_name());
            if kind.is_dir() {
                self.tree(&entry.path(), &target)?;
            } else if kind.is_file() {
                self.file(&entry.path(), &target)?;
            } else {
                eprintln!("import: skipping {}", entry.path().display());
            }
        }
        Ok(())
    }

    fn file(&mut self, from: &Path, to: &Path) -> Result<(), Failure> {
        let mut input = File::open(from)?;
        let mut output = File::create(to)?;
        let mut buffer = vec![0; CHUNK];
        loop {
            self.check()?;
            let read = match input.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            output.write_all(&buffer[..read])?;
            self.copied += read as u64;
            if self.last_report.elapsed() >= PROGRESS_EVERY {
                self.last_report = Instant::now();
                (self.on_progress)(self.copied);
            }
        }
        output.sync_all()?;
        Ok(())
    }
}

fn friendly(error: Failure, source: &Path) -> Failure {
    match error {
        Failure::Error(_) if !source.exists() => {
            Failure::Error("The USB drive was removed during the import.".to_string())
        }
        Failure::Error(message) => Failure::Error(format!("Copying failed: {message}")),
        other => other,
    }
}

/// Check the request and pick the library folder. Only game folders on
/// mounted USB drives may be imported.
pub fn plan(source: &Path, library_dir: &Path, folder: &str) -> Result<PathBuf, String> {
    let source = source.canonicalize().map_err(|_| {
        "The game folder is no longer there. Was the USB drive removed?".to_string()
    })?;
    if !source.starts_with(usb::MOUNT_ROOT) || !library::is_game_folder(&source) {
        return Err("Only game folders on USB drives can be imported.".to_string());
    }
    if !library::valid_folder_name(folder) {
        return Err(format!("\"{folder}\" cannot be used as a folder name."));
    }
    let target = library_dir.join(folder);
    if target.exists() {
        return Err(format!(
            "A game folder named \"{folder}\" is in the library already."
        ));
    }
    Ok(target)
}

pub fn run(
    source: &Path,
    library_dir: &Path,
    folder: &str,
    cancel: &AtomicBool,
    on_total: &mut dyn FnMut(u64),
    on_progress: &mut dyn FnMut(u64),
) -> Result<PathBuf, Failure> {
    let target = library_dir.join(folder);
    let partial = library_dir.join(format!(".{folder}.partial"));
    let total = tree_size(source).map_err(|e| friendly(e.into(), source))?;
    on_total(total);
    let free = free_space(library_dir)?;
    if total + RESERVE > free {
        return Err(Failure::Error(format!(
            "Not enough free space: the game needs {}, {} are free.",
            human(total),
            human(free.saturating_sub(RESERVE))
        )));
    }
    if partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    let mut copy = Copy::new(cancel, on_progress);
    let result = copy.tree(source, &partial).map_err(|e| friendly(e, source));
    if let Err(failure) = result {
        let _ = fs::remove_dir_all(&partial);
        return Err(failure);
    }
    (copy.on_progress)(copy.copied);
    fs::rename(&partial, &target)?;
    Ok(target)
}

pub fn human(bytes: u64) -> String {
    const GIB: f64 = (1u64 << 30) as f64;
    const MIB: f64 = (1u64 << 20) as f64;
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{:.1} GB", bytes / GIB)
    } else {
        format!("{:.0} MB", (bytes / MIB).max(1.0))
    }
}

#[tauri::command]
pub fn import_game(
    app: AppHandle,
    path: String,
    folder: String,
    title: String,
) -> Result<(), String> {
    let library_dir = library::games_dir();
    fs::create_dir_all(&library_dir).map_err(|e| e.to_string())?;
    let source = PathBuf::from(&path);
    plan(&source, &library_dir, &folder)?;

    let importer = app.state::<Importer>();
    let mut running = importer.running.lock().unwrap_or_else(|e| e.into_inner());
    if running.is_some() {
        return Err("Another game is being imported.".to_string());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    *running = Some(cancel.clone());
    drop(running);

    thread::spawn(move || {
        let total = std::cell::Cell::new(0);
        let emit = |copied: u64, total: u64| {
            let _ = app.emit(
                "import-progress",
                Progress {
                    title: title.clone(),
                    copied,
                    total,
                },
            );
        };
        let result = run(
            &source,
            &library_dir,
            &folder,
            &cancel,
            &mut |bytes| {
                total.set(bytes);
                emit(0, bytes);
            },
            &mut |copied| emit(copied, total.get()),
        );
        *app.state::<Importer>()
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        let finished = match result {
            Ok(_) => Finished {
                title,
                game_id: Some(folder),
                cancelled: false,
                error: None,
            },
            Err(Failure::Cancelled) => Finished {
                title,
                game_id: None,
                cancelled: true,
                error: None,
            },
            Err(Failure::Error(error)) => {
                eprintln!("import of {path} failed: {error}");
                Finished {
                    title,
                    game_id: None,
                    cancelled: false,
                    error: Some(error),
                }
            }
        };
        let _ = app.emit("import-finished", finished);
        // What is installed changed.
        usb::refresh(&app);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_import(importer: tauri::State<'_, Importer>) {
    if let Some(cancel) = importer
        .running
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::{make_game, Scratch};

    #[test]
    fn copies_a_game_and_renames_it_into_place() {
        let drive = Scratch::new("import-src");
        let library = Scratch::new("import-dst");
        make_game(&drive.0, "Game", Some("A Game"), true);
        fs::write(drive.0.join("Game/data.bin"), vec![7u8; 3 * CHUNK + 5]).unwrap();

        let cancel = AtomicBool::new(false);
        let mut total = 0;
        let mut last = 0;
        let target = run(
            &drive.0.join("Game"),
            &library.0,
            "Game",
            &cancel,
            &mut |t| total = t,
            &mut |c| last = c,
        )
        .unwrap();
        assert_eq!(target, library.0.join("Game"));
        assert_eq!(total, tree_size(&drive.0.join("Game")).unwrap());
        assert_eq!(last, total);
        assert_eq!(
            fs::read(target.join("data.bin")).unwrap().len(),
            3 * CHUNK + 5
        );
        assert!(library::is_game_folder(&target));
        assert!(!library.0.join(".Game.partial").exists());
    }

    #[test]
    fn cancelling_leaves_nothing_behind() {
        let drive = Scratch::new("cancel-src");
        let library = Scratch::new("cancel-dst");
        make_game(&drive.0, "Game", None, false);
        let cancel = AtomicBool::new(true);
        let result = run(
            &drive.0.join("Game"),
            &library.0,
            "Game",
            &cancel,
            &mut |_| {},
            &mut |_| {},
        );
        assert!(matches!(result, Err(Failure::Cancelled)));
        assert_eq!(fs::read_dir(&library.0).unwrap().count(), 0);
    }

    #[test]
    fn refuses_anything_but_usb_game_folders() {
        let library = Scratch::new("plan-dst");
        make_game(&library.0, "Existing", None, false);
        // Not on a USB drive.
        assert!(plan(&library.0.join("Existing"), &library.0, "Other").is_err());
        assert!(plan(Path::new("/nonexistent"), &library.0, "x").is_err());
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!(human(0), "1 MB");
        assert_eq!(human(300 << 20), "300 MB");
        assert_eq!(human(45 << 30), "45.0 GB");
    }
}
