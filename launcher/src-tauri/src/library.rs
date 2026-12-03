//! The game library: one game per folder `~/games/<folder>/` that contains
//! `eboot.bin`. Title and title ID come from `sce_sys/param.sfo`, the tile
//! from `sce_sys/icon0.png` and the focused-game background from
//! `sce_sys/pic1.png`.
//!
//! The web view gets the images through the `gameart:` URI scheme, which only
//! ever answers with those two files of a game folder.

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use tauri::http::{header, Request, Response, StatusCode};

use crate::sfo::Sfo;

pub const SCHEME: &str = "gameart";
/// Larger files are not served; real icons and backgrounds are far smaller.
const MAX_IMAGE_LEN: u64 = 16 << 20;
const IMAGES: [&str; 2] = ["icon0.png", "pic1.png"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    /// The folder name: stable, unique, and what the launch command takes.
    pub id: String,
    pub title: String,
    pub title_id: Option<String>,
    /// `gameart:` URL of icon0.png, if the game has one.
    pub icon: Option<String>,
    /// `gameart:` URL of pic1.png, if the game has one.
    pub background: Option<String>,
}

/// `~/games`, or `$CONSOLE_GAMES_DIR` for development.
pub fn games_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CONSOLE_GAMES_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/home/player".into());
    Path::new(&home).join("games")
}

/// Folder names that can be used as a single path component.
pub fn valid_folder_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/') && !name.contains('\0')
}

pub fn is_game_folder(path: &Path) -> bool {
    path.join("eboot.bin").is_file()
}

/// Percent-encode everything except RFC 3986 unreserved characters.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn image_url(folder: &Path, id: &str, name: &str) -> Option<String> {
    let meta = fs::metadata(folder.join("sce_sys").join(name)).ok()?;
    if !meta.is_file() {
        return None;
    }
    // The modification time makes the web view reload a replaced image.
    let version = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs());
    Some(format!(
        "{SCHEME}://localhost/{}/{name}?v={version}",
        encode(id)
    ))
}

/// Title and title ID of a game folder, falling back to the folder name.
pub fn describe(folder: &Path, id: &str) -> (String, Option<String>) {
    let sfo = Sfo::read(&folder.join("sce_sys/param.sfo"))
        .inspect_err(|e| {
            if folder.join("sce_sys/param.sfo").exists() {
                eprintln!("library: {id}: {e}");
            }
        })
        .unwrap_or_default();
    let title = sfo.text("TITLE").unwrap_or(id).trim().to_string();
    let title_id = sfo.text("TITLE_ID").map(|t| t.trim().to_string());
    (title, title_id)
}

pub fn game(dir: &Path, id: &str) -> Option<Game> {
    let folder = dir.join(id);
    if !valid_folder_name(id) || !is_game_folder(&folder) {
        return None;
    }
    let (title, title_id) = describe(&folder, id);
    Some(Game {
        id: id.to_string(),
        title,
        title_id,
        icon: image_url(&folder, id, IMAGES[0]),
        background: image_url(&folder, id, IMAGES[1]),
    })
}

pub fn scan(dir: &Path) -> Vec<Game> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut games: Vec<Game> = entries
        .flatten()
        .filter_map(|entry| game(dir, entry.file_name().to_str()?))
        .collect();
    games.sort_by_cached_key(|game| (game.title.to_lowercase(), game.id.clone()));
    games
}

#[tauri::command]
pub async fn games() -> Vec<Game> {
    tauri::async_runtime::spawn_blocking(|| scan(&games_dir()))
        .await
        .unwrap_or_default()
}

/// The file a `gameart:` path such as `/My%20Game/icon0.png` stands for, if
/// it is one of the served images of a game folder inside `dir`.
pub fn image_path(dir: &Path, url_path: &str) -> Option<PathBuf> {
    let (folder, name) = url_path.strip_prefix('/')?.split_once('/')?;
    let folder = decode(folder)?;
    if !valid_folder_name(&folder) || !IMAGES.contains(&name) {
        return None;
    }
    let path = dir.join(&folder).join("sce_sys").join(name);
    // Symlinks must not lead out of the library.
    let real = path.canonicalize().ok()?;
    let root = dir.canonicalize().ok()?;
    (real.starts_with(root) && real.is_file()).then_some(real)
}

fn respond(status: StatusCode, body: Vec<u8>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(
            header::CONTENT_TYPE,
            if status.is_success() {
                "image/png"
            } else {
                "text/plain"
            },
        )
        .header(header::CACHE_CONTROL, "max-age=3600")
        .body(Cow::Owned(body))
        .expect("static response parts are valid")
}

pub fn serve_image(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let Some(path) = image_path(&games_dir(), request.uri().path()) else {
        return respond(StatusCode::NOT_FOUND, Vec::new());
    };
    match fs::metadata(&path) {
        Ok(meta) if meta.len() <= MAX_IMAGE_LEN => match fs::read(&path) {
            Ok(bytes) => respond(StatusCode::OK, bytes),
            Err(_) => respond(StatusCode::NOT_FOUND, Vec::new()),
        },
        _ => respond(StatusCode::NOT_FOUND, Vec::new()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::sfo::{build, Value};

    /// A scratch directory under the system temp dir, removed on drop.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("console-launcher-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn make_game(dir: &Path, folder: &str, title: Option<&str>, icon: bool) {
        let sys = dir.join(folder).join("sce_sys");
        fs::create_dir_all(&sys).unwrap();
        fs::write(dir.join(folder).join("eboot.bin"), b"not a real executable").unwrap();
        if let Some(title) = title {
            let sfo = build(&[
                ("TITLE", Value::Text(title.into())),
                ("TITLE_ID", Value::Text("TEST00001".into())),
            ]);
            fs::write(sys.join("param.sfo"), sfo).unwrap();
        }
        if icon {
            fs::write(sys.join("icon0.png"), b"png").unwrap();
        }
    }

    #[test]
    fn scans_game_folders() {
        let scratch = Scratch::new("scan");
        let dir = &scratch.0;
        make_game(dir, "zeta", Some("Alpha Game"), true);
        make_game(dir, "beta folder", None, false);
        make_game(dir, ".beta.partial", Some("Half copied"), false);
        fs::create_dir_all(dir.join("not-a-game/sce_sys")).unwrap();
        fs::write(dir.join("stray-file"), b"").unwrap();

        let games = scan(dir);
        let titles: Vec<_> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Alpha Game", "beta folder"]);
        assert_eq!(games[0].id, "zeta");
        assert_eq!(games[0].title_id.as_deref(), Some("TEST00001"));
        assert!(games[0]
            .icon
            .as_deref()
            .unwrap()
            .starts_with("gameart://localhost/zeta/icon0.png?v="));
        assert!(games[0].background.is_none());
        assert!(games[1].icon.is_none());
        assert_eq!(games[1].title_id, None);
        assert!(scan(&dir.join("missing")).is_empty());
    }

    #[test]
    fn serves_only_game_images() {
        let scratch = Scratch::new("images");
        let dir = &scratch.0;
        make_game(dir, "My Game", Some("x"), true);
        let ok = image_path(dir, "/My%20Game/icon0.png").unwrap();
        assert!(ok.ends_with("My Game/sce_sys/icon0.png"));

        assert!(image_path(dir, "/My%20Game/param.sfo").is_none());
        assert!(image_path(dir, "/My%20Game/pic1.png").is_none()); // missing
        assert!(image_path(dir, "/..%2F..%2Fetc/icon0.png").is_none());
        assert!(image_path(dir, "/../My%20Game/icon0.png").is_none());
        assert!(image_path(dir, "/%2E%2E/icon0.png").is_none());
        assert!(image_path(dir, "My%20Game/icon0.png").is_none());

        // A symlinked icon that points outside the library is refused.
        let outside = Scratch::new("outside");
        fs::write(outside.0.join("secret.png"), b"x").unwrap();
        make_game(dir, "linked", Some("x"), false);
        std::os::unix::fs::symlink(
            outside.0.join("secret.png"),
            dir.join("linked/sce_sys/icon0.png"),
        )
        .unwrap();
        assert!(image_path(dir, "/linked/icon0.png").is_none());
    }

    #[test]
    fn percent_encoding_round_trips() {
        for text in ["plain", "with space", "100% ü/?#", ""] {
            assert_eq!(decode(&encode(text)).as_deref(), Some(text));
        }
        assert_eq!(decode("%zz"), None);
        assert_eq!(decode("%4"), None);
    }
}
