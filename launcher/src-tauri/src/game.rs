//! Running a game: shadPS4 runs as a child process in its own process group.
//! cage shows its window on top of the launcher and returns to the launcher
//! when it closes; the launcher window itself is never hidden (unmapping and
//! remapping it crashed cage 0.2 under VMware). Meanwhile the UI shows a
//! "now playing" screen and ignores input, and afterwards it learns how the
//! game ended, with the last lines of its log if it crashed. Holding the home button (controller) or the Home key (keyboard)
//! for two seconds ends the game.
//!
//! shadPS4 0.21.0 CLI (src/main.cpp at the pinned tag):
//!   shadps4 [--fullscreen true|false] <game folder or eboot.bin>
//! A folder is resolved to `<folder>/eboot.bin` by Emulator::Run. When it
//! cannot load a game it logs a `<Critical>` line and exits with code 0, so
//! the end of the log counts as much as the exit status.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{library, settings, vulkan};

const EMULATOR: &str = "shadps4";
/// Hold the home button this long to end a game.
pub const FORCE_QUIT_HOLD: Duration = Duration::from_secs(2);
/// After SIGTERM, wait this long before SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(3);
const LOG_RUNS_KEPT: usize = 5;
const LOG_TAIL_LINES: usize = 12;
/// A critical line among this many last log lines means the start failed.
const CRITICAL_WINDOW: usize = 8;

/// QEMU smoke test only: the title ID that runs the stand-in emulator. The
/// file is written at boot by console-os-qemu-test.service, which runs only
/// when QEMU passes `-fw_cfg name=opt/console-os/test-stub-title,...`.
const TEST_STUB_SWITCH: &str = "/run/console-os/test-stub-title";
const TEST_STUB: &str = "/usr/lib/console-os/test-emulator";

const KEY_HOME: u16 = 102;
const EV_KEY: u16 = 1;

struct Running {
    pid: i32,
    run: u64,
    game_id: String,
    title: String,
    started: Instant,
    log: PathBuf,
}

#[derive(Default)]
pub struct Games {
    running: Mutex<Option<Running>>,
    /// Set when the player asked to end the current run.
    quit_requested: AtomicBool,
    /// Counts runs, so a late SIGKILL never hits a newer game.
    runs: AtomicU64,
    /// The controller's home button is down (from the input thread).
    pub pad_home_down: AtomicBool,
}

impl Games {
    pub fn is_running(&self) -> bool {
        self.running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exited {
    game_id: String,
    title: String,
    /// The player ended the game with the home button.
    forced: bool,
    /// Ended on its own with a failure: non-zero exit code or a signal.
    crashed: bool,
    /// "exit code 1", "signal 11 (SIGSEGV)".
    reason: String,
    seconds: u64,
    log_path: String,
    log_tail: Vec<String>,
}

fn data_dir() -> PathBuf {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/home/player".into()))
            .join(".local/share"),
    }
}

/// `YYYYMMDD-HHMMSS` in UTC; sorts by time.
pub fn timestamp(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64;
    let rest = unix_seconds % 86_400;
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Folder name for a game's logs: the title ID, else the library folder.
fn log_key(title_id: Option<&str>, game_id: &str) -> String {
    let key: String = title_id
        .unwrap_or(game_id)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    key.trim_start_matches('.').to_string()
}

/// Delete all but the newest `keep` `.log` files in `dir`.
pub fn prune_logs(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "log"))
        .collect();
    logs.sort();
    let excess = logs.len().saturating_sub(keep);
    for old in &logs[..excess] {
        let _ = fs::remove_file(old);
    }
}

/// Remove terminal colour codes (`ESC [ ... letter`).
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if !c.is_control() || c == '\t' {
            out.push(c);
        }
    }
    out
}

/// The last `count` non-empty lines of a log file.
pub fn log_tail(path: &Path, count: usize) -> Vec<String> {
    const WINDOW: u64 = 64 * 1024;
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let len = file.metadata().map_or(0, |m| m.len());
    let _ = file.seek(SeekFrom::Start(len.saturating_sub(WINDOW)));
    let mut bytes = Vec::new();
    let _ = file.read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text
        .lines()
        .map(strip_ansi)
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

pub fn describe_status(status: ExitStatus) -> (bool, String) {
    if let Some(code) = status.code() {
        return (code != 0, format!("exit code {code}"));
    }
    let signal = status.signal().unwrap_or(0);
    let name = match signal {
        libc::SIGSEGV => " (SIGSEGV)",
        libc::SIGABRT => " (SIGABRT)",
        libc::SIGILL => " (SIGILL)",
        libc::SIGBUS => " (SIGBUS)",
        libc::SIGFPE => " (SIGFPE)",
        libc::SIGKILL => " (SIGKILL)",
        libc::SIGTERM => " (SIGTERM)",
        // shadPS4's assertions end in a breakpoint instruction.
        libc::SIGTRAP => " (SIGTRAP: an internal check of the emulator failed)",
        _ => "",
    };
    (true, format!("signal {signal}{name}"))
}

/// The MESA_VK_DEVICE_SELECT value for the GPU chosen in Settings: the
/// `vendor:device` IDs with `!`, which hides every other GPU from the game
/// (Mesa's src/vulkan/device-select-layer). None for "Automatic", or when the
/// chosen GPU is no longer in this PC.
fn game_device_select() -> Option<String> {
    let id = settings::load().game_gpu?;
    if !settings::valid_gpu_id(&id) {
        return None;
    }
    if let Some(devices) = vulkan::probed_devices() {
        if !devices.iter().any(|device| device.id == id) {
            eprintln!("game: the chosen GPU {id} is not present, using automatic selection");
            return None;
        }
    }
    Some(format!("{id}!"))
}

fn emulator_for(title_id: Option<&str>) -> PathBuf {
    if let (Some(id), Ok(stub_id)) = (title_id, fs::read_to_string(TEST_STUB_SWITCH)) {
        if !id.is_empty() && stub_id.trim() == id && Path::new(TEST_STUB).is_file() {
            return PathBuf::from(TEST_STUB);
        }
    }
    std::env::var_os("CONSOLE_EMULATOR").map_or_else(|| PathBuf::from(EMULATOR), PathBuf::from)
}

#[tauri::command]
pub fn launch_game(app: AppHandle, id: String) -> Result<(), String> {
    let dir = library::games_dir();
    let game = library::game(&dir, &id)
        .ok_or_else(|| "This game folder is no longer there.".to_string())?;
    let folder = dir.join(&id);
    let games = app.state::<Games>();
    let mut running = games.running.lock().unwrap_or_else(|e| e.into_inner());
    if running.is_some() {
        return Err("A game is running already.".to_string());
    }

    let data = data_dir();
    let log_dir = data
        .join("console-os/logs")
        .join(log_key(game.title_id.as_deref(), &id));
    fs::create_dir_all(&log_dir)
        .map_err(|e| format!("Cannot create {}: {e}", log_dir.display()))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let log_path = log_dir.join(format!("{}.log", timestamp(now)));
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("Cannot create the log file: {e}"))?;

    let emulator = emulator_for(game.title_id.as_deref());
    let args = ["--fullscreen".as_ref(), "true".as_ref(), folder.as_os_str()];
    let _ = writeln!(
        log,
        "console-launcher: {} {} {}\nconsole-launcher: shadPS4's own log: {}\n",
        emulator.display(),
        "--fullscreen true",
        folder.display(),
        data.join("shadPS4/log").display()
    );
    let device_select = game_device_select();
    if let Some(select) = &device_select {
        let _ = writeln!(log, "console-launcher: MESA_VK_DEVICE_SELECT={select}\n");
    }
    let stderr = log.try_clone().map_err(|e| e.to_string())?;
    // The emulator's working directory decides about its "portable" mode
    // (a `user` folder there); use one that never has it.
    let work_dir = data.join("console-os");
    let mut command = Command::new(&emulator);
    if let Some(select) = &device_select {
        // Mesa's device-select layer: only this GPU is visible to the game.
        command.env("MESA_VK_DEVICE_SELECT", select);
    }
    let child = command
        .args(args)
        .current_dir(&work_dir)
        // SDL3 picks X11 (Xwayland) on compositors without the Wayland fifo
        // and commit-timing protocols, such as cage 0.2. Under VMware that
        // broke on DMA-BUF import and took the session down with it.
        .env("SDL_VIDEODRIVER", "wayland")
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(stderr)
        .process_group(0)
        .spawn()
        .map_err(|e| format!("Cannot start {}: {e}", emulator.display()))?;

    let run = games.runs.fetch_add(1, Ordering::Relaxed) + 1;
    let pid = child.id() as i32;
    games.quit_requested.store(false, Ordering::Relaxed);
    *running = Some(Running {
        pid,
        run,
        game_id: id.clone(),
        title: game.title.clone(),
        started: Instant::now(),
        log: log_path,
    });
    drop(running);
    eprintln!("game: started {id} ({}) as pid {pid}", emulator.display());

    let _ = app.emit("game-started", &id);

    let watcher = app.clone();
    thread::spawn(move || wait_for_exit(watcher, child));
    let holder = app.clone();
    thread::spawn(move || watch_home_hold(holder, run));
    Ok(())
}

fn group_alive(pgid: i32) -> bool {
    // SAFETY: signal 0 only checks whether the process group exists.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

/// shadPS4 exits with code 0 even when it cannot load a game; it logs a
/// `<Critical>` line just before. Only the end of the log counts: games log
/// critical lines while they run fine, too.
pub fn ended_with_critical(tail: &[String]) -> bool {
    tail.iter()
        .rev()
        .take(CRITICAL_WINDOW)
        .any(|line| line.contains("<Critical>"))
}

fn wait_for_exit(app: AppHandle, mut child: std::process::Child) {
    let pgid = child.id() as i32;
    let status = child.wait();
    // Some games make shadPS4 restart itself: it starts a new instance and
    // the first one exits. The game runs as long as its process group does.
    if group_alive(pgid) {
        eprintln!("game: pid {pgid} exited, waiting for the rest of its process group");
        while group_alive(pgid) {
            thread::sleep(Duration::from_millis(500));
        }
    }
    let games = app.state::<Games>();
    let Some(run) = games
        .running
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    else {
        return;
    };
    let forced = games.quit_requested.swap(false, Ordering::Relaxed);
    let (mut failed, mut reason) = match status {
        Ok(status) => describe_status(status),
        Err(error) => (true, error.to_string()),
    };
    let tail = log_tail(&run.log, LOG_TAIL_LINES);
    if !failed && ended_with_critical(&tail) {
        failed = true;
        reason = "the emulator reported a critical error".to_string();
    }
    let crashed = failed && !forced;
    eprintln!(
        "game: {} ended: {reason}{}",
        run.game_id,
        if forced { ", closed by the player" } else { "" }
    );
    let exited = Exited {
        game_id: run.game_id,
        title: run.title,
        forced,
        crashed,
        reason,
        seconds: run.started.elapsed().as_secs(),
        log_path: run.log.to_string_lossy().into_owned(),
        log_tail: if crashed { tail } else { Vec::new() },
    };
    if let Some(dir) = run.log.parent() {
        prune_logs(dir, LOG_RUNS_KEPT);
    }
    let _ = app.emit("game-exited", exited);
}

/// SIGTERM to the game's process group, SIGKILL if it is still there later.
fn force_quit(app: &AppHandle, run: u64) {
    let games = app.state::<Games>();
    let pid = match games
        .running
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        Some(running) if running.run == run => running.pid,
        _ => return,
    };
    eprintln!("game: home held, ending pid {pid}");
    games.quit_requested.store(true, Ordering::Relaxed);
    unsafe { libc::kill(-pid, libc::SIGTERM) };
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(KILL_GRACE);
        let games = app.state::<Games>();
        let still_running = games
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|running| running.run == run);
        if still_running {
            eprintln!("game: pid {pid} ignored SIGTERM, killing it");
            unsafe { libc::kill(-pid, libc::SIGKILL) };
        }
    });
}

/// Keyboards, read directly while a game has the screen: the launcher's web
/// view gets no key presses then. `player` is in the `input` group.
struct Keyboards(Vec<File>);

impl Keyboards {
    fn open() -> Self {
        let files = fs::read_dir("/dev/input")
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("event"))
            .filter_map(|entry| {
                OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(entry.path())
                    .ok()
            })
            .collect();
        Self(files)
    }

    /// Latest state of the Home key from the pending events, if any changed.
    fn home_key(&mut self) -> Option<bool> {
        // struct input_event on 64-bit: timeval (16), type u16, code u16, value i32.
        const SIZE: usize = 24;
        let mut state = None;
        let mut buffer = [0u8; SIZE * 64];
        for file in &mut self.0 {
            loop {
                let read = unsafe {
                    libc::read(file.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len())
                };
                if read <= 0 {
                    break;
                }
                for event in buffer[..read as usize].chunks_exact(SIZE) {
                    let kind = u16::from_ne_bytes([event[16], event[17]]);
                    let code = u16::from_ne_bytes([event[18], event[19]]);
                    let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
                    if kind == EV_KEY && code == KEY_HOME {
                        // 1 pressed, 2 auto-repeat, 0 released.
                        state = Some(value != 0);
                    }
                }
            }
        }
        state
    }
}

fn watch_home_hold(app: AppHandle, run: u64) {
    let mut keyboards = Keyboards::open();
    let mut key_down = false;
    let mut held_since: Option<Instant> = None;
    loop {
        thread::sleep(Duration::from_millis(50));
        let games = app.state::<Games>();
        let current = games
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|r| r.run);
        if current != Some(run) {
            return;
        }
        if let Some(down) = keyboards.home_key() {
            key_down = down;
        }
        let down = key_down || games.pad_home_down.load(Ordering::Relaxed);
        match (down, held_since) {
            (true, None) => held_since = Some(Instant::now()),
            (true, Some(since)) if since.elapsed() >= FORCE_QUIT_HOLD => {
                force_quit(&app, run);
                held_since = None;
                key_down = false;
                // Do not fire again for the same hold.
                while games.pad_home_down.load(Ordering::Relaxed)
                    && games
                        .running
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                        .map(|r| r.run)
                        == Some(run)
                {
                    thread::sleep(Duration::from_millis(50));
                }
            }
            (false, _) => held_since = None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::Scratch;

    #[test]
    fn timestamps_are_utc_and_sortable() {
        assert_eq!(timestamp(0), "19700101-000000");
        assert_eq!(timestamp(951_782_400), "20000229-000000");
        assert_eq!(timestamp(1_796_310_000), "20261203-150000");
    }

    #[test]
    fn log_folder_names_are_safe() {
        assert_eq!(log_key(Some("CUSA00001"), "x"), "CUSA00001");
        assert_eq!(log_key(None, "My Game/../x"), "My_Game_.._x");
        assert_eq!(log_key(None, "..hidden"), "hidden");
    }

    #[test]
    fn keeps_the_newest_logs() {
        let dir = Scratch::new("logs");
        for name in [
            "20260101-000000.log",
            "20260102-000000.log",
            "20260103-000000.log",
            "notes.txt",
        ] {
            fs::write(dir.0.join(name), b"x").unwrap();
        }
        prune_logs(&dir.0, 2);
        let mut left: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["20260102-000000.log", "20260103-000000.log", "notes.txt"]
        );
    }

    #[test]
    fn tails_logs_without_colour_codes() {
        let dir = Scratch::new("tail");
        let path = dir.0.join("run.log");
        let mut text = String::new();
        for i in 0..20 {
            text.push_str(&format!("\u{1b}[1;31mline {i}\u{1b}[0m\n\n"));
        }
        fs::write(&path, text).unwrap();
        let tail = log_tail(&path, 3);
        assert_eq!(tail, ["line 17", "line 18", "line 19"]);
        assert!(log_tail(&dir.0.join("missing.log"), 3).is_empty());
    }

    #[test]
    fn notices_a_critical_error_at_the_end() {
        let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();
        let failed = lines("[Loader] <Info> start\n[Loader] <Critical> emulator.cpp:Run: Failed to load game's eboot.bin\n[Core] <Info> shutdown");
        assert!(ended_with_critical(&failed));
        let mut fine = lines("[Lib.Gnm] <Critical> something unimplemented");
        fine.extend((0..CRITICAL_WINDOW).map(|i| format!("[Render] <Info> frame {i}")));
        assert!(!ended_with_critical(&fine));
    }

    #[test]
    fn describes_how_a_process_ended() {
        let ok = Command::new("true").status().unwrap();
        assert_eq!(describe_status(ok), (false, "exit code 0".to_string()));
        let failed = Command::new("false").status().unwrap();
        assert_eq!(describe_status(failed), (true, "exit code 1".to_string()));
        let killed = Command::new("sh")
            .args(["-c", "kill -SEGV $$"])
            .status()
            .unwrap();
        assert_eq!(
            describe_status(killed),
            (true, "signal 11 (SIGSEGV)".to_string())
        );
    }
}
