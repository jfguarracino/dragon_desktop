//! Debian text encoding (`iconv`), newline normalization, atomic file I/O,
//! and document telemetry for `bes-editor`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Supported plain-text character encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Iso88591,
}

impl TextEncoding {
    /// Short display label shown in the status bar and CLI output.
    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 (BOM)",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Windows1252 => "Windows-1252",
            TextEncoding::Iso88591 => "ISO-8859-1",
        }
    }

    /// Canonical Debian `iconv` charset name.
    pub fn iconv_name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16LE",
            TextEncoding::Utf16Be => "UTF-16BE",
            TextEncoding::Windows1252 => "CP1252",
            TextEncoding::Iso88591 => "ISO-8859-1",
        }
    }
}

/// Detected or selected newline convention for a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnding {
    Lf,
    Crlf,
    Cr,
}

impl LineEnding {
    /// Compact label displayed in the editor status bar.
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }

    /// Cycles between UNIX (`LF`) and Windows (`CRLF`) line endings.
    pub fn toggle(self) -> Self {
        match self {
            LineEnding::Lf => LineEnding::Crlf,
            LineEnding::Crlf | LineEnding::Cr => LineEnding::Lf,
        }
    }
}

/// Live counts displayed in the editor status bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DocumentStats {
    pub lines: usize,
    pub words: usize,
    pub chars: usize,
    pub bytes: usize,
}

/// Computes live line, word, character, and UTF-8 byte metrics for buffer contents in a single pass.
pub fn compute_stats(text: &str) -> DocumentStats {
    let bytes = text.len();
    if bytes == 0 {
        return DocumentStats {
            lines: 1,
            words: 0,
            chars: 0,
            bytes: 0,
        };
    }
    let mut lines = 1usize;
    let mut words = 0usize;
    let mut chars = 0usize;
    let mut in_word = false;
    for ch in text.chars() {
        chars += 1;
        if ch == '\n' {
            lines += 1;
        }
        if ch.is_whitespace() {
            in_word = false;
        } else if !in_word {
            in_word = true;
            words += 1;
        }
    }
    DocumentStats {
        lines,
        words,
        chars,
        bytes,
    }
}

/// Detects the dominant newline style present in `text`.
pub fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let mut cr = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    crlf += 1;
                    i += 2;
                    continue;
                }
                cr += 1;
            }
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    if crlf > 0 && crlf >= lf && crlf >= cr {
        LineEnding::Crlf
    } else if cr > 0 && cr > lf {
        LineEnding::Cr
    } else {
        LineEnding::Lf
    }
}

/// Rewrites every line break (`CRLF`, bare `CR`, or `LF`) to `sep` in a single byte-slice pass.
fn replace_line_endings(text: &str, sep: &str) -> String {
    let bytes = text.as_bytes();
    let extra = if sep.len() > 1 { bytes.len() / 16 } else { 0 };
    let mut out = String::with_capacity(bytes.len() + extra);
    let mut seg_start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let step = match bytes[i] {
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    2
                } else {
                    1
                }
            }
            b'\n' => 1,
            _ => {
                i += 1;
                continue;
            }
        };
        if i > seg_start {
            out.push_str(&text[seg_start..i]);
        }
        out.push_str(sep);
        i += step;
        seg_start = i;
    }
    if seg_start < bytes.len() {
        out.push_str(&text[seg_start..]);
    }
    out
}

/// Normalizes all line breaks (`CRLF` and bare `CR`) to `\n` for GTK buffer editing
/// using byte-slice chunk copying (single pass, zero per-character dispatch).
pub fn normalize_to_lf(text: &str) -> String {
    if !text.as_bytes().contains(&b'\r') {
        return text.to_string();
    }
    replace_line_endings(text, "\n")
}

/// Converts buffer text to the target [`LineEnding`] in a single byte-slice pass before saving.
pub fn apply_line_ending(lf_text: &str, ending: LineEnding) -> String {
    match ending {
        LineEnding::Lf => normalize_to_lf(lf_text),
        LineEnding::Crlf => replace_line_endings(lf_text, "\r\n"),
        LineEnding::Cr => replace_line_endings(lf_text, "\r"),
    }
}

/// Checks whether a Debian CLI binary exists on standard system paths.
pub fn find_debian_tool(name: &str) -> Option<PathBuf> {
    for dir in ["/usr/bin", "/bin", "/usr/sbin", "/sbin", "/usr/local/bin"] {
        let p = Path::new(dir).join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Transcodes raw bytes via Debian's `/usr/bin/iconv` utility (`from` -> `to`).
pub fn run_debian_iconv(input: &[u8], from: &str, to: &str) -> Option<Vec<u8>> {
    let iconv_bin = find_debian_tool("iconv")?;
    let mut child = Command::new(iconv_bin)
        .args(["-f", from, "-t", to])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(input).is_err() {
            let _ = child.kill();
            return None;
        }
    }
    let output = child.wait_with_output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn decode_utf16(payload: &[u8], little_endian: bool) -> String {
    let charset = if little_endian { "UTF-16LE" } else { "UTF-16BE" };
    if let Some(conv) = run_debian_iconv(payload, charset, "UTF-8") {
        if let Ok(s) = String::from_utf8(conv) {
            return s;
        }
    }
    let units: Vec<u16> = payload
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| {
            if little_endian {
                u16::from_le_bytes(c)
            } else {
                u16::from_be_bytes(c)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

fn encode_utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let (bom, charset) = if little_endian {
        (&[0xFFu8, 0xFE][..], "UTF-16LE")
    } else {
        (&[0xFEu8, 0xFF][..], "UTF-16BE")
    };
    let mut out = Vec::with_capacity(text.len() * 2 + 2);
    out.extend_from_slice(bom);
    if let Some(conv) = run_debian_iconv(text.as_bytes(), "UTF-8", charset) {
        out.extend_from_slice(&conv);
    } else {
        for u in text.encode_utf16() {
            let pair = if little_endian {
                u.to_le_bytes()
            } else {
                u.to_be_bytes()
            };
            out.extend_from_slice(&pair);
        }
    }
    out
}

/// Decodes raw file bytes into `(utf8_text, TextEncoding)` using BOM detection,
/// Debian `iconv` for legacy encodings, and pure-Rust fallback decoders.
pub fn decode_bytes(raw: &[u8]) -> (String, TextEncoding) {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        if let Ok(s) = std::str::from_utf8(&raw[3..]) {
            return (s.to_string(), TextEncoding::Utf8Bom);
        }
    }
    if raw.starts_with(&[0xFF, 0xFE]) && raw.len() >= 2 {
        return (decode_utf16(&raw[2..], true), TextEncoding::Utf16Le);
    }
    if raw.starts_with(&[0xFE, 0xFF]) && raw.len() >= 2 {
        return (decode_utf16(&raw[2..], false), TextEncoding::Utf16Be);
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return (s.to_string(), TextEncoding::Utf8);
    }

    let target_enc = if raw.iter().any(|&b| (0x80..=0x9F).contains(&b)) {
        TextEncoding::Windows1252
    } else {
        TextEncoding::Iso88591
    };
    if let Some(conv) = run_debian_iconv(raw, target_enc.iconv_name(), "UTF-8") {
        if let Ok(s) = String::from_utf8(conv) {
            return (s, target_enc);
        }
    }

    // Pure-Rust fallback: map each byte directly to its Unicode code point (ISO-8859-1).
    let fallback: String = raw.iter().map(|&b| b as char).collect();
    (fallback, TextEncoding::Iso88591)
}

/// Encodes LF-normalized UTF-8 text into raw file bytes honoring `encoding` and `ending`.
pub fn encode_text(lf_text: &str, encoding: TextEncoding, ending: LineEnding) -> Vec<u8> {
    let with_endings = apply_line_ending(lf_text, ending);
    match encoding {
        TextEncoding::Utf8 => with_endings.into_bytes(),
        TextEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(with_endings.len() + 3);
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(with_endings.as_bytes());
            out
        }
        TextEncoding::Utf16Le => encode_utf16(&with_endings, true),
        TextEncoding::Utf16Be => encode_utf16(&with_endings, false),
        TextEncoding::Windows1252 | TextEncoding::Iso88591 => {
            run_debian_iconv(with_endings.as_bytes(), "UTF-8", encoding.iconv_name())
                .unwrap_or_else(|| with_endings.into_bytes())
        }
    }
}

/// Loaded text file ready to populate an editor buffer.
#[derive(Debug, Clone)]
pub struct LoadedDocument {
    pub path: PathBuf,
    pub content_lf: String,
    pub encoding: TextEncoding,
    pub line_ending: LineEnding,
    pub modified_time: Option<SystemTime>,
    pub file_size: u64,
    pub read_only: bool,
    /// True if raw input contained NUL bytes (likely binary file warning).
    pub had_nul_bytes: bool,
}

/// Reads and decodes a text file from disk.
pub fn load_document(path: &Path) -> Result<LoadedDocument> {
    let raw = fs::read(path)
        .with_context(|| format!("Failed to read file '{}'", path.display()))?;
    let meta = fs::metadata(path).ok();
    let modified_time = meta.as_ref().and_then(|m| m.modified().ok());
    let file_size = raw.len() as u64;
    let read_only = meta
        .as_ref()
        .map(|m| m.permissions().readonly())
        .unwrap_or(false);

    let (decoded, encoding) = decode_bytes(&raw);
    let had_nul_bytes = decoded.contains('\0');
    let safe_decoded = if had_nul_bytes {
        decoded.replace('\0', "\u{FFFD}")
    } else {
        decoded
    };
    let line_ending = detect_line_ending(&safe_decoded);
    let content_lf = normalize_to_lf(&safe_decoded);

    Ok(LoadedDocument {
        path: path.to_path_buf(),
        content_lf,
        encoding,
        line_ending,
        modified_time,
        file_size,
        read_only,
        had_nul_bytes,
    })
}

/// Atomically writes `lf_text` to `path` via a sibling temporary file + `sync_all` + `rename`,
/// preventing data truncation on sudden power loss.
pub fn save_document_atomic(
    path: &Path,
    lf_text: &str,
    encoding: TextEncoding,
    ending: LineEnding,
) -> Result<(Option<SystemTime>, u64)> {
    let bytes = encode_text(lf_text, encoding, ending);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    if !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory '{}'", parent.display()))?;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.txt");
    let tmp_path = parent.join(format!(".{}.bes-editor.{}.tmp", file_name, std::process::id()));
    let existing_perms = fs::metadata(path).ok().map(|m| m.permissions());

    let write_res: Result<()> = (|| {
        let mut f = fs::File::create(&tmp_path)
            .with_context(|| format!("Failed to create temp file '{}'", tmp_path.display()))?;
        f.write_all(&bytes)
            .with_context(|| format!("Failed to write to '{}'", tmp_path.display()))?;
        f.sync_all().ok();
        if let Some(perms) = existing_perms {
            let _ = fs::set_permissions(&tmp_path, perms);
        }
        fs::rename(&tmp_path, path)
            .with_context(|| format!("Failed to replace '{}'", path.display()))?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
        // Fallback: direct overwrite when directory permissions prevent creating sibling temp files.
        fs::write(path, &bytes)
            .with_context(|| format!("Failed to write file '{}'", path.display()))?;
    }

    let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    Ok((mtime, bytes.len() as u64))
}

/// Checks whether the file on disk has been modified externally since `last_mtime`.
pub fn is_modified_externally(path: &Path, last_mtime: Option<SystemTime>) -> bool {
    let Some(prev) = last_mtime else {
        return false;
    };
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|cur| cur != prev)
        .unwrap_or(false)
}

/// Returns a concise display title for a tab (`filename.txt` or `Untitled N`).
pub fn display_tab_name(path: Option<&Path>, untitled_index: usize) -> String {
    path.and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Untitled {}", untitled_index))
}

/// Summary of available Debian backend components for `bes-editor --status` / `--json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendProbeReport {
    pub gtksourceview4_available: bool,
    pub gtksourceview_library: String,
    pub gtksourceview_data_dir_present: bool,
    pub iconv_path: Option<String>,
    pub file_tool_path: Option<String>,
    pub gio_path: Option<String>,
    pub xdg_open_path: Option<String>,
}

/// Probes the Debian runtime backend libraries and utilities installed on the system.
pub fn probe_debian_backend() -> BackendProbeReport {
    let sv_ok = crate::sourceview::is_gtksourceview_available();
    let data_dir = Path::new("/usr/share/gtksourceview-4/styles").is_dir();
    BackendProbeReport {
        gtksourceview4_available: sv_ok,
        gtksourceview_library: if sv_ok {
            "libgtksourceview-4.so.0".to_string()
        } else {
            "fallback:libgtk-3.so.0".to_string()
        },
        gtksourceview_data_dir_present: data_dir,
        iconv_path: find_debian_tool("iconv").map(|p| p.to_string_lossy().to_string()),
        file_tool_path: find_debian_tool("file").map(|p| p.to_string_lossy().to_string()),
        gio_path: find_debian_tool("gio").map(|p| p.to_string_lossy().to_string()),
        xdg_open_path: find_debian_tool("xdg-open").map(|p| p.to_string_lossy().to_string()),
    }
}
