//! FreeDesktop MIME detection, `Exec=` tokenization, Default App, and "Open With" resolution.

use crate::config::home_dir_or_root;
use std::collections::HashSet;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Candidate application entry for an "Open With" submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWithApp {
    pub app_id: String,
    pub title: String,
    pub command: String,
    pub args: Vec<String>,
    pub icon_stem: String,
    pub working_dir: Option<PathBuf>,
}

/// Maps a filesystem path to its primary IANA MIME type using extension matching.
/// Zero-allocation stack lowercase conversion avoids heap `String` churn on large directories.
pub fn detect_mime_for_path(path: &Path) -> &'static str {
    if path.is_dir() {
        return "inode/directory";
    }
    let Some(ext_raw) = path.extension().and_then(|e| e.to_str()) else {
        return "application/octet-stream";
    };
    let bytes = ext_raw.as_bytes();
    if bytes.is_empty() || bytes.len() > 12 {
        return "application/octet-stream";
    }
    let mut lower = [0u8; 12];
    for (i, &b) in bytes.iter().enumerate() {
        lower[i] = b.to_ascii_lowercase();
    }
    match &lower[..bytes.len()] {
        b"txt" | b"log" | b"cfg" | b"conf" | b"ini" | b"env" => "text/plain",
        b"md" | b"markdown" => "text/markdown",
        b"csv" => "text/csv",
        b"rs" => "text/rust",
        b"c" | b"h" => "text/x-csrc",
        b"cpp" | b"cc" | b"cxx" | b"hpp" => "text/x-c++src",
        b"py" => "text/x-python",
        b"sh" | b"bash" | b"zsh" => "application/x-shellscript",
        b"json" => "application/json",
        b"toml" => "application/toml",
        b"yaml" | b"yml" => "application/yaml",
        b"xml" => "text/xml",
        b"html" | b"htm" => "text/html",
        b"css" => "text/css",
        b"js" | b"mjs" => "application/javascript",
        b"ts" => "application/typescript",
        b"png" => "image/png",
        b"jpg" | b"jpeg" => "image/jpeg",
        b"webp" => "image/webp",
        b"gif" => "image/gif",
        b"bmp" => "image/bmp",
        b"svg" => "image/svg+xml",
        b"tif" | b"tiff" => "image/tiff",
        b"avi" => "video/x-msvideo",
        b"mp4" | b"m4v" => "video/mp4",
        b"webm" => "video/webm",
        b"mkv" => "video/x-matroska",
        b"mp3" => "audio/mpeg",
        b"ogg" => "audio/ogg",
        b"wav" => "audio/wav",
        b"flac" => "audio/flac",
        b"pdf" => "application/pdf",
        b"zip" => "application/zip",
        b"tar" => "application/x-tar",
        b"gz" => "application/gzip",
        b"xz" => "application/x-xz",
        b"desktop" => "application/x-desktop",
        _ => "application/octet-stream",
    }
}

/// Splits a `.desktop` `Exec=` line and substitutes `%f/%F/%u/%U` with `target` when supplied.
pub fn parse_desktop_exec_for_target(
    exec_raw: &str,
    target: Option<&Path>,
) -> Option<(String, Vec<String>)> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;
    for ch in exec_raw.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escape = true;
            continue;
        }
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    let mut out = Vec::new();
    let mut inserted_target = false;
    for tok in tokens {
        match tok.as_str() {
            "%f" | "%F" | "%u" | "%U" => {
                if let Some(p) = target {
                    out.push(p.to_string_lossy().into_owned());
                    inserted_target = true;
                }
            }
            "%d" | "%D" | "%n" | "%N" | "%i" | "%c" | "%k" | "%v" | "%m" => {}
            _ => out.push(tok),
        }
    }
    if let Some(p) = target {
        if !inserted_target && !out.is_empty() {
            out.push(p.to_string_lossy().into_owned());
        }
    }
    let (prog, rest) = out.split_first()?;
    Some((prog.clone(), rest.to_vec()))
}

struct DesktopEntryFields {
    name: String,
    exec: Option<String>,
    matches_mime: bool,
}

fn parse_desktop_entry_fields(path: &Path, wanted_mime: Option<&str>) -> Option<DesktopEntryFields> {
    let raw = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = String::new();
    let mut exec = None;
    let mut matches_mime = false;

    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_entry = t == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = t.strip_prefix("Name=") {
            if name.is_empty() {
                name = v.trim().to_string();
            }
        } else if let Some(v) = t.strip_prefix("Exec=") {
            exec = Some(v.trim().to_string());
        } else if let (Some(mime), Some(v)) = (wanted_mime, t.strip_prefix("MimeType=")) {
            if v.split(';').any(|m| m.trim() == mime) {
                matches_mime = true;
            }
        }
    }
    Some(DesktopEntryFields {
        name,
        exec,
        matches_mime,
    })
}

fn lookup_mimeapps_desktop_ids(mime: &str, mimeapps_files: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for file in mimeapps_files {
        let Ok(raw) = fs::read_to_string(file) else {
            continue;
        };
        let mut in_defaults = false;
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                in_defaults = t == "[Default Applications]" || t == "[Added Associations]";
                continue;
            }
            if !in_defaults || t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == mime {
                    for part in v.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                        let s = part.to_string();
                        if !out.contains(&s) {
                            out.push(s);
                        }
                    }
                }
            }
        }
    }
    out
}

fn resolve_desktop_id_to_path(desktop_id: &str, app_dirs: &[PathBuf]) -> Option<PathBuf> {
    let fname = if desktop_id.ends_with(".desktop") {
        desktop_id.to_string()
    } else {
        format!("{}.desktop", desktop_id)
    };
    app_dirs
        .iter()
        .map(|d| d.join(&fname))
        .find(|p| p.is_file())
}

fn resolve_executable_path(prog: &str) -> String {
    if prog.contains('/') {
        return prog.to_string();
    }
    for dir in ["/usr/local/bin", "/usr/bin", "/bin"] {
        let cand = Path::new(dir).join(prog);
        if cand.is_file() {
            return cand.to_string_lossy().into_owned();
        }
    }
    prog.to_string()
}

fn for_each_desktop_mime_handler<F>(dirs: &[PathBuf], mime: &str, path: &Path, mut cb: F)
where
    F: FnMut(&str, &str, String, Vec<String>) -> bool,
{
    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if let Some(fields) = parse_desktop_entry_fields(&p, Some(mime)) {
                if fields.matches_mime {
                    if let Some(er) = fields.exec.filter(|s| !s.is_empty()) {
                        if let Some((prog, args)) = parse_desktop_exec_for_target(&er, Some(path)) {
                            if cb(stem, &fields.name, resolve_executable_path(&prog), args) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Resolves the default `(program, args)` command to open `path` according to FreeDesktop
/// `mimeapps.list`, installed `.desktop` entries, and BesOS native defaults.
pub fn resolve_default_app_for_path_with(
    path: &Path,
    mimeapps_files: &[PathBuf],
    app_dirs: &[PathBuf],
) -> Option<(String, Vec<String>)> {
    if path.is_dir() {
        return Some((
            "/usr/local/bin/aronnax".to_string(),
            vec![path.to_string_lossy().into_owned()],
        ));
    }

    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("desktop"))
    {
        if let Some(exec_raw) = parse_desktop_entry_fields(path, None).and_then(|f| f.exec) {
            if let Some((prog, args)) = parse_desktop_exec_for_target(&exec_raw, None) {
                return Some((resolve_executable_path(&prog), args));
            }
        }
    }

    let mime = detect_mime_for_path(path);

    for desktop_id in lookup_mimeapps_desktop_ids(mime, mimeapps_files) {
        if let Some(df) = resolve_desktop_id_to_path(&desktop_id, app_dirs) {
            if let Some(exec_raw) = parse_desktop_entry_fields(&df, None).and_then(|f| f.exec) {
                if let Some((prog, args)) = parse_desktop_exec_for_target(&exec_raw, Some(path)) {
                    let resolved = resolve_executable_path(&prog);
                    if Path::new(&resolved).is_file() || !resolved.contains('/') {
                        return Some((resolved, args));
                    }
                }
            }
        }
    }

    let path_str = path.to_string_lossy().into_owned();
    let is_text = mime.starts_with("text/")
        || matches!(
            mime,
            "application/json"
                | "application/toml"
                | "application/yaml"
                | "application/javascript"
                | "application/typescript"
                | "application/x-shellscript"
                | "application/xml"
        );
    if is_text && Path::new("/usr/local/bin/bes-editor").is_file() {
        return Some(("/usr/local/bin/bes-editor".to_string(), vec![path_str]));
    }
    if (mime.starts_with("image/") || mime.starts_with("video/"))
        && Path::new("/usr/local/bin/bes-camera").is_file()
    {
        return Some(("/usr/local/bin/bes-camera".to_string(), vec![path_str]));
    }

    let mut matched = None;
    for_each_desktop_mime_handler(app_dirs, mime, path, |_, _, prog, args| {
        matched = Some((prog, args));
        true
    });
    if matched.is_some() {
        return matched;
    }

    if mime == "application/octet-stream"
        && is_probable_text_file(path)
        && Path::new("/usr/local/bin/bes-editor").is_file()
    {
        return Some(("/usr/local/bin/bes-editor".to_string(), vec![path_str]));
    }
    if Path::new("/usr/bin/gio").is_file() {
        return Some((
            "/usr/bin/gio".to_string(),
            vec!["open".to_string(), path_str],
        ));
    }
    if Path::new("/usr/bin/xdg-open").is_file() {
        return Some(("/usr/bin/xdg-open".to_string(), vec![path_str]));
    }
    if Path::new("/usr/local/bin/bes-editor").is_file() {
        return Some(("/usr/local/bin/bes-editor".to_string(), vec![path_str]));
    }
    None
}

/// Returns `true` if `path` is a regular file whose leading bytes (up to 4 KiB)
/// contain no NUL byte and are valid UTF-8 (allowing empty files such as newly created notes).
pub fn is_probable_text_file(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    let slice = &buf[..n];
    !slice.contains(&0) && std::str::from_utf8(slice).is_ok()
}

/// Resolves the default application for `path` using the active user's FreeDesktop paths.
pub fn resolve_default_app_for_path(path: &Path) -> Option<(String, Vec<String>)> {
    let home = home_dir_or_root();
    let mimeapps = vec![
        home.join(".config/mimeapps.list"),
        PathBuf::from("/etc/xdg/mimeapps.list"),
        PathBuf::from("/usr/share/applications/mimeapps.list"),
    ];
    let app_dirs = vec![
        home.join(".local/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    resolve_default_app_for_path_with(path, &mimeapps, &app_dirs)
}

/// Returns an ordered list of candidate apps for the **"Open With ▸"** submenu for `path`.
pub fn list_open_with_apps(path: &Path) -> Vec<OpenWithApp> {
    let mime = detect_mime_for_path(path);
    let path_str = path.to_string_lossy().into_owned();
    let parent_str = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string());

    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    let mut push_app = |id: &str,
                        title: &str,
                        cmd: &str,
                        args: Vec<String>,
                        icon: &str,
                        working_dir: Option<PathBuf>| {
        if seen.insert(id.to_string()) {
            apps.push(OpenWithApp {
                app_id: id.to_string(),
                title: title.to_string(),
                command: cmd.to_string(),
                args,
                icon_stem: icon.to_string(),
                working_dir,
            });
        }
    };

    if path.is_dir() {
        push_app(
            "aronnax",
            "Aronnax Files",
            "/usr/local/bin/aronnax",
            vec![path_str],
            "icon-aronnax",
            None,
        );
        // Set working_dir directly via chdir in spawn_detached_in_dir rather than building
        // a shell-interpolated command string (prevents command injection).
        push_app(
            "bes-terminal",
            "Terminal",
            "/usr/local/bin/bes-terminal",
            Vec::new(),
            "icon-terminal",
            Some(path.to_path_buf()),
        );
    } else {
        let is_media = mime.starts_with("image/") || mime.starts_with("video/");
        let mut defaults = [
            ("bes-editor", "Text Editor", "/usr/local/bin/bes-editor", "icon-editor"),
            ("bes-camera", "Camera & Media Viewer", "/usr/local/bin/bes-camera", "icon-camera"),
        ];
        if is_media {
            defaults.swap(0, 1);
        }
        for (id, title, cmd, icon) in defaults {
            push_app(id, title, cmd, vec![path_str.clone()], icon, None);
        }
        push_app(
            "aronnax",
            "Aronnax Files (Folder)",
            "/usr/local/bin/aronnax",
            vec![parent_str],
            "icon-aronnax",
            None,
        );
    }

    let home = home_dir_or_root();
    let extra_dirs = [
        home.join(".local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    for_each_desktop_mime_handler(&extra_dirs, mime, path, |stem, name, prog, args| {
        if !stem.is_empty() && !name.is_empty() {
            push_app(stem, name, &prog, args, "icon-app-generic", None);
        }
        false
    });

    apps
}
