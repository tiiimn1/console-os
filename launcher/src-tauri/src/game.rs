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
//!
//! Each run's output goes to its log with the seconds since the start in
//! front of every line. Before each launch and after each run the launcher
//! checks what runs leave behind (see postrun.rs), writes the result to the
//! run's log and adds a line to `runs.tsv` (which GPU and driver the run
//! used, how long it took, what was left over), next to the per-game logs.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{graphics, library, postrun, settings, vulkan};

const EMULATOR: &str = "shadps4";
/// Hold the home button this long to end a game.
pub const FORCE_QUIT_HOLD: Duration = Duration::from_secs(2);
/// After SIGTERM, wait this long before SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(3);
const LOG_RUNS_KEPT: usize = 5;
const LOG_TAIL_LINES: usize = 12;
/// A critical line among this many last log lines means the start failed.
const CRITICAL_WINDOW: usize = 8;
const RUNS_FILE: &str = "runs.tsv";
const SDL_AUDIO_DRIVERS: &str = "pipewire,pulseaudio,alsa,dummy";
/// A game silent this long early in its run gets its threads logged.
const STALL_AFTER: Duration = Duration::from_secs(10);
/// Only this early in a run (later, silence is normal play) and this often.
const STALL_WINDOW: Duration = Duration::from_secs(240);
const STALL_SNAPSHOTS: usize = 3;
const RUNS_KEPT: usize = 300;
const RUNS_HEADER: &str = "started_utc\tgame\tseconds\toutcome\tgpu_setting\tvulkan_gpu\tvulkan_driver\t\
kernel_driver\tdisplay_gpu\tvulkan_device_after_s\tleftovers_before\tleftovers_after\t\
mem_available_mib_before\tmem_available_mib_after\tlog";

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
    started_at: SystemTime,
    log: PathBuf,
    /// For runs.tsv and the post-exit check.
    stats: RunStats,
}

/// What a run's summary needs from its start.
struct RunStats {
    key: String,
    started_utc: String,
    gpu_setting: String,
    kernel_driver: String,
    display_gpu: String,
    leftovers_before: usize,
    mem_before: (u64, u64),
    launcher_before: String,
    output: Arc<Mutex<Output>>,
}

/// Collected from the run's output while it runs.
#[derive(Default)]
struct Output {
    lines: u64,
    first: Option<f64>,
    last: Option<f64>,
    /// shadPS4 logs the Vulkan device it uses: GPU_Model, GPU_Vulkan_Driver.
    gpu_model: Option<(f64, String)>,
    vulkan_driver: Option<String>,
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

/// Without the `[   12.345] ` the launcher puts in front of output lines.
fn strip_time(line: &str) -> &str {
    line.strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
        .filter(|(time, _)| time.trim().parse::<f64>().is_ok())
        .map_or(line, |(_, text)| text)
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
        .map(|line| strip_time(&strip_ansi(line)).to_string())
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

/// A USB drive with this file in its top folder turns on shadPS4's detailed
/// log for every game started while it is plugged in. An empty file means
/// DEBUG_LOG_FILTER; otherwise its first line is the filter (shadPS4 syntax:
/// space-separated `<class>:<level>`, e.g. `*:info Lib.Ngs2:debug`).
const DEBUG_LOG_TRIGGER: &str = "console-os-shadps4-debug-log";
/// Marks a per-game shadPS4 config the launcher wrote (shadPS4 ignores
/// unknown keys), so that it never touches one the player made.
const DEBUG_LOG_MARKER: &str = "console_os_debug_log";
/// Every class at debug level: the game's library calls (the last one before
/// a pause names what it waits for); event flags and queues at trace.
const DEBUG_LOG_FILTER: &str = "*:debug Kernel.Event:trace";

/// The filter asked for by a USB drive, if any drive asks.
fn debug_log_requested(usb_root: &Path) -> Option<String> {
    fs::read_dir(usb_root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(DEBUG_LOG_TRIGGER))
        .find(|path| path.is_file())
        .map(|path| debug_log_filter(&fs::read_to_string(path).unwrap_or_default()))
}

/// The first line of the trigger file as a filter, if it is one; else the default.
fn debug_log_filter(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let valid = !line.is_empty()
        && line.len() <= 200
        && line.split_whitespace().all(|part| {
            part.split_once(':').is_some_and(|(class, level)| {
                !class.is_empty()
                    && class.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '*')
                    && ["trace", "debug", "info", "warning", "error", "critical", "off"].contains(&level)
            })
        });
    if valid { line.to_string() } else { DEBUG_LOG_FILTER.to_string() }
}

/// Write or remove the launcher's per-game shadPS4 config
/// (`custom_configs/<title ID>.json`, read by shadPS4 for that game only).
/// Returns a line for the run's log.
fn set_debug_log(config_dir: &Path, title_id: &str, wanted: Option<&str>) -> Option<String> {
    let path = config_dir.join(format!("{title_id}.json"));
    let ours = fs::read_to_string(&path).ok().map(|text| {
        serde_json::from_str::<serde_json::Value>(&text)
            .is_ok_and(|json| json.get(DEBUG_LOG_MARKER).is_some())
    });
    match (wanted, ours) {
        (Some(_), Some(false)) => Some(format!(
            "detailed emulator log NOT turned on: {} was made by someone else",
            path.display()
        )),
        (Some(filter), _) => {
            let config = serde_json::json!({
                DEBUG_LOG_MARKER: true,
                "Log": { "filter": filter, "size_limit": 1_073_741_824u64, "skip_duplicate": true },
            });
            let written = fs::create_dir_all(config_dir)
                .and_then(|()| fs::write(&path, serde_json::to_string_pretty(&config).unwrap_or_default()));
            Some(match written {
                Ok(()) => format!("detailed emulator log on ({DEBUG_LOG_TRIGGER} on a USB drive): {filter}"),
                Err(error) => format!("detailed emulator log NOT turned on: {}: {error}", path.display()),
            })
        }
        (None, Some(true)) => {
            let _ = fs::remove_file(&path);
            Some("detailed emulator log off again (its USB drive is gone)".to_string())
        }
        (None, _) => None,
    }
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
    let requested = Instant::now();
    // Anything an earlier run left behind would compete with this one.
    let leftovers_before = postrun::end_leftovers(None);
    for line in leftovers_before.lines() {
        eprintln!("game: before the launch, left over from an earlier run: {line}");
    }

    let data = data_dir();
    let key = log_key(game.title_id.as_deref(), &id);
    let log_dir = data.join("console-os/logs").join(&key);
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
    if let Some(title_id) = game.title_id.as_deref().filter(|id| library::valid_folder_name(id)) {
        let wanted = debug_log_requested(Path::new(crate::usb::MOUNT_ROOT));
        if let Some(line) = set_debug_log(&data.join("shadPS4/custom_configs"), title_id, wanted.as_deref()) {
            let _ = writeln!(log, "console-launcher: {line}");
            eprintln!("game: {line}");
        }
    }
    let device_select = game_device_select();
    if let Some(select) = &device_select {
        let _ = writeln!(log, "console-launcher: MESA_VK_DEVICE_SELECT={select}\n");
    }
    let gpu_setting = gpu_setting_label(device_select.as_deref());
    let graphics = graphics::info();
    let mem_before = postrun::memory();
    let launcher_before = postrun::launcher_usage();
    let _ = writeln!(
        log,
        "console-launcher: GPU for games: {gpu_setting}\n\
         console-launcher: graphics driver: {}; kernel GPU drivers: {}; display GPU: {}\n\
         console-launcher: before the launch: MemAvailable {} MiB, Shmem {} MiB; launcher: {launcher_before}",
        graphics.driver, graphics.kernel_drivers, graphics.display_gpu, mem_before.0, mem_before.1
    );
    for line in leftovers_before.lines() {
        let _ = writeln!(log, "console-launcher: left over from an earlier run: {line}");
    }
    for holder in postrun::device_holders() {
        let _ = writeln!(log, "console-launcher: device holder before the launch: {holder}");
    }
    let _ = writeln!(log);
    // One pipe for stdout and stderr; a thread puts the time in front of
    // each line (shadPS4's own lines carry none).
    let (output_reader, output_writer) = std::io::pipe().map_err(|e| format!("Cannot create a pipe: {e}"))?;
    let output_writer2 = output_writer.try_clone().map_err(|e| e.to_string())?;
    let run = games.runs.fetch_add(1, Ordering::Relaxed) + 1;
    // The emulator's working directory decides about its "portable" mode
    // (a `user` folder there); use one that never has it.
    let work_dir = data.join("console-os");
    let mut command = Command::new(&emulator);
    if let Some(select) = &device_select {
        // Mesa's device-select layer: only this GPU is visible to the game.
        command.env("MESA_VK_DEVICE_SELECT", select);
    }
    let started = Instant::now();
    let child = command
        .args(args)
        .current_dir(&work_dir)
        // SDL3 picks X11 (Xwayland) on compositors without the Wayland fifo
        // and commit-timing protocols, such as cage 0.2. Under VMware that
        // broke on DMA-BUF import and took the session down with it.
        .env("SDL_VIDEODRIVER", "wayland")
        // The image has no sound server yet. Without any SDL audio driver,
        // shadPS4's audio ports have no device ("Audio subsystem is not
        // initialized"), and games paused for a random time (seconds to
        // forever) right after opening them. SDL tries the drivers in order;
        // "dummy" plays into nothing at the normal rate.
        .env("SDL_AUDIO_DRIVER", SDL_AUDIO_DRIVERS)
        // Inherited by every process the game starts; see postrun.rs.
        .env(postrun::RUN_MARKER, run.to_string())
        .stdin(Stdio::null())
        .stdout(output_writer)
        .stderr(output_writer2)
        .process_group(0)
        .spawn()
        .map_err(|e| format!("Cannot start {}: {e}", emulator.display()))?;
    // Close the launcher's ends of the pipe: the output ends when the game's
    // processes are gone.
    drop(command);
    let spawn_ms = requested.elapsed().as_millis();

    let pid = child.id() as i32;
    let output = Arc::new(Mutex::new(Output::default()));
    let reader = {
        let output = Arc::clone(&output);
        thread::spawn(move || copy_output(output_reader, log, started, &output))
    };
    games.quit_requested.store(false, Ordering::Relaxed);
    *running = Some(Running {
        pid,
        run,
        game_id: id.clone(),
        title: game.title.clone(),
        started,
        started_at: SystemTime::now(),
        log: log_path,
        stats: RunStats {
            key,
            started_utc: timestamp(now),
            gpu_setting,
            kernel_driver: graphics.driver,
            display_gpu: graphics.display_gpu,
            leftovers_before: leftovers_before.processes.len(),
            mem_before,
            launcher_before,
            output,
        },
    });
    drop(running);
    eprintln!(
        "game: started {id} ({}) as pid {pid}, run {run}, {spawn_ms} ms after the request",
        emulator.display()
    );

    let _ = app.emit("game-started", &id);

    let watcher = app.clone();
    thread::spawn(move || wait_for_exit(watcher, child, reader));
    let holder = app.clone();
    thread::spawn(move || watch_home_hold(holder, run));
    let watcher = app.clone();
    thread::spawn(move || watch_for_stalls(watcher, run));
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

fn wait_for_exit(app: AppHandle, mut child: std::process::Child, reader: JoinHandle<()>) {
    let pgid = child.id() as i32;
    let status = child.wait();
    let main_exit = Instant::now();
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
    let group_gone = run.started.elapsed();
    // Game processes outside the process group, found by their marker.
    let leftovers = postrun::end_leftovers(Some(pgid));
    // The output ends once no game process holds the pipe any more.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !reader.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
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
    // After the tail: the crash check reads the emulator's last lines.
    post_exit_check(&run, &PostExit {
        outcome: if forced { "closed by the player".to_string() } else { reason.clone() },
        main_exit: main_exit.duration_since(run.started),
        group_gone,
        leftovers,
        output_done: reader.is_finished(),
    });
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

/// Turn the run's output into timestamped log lines, and note what the
/// summary needs (first output, the Vulkan device shadPS4 picked).
fn copy_output(pipe: std::io::PipeReader, mut log: File, started: Instant, output: &Mutex<Output>) {
    let mut pipe = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match pipe.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let seconds = started.elapsed().as_secs_f64();
        let plain = strip_ansi(&String::from_utf8_lossy(&line));
        {
            let mut output = output.lock().unwrap_or_else(|e| e.into_inner());
            output.lines += 1;
            output.first.get_or_insert(seconds);
            output.last = Some(seconds);
            if output.gpu_model.is_none() {
                if let Some(model) = value_after(&plain, "GPU_Model: ") {
                    output.gpu_model = Some((seconds, model));
                }
            }
            if output.vulkan_driver.is_none() {
                output.vulkan_driver = value_after(&plain, "GPU_Vulkan_Driver: ");
            }
        }
        let _ = write!(log, "[{seconds:9.3}] ");
        let _ = log.write_all(&line);
        if !line.ends_with(b"\n") {
            let _ = log.write_all(b"\n");
        }
    }
}

fn value_after(line: &str, key: &str) -> Option<String> {
    let (_, value) = line.split_once(key)?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// While a run is young: when its output stays silent for STALL_AFTER, log
/// what each of its threads is doing (state, kernel wait channel, CPU time),
/// so that a game stuck while starting shows where. Snapshots of one stall
/// are STALL_AFTER apart, so the CPU times show which threads still run.
fn watch_for_stalls(app: AppHandle, run: u64) {
    let mut taken = 0;
    let mut last_snapshot: Option<f64> = None;
    while taken < STALL_SNAPSHOTS {
        thread::sleep(Duration::from_secs(1));
        let games = app.state::<Games>();
        let (pid, started, log, output) = {
            let running = games.running.lock().unwrap_or_else(|e| e.into_inner());
            match running.as_ref() {
                Some(r) if r.run == run => (r.pid, r.started, r.log.clone(), Arc::clone(&r.stats.output)),
                _ => return,
            }
        };
        let now = started.elapsed();
        if now > STALL_WINDOW {
            return;
        }
        let last = output.lock().unwrap_or_else(|e| e.into_inner()).last.unwrap_or(0.0);
        let silent = now.as_secs_f64() - last.max(last_snapshot.unwrap_or(0.0));
        if silent < STALL_AFTER.as_secs_f64() {
            continue;
        }
        taken += 1;
        last_snapshot = Some(now.as_secs_f64());
        let threads = postrun::thread_states(pid);
        eprintln!(
            "game: run {run}: no output for {:.0} s at {:.0} s, threads: {}",
            now.as_secs_f64() - last,
            now.as_secs_f64(),
            postrun::summarize_threads(&threads)
        );
        if let Ok(mut file) = OpenOptions::new().append(true).open(&log) {
            let _ = writeln!(
                file,
                "console-launcher: [{:9.3}] no output for {:.1} s; threads of pid {pid} (state, wait channel, CPU ticks):",
                now.as_secs_f64(),
                now.as_secs_f64() - last
            );
            for line in &threads {
                let _ = writeln!(file, "console-launcher:   {line}");
            }
        }
    }
}

/// "Automatic", or the chosen device with its name.
fn gpu_setting_label(device_select: Option<&str>) -> String {
    let Some(select) = device_select else {
        return match settings::load().game_gpu {
            Some(id) => format!("Automatic (the chosen {id} is not available)"),
            None => "Automatic".to_string(),
        };
    };
    let id = select.trim_end_matches('!');
    let name = vulkan::probed_devices()
        .and_then(|devices| devices.iter().find(|device| device.id == id))
        .map(|device| format!(" ({}, {})", device.name, device.driver));
    format!("{id}{}", name.unwrap_or_default())
}

struct PostExit {
    outcome: String,
    main_exit: Duration,
    group_gone: Duration,
    leftovers: postrun::Leftovers,
    output_done: bool,
}

/// What the run left behind, into its log, runs.tsv and the journal.
fn post_exit_check(run: &Running, exit: &PostExit) {
    let check_started = Instant::now();
    let stats = &run.stats;
    let output = stats.output.lock().unwrap_or_else(|e| e.into_inner());
    let mem_after = postrun::memory();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/home/player".into()));
    let mut lines = vec![
        format!(
            "main process exited after {:.3} s, process group gone after {:.3} s",
            exit.main_exit.as_secs_f64(),
            exit.group_gone.as_secs_f64()
        ),
        format!(
            "output: {} lines, first after {}, last after {}{}",
            output.lines,
            seconds_text(output.first),
            seconds_text(output.last),
            if exit.output_done { "" } else { "; still open 2 s after the end (a process holds it)" }
        ),
        format!(
            "Vulkan device: {} after {}, driver {}",
            output.gpu_model.as_ref().map_or("not logged", |(_, model)| model.as_str()),
            seconds_text(output.gpu_model.as_ref().map(|(at, _)| *at)),
            output.vulkan_driver.as_deref().unwrap_or("not logged")
        ),
    ];
    if exit.leftovers.processes.is_empty() {
        lines.push("leftover game processes: none".to_string());
    } else {
        lines.extend(exit.leftovers.lines().map(|line| format!("leftover game process: {line}")));
    }
    lines.push(format!(
        "memory: MemAvailable {} -> {} MiB, Shmem {} -> {} MiB",
        stats.mem_before.0, mem_after.0, stats.mem_before.1, mem_after.1
    ));
    lines.push(format!(
        "launcher before: {}; after: {}",
        stats.launcher_before,
        postrun::launcher_usage()
    ));
    lines.extend(postrun::device_holders().into_iter().map(|holder| format!("device holder after: {holder}")));
    for root in postrun::scan_roots(&home) {
        let changes = postrun::changed_files(&root, run.started_at);
        if changes.written == 0 && changes.locks.is_empty() {
            continue;
        }
        lines.push(format!(
            "files in {}: {} written ({} KiB){}",
            root.display(),
            changes.written,
            changes.bytes / 1024,
            if changes.locks.is_empty() {
                String::new()
            } else {
                format!(
                    "; locks/sockets left: {}",
                    changes.locks.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
                )
            }
        ));
    }
    lines.push(format!("check took {} ms", check_started.elapsed().as_millis()));

    if let Ok(mut log) = OpenOptions::new().append(true).open(&run.log) {
        let _ = writeln!(log, "\nconsole-launcher: post-exit check, run {} ({}):", run.run, exit.outcome);
        for line in &lines {
            let _ = writeln!(log, "console-launcher:   {line}");
        }
    }
    let leftovers_after = exit.leftovers.processes.len();
    eprintln!(
        "game: post-exit check, run {}: {} leftover process(es), group gone after {:.1} s, \
         Vulkan device after {}, MemAvailable {} -> {} MiB",
        run.run,
        leftovers_after,
        exit.group_gone.as_secs_f64(),
        seconds_text(output.gpu_model.as_ref().map(|(at, _)| *at)),
        stats.mem_before.0,
        mem_after.0
    );
    for line in exit.leftovers.lines() {
        eprintln!("game: post-exit check, run {}: leftover {line}", run.run);
    }

    let row = [
        stats.started_utc.clone(),
        stats.key.clone(),
        run.started.elapsed().as_secs().to_string(),
        exit.outcome.clone(),
        stats.gpu_setting.clone(),
        output.gpu_model.as_ref().map(|(_, model)| model.clone()).unwrap_or_default(),
        output.vulkan_driver.clone().unwrap_or_default(),
        stats.kernel_driver.clone(),
        stats.display_gpu.clone(),
        output.gpu_model.as_ref().map(|(at, _)| format!("{at:.3}")).unwrap_or_default(),
        stats.leftovers_before.to_string(),
        leftovers_after.to_string(),
        stats.mem_before.0.to_string(),
        mem_after.0.to_string(),
        run.log.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    ];
    if let Some(dir) = run.log.parent().and_then(Path::parent) {
        append_run(&dir.join(RUNS_FILE), &row);
    }
    thread::spawn(crate::logs::copy_to_trigger_drives);
}

fn seconds_text(seconds: Option<f64>) -> String {
    seconds.map_or_else(|| "-".to_string(), |s| format!("{s:.3} s"))
}

/// One line per run, newest last; the oldest are dropped past RUNS_KEPT.
fn append_run(path: &Path, row: &[String]) {
    let clean: Vec<String> = row
        .iter()
        .map(|field| field.replace(['\t', '\n', '\r'], " "))
        .collect();
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut rows: Vec<&str> = text.lines().filter(|line| !line.is_empty() && !line.starts_with("started_utc")).collect();
    let new_row = clean.join("\t");
    rows.push(&new_row);
    let start = rows.len().saturating_sub(RUNS_KEPT);
    let mut out = String::from(RUNS_HEADER);
    out.push('\n');
    for row in &rows[start..] {
        out.push_str(row);
        out.push('\n');
    }
    let tmp = path.with_extension("tsv.tmp");
    if fs::write(&tmp, out).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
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
    fn timestamps_output_and_notes_the_vulkan_device() {
        let dir = Scratch::new("output");
        let path = dir.0.join("run.log");
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer
            .write_all(
                b"\x1b[0;37m[Render.Vulkan] <Info> vk_instance.cpp:689 GPU_Model: AMD Radeon Graphics (RADV RAPHAEL_MENDOCINO)\x1b[m\n\
                  [Render.Vulkan] <Info> GPU_Vulkan_Driver: radv\n\
                  [Render.Vulkan] <Info> GPU_Model: second device\n\
                  [Debug] <Critical> no newline at the end",
            )
            .unwrap();
        drop(writer);
        let output = Mutex::new(Output::default());
        copy_output(reader, File::create(&path).unwrap(), Instant::now(), &output);
        let output = output.into_inner().unwrap();
        assert_eq!(output.lines, 4);
        assert_eq!(output.gpu_model.unwrap().1, "AMD Radeon Graphics (RADV RAPHAEL_MENDOCINO)");
        assert_eq!(output.vulkan_driver.as_deref(), Some("radv"));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.lines().all(|line| line.starts_with("[    0.0")), "{text}");
        // The crash dialog and the crash check see the lines without the time.
        let tail = log_tail(&path, 1);
        assert_eq!(tail, ["[Debug] <Critical> no newline at the end"]);
        assert!(ended_with_critical(&tail));
        assert_eq!(strip_time("[Debug] <Info> x"), "[Debug] <Info> x");
    }

    #[test]
    fn turns_the_detailed_emulator_log_on_and_off() {
        let dir = Scratch::new("debuglog");
        let usb = dir.0.join("usb");
        let configs = dir.0.join("custom_configs");
        fs::create_dir_all(usb.join("sdb1")).unwrap();
        assert_eq!(debug_log_requested(&usb), None);
        fs::write(usb.join("sdb1").join(DEBUG_LOG_TRIGGER), b"").unwrap();
        assert_eq!(debug_log_requested(&usb).as_deref(), Some(DEBUG_LOG_FILTER));
        fs::write(usb.join("sdb1").join(DEBUG_LOG_TRIGGER), b"*:info Lib.Ngs2:debug\r\nignored").unwrap();
        assert_eq!(debug_log_requested(&usb).as_deref(), Some("*:info Lib.Ngs2:debug"));
        assert_eq!(debug_log_filter("rm -rf /"), DEBUG_LOG_FILTER);
        assert_eq!(debug_log_filter("Lib.Ngs2:loud"), DEBUG_LOG_FILTER);

        assert!(set_debug_log(&configs, "CUSA00001", Some(DEBUG_LOG_FILTER)).unwrap().contains("log on"));
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(configs.join("CUSA00001.json")).unwrap()).unwrap();
        assert_eq!(json["Log"]["filter"], DEBUG_LOG_FILTER);
        assert!(set_debug_log(&configs, "CUSA00001", None).unwrap().contains("off again"));
        assert!(!configs.join("CUSA00001.json").exists());
        assert_eq!(set_debug_log(&configs, "CUSA00001", None), None);

        // A config the player made is never touched.
        fs::write(configs.join("CUSA00002.json"), r#"{"GPU": {"fsr_enabled": true}}"#).unwrap();
        assert!(set_debug_log(&configs, "CUSA00002", Some(DEBUG_LOG_FILTER)).unwrap().contains("NOT turned on"));
        assert_eq!(set_debug_log(&configs, "CUSA00002", None), None);
        assert!(fs::read_to_string(configs.join("CUSA00002.json")).unwrap().contains("fsr_enabled"));
    }

    #[test]
    fn keeps_a_bounded_runs_table() {
        let dir = Scratch::new("runs");
        let path = dir.0.join(RUNS_FILE);
        for i in 0..(RUNS_KEPT + 5) {
            append_run(&path, &[format!("run{i}"), "tab\there".into(), "line\nbreak".into()]);
        }
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], RUNS_HEADER);
        assert_eq!(lines.len(), RUNS_KEPT + 1);
        assert_eq!(lines[1], "run5\ttab here\tline break");
        assert!(lines.last().unwrap().starts_with(&format!("run{}\t", RUNS_KEPT + 4)));
        assert_eq!(RUNS_HEADER.split('\t').count(), 15);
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
