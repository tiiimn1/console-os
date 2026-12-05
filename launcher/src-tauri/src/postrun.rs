//! What a game run leaves behind: processes, device handles, memory and
//! files, checked before each launch and after each run.
//!
//! Every game process gets `CONSOLE_OS_GAME_RUN=<run>` in its environment.
//! Children inherit it, also those that leave the game's process group (with
//! setsid, or a double fork), so a leftover is found by the marker, not by
//! its process group. Leftovers are ended (SIGTERM, then SIGKILL) and logged.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub const RUN_MARKER: &str = "CONSOLE_OS_GAME_RUN";
/// How long leftovers get to end after SIGTERM, and after SIGKILL.
const TERM_GRACE: Duration = Duration::from_secs(2);
const KILL_GRACE: Duration = Duration::from_secs(1);
/// Bounds for the file scan: it must stay quick.
const SCAN_MAX_ENTRIES: usize = 50_000;
const SCAN_MAX_DEPTH: usize = 8;
const SCAN_LISTED: usize = 20;

/// One process, from /proc/<pid>/stat.
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: i32,
    pub ppid: i32,
    pub pgid: i32,
    pub sid: i32,
    /// R running, S sleeping, D uninterruptible (stuck in the kernel), Z zombie...
    pub state: char,
    pub comm: String,
}

/// Parse /proc/<pid>/stat. The command name is in parentheses and may itself
/// contain spaces and parentheses, so the fields start after the last ")".
pub fn parse_stat(text: &str) -> Option<Proc> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let pid = text[..open].trim().parse().ok()?;
    let comm = text.get(open + 1..close)?.to_string();
    let mut rest = text.get(close + 1..)?.split_whitespace();
    let state = rest.next()?.chars().next()?;
    let ppid = rest.next()?.parse().ok()?;
    let pgid = rest.next()?.parse().ok()?;
    let sid = rest.next()?.parse().ok()?;
    Some(Proc { pid, ppid, pgid, sid, state, comm })
}

/// The run number in a process environment (NUL-separated), if marked.
pub fn marker_in_environ(environ: &[u8]) -> Option<u64> {
    let prefix = format!("{RUN_MARKER}=");
    environ
        .split(|&b| b == 0)
        .filter_map(|entry| std::str::from_utf8(entry).ok())
        .find_map(|entry| entry.strip_prefix(&prefix))
        .and_then(|value| value.parse().ok())
}

fn own_processes() -> Vec<(Proc, Option<u64>)> {
    // SAFETY: getuid/getpid cannot fail.
    let (uid, me) = unsafe { (libc::getuid(), libc::getpid()) };
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            if pid == me || entry.metadata().ok()?.uid() != uid {
                return None;
            }
            let proc = parse_stat(&fs::read_to_string(entry.path().join("stat")).ok()?)?;
            let read_marker = || fs::read(entry.path().join("environ")).ok().filter(|env| !env.is_empty());
            // During an exec the environment is briefly unreadable or empty:
            // read again once, so a game process that is just starting
            // another program is not missed.
            let environ = read_marker().or_else(|| {
                if proc.state == 'Z' {
                    return None;
                }
                thread::sleep(Duration::from_millis(50));
                read_marker()
            });
            let marker = environ.and_then(|env| marker_in_environ(&env));
            Some((proc, marker))
        })
        .collect()
}

fn cmdline(pid: i32) -> String {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let mut text: String = String::from_utf8_lossy(&raw)
        .split('\0')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.len() > 160 {
        let mut end = 160;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    text
}

/// Devices and the emulator's guest memory, as open in /proc/<pid>/fd.
pub fn is_tracked_handle(target: &str) -> bool {
    ["/dev/dri/", "/dev/input/", "/dev/snd/", "/dev/hidraw", "/dev/uinput", "/dev/nvidia"]
        .iter()
        .any(|prefix| target.starts_with(prefix))
        || target.contains("BackingDmem")
}

/// The tracked handles a process holds, e.g. ["/dev/dri/renderD128 ×2"].
fn handles(pid: i32) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fd")) {
        for entry in entries.flatten() {
            if let Ok(target) = fs::read_link(entry.path()) {
                let target = target.to_string_lossy().into_owned();
                if is_tracked_handle(&target) {
                    *counts.entry(target).or_default() += 1;
                }
            }
        }
    }
    counts
        .into_iter()
        .map(|(target, n)| if n > 1 { format!("{target} ×{n}") } else { target })
        .collect()
}

fn describe(proc: &Proc, marker: Option<u64>) -> String {
    let held = handles(proc.pid);
    format!(
        "pid {} {} (state {}{}, pgid {}, session {}, parent {}{}){}{}",
        proc.pid,
        proc.comm,
        proc.state,
        match proc.state {
            'D' => " = stuck in the kernel",
            'Z' => " = zombie, not reaped",
            _ => "",
        },
        proc.pgid,
        proc.sid,
        proc.ppid,
        marker.map(|run| format!(", from run {run}")).unwrap_or_default(),
        match cmdline(proc.pid) {
            line if line.is_empty() => String::new(),
            line => format!(": {line}"),
        },
        if held.is_empty() { String::new() } else { format!("; holds {}", held.join(", ")) },
    )
}

fn alive(pid: i32) -> bool {
    // A zombie still has a /proc entry but holds nothing any more.
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|text| parse_stat(&text))
        .is_some_and(|proc| proc.state != 'Z')
}

fn wait_gone(pids: &[i32], limit: Duration) -> Vec<i32> {
    let deadline = Instant::now() + limit;
    loop {
        let left: Vec<i32> = pids.iter().copied().filter(|&pid| alive(pid)).collect();
        if left.is_empty() || Instant::now() >= deadline {
            return left;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Game processes found by `end_leftovers`.
#[derive(Default)]
pub struct Leftovers {
    /// One line per process, as found (state, group, command, handles).
    pub processes: Vec<String>,
    /// How they were ended.
    pub summary: Option<String>,
}

impl Leftovers {
    /// All lines, the summary last.
    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.processes.iter().chain(self.summary.iter())
    }
}

/// Processes of earlier game runs (any marker), or in the process group
/// `pgid`: described, then ended.
pub fn end_leftovers(pgid: Option<i32>) -> Leftovers {
    let found: Vec<(Proc, Option<u64>)> = own_processes()
        .into_iter()
        .filter(|(proc, marker)| marker.is_some() || Some(proc.pgid) == pgid)
        .collect();
    if found.is_empty() {
        return Leftovers::default();
    }
    let processes: Vec<String> = found.iter().map(|(proc, marker)| describe(proc, *marker)).collect();
    let pids: Vec<i32> = found.iter().map(|(proc, _)| proc.pid).filter(|&pid| alive(pid)).collect();
    for &pid in &pids {
        // SAFETY: plain signal to a process of this user.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    let stubborn = wait_gone(&pids, TERM_GRACE);
    for &pid in &stubborn {
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    let stuck = wait_gone(&stubborn, KILL_GRACE);
    let summary = format!(
        "ended {} of them: {} with SIGTERM, {} with SIGKILL{}",
        pids.len(),
        pids.len() - stubborn.len(),
        stubborn.len() - stuck.len(),
        if stuck.is_empty() {
            String::new()
        } else {
            format!("; still there (stuck in the kernel?): {stuck:?}")
        }
    );
    Leftovers { processes, summary: Some(summary) }
}

/// MemAvailable and Shmem in MiB, from /proc/meminfo.
pub fn memory() -> (u64, u64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kb| kb.parse::<u64>().ok())
            .map_or(0, |kb| kb / 1024)
    };
    (field("MemAvailable:"), field("Shmem:"))
}

/// The launcher's own open files, threads and tracked handles: if these grow
/// from run to run, the launcher leaks.
pub fn launcher_usage() -> String {
    let fds = fs::read_dir("/proc/self/fd").map_or(0, |entries| entries.count());
    let threads = fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("Threads:").map(|n| n.trim().to_string()))
        .unwrap_or_default();
    // SAFETY: getpid cannot fail.
    let held = handles(unsafe { libc::getpid() });
    format!("{fds} open files, {threads} threads, devices: {}", if held.is_empty() { "none".into() } else { held.join(", ") })
}

/// Other processes of this user that hold a GPU, input or sound device.
/// The compositor and the launcher's web view hold GPUs all the time; listed
/// so that runs can be compared.
pub fn device_holders() -> Vec<String> {
    own_processes()
        .into_iter()
        .filter_map(|(proc, _)| {
            let held = handles(proc.pid);
            (!held.is_empty()).then(|| format!("{} ({}): {}", proc.comm, proc.pid, held.join(", ")))
        })
        .collect()
}

/// One line per thread of `pid`: "tid name: state, wait channel, CPU ticks".
pub fn thread_states(pid: i32) -> Vec<String> {
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    let mut threads: Vec<(i32, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let tid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = fs::read_to_string(entry.path().join("stat")).ok()?;
            let proc = parse_stat(&stat)?;
            let wchan = fs::read_to_string(entry.path().join("wchan")).unwrap_or_default();
            Some((tid, format!(
                "{tid} {}: {}, {}, {} ticks",
                proc.comm,
                proc.state,
                if wchan.is_empty() || wchan == "0" { "-" } else { wchan.trim() },
                cpu_ticks(&stat).unwrap_or(0)
            )))
        })
        .collect();
    threads.sort();
    threads.into_iter().map(|(_, line)| line).collect()
}

/// utime + stime from a stat line (fields 14 and 15).
pub fn cpu_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // rest starts at field 3 (state): field n is fields[n - 3].
    Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
}

/// "41 threads: 2 running, 37 waiting (futex_wait_queue ×30, ...)" for the journal.
pub fn summarize_threads(lines: &[String]) -> String {
    let mut running = 0;
    let mut waits: BTreeMap<String, usize> = BTreeMap::new();
    for line in lines {
        let Some((_, rest)) = line.split_once(": ") else { continue };
        let mut parts = rest.split(", ");
        let state = parts.next().unwrap_or("");
        let wchan = parts.next().unwrap_or("-");
        if state == "R" {
            running += 1;
        } else {
            *waits.entry(wchan.to_string()).or_default() += 1;
        }
    }
    let waits: Vec<String> = waits.into_iter().map(|(w, n)| format!("{w} ×{n}")).collect();
    format!("{} threads: {running} running, waiting in {}", lines.len(), waits.join(", "))
}

pub fn is_lock_or_socket(path: &Path, file_type: fs::FileType) -> bool {
    if file_type.is_socket() || file_type.is_fifo() {
        return true;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.ends_with(".lock") || name.ends_with(".lck") || name == "lock" || name.ends_with(".pid")
}

#[derive(Default, Debug)]
pub struct FileChanges {
    /// Regular files written since the run started, and their total size.
    pub written: usize,
    pub bytes: u64,
    /// Lock files, sockets and FIFOs that exist after the run and were
    /// created or touched during it.
    pub locks: Vec<PathBuf>,
}

/// Files below `root` changed since `since` (bounded scan, symlinks not followed).
pub fn changed_files(root: &Path, since: SystemTime) -> FileChanges {
    let mut changes = FileChanges::default();
    let mut seen = 0usize;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut visited = HashSet::new();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > SCAN_MAX_ENTRIES {
                return changes;
            }
            let Ok(meta) = entry.path().symlink_metadata() else { continue };
            let path = entry.path();
            let file_type = meta.file_type();
            if file_type.is_dir() {
                if depth < SCAN_MAX_DEPTH && visited.insert(meta.ino()) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let changed = [meta.modified(), meta.created()]
                .into_iter()
                .flatten()
                .chain(std::iter::once(SystemTime::UNIX_EPOCH + Duration::from_secs(meta.ctime().max(0) as u64)))
                .any(|time| time >= since);
            if !changed {
                continue;
            }
            if is_lock_or_socket(&path, file_type) {
                if changes.locks.len() < SCAN_LISTED {
                    changes.locks.push(path);
                }
            } else if file_type.is_file() {
                changes.written += 1;
                changes.bytes += meta.len();
            }
        }
    }
    changes
}

/// The places a run writes to besides the game folder.
pub fn scan_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![
        home.join(".local/share/shadPS4"),
        home.join(".cache"),
        home.join(".config"),
        PathBuf::from("/tmp"),
        PathBuf::from("/dev/shm"),
    ];
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        roots.push(PathBuf::from(runtime));
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stat_with_odd_command_names() {
        let line = "4242 (Main (thread) x) D 1 4240 4240 0 -1 4194560 100 0 0 0 5 3 0 0 20 0 7 0 12345 0";
        assert_eq!(
            parse_stat(line),
            Some(Proc { pid: 4242, ppid: 1, pgid: 4240, sid: 4240, state: 'D', comm: "Main (thread) x".into() })
        );
        assert_eq!(parse_stat("garbage"), None);
    }

    #[test]
    fn reads_thread_states() {
        let stat = "4242 (Game:Main) S 1 4240 4240 0 -1 4194560 100 0 0 0 150 25 0 0 20 0 7 0 12345 0";
        assert_eq!(cpu_ticks(stat), Some(175));
        // This test's own threads: at least the main one, with its name.
        let threads = thread_states(std::process::id() as i32);
        assert!(!threads.is_empty());
        assert!(threads.iter().all(|line| line.contains(" ticks")), "{threads:?}");
        let summary = summarize_threads(&[
            "1 a: R, -, 5 ticks".into(),
            "2 b: S, futex_wait_queue, 1 ticks".into(),
            "3 c: S, futex_wait_queue, 0 ticks".into(),
            "4 d: D, io_schedule, 0 ticks".into(),
        ]);
        assert_eq!(summary, "4 threads: 1 running, waiting in futex_wait_queue ×2, io_schedule ×1");
    }

    #[test]
    fn finds_the_run_marker() {
        assert_eq!(marker_in_environ(b"HOME=/home/player\0CONSOLE_OS_GAME_RUN=3\0PATH=/bin\0"), Some(3));
        assert_eq!(marker_in_environ(b"HOME=/home/player\0XCONSOLE_OS_GAME_RUN=3\0"), None);
        assert_eq!(marker_in_environ(b""), None);
    }

    #[test]
    fn ends_marked_processes_that_left_the_process_group() {
        // A game that starts a helper in its own session, then exits.
        let status = std::process::Command::new("sh")
            .args(["-c", "setsid sleep 60 </dev/null >/dev/null 2>&1 & echo $! >\"$PIDFILE\""])
            .env(RUN_MARKER, "777")
            .env("PIDFILE", std::env::temp_dir().join(format!("postrun-pid-{}", std::process::id())))
            .status()
            .unwrap();
        assert!(status.success());
        let pidfile = std::env::temp_dir().join(format!("postrun-pid-{}", std::process::id()));
        let pid: i32 = fs::read_to_string(&pidfile).unwrap().trim().parse().unwrap();
        fs::remove_file(&pidfile).unwrap();
        // Until `sleep` runs: before, $! is still a copy of the shell (or
        // setsid), and its environment is unreadable during the exec.
        let ready = || {
            fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|comm| comm.trim() == "sleep")
                && fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| marker_in_environ(&env) == Some(777))
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "the helper never started");
            thread::sleep(Duration::from_millis(20));
        }
        let found = end_leftovers(None);
        let mine: Vec<&String> = found.processes.iter().filter(|line| line.starts_with(&format!("pid {pid} "))).collect();
        assert_eq!(mine.len(), 1, "{:?}", found.processes);
        assert!(mine[0].contains("from run 777") && mine[0].contains("sleep 60"), "{}", mine[0]);
        assert!(found.summary.unwrap().contains("with SIGTERM"));
        // Ended and reaped: the test process is not its parent, init reaps it.
        assert!(!alive(pid));
        assert!(end_leftovers(None).processes.iter().all(|line| !line.starts_with(&format!("pid {pid} "))));
    }

    #[test]
    fn tracks_devices_and_guest_memory() {
        assert!(is_tracked_handle("/dev/dri/renderD128"));
        assert!(is_tracked_handle("/dev/input/event3"));
        assert!(is_tracked_handle("/memfd:BackingDmem (deleted)"));
        assert!(is_tracked_handle("/dev/nvidiactl"));
        assert!(!is_tracked_handle("/dev/null"));
        assert!(!is_tracked_handle("socket:[1234]"));
    }

    #[test]
    fn finds_new_locks_and_written_files() {
        let root = std::env::temp_dir().join(format!("console-launcher-postrun-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        let before = SystemTime::now() - Duration::from_secs(2);
        fs::write(root.join("a/b/data.bin"), [0u8; 100]).unwrap();
        fs::write(root.join("a/run.lock"), b"").unwrap();
        let _listener = std::os::unix::net::UnixListener::bind(root.join("a/ipc.sock")).unwrap();
        let changes = changed_files(&root, before);
        assert_eq!((changes.written, changes.bytes), (1, 100));
        let mut locks: Vec<String> =
            changes.locks.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        locks.sort();
        assert_eq!(locks, ["ipc.sock", "run.lock"]);
        let later = changed_files(&root, SystemTime::now() + Duration::from_secs(60));
        assert_eq!((later.written, later.locks.len()), (0, 0));
        fs::remove_dir_all(&root).unwrap();
    }
}
