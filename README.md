# AetherOS

A reproducible, zero-bloat custom Arch Linux distribution tailored for **Wayland (Hyprland)**, **NVIDIA gaming**, and **developers**, built with **`archiso`** and a dedicated **Rust + Ratatui TTY TUI installer** (`aether-install`).

---

## Design Principles & Architecture

- **Zero Bloat:** Ships **only** essential firmware/drivers, PipeWire audio, Bluetooth, `iwd` + `systemd-networkd`/`systemd-resolved`, Hyprland + **Quickshell** + Rofi (`rofi`, native Wayland 2.0+) + `awww` + `adw-gtk-theme`/`nwg-look` + `python-pillow`, `kitty`, `mousepad`, `nano`, and `yazi`.
  - **No pre-installed compilers** (`gcc`, `clang`), **no** `vim`/`neovim`, **no** `git`, **no** office suites, **no** browsers, and **no** game launchers (`steam`/`lutris`). Developers install their preferred toolchain cleanly via `pacman`.
  - **Custom Pywal-Alternative Theme Engine (`aether-theme` + `palette.py`):** Uses perceptual median-cut quantization and WCAG contrast enforcement in pure Python + Pillow (zero PyPI/AUR packages) to generate a complete tonal palette (`~/.cache/aether/colors.json`, `colors.sh`, `colors-hyprland.lua`, `colors-rofi.rasi`, `colors-kitty.conf`, `colors-gtk3.css`, `colors-gtk4.css`) and live-reload Quickshell, Hyprland borders, Kitty, Rofi, and all GTK2/GTK3/GTK4 widgets simultaneously.
  - **Custom Arch-Based Identity:** Signature AetherOS ASCII crest across `/etc/issue`, `/etc/motd`, `aether-fetch`, `aether-install`, `os-release`, `lsb-release`, and boot menus.
  - Note on DKMS: When selecting `linux-zen` + `nvidia-open-dkms` or `nvidia-dkms` on the installed target, Arch's `dkms` package pulls `gcc`/`make` as transitive DKMS dependencies on the target system. The **Live ISO** itself uses prebuilt `nvidia-open` on `linux` and compiles `aether-install` on the build host so **no Rust toolchain or compilers exist inside the ISO**.
- **Centralized Branding (`distro.conf`):** Change `DISTRO_NAME`, `DISTRO_ID`, `DISTRO_ISO_LABEL`, or `DEFAULT_HOSTNAME` once in `distro.conf` and rebuild. `build.sh` propagates branding to `profiledef.sh`, `os-release`, boot menus, and the compiled `aether-install` binary.
- **Fast Boot & Secure Boot (`systemd-boot` + `sbctl`):**
  - Uses `systemd` + `systemd-boot` with `ext4` root and `zram-generator`.
  - Optional automated Secure Boot setup in `aether-install`: generates keys (`sbctl create-keys`), enrolls them with Microsoft keys (`sbctl enroll-keys -m`), builds a Unified Kernel Image (UKI) bundling kernel + microcode + initramfs + cmdline, signs the UKI and `systemd-boot` EFI binaries, and installs a `pacman` hook (`99-sbctl-sign.hook`) for automatic re-signing on updates.
- **Minimal Networking:** `iwd` (`iwctl`) + `systemd-networkd` + `systemd-resolved`, plus `net-setup` CLI/TUI helper.

---

## Repository Structure

```text
aetheros/
├── distro.conf                         # Central distro name, ID, ISO label & version config
├── build.sh                            # Automated root build script (compiles Rust installer + runs mkarchiso)
├── README.md                           # Build, QEMU/KVM testing, and USB flashing guide
├── archiso-profile/
│   ├── profiledef.sh                   # archiso metadata, zstd squashfs, bootmodes, permissions
│   ├── pacman.conf                     # Arch repos with [multilib] enabled & parallel downloads
│   ├── bootstrap_packages.x86_64       # Minimal archiso bootstrap package list
│   ├── packages.x86_64                 # Audited zero-bloat Live ISO package manifest
│   ├── efiboot/loader/                 # UEFI systemd-boot ISO entries (standard + nomodeset fallback)
│   ├── syslinux/                       # BIOS syslinux ISO boot menus
│   └── airootfs/
│       ├── etc/
│       │   ├── iwd/main.conf           # iwd config delegating DHCP/DNS to systemd-networkd/resolved
│       │   ├── mkinitcpio.conf.d/archiso.conf
│       │   ├── mkinitcpio.d/linux.preset
│       │   ├── modprobe.d/nvidia.conf  # options nvidia_drm modeset=1 fbdev=1
│       │   ├── pacman.conf             # Target/live pacman config with [multilib]
│       │   ├── skel/                   # Stock fallback dotfiles (~/.bash_profile, hypr, waybar, kitty, rofi, mako)
│       │   ├── sudoers.d/wheel
│       │   └── systemd/
│       │       ├── network/            # 20-wired.network & 25-wireless.network (DHCPv4/IPv6)
│       │       ├── system/getty@tty1.service.d/autologin.conf
│       │       └── zram-generator.conf
│       ├── root/.bash_profile          # Auto-launches aether-install on TTY1
│       └── usr/
│           ├── local/
│           │   ├── bin/
│           │   │   ├── net-setup           # Interactive Wi-Fi helper wrapping iwctl
│           │   │   ├── aether-live-session # Optional live Hyprland test session launcher
│           │   │   ├── aether-theme        # Wallpaper (awww) + perceptual theme controller
│           │   │   ├── aether-power        # Rofi session/power menu
│           │   │   └── aether-fetch        # Custom AetherOS ASCII & system info fetch
│           │   └── lib/aether/palette.py   # Custom Pywal-alternative perceptual palette engine
│           └── share/aetheros/configs/     # Curated desktop rice (Hyprland Lua, Quickshell QML, Rofi, GTK2/3/4, default wallpaper)
└── installer/
    ├── Cargo.toml                      # Rust workspace manifest (ratatui + crossterm + serde)
    └── src/
        ├── main.rs                     # Terminal lifecycle, raw mode & panic-safe TUI event loop
        ├── config.rs                   # InstallConfig, kernel/GPU/partition enums & validators
        ├── system.rs                   # lsblk JSON discovery, preflight checks & streamed command runner
        ├── install.rs                  # Disk partitioning, pacstrap, CachyOS repo, systemd-boot & sbctl
        └── ui.rs                       # Ratatui arrow-key TUI wizard & live install progress log
```

---

## Rebranding (Custom Distro Name)

Edit `distro.conf` before running `build.sh`:

```bash
DISTRO_NAME="MyOS"
DISTRO_ID="myos"
DISTRO_ISO_LABEL="MYOS"
DEFAULT_HOSTNAME="myos"
```

---

## Building the ISO (on Arch Linux)

### Prerequisites

Install `archiso` and `rust` on an Arch Linux build host:

```bash
sudo pacman -S --needed archiso rust
```

### Build

```bash
chmod +x build.sh
sudo ./build.sh --clean
```

What `build.sh` does:
1. Sources `distro.conf`.
2. Compiles `installer/` in release mode (`aether-install`) on the build host (keeping `cargo`/`rustc` out of the ISO).
3. Stages `archiso-profile/` into `work/profile/`, injects branding and compiled `aether-install`, and creates systemd service symlinks (`iwd`, `systemd-networkd`, `systemd-resolved`, `bluetooth`, `/etc/resolv.conf`).
4. Runs `mkarchiso` to produce `out/aetheros-YYYY.MM.DD-x86_64.iso`.

---

## Testing the TUI Installer Locally (Dry Run)

You can preview and test the full TUI flow safely without modifying disks using `--dry-run`:

```bash
cd installer
cargo run -- --dry-run
```

---

## Testing the ISO in QEMU / KVM (UEFI + Secure Boot)

Install QEMU and OVMF UEFI firmware on Arch Linux:

```bash
sudo pacman -S --needed qemu-desktop edk2-ovmf
```

Create a virtual disk and OVMF NVRAM copy (so Secure Boot key enrollment persists across reboots):

```bash
qemu-img create -f qcow2 aether-disk.qcow2 40G
cp /usr/share/edk2/x64/OVMF_VARS.secboot.4m.fd ./OVMF_VARS.fd
```

Boot the ISO in KVM with UEFI:

```bash
qemu-system-x86_64 \
  -enable-kvm \
  -m 4096 \
  -smp 4 \
  -cpu host \
  -machine q35 \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.secboot.4m.fd \
  -drive if=pflash,format=raw,file=./OVMF_VARS.fd \
  -drive file=aether-disk.qcow2,format=qcow2,if=virtio \
  -cdrom out/aetheros-*.iso \
  -boot d \
  -device virtio-vga-gl \
  -display gtk,gl=on \
  -nic user,model=virtio-net-pci
```

> **Tip:** To test `sbctl` enrollment in QEMU, ensure OVMF starts in Secure Boot Setup Mode (or enter OVMF Setup via `ESC` -> `Device Manager` -> `Secure Boot Configuration` -> `Reset Secure Boot Keys` to enter Setup Mode).

---

## Flashing to a USB Drive

Identify your USB device carefully (e.g., `/dev/sdX`) with `lsblk`, then write the ISO:

```bash
lsblk
sudo dd bs=4M if=out/aetheros-*.iso of=/dev/sdX status=progress oflag=sync
```

Boot from the USB drive on your target machine:
1. TTY1 automatically launches **`aether-install`**.
2. If installing over Wi-Fi, press `n` on the Welcome screen to launch **`net-setup`**, connect to your network, and return to the installer.
3. Press `Enter` through the pre-selected smart defaults (or customize Disk, Kernel `linux-zen` / `linux-cachyos`, GPU profile, Secure Boot `sbctl`, Locale, and Account).
4. Reboot into `systemd-boot`, log in on TTY1, and Hyprland starts automatically (`SUPER + Return` for `kitty`, `SUPER + Space` for `rofi`, `SUPER + W` to pick a wallpaper & regenerate Pywal/GTK/Waybar/Hyprland colors, `SUPER + X` for power menu, `SUPER + E` for `mousepad`, `SUPER + F` for `yazi`).
