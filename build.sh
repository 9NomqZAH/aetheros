#!/usr/bin/env bash
set -euo pipefail

# AetherOS ISO Builder
# Builds the Rust TUI installer in release mode and produces a bootable ISO via mkarchiso.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# Load central distro branding & configuration
source "${SCRIPT_DIR}/distro.conf"

PROFILE_SRC="${SCRIPT_DIR}/archiso-profile"
INSTALLER_MANIFEST="${SCRIPT_DIR}/installer/Cargo.toml"
WORK_ROOT="${SCRIPT_DIR}/work"
STAGED_PROFILE="${WORK_ROOT}/profile"
ARCHISO_WORK="${WORK_ROOT}/archiso"
OUT_DIR="${SCRIPT_DIR}/out"

log()  { printf '\033[1;36m[build]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*"; }
err()  { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; exit 1; }

cleanup() {
    # Keep out/ intact; clean temporary staged profile on exit if requested
    if [[ "${CLEAN_WORK:-0}" == "1" && -d "$WORK_ROOT" ]]; then
        rm -rf "$WORK_ROOT"
    fi
}
trap cleanup EXIT

usage() {
    cat <<EOF
Usage: sudo ./build.sh [OPTIONS]

Options:
  --clean          Remove previous work/ and out/ artifacts before building
  --skip-installer Skip compiling the Rust installer (reuse existing binary)
  --clean-work     Delete temporary work/ directory after successful build
  -h, --help       Show this help message
EOF
}

CLEAN_ALL=0
SKIP_INSTALLER=0
CLEAN_WORK=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --clean)          CLEAN_ALL=1; shift ;;
        --skip-installer) SKIP_INSTALLER=1; shift ;;
        --clean-work)     CLEAN_WORK=1; shift ;;
        -h|--help)        usage; exit 0 ;;
        *)                err "Unknown option: $1" ;;
    esac
done

# Pre-flight checks
[[ $EUID -eq 0 ]] || err "This script must be run as root (mkarchiso requires root privileges)."
command -v mkarchiso >/dev/null 2>&1 || err "mkarchiso not found. Install 'archiso' on your Arch host: pacman -S archiso"

if [[ "$CLEAN_ALL" == "1" ]]; then
    log "Cleaning work/ and out/ directories..."
    rm -rf "$WORK_ROOT" "$OUT_DIR"
fi

# Step 1: Build the Rust TUI installer (compiled on host so Rust/gcc never enter the ISO!)
INSTALLER_TARGET_DIR="${SCRIPT_DIR}/installer/target"
INSTALLER_BIN_PATH="${INSTALLER_TARGET_DIR}/release/${INSTALLER_BIN}"

if [[ "$SKIP_INSTALLER" == "0" ]]; then
    command -v cargo >/dev/null 2>&1 || err "cargo not found. Install 'rust' on your build host: pacman -Syu rust"
    log "Compiling ${INSTALLER_BIN} (release) for ${DISTRO_NAME}..."

    # Verify rustc actually executes (catches rustup with no default toolchain or partial Arch libLLVM upgrades)
    if [[ -n "${SUDO_USER:-}" ]]; then
        sudo -u "$SUDO_USER" rustc -vV >/dev/null 2>&1 || {
            sudo -u "$SUDO_USER" rustc -vV || true
            err "rustc failed to run. If using rustup: 'rustup default stable'. If using Arch 'rust' package: 'sudo pacman -Syu rust'."
        }
    else
        rustc -vV >/dev/null 2>&1 || {
            rustc -vV || true
            err "rustc failed to run. If using rustup: 'rustup default stable' (or run via sudo from your user). If using Arch 'rust' package: 'pacman -Syu rust'."
        }
    fi

    # Build as the invoking sudo user if available so cargo cache stays owned by them
    CARGO_ENV=(
        "AETHER_DISTRO_NAME=${DISTRO_NAME}"
        "AETHER_DISTRO_ID=${DISTRO_ID}"
        "AETHER_DISTRO_VERSION=${DISTRO_VERSION}"
        "AETHER_DEFAULT_HOSTNAME=${DEFAULT_HOSTNAME}"
    )
    if [[ -n "${SUDO_USER:-}" ]]; then
        sudo -u "$SUDO_USER" env "${CARGO_ENV[@]}" cargo build --release --manifest-path "$INSTALLER_MANIFEST"
    else
        env "${CARGO_ENV[@]}" cargo build --release --manifest-path "$INSTALLER_MANIFEST"
    fi
fi

[[ -x "$INSTALLER_BIN_PATH" ]] || err "Compiled installer binary not found at: $INSTALLER_BIN_PATH"

# Step 2: Stage archiso-profile into work/profile and inject central config tokens
log "Staging archiso profile into ${STAGED_PROFILE}..."
rm -rf "$STAGED_PROFILE"
mkdir -p "$STAGED_PROFILE" "$ARCHISO_WORK" "$OUT_DIR"
cp -a "${PROFILE_SRC}/." "${STAGED_PROFILE}/"

# Copy distro.conf into staged profile so profiledef.sh can source it directly
cp -f "${SCRIPT_DIR}/distro.conf" "${STAGED_PROFILE}/distro.conf"

# Install compiled Rust TUI installer into airootfs
install -Dm755 "$INSTALLER_BIN_PATH" "${STAGED_PROFILE}/airootfs/usr/local/bin/${INSTALLER_BIN}"

# Install /etc/distro-release & /etc/os-release branding inside airootfs
install -Dm644 /dev/stdin "${STAGED_PROFILE}/airootfs/etc/os-release" <<EOF
NAME="${DISTRO_NAME}"
PRETTY_NAME="${DISTRO_NAME} (Arch Linux)"
ID=${DISTRO_ID}
ID_LIKE=arch
BUILD_ID=${DISTRO_VERSION}
ANSI_COLOR="38;2;122;162;247"
HOME_URL="https://archlinux.org/"
EOF

install -Dm644 /dev/stdin "${STAGED_PROFILE}/airootfs/etc/lsb-release" <<EOF
DISTRIB_ID="${DISTRO_NAME}"
DISTRIB_RELEASE="${DISTRO_VERSION}"
DISTRIB_DESCRIPTION="${DISTRO_NAME} (Zero-Bloat Arch Linux)"
EOF

install -Dm644 /dev/stdin "${STAGED_PROFILE}/airootfs/etc/hostname" <<EOF
${DEFAULT_HOSTNAME}
EOF

# Substitute template placeholders across bootloader/syslinux/efiboot/issue configs
TEMPLATE_FILES=(
    "${STAGED_PROFILE}/airootfs/etc/issue"
    "${STAGED_PROFILE}/airootfs/etc/motd"
    "${STAGED_PROFILE}/efiboot/loader/loader.conf"
    "${STAGED_PROFILE}/efiboot/loader/entries/01-archiso-x86_64-linux.conf"
    "${STAGED_PROFILE}/efiboot/loader/entries/02-archiso-x86_64-nomodeset.conf"
    "${STAGED_PROFILE}/syslinux/archiso_sys-linux.cfg"
    "${STAGED_PROFILE}/syslinux/archiso_head.cfg"
    "${STAGED_PROFILE}/grub/grub.cfg"
)

for tf in "${TEMPLATE_FILES[@]}"; do
    if [[ -f "$tf" ]]; then
        sed -i \
            -e "s|__DISTRO_NAME__|${DISTRO_NAME}|g" \
            -e "s|__DISTRO_ID__|${DISTRO_ID}|g" \
            -e "s|__DISTRO_ISO_LABEL__|${DISTRO_ISO_LABEL}|g" \
            -e "s|__DISTRO_VERSION__|${DISTRO_VERSION}|g" \
            -e "s|__INSTALLER_BIN__|${INSTALLER_BIN}|g" \
            "$tf"
    fi
done

# Ensure script permissions inside airootfs
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/bin/net-setup" || true
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/bin/aether-live-session" || true
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/bin/aether-theme" || true
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/bin/aether-power" || true
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/bin/aether-fetch" || true
chmod 755 "${STAGED_PROFILE}/airootfs/usr/local/lib/aether/palette.py" || true
chmod 755 "${STAGED_PROFILE}/airootfs/root/.bash_profile" || true

# Create systemd service symlinks & stub resolv.conf cleanly on Linux build host
mkdir -p "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants"
mkdir -p "${STAGED_PROFILE}/airootfs/etc/systemd/system/network-online.target.wants"
mkdir -p "${STAGED_PROFILE}/airootfs/etc/systemd/system/sockets.target.wants"

ln -sf /usr/lib/systemd/system/iwd.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/iwd.service"
ln -sf /usr/lib/systemd/system/systemd-networkd.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/systemd-networkd.service"
ln -sf /usr/lib/systemd/system/systemd-networkd-wait-online.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/network-online.target.wants/systemd-networkd-wait-online.service"
ln -sf /usr/lib/systemd/system/systemd-resolved.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/systemd-resolved.service"
ln -sf /usr/lib/systemd/system/systemd-timesyncd.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/systemd-timesyncd.service"

# Populate the pacman keyring at boot (squashfs is read-only, so gnupg lives on tmpfs)
ln -sf ../pacman-init.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/pacman-init.service"

# Mask systemd-firstboot in the live environment: it would otherwise prompt for
# timezone/locale on the console before the TUI installer autostarts.
ln -sf /dev/null "${STAGED_PROFILE}/airootfs/etc/systemd/system/systemd-firstboot.service"
ln -sf /usr/lib/systemd/system/bluetooth.service "${STAGED_PROFILE}/airootfs/etc/systemd/system/multi-user.target.wants/bluetooth.service"
ln -sf /usr/lib/systemd/system/systemd-networkd.socket "${STAGED_PROFILE}/airootfs/etc/systemd/system/sockets.target.wants/systemd-networkd.socket"
ln -sf /run/systemd/resolve/stub-resolv.conf "${STAGED_PROFILE}/airootfs/etc/resolv.conf"

# Step 3: Run mkarchiso
log "Building ${DISTRO_NAME} ISO with mkarchiso..."
mkarchiso -v -w "$ARCHISO_WORK" -o "$OUT_DIR" "$STAGED_PROFILE"

log "Build complete! Output ISO(s) in ${OUT_DIR}:"
ls -lh "$OUT_DIR"/*.iso
