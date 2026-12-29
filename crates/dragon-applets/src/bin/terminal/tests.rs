use super::config::{
    besos_ansi_palette, build_terminal_css, detect_preferred_shell, resolve_launch_argv,
    resolve_terminal_bg_hex, TerminalConfig,
};
use super::vte::{probe_debian_backend, GdkRGBA};
use super::Cli;
use dragon_ui::theme_model::BesTheme;
use clap::Parser;
use std::path::PathBuf;

#[test]
fn test_resolve_launch_argv_supports_shell_command_and_bash_default() {
    let def = resolve_launch_argv(None, &[]);
    assert_eq!(def.len(), 1);
    assert!(
        def[0].ends_with("/bash") || def[0].ends_with("/sh"),
        "unexpected default shell: {:?}",
        def
    );

    let sh = resolve_launch_argv(Some("/usr/local/bin/welcome-wizard.sh --live"), &[]);
    assert_eq!(sh, vec!["/usr/local/bin/welcome-wizard.sh", "--live"]);

    let cmd = resolve_launch_argv(
        Some("/bin/bash"),
        &["fastfetch".to_string(), "--pipe".to_string()],
    );
    assert_eq!(cmd, vec!["fastfetch", "--pipe"]);
}

#[test]
fn test_terminal_colors_and_css_enforce_solid_opaque_interior_across_all_themes() {
    let cfg = TerminalConfig::default();
    assert!((cfg.opacity - 1.0).abs() < 1e-6);

    let sl = BesTheme::solid_light();
    let sd = BesTheme::solid_dark();
    let gl = BesTheme::glass_light();
    let gd = BesTheme::glass_dark();

    assert_eq!(resolve_terminal_bg_hex(&sl, &cfg), "#1A1F26");
    assert_eq!(resolve_terminal_bg_hex(&gl, &cfg), "#1A1F26");
    assert_eq!(resolve_terminal_bg_hex(&sd, &cfg), "#14181E");
    assert_eq!(resolve_terminal_bg_hex(&gd, &cfg), "#14181E");

    let rgba_light = GdkRGBA::from_hex(&resolve_terminal_bg_hex(&sl, &cfg), 1.0);
    assert!((rgba_light.alpha - 1.0).abs() < 1e-6);
    assert_eq!(besos_ansi_palette(false).len(), 16);
    assert_eq!(besos_ansi_palette(true).len(), 16);

    let css_sl = build_terminal_css(&sl, &cfg);
    let css_sd = build_terminal_css(&sd, &cfg);
    let css_gl = build_terminal_css(&gl, &cfg);
    let css_gd = build_terminal_css(&gd, &cfg);
    assert!(css_sl.contains("background-color: #1A1F26;"));
    assert!(css_sd.contains("background-color: #14181E;"));
    assert!(css_sl.contains(".bes-term-body"));
    assert!(css_sd.contains(".bes-term-notebook"));
    // Top-level window must inherit CSD theme alpha so Wayland Glass headerbars have no 12x12 corner flaps.
    assert!(!css_gl.contains("window.bes-term-window"));
    assert!(!css_gd.contains("window.bes-term-window"));
}

#[test]
fn test_debian_backend_probe_finds_bash_and_vte_on_host() {
    let shell = detect_preferred_shell();
    assert!(shell.ends_with("/bash"), "expected GNU bash on host, got {shell}");
    let rep = probe_debian_backend();
    // On Debian/Ubuntu hosts (including GitHub CI) with libvte-2.91-0 installed, dlopen must succeed cleanly.
    let vte_so_present = [
        "/usr/lib/x86_64-linux-gnu/libvte-2.91.so.0",
        "/lib/x86_64-linux-gnu/libvte-2.91.so.0",
        "/usr/lib/libvte-2.91.so.0",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).exists());
    if vte_so_present {
        assert!(rep.vte_available, "expected libvte-2.91.so.0 on host: {:?}", rep);
        assert!(rep.vte_library.contains("libvte-2.91.so.0"));
    }
}

#[test]
fn test_cli_parses_working_directory_and_hyphenated_command_flags() {
    let parsed = Cli::try_parse_from([
        "bes-terminal",
        "--working-directory",
        "/tmp",
        "-e",
        "/bin/bash",
        "-c",
        "pwd",
    ])
    .expect("bes-terminal CLI should accept hyphenated args after -e");
    assert_eq!(parsed.working_directory, Some(PathBuf::from("/tmp")));
    assert_eq!(parsed.command, vec!["/bin/bash", "-c", "pwd"]);
}
