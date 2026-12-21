//! Runtime `libweston` ABI safety guard for `libdragon_wm.so`.
//!
//! Because `dragon-wm` hooks private `libweston-13` struct offsets on `x86_64`
//! (`WestonDesktopApi`, `weston_compositor`, `weston_surface`, `weston_view`),
//! running against an unverified `libweston` major version (e.g., `libweston-12`
//! or `libweston-14`) or non-`x86_64` host could read invalid memory offsets.
//!
//! Before installing compositor hooks, this guard inspects `/proc/self/maps` for
//! the loaded `libweston-<major>.so` soname and validates architecture + major
//! ABI version. On mismatch, `libdragon_wm.so` automatically degrades to a safe
//! pass-through shim (preserving stock Weston stability) unless the operator
//! explicitly sets `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1`.

/// `libweston` major ABI version verified against `crate::abi` struct offsets.
pub const VERIFIED_LIBWESTON_MAJOR: u32 = 13;

/// Verified CPU architecture for `crate::abi` struct offsets.
pub const VERIFIED_ARCH: &str = "x86_64";

/// Environment variable allowing developers to bypass the ABI guard on new
/// `libweston` builds while updating struct offsets.
pub const ENV_ALLOW_UNVERIFIED_ABI: &str = "DRAGON_WM_ALLOW_UNVERIFIED_ABI";

/// Result of verifying the host process's `libweston` ABI compatibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WestonAbiStatus {
    /// Host matches `x86_64` + `libweston-13`.
    Verified { major: u32, soname: String },
    /// Host does not match verified ABI, but `DRAGON_WM_ALLOW_UNVERIFIED_ABI=1`
    /// explicitly authorized hook activation.
    OverrideAllowed {
        major: Option<u32>,
        soname: Option<String>,
        arch: String,
    },
    /// Host is not verified and override is off; hooks must pass straight through.
    Unsupported {
        major: Option<u32>,
        soname: Option<String>,
        arch: String,
        reason: String,
    },
}

impl WestonAbiStatus {
    /// Returns `true` when Dragon WM struct-offset hooks are authorized to run.
    pub fn is_safe(&self) -> bool {
        matches!(self, Self::Verified { .. } | Self::OverrideAllowed { .. })
    }

    /// Formats a concise single-line diagnostic suitable for Weston logs / stderr.
    pub fn summary(&self) -> String {
        match self {
            Self::Verified { major, soname } => {
                format!(
                    "ABI guard verified: {} (libweston major {} on {})",
                    soname, major, VERIFIED_ARCH
                )
            }
            Self::OverrideAllowed {
                major,
                soname,
                arch,
            } => {
                let detected = describe_detected(*major, soname.as_deref());
                format!(
                    "ABI guard bypassed via {}=1 (arch={}, detected={}; verified={} libweston-{})",
                    ENV_ALLOW_UNVERIFIED_ABI,
                    arch,
                    detected,
                    VERIFIED_ARCH,
                    VERIFIED_LIBWESTON_MAJOR
                )
            }
            Self::Unsupported { reason, .. } => reason.clone(),
        }
    }
}

fn describe_detected(major: Option<u32>, soname: Option<&str>) -> String {
    match (major, soname) {
        (Some(m), Some(s)) => format!("{} (major {})", s, m),
        (Some(m), None) => format!("major {}", m),
        _ => "none".to_string(),
    }
}

/// Extracts `(major_version, soname)` for the core `libweston-<N>.so*` shared
/// library from `/proc/self/maps` contents.
///
/// Intentionally ignores auxiliary libraries such as `libweston-desktop-13.so`
/// so only the core compositor soname is matched.
pub fn parse_libweston_major_from_maps(maps: &str) -> Option<(u32, String)> {
    for line in maps.lines() {
        for token in line.split_whitespace() {
            let basename = token.rsplit('/').next().unwrap_or(token);
            let Some(rest) = basename.strip_prefix("libweston-") else {
                continue;
            };
            let Some((major_str, _)) = rest.split_once(".so") else {
                continue;
            };
            if major_str.is_empty() || !major_str.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if let Ok(major) = major_str.parse::<u32>() {
                return Some((major, basename.to_string()));
            }
        }
    }
    None
}

/// Evaluates whether Dragon WM struct-offset hooks are safe for `(arch, detected)`.
pub fn evaluate_weston_abi(
    arch: &str,
    detected: Option<(u32, String)>,
    allow_unverified: bool,
) -> WestonAbiStatus {
    if arch == VERIFIED_ARCH {
        if let Some((major, soname)) = &detected {
            if *major == VERIFIED_LIBWESTON_MAJOR {
                return WestonAbiStatus::Verified {
                    major: *major,
                    soname: soname.clone(),
                };
            }
        }
    }

    let (major, soname) = match detected {
        Some((m, s)) => (Some(m), Some(s)),
        None => (None, None),
    };

    if allow_unverified {
        return WestonAbiStatus::OverrideAllowed {
            major,
            soname,
            arch: arch.to_string(),
        };
    }

    let detected_desc = describe_detected(major, soname.as_deref());
    let reason = format!(
        "ABI guard disabled Dragon WM hooks (safe pass-through): expected {} + libweston-{}.so, found arch={} libweston={}. Set {}=1 to force-enable.",
        VERIFIED_ARCH, VERIFIED_LIBWESTON_MAJOR, arch, detected_desc, ENV_ALLOW_UNVERIFIED_ABI
    );
    WestonAbiStatus::Unsupported {
        major,
        soname,
        arch: arch.to_string(),
        reason,
    }
}

/// Returns `true` when `DRAGON_WM_ALLOW_UNVERIFIED_ABI` is set to a truthy value.
pub fn is_abi_override_enabled() -> bool {
    std::env::var(ENV_ALLOW_UNVERIFIED_ABI)
        .ok()
        .map(|v| {
            let trimmed = v.trim();
            trimmed == "1"
                || trimmed.eq_ignore_ascii_case("true")
                || trimmed.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false)
}

/// Probes the current compositor process via `/proc/self/maps`.
pub(crate) fn probe_host_weston_abi() -> WestonAbiStatus {
    let detected = std::fs::read_to_string("/proc/self/maps")
        .ok()
        .and_then(|maps| parse_libweston_major_from_maps(&maps));
    evaluate_weston_abi(std::env::consts::ARCH, detected, is_abi_override_enabled())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_MAPS_WESTON_13: &str = "\
7f8a00100000-7f8a00140000 r-xp 00000000 08:01 101 /usr/lib/x86_64-linux-gnu/libweston-desktop-13.so.0
7f8a00200000-7f8a00280000 r-xp 00000000 08:01 102 /usr/lib/x86_64-linux-gnu/libweston-13.so.0
7f8a00300000-7f8a00320000 r-xp 00000000 08:01 103 /usr/lib/dragon/libdragon_wm.so
";

    const SAMPLE_MAPS_WESTON_14: &str = "\
7f8a00200000-7f8a00280000 r-xp 00000000 08:01 102 /usr/lib/libweston-14.so.0 (deleted)
";

    #[test]
    fn test_parse_libweston_major_matches_core_soname_only() {
        assert_eq!(
            parse_libweston_major_from_maps(SAMPLE_MAPS_WESTON_13),
            Some((13, "libweston-13.so.0".to_string()))
        );
        assert_eq!(
            parse_libweston_major_from_maps(SAMPLE_MAPS_WESTON_14),
            Some((14, "libweston-14.so.0".to_string()))
        );
        assert_eq!(
            parse_libweston_major_from_maps(
                "7f00-7f10 r-xp 0 0:0 1 /usr/lib/libweston-desktop-13.so.0\n"
            ),
            None
        );
        assert_eq!(parse_libweston_major_from_maps(""), None);
    }

    #[test]
    fn test_evaluate_weston_abi_allows_verified_and_blocks_mismatches() {
        let ok = evaluate_weston_abi("x86_64", Some((13, "libweston-13.so.0".into())), false);
        assert!(ok.is_safe());
        assert!(matches!(ok, WestonAbiStatus::Verified { major: 13, .. }));

        let old = evaluate_weston_abi("x86_64", Some((12, "libweston-12.so.0".into())), false);
        assert!(!old.is_safe());
        assert!(old.summary().contains("safe pass-through"));
        assert!(old.summary().contains("libweston-12.so.0"));

        let newer = evaluate_weston_abi("x86_64", Some((14, "libweston-14.so.0".into())), false);
        assert!(!newer.is_safe());
        assert!(matches!(
            newer,
            WestonAbiStatus::Unsupported {
                major: Some(14),
                ..
            }
        ));

        let arm = evaluate_weston_abi("aarch64", Some((13, "libweston-13.so.0".into())), false);
        assert!(!arm.is_safe());
        assert!(arm.summary().contains("arch=aarch64"));

        let missing = evaluate_weston_abi("x86_64", None, false);
        assert!(!missing.is_safe());

        let forced = evaluate_weston_abi("x86_64", Some((14, "libweston-14.so.0".into())), true);
        assert!(forced.is_safe());
        assert!(matches!(forced, WestonAbiStatus::OverrideAllowed { .. }));
        assert!(forced.summary().contains(ENV_ALLOW_UNVERIFIED_ABI));
    }
}
