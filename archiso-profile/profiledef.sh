#!/usr/bin/env bash
# shellcheck disable=SC2034

# Load central branding configuration staged alongside profiledef.sh
_PROFILE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -f "${_PROFILE_DIR}/distro.conf" ]]; then
    source "${_PROFILE_DIR}/distro.conf"
fi

iso_name="${DISTRO_ISO_NAME:-aetheros}"
iso_label="${DISTRO_ISO_LABEL:-AETHEROS}"
iso_publisher="${DISTRO_PUBLISHER:-AetherOS Project}"
iso_application="${DISTRO_APPLICATION:-AetherOS Live/Install ISO}"
iso_version="${DISTRO_VERSION:-$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y.%m.%d)}"
install_dir="arch"
buildmodes=('iso')
bootmodes=(
    'bios.syslinux.mbr'
    'bios.syslinux.eltorito'
    'uefi-x64.systemd-boot.esp'
    'uefi-x64.systemd-boot.eltorito'
)
arch="x86_64"
pacman_conf="pacman.conf"
airootfs_image_type="squashfs"
airootfs_image_tool_options=('-comp' 'zstd' '-Xcompression-level' '15' '-b' '1M')
bootstrap_tarball_compression=('zstd' '-c' '-T0' '--auto-threads=logical' '--long' '-19')
file_permissions=(
    ["/etc/shadow"]="0:0:400"
    ["/etc/gshadow"]="0:0:400"
    ["/root"]="0:0:750"
    ["/root/.bash_profile"]="0:0:755"
    ["/etc/sudoers.d"]="0:0:750"
    ["/etc/sudoers.d/wheel"]="0:0:440"
    ["/usr/local/bin/net-setup"]="0:0:755"
    ["/usr/local/bin/aether-live-session"]="0:0:755"
    ["/usr/local/bin/aether-theme"]="0:0:755"
    ["/usr/local/bin/aether-power"]="0:0:755"
    ["/usr/local/bin/aether-fetch"]="0:0:755"
    ["/usr/local/lib/aether/palette.py"]="0:0:755"
    ["/usr/local/bin/aether-install"]="0:0:755"
)
