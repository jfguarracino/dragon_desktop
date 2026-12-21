#!/usr/bin/env bash
# verify-dragon.sh
# Automated quality, modularity, syntax, ABI, and test verification gate for
# Dragon Desktop. Enforces the <500 lines/file limit across all .rs and .sh
# files, shell syntax checks, clippy -D warnings, and workspace unit tests.
#
# Exit codes:
#   0  All checks passed.
#   1  One or more verification assertions failed.

set -euo pipefail

readonly MAX_SOURCE_LINES=500
readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

OFFLINE_FLAG=()
SKIP_CARGO=0
FAILED=0

pass() { printf '  [OK]   %s\n' "$1"; }
fail() { printf '  [FAIL] %s\n' "$1" >&2; FAILED=1; }

usage() {
    cat << 'EOF'
Usage: verify-dragon.sh [OPTIONS]

Options:
  --offline     Pass --offline to cargo commands
  --skip-cargo  Run static file, line-count, and shell checks only
  -h, --help    Show this help message
EOF
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --offline)
                OFFLINE_FLAG=(--offline)
                shift
                ;;
            --skip-cargo)
                SKIP_CARGO=1
                shift
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            *)
                printf 'verify-dragon.sh: unknown option: %s\n' "$1" >&2
                exit 64
                ;;
        esac
    done
}

check_required_files() {
    local rel
    local required=(
        Cargo.toml
        AGENTS.md
        README.md
        docs/DEVELOPMENT_LOG.md
        docs/USER_MANUAL.md
        session/dragon.desktop
        session/dragon-session
        session/dragon-desktop-shell
        session/dragon-preview
        scripts/install.sh
        themes/light.toml
        themes/dark.toml
        themes/gtk-light.css
        themes/gtk-dark.css
        packaging/debian/control
        packaging/debian/rules
        packaging/debian/changelog
        packaging/debian/copyright
        packaging/arch/PKGBUILD
        packaging/fedora/dragon-desktop.spec
    )
    for rel in "${required[@]}"; do
        if [[ -f "${REPO_ROOT}/${rel}" ]]; then
            pass "Required file present: ${rel}"
        else
            fail "Missing required file: ${rel}"
        fi
    done
}

check_line_limits() {
    local offenders=0
    local file lines
    while IFS= read -r -d '' file; do
        lines="$(wc -l < "${file}")"
        if [[ "${lines}" -ge "${MAX_SOURCE_LINES}" ]]; then
            fail "Exceeds ${MAX_SOURCE_LINES}-line limit (${lines} lines): ${file#${REPO_ROOT}/}"
            offenders=$((offenders + 1))
        fi
    done < <(find "${REPO_ROOT}/crates" "${REPO_ROOT}/scripts" "${REPO_ROOT}/session" \
        -type f \( -name '*.rs' -o -name '*.sh' -o -name 'dragon-*' \) -print0)

    if [[ "${offenders}" -eq 0 ]]; then
        pass "All .rs and shell files are strictly under ${MAX_SOURCE_LINES} lines"
    fi
}

check_shell_scripts() {
    local bash_scripts=(
        session/dragon-session
        session/dragon-preview
        scripts/install.sh
        scripts/verify-dragon.sh
    )
    local sh_scripts=(
        session/dragon-desktop-shell
    )
    local rel
    for rel in "${bash_scripts[@]}"; do
        if bash -n "${REPO_ROOT}/${rel}"; then
            pass "bash -n clean: ${rel}"
        else
            fail "bash syntax error: ${rel}"
        fi
    done
    if bash -n "${REPO_ROOT}/packaging/arch/PKGBUILD"; then
        pass "bash -n clean: packaging/arch/PKGBUILD"
    else
        fail "bash syntax error: packaging/arch/PKGBUILD"
    fi
    if [[ -x "${REPO_ROOT}/packaging/debian/rules" ]]; then
        pass "executable bit set: packaging/debian/rules"
    else
        fail "packaging/debian/rules is not executable"
    fi
    for rel in "${sh_scripts[@]}"; do
        if sh -n "${REPO_ROOT}/${rel}"; then
            pass "sh -n clean: ${rel}"
        else
            fail "sh syntax error: ${rel}"
        fi
    done
    if command -v shellcheck >/dev/null 2>&1; then
        if shellcheck "${bash_scripts[@]/#/${REPO_ROOT}/}" "${sh_scripts[@]/#/${REPO_ROOT}/}"; then
            pass "shellcheck clean across all session and build scripts"
        else
            fail "shellcheck reported warnings or errors"
        fi
    fi
}

check_cargo_workspace() {
    if [[ "${SKIP_CARGO}" -eq 1 ]]; then
        pass "Cargo checks skipped (--skip-cargo)"
        return
    fi

    if cargo clippy --manifest-path "${REPO_ROOT}/Cargo.toml" \
        --workspace --all-targets "${OFFLINE_FLAG[@]}" -- -D warnings; then
        pass "cargo clippy --workspace --all-targets -- -D warnings (0 warnings)"
    else
        fail "cargo clippy failed"
    fi

    if cargo test --manifest-path "${REPO_ROOT}/Cargo.toml" \
        --workspace "${OFFLINE_FLAG[@]}"; then
        pass "cargo test --workspace passed"
    else
        fail "cargo test --workspace failed"
    fi
}

check_release_abi_exports() {
    local shell_so="${REPO_ROOT}/target/release/libdragon_shell.so"
    local wm_so="${REPO_ROOT}/target/release/libdragon_wm.so"
    if [[ -f "${shell_so}" ]] && command -v nm >/dev/null 2>&1; then
        if nm -D "${shell_so}" | grep -q ' wl_proxy_marshal_flags$'; then
            pass "libdragon_shell.so exports wl_proxy_marshal_flags"
        else
            fail "libdragon_shell.so missing wl_proxy_marshal_flags export"
        fi
    fi
    if [[ -f "${wm_so}" ]] && command -v nm >/dev/null 2>&1; then
        if nm -D "${wm_so}" | grep -q ' weston_compositor_add_key_binding$'; then
            pass "libdragon_wm.so exports weston_compositor_add_key_binding"
        else
            fail "libdragon_wm.so missing weston_compositor_add_key_binding export"
        fi
    fi
}

main() {
    parse_args "$@"
    printf 'Dragon Desktop Verification Suite (%s)\n' "${REPO_ROOT}"
    check_required_files
    check_line_limits
    check_shell_scripts
    check_cargo_workspace
    check_release_abi_exports

    if [[ "${FAILED}" -ne 0 ]]; then
        printf 'Verification FAILED.\n' >&2
        exit 1
    fi
    printf 'Verification PASSED.\n'
}

main "$@"
