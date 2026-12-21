#!/usr/bin/env bash
# install.sh
# Prefix- and DESTDIR-aware installer for standalone Dragon Desktop deployments.
# Never overwrites upstream /usr/bin/weston or /usr/libexec/weston-desktop-shell.
#
# Exit codes:
#   64 (E_USAGE)       Invalid flag or missing option value.
#   66 (E_NOINPUT)     Release binaries not built yet.

set -euo pipefail

readonly E_USAGE=64
readonly E_NOINPUT=66
readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PREFIX="/usr/local"
DESTDIR=""
DRY_RUN=0
CORE_ONLY=0

readonly CORE_BINS=(
    dragon-appearance
    dragon-panel
    dragon-tile
    dragon-power
    dragon-lock
    dragon-start-menu
)

readonly APPLET_BINS=(
    dragon-terminal
    dragon-audio
    dragon-network
    dragon-bluetooth
    dragon-redshift
    dragon-system-monitor
    dragon-hardware
    dragon-editor
    dragon-camera
)

readonly HOOK_LIBS=(
    libdragon_shell.so
    libdragon_wm.so
    libdragon_terminal_hook.so
)

usage() {
    cat << 'EOF'
Usage: install.sh [OPTIONS]

Install Dragon Desktop hooks, tools, themes, assets, and Wayland session entry.

Options:
  --prefix PATH   Installation prefix (default: /usr/local)
  --destdir PATH  Staging root for distro packaging (default: empty)
  --core-only     Install core DE only (skip optional dragon-applets)
  -n, --dry-run   Print install actions without writing files
  -h, --help      Show this help message
EOF
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --prefix)
                [[ $# -ge 2 ]] || { printf 'install.sh: --prefix requires a path\n' >&2; exit "${E_USAGE}"; }
                PREFIX="$2"
                shift 2
                ;;
            --destdir)
                [[ $# -ge 2 ]] || { printf 'install.sh: --destdir requires a path\n' >&2; exit "${E_USAGE}"; }
                DESTDIR="$2"
                shift 2
                ;;
            --core-only)
                CORE_ONLY=1
                shift
                ;;
            -n|--dry-run)
                DRY_RUN=1
                shift
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            *)
                printf 'install.sh: unknown option: %s\n' "$1" >&2
                usage >&2
                exit "${E_USAGE}"
                ;;
        esac
    done
}

run_cmd() {
    if [[ "${DRY_RUN}" -eq 1 ]]; then
        printf '[dry-run] %s\n' "$*"
    else
        "$@"
    fi
}

install_binary_list() {
    local src_dir="$1"
    local dst_dir="$2"
    shift 2
    local bin
    for bin in "$@"; do
        if [[ -f "${src_dir}/${bin}" ]]; then
            run_cmd install -m 0755 "${src_dir}/${bin}" "${dst_dir}/${bin}"
        fi
    done
}

main() {
    parse_args "$@"

    local rel_dir="${REPO_ROOT}/target/release"
    if [[ "${DRY_RUN}" -eq 0 && ! -f "${rel_dir}/libdragon_shell.so" ]]; then
        printf 'install.sh: release artifacts missing — run: cargo build --release --workspace\n' >&2
        exit "${E_NOINPUT}"
    fi

    local root="${DESTDIR}${PREFIX}"
    local bin_dir="${root}/bin"
    local lib_dir="${root}/lib/dragon"
    local libexec_dir="${root}/libexec"
    local share_dir="${root}/share/dragon"
    local session_dir="${DESTDIR}/usr/share/wayland-sessions"

    run_cmd mkdir -p "${bin_dir}" "${lib_dir}" "${libexec_dir}" \
        "${share_dir}/icons" "${share_dir}/backgrounds" "${share_dir}/themes" \
        "${share_dir}/layout" "${session_dir}"

    install_binary_list "${rel_dir}" "${bin_dir}" "${CORE_BINS[@]}"
    if [[ "${CORE_ONLY}" -eq 0 ]]; then
        install_binary_list "${rel_dir}" "${bin_dir}" "${APPLET_BINS[@]}"
    fi
    if [[ -f "${rel_dir}/dragon-appearance" || "${DRY_RUN}" -eq 1 ]]; then
        run_cmd ln -sf dragon-appearance "${bin_dir}/dragon-display"
        run_cmd ln -sf dragon-appearance "${bin_dir}/dragon-theme-manager"
    fi

    local lib
    for lib in "${HOOK_LIBS[@]}"; do
        if [[ -f "${rel_dir}/${lib}" || "${DRY_RUN}" -eq 1 ]]; then
            run_cmd install -m 0644 "${rel_dir}/${lib}" "${lib_dir}/${lib}"
        fi
    done

    run_cmd install -m 0755 "${REPO_ROOT}/session/dragon-session" "${bin_dir}/dragon-session"
    run_cmd install -m 0755 "${REPO_ROOT}/session/dragon-preview" "${bin_dir}/dragon-preview"
    run_cmd install -m 0755 "${REPO_ROOT}/session/dragon-desktop-shell" "${libexec_dir}/dragon-desktop-shell"
    run_cmd install -m 0644 "${REPO_ROOT}/session/dragon.desktop" "${session_dir}/dragon.desktop"

    run_cmd cp -af "${REPO_ROOT}/assets/icons/." "${share_dir}/icons/"
    run_cmd cp -af "${REPO_ROOT}/assets/backgrounds/." "${share_dir}/backgrounds/"
    run_cmd cp -af "${REPO_ROOT}/themes/." "${share_dir}/themes/"
    run_cmd cp -af "${REPO_ROOT}/layout/." "${share_dir}/layout/"

    printf 'Dragon Desktop installation complete (prefix=%s).\n' "${PREFIX}"
}

main "$@"
