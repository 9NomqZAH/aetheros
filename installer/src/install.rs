use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::Sender;

use anyhow::{bail, Context, Result};

use crate::config::{distro_id, distro_name, partition_path, InstallConfig, KernelChoice, PartitionMode};
use crate::system::{run_capture, run_logged, run_logged_with_stdin, InstallEvent};

const CACHYOS_KEY_ID: &str = "F3B607488DB35A47";

const AMD_INTEL_HYPR_ENV: &str = "\
hl.env(\"XDG_SESSION_TYPE\", \"wayland\")
hl.env(\"XDG_CURRENT_DESKTOP\", \"Hyprland\")
hl.env(\"XDG_SESSION_DESKTOP\", \"Hyprland\")
hl.env(\"QT_QPA_PLATFORM\", \"wayland;xcb\")
hl.env(\"QT_WAYLAND_DISABLE_WINDOWDECORATION\", \"1\")
hl.env(\"MOZ_ENABLE_WAYLAND\", \"1\")
hl.env(\"ELECTRON_OZONE_PLATFORM_HINT\", \"auto\")
hl.env(\"XCURSOR_SIZE\", \"24\")
";

// Replaces the content between the AETHER_GPU_ENV_BEGIN/END markers in a
// hyprland.lua file (paths are relative to /mnt).
fn rewrite_gpu_env_block(rel_hypr_path: &str, env_block: &str, dry: bool, tx: &Sender<InstallEvent>) -> Result<()> {
    let full_path = format!("/mnt{rel_hypr_path}");
    let _ = tx.send(InstallEvent::Log(format!("  rewrite GPU env block in {full_path}")));
    if dry {
        return Ok(());
    }
    let content = fs::read_to_string(&full_path)
        .with_context(|| format!("Failed reading {full_path}"))?;
    let begin = content
        .find("AETHER_GPU_ENV_BEGIN")
        .with_context(|| format!("GPU env BEGIN marker not found in {full_path}"))?;
    let begin_line_end = content[begin..]
        .find('\n')
        .map(|i| begin + i + 1)
        .unwrap_or(content.len());
    let end = content
        .find("AETHER_GPU_ENV_END")
        .with_context(|| format!("GPU env END marker not found in {full_path}"))?;
    let updated = format!("{}{}{}", &content[..begin_line_end], env_block, &content[end..]);
    fs::write(&full_path, updated)
        .with_context(|| format!("Failed writing {full_path}"))?;
    Ok(())
}

fn create_symlink(target: &Path, dst: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, dst)?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (target, dst);
        bail!("POSIX symlinks require a Unix host")
    }
}

fn stage(tx: &Sender<InstallEvent>, percent: u16, title: &str) {
    let _ = tx.send(InstallEvent::Stage {
        title: title.to_string(),
        percent,
    });
    let _ = tx.send(InstallEvent::Log(format!("\n=== [{percent}%] {title} ===")));
}

fn write_target_file(dry_run: bool, tx: &Sender<InstallEvent>, rel_path: &str, content: &str) -> Result<()> {
    let full_path = format!("/mnt{rel_path}");
    let _ = tx.send(InstallEvent::Log(format!("  write {full_path}")));
    if dry_run {
        return Ok(());
    }
    let p = Path::new(&full_path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed creating directory {}", parent.display()))?;
    }
    fs::write(p, content).with_context(|| format!("Failed writing {full_path}"))?;
    Ok(())
}

pub fn execute_install(cfg: InstallConfig, tx: Sender<InstallEvent>) {
    let res = run_pipeline(&cfg, &tx);
    match res {
        Ok(()) => {
            let _ = tx.send(InstallEvent::Stage {
                title: "Installation Complete!".to_string(),
                percent: 100,
            });
            let _ = tx.send(InstallEvent::Finished(Ok(())));
        }
        Err(err) => {
            let _ = tx.send(InstallEvent::Log(format!("\n[ERROR] {err:#}")));
            let _ = tx.send(InstallEvent::Finished(Err(format!("{err:#}"))));
        }
    }
}

fn run_pipeline(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<()> {
    let dry = cfg.dry_run;

    // 1. Partition & Format
    stage(tx, 5, "Preparing disk and filesystems");
    let (efi_part, root_part) = prepare_storage(cfg, tx)?;

    // 2. Mount partitions
    stage(tx, 15, "Mounting target filesystems");
    if !dry {
        let _ = Command::new("umount").args(["-R", "/mnt"]).status();
    }
    run_logged(tx, dry, "mount", &[&root_part, "/mnt"])?;
    run_logged(tx, dry, "mkdir", &["-p", "/mnt/boot"])?;
    run_logged(tx, dry, "mount", &[&efi_part, "/mnt/boot"])?;

    // 3. Optional CachyOS repository configuration before pacstrap
    if cfg.kernel == KernelChoice::LinuxCachyos {
        stage(tx, 22, "Configuring CachyOS repositories & keyring");
        configure_cachyos_live_repo(dry, tx)?;
    }

    // 4. Pacstrap zero-bloat base + drivers + Hyprland + minimal apps
    stage(tx, 30, "Installing zero-bloat base system via pacstrap");
    let packages = build_package_list(cfg);
    // NOTE: no -K here — an empty target keyring cannot verify package
    // signatures (chicken-and-egg with archlinux-keyring). pacstrap copies the
    // live ISO's populated keyring, which is required for signature checks.
    let mut pacstrap_args: Vec<&str> = vec!["/mnt"];
    for pkg in &packages {
        pacstrap_args.push(pkg);
    }
    run_logged(tx, dry, "pacstrap", &pacstrap_args)?;

    // 5. Generate fstab
    stage(tx, 58, "Generating /etc/fstab");
    let fstab_out = run_capture(
        dry,
        "genfstab",
        &["-U", "/mnt"],
        "# dry-run fstab\nUUID=0000-0000 / ext4 rw,relatime 0 1\n",
    )?;
    write_target_file(dry, tx, "/etc/fstab", &(fstab_out + "\n"))?;

    // 6. Copy pacman, networking, zram, sudoers, and /etc/skel dotfiles
    stage(tx, 65, "Applying system, networkd/iwd, and Hyprland dotfiles");
    copy_system_configs(cfg, tx)?;

    // 7. System localization, hostname, and initramfs
    stage(tx, 74, "Configuring timezone, locale, hostname & mkinitcpio");
    configure_system_identity_and_initramfs(cfg, &root_part, tx)?;

    // 8. User account & services
    stage(tx, 82, "Creating user account and enabling systemd services");
    configure_user_and_services(cfg, tx)?;

    // 9. Bootloader (systemd-boot)
    stage(tx, 88, "Installing systemd-boot and kernel boot entries");
    configure_systemd_boot(cfg, &root_part, tx)?;

    // 10. Optional Secure Boot (sbctl)
    if cfg.enable_secure_boot {
        stage(tx, 94, "Configuring Secure Boot keys and EFI signing (sbctl)");
        configure_secure_boot(cfg, tx)?;
    }

    // 11. Sync & clean unmount
    stage(tx, 98, "Syncing disks");
    run_logged(tx, dry, "sync", &[])?;

    Ok(())
}

fn prepare_storage(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<(String, String)> {
    let dry = cfg.dry_run;
    match cfg.partition_mode {
        PartitionMode::AutoExt4 => {
            if cfg.disk.is_empty() {
                bail!("No target disk selected");
            }
            let efi_part = partition_path(&cfg.disk, 1);
            let root_part = partition_path(&cfg.disk, 2);

            if !dry {
                let _ = Command::new("umount").args(["-R", "/mnt"]).status();
            }
            run_logged(tx, dry, "wipefs", &["-af", &cfg.disk])?;
            run_logged(tx, dry, "parted", &["-s", &cfg.disk, "mklabel", "gpt"])?;
            run_logged(
                tx,
                dry,
                "parted",
                &["-s", &cfg.disk, "mkpart", "ESP", "fat32", "1MiB", "1025MiB"],
            )?;
            run_logged(
                tx,
                dry,
                "parted",
                &["-s", &cfg.disk, "set", "1", "esp", "on"],
            )?;
            run_logged(
                tx,
                dry,
                "parted",
                &["-s", &cfg.disk, "mkpart", "root", "ext4", "1025MiB", "100%"],
            )?;
            run_logged(tx, dry, "udevadm", &["settle"])?;
            run_logged(tx, dry, "mkfs.fat", &["-F32", "-n", "EFI", &efi_part])?;
            run_logged(
                tx,
                dry,
                "mkfs.ext4",
                &["-F", "-L", "AETHER_ROOT", &root_part],
            )?;

            Ok((efi_part, root_part))
        }
        PartitionMode::Manual => {
            if cfg.manual_efi_part.is_empty() || cfg.manual_root_part.is_empty() {
                bail!("Manual mode requires both EFI and Root partitions");
            }
            if cfg.format_manual_efi {
                run_logged(
                    tx,
                    dry,
                    "mkfs.fat",
                    &["-F32", "-n", "EFI", &cfg.manual_efi_part],
                )?;
            }
            run_logged(
                tx,
                dry,
                "mkfs.ext4",
                &["-F", "-L", "AETHER_ROOT", &cfg.manual_root_part],
            )?;
            Ok((cfg.manual_efi_part.clone(), cfg.manual_root_part.clone()))
        }
    }
}

fn configure_cachyos_live_repo(dry: bool, tx: &Sender<InstallEvent>) -> Result<()> {
    run_logged(
        tx,
        dry,
        "pacman-key",
        &["--recv-keys", CACHYOS_KEY_ID, "--keyserver", "keyserver.ubuntu.com"],
    )?;
    run_logged(tx, dry, "pacman-key", &["--lsign-key", CACHYOS_KEY_ID])?;

    let mirrorlist = "\
# CachyOS Repository Mirrors
Server = https://mirror.cachyos.org/repo/$arch/$repo
Server = https://cdn77.mirror.cachyos.org/repo/$arch/$repo
Server = https://us.mirrors.cachyos.org/repo/$arch/$repo
";
    let _ = tx.send(InstallEvent::Log("  write /etc/pacman.d/cachyos-mirrorlist".to_string()));
    if !dry {
        fs::write("/etc/pacman.d/cachyos-mirrorlist", mirrorlist)
            .context("Failed writing /etc/pacman.d/cachyos-mirrorlist")?;
    }

    let cachyos_pacman = "\
# /etc/pacman.conf - AetherOS + CachyOS repositories
[options]
HoldPkg     = pacman glibc
Architecture = auto
Color
CheckSpace
ParallelDownloads = 8
VerbosePkgLists
SigLevel    = Required DatabaseOptional
LocalFileSigLevel = Optional

[cachyos]
Include = /etc/pacman.d/cachyos-mirrorlist

[core]
Include = /etc/pacman.d/mirrorlist

[extra]
Include = /etc/pacman.d/mirrorlist

[multilib]
Include = /etc/pacman.d/mirrorlist
";
    let _ = tx.send(InstallEvent::Log("  update /etc/pacman.conf with [cachyos]".to_string()));
    if !dry {
        fs::write("/etc/pacman.conf", cachyos_pacman)
            .context("Failed updating /etc/pacman.conf for CachyOS")?;
    }
    run_logged(tx, dry, "pacman", &["-Sy"])?;
    Ok(())
}

pub fn build_package_list(cfg: &InstallConfig) -> Vec<&'static str> {
    let mut pkgs = vec![
        // Base & Kernel
        "base",
        "linux-firmware",
        "amd-ucode",
        "intel-ucode",
        cfg.kernel.pkg_name(),
        cfg.kernel.headers_pkg(),
        "mkinitcpio",
        "efibootmgr",
        "dosfstools",
        "e2fsprogs",
        "sbctl",
        "sudo",
        "polkit",
        "zram-generator",
        "less",
        "which",
        "brightnessctl",
        // Minimal Networking
        "iwd",
        "systemd-resolvconf",
        // Audio & Bluetooth
        "pipewire",
        "pipewire-alsa",
        "pipewire-pulse",
        "pipewire-jack",
        "wireplumber",
        "bluez",
        "bluez-utils",
        // Wayland Compositor, Rofi, Wallpaper & Dynamic GTK Theming
        "hyprland",
        "xdg-desktop-portal-hyprland",
        "xdg-desktop-portal-gtk",
        "xorg-xwayland",
        "waybar",
        "rofi",
        "awww",
        "mako",
        "libnotify",
        "wl-clipboard",
        "hyprpolkitagent",
        "qt5-wayland",
        "qt6-wayland",
        "gtk3",
        "gtk4",
        "dconf",
        "adw-gtk-theme",
        "nwg-look",
        "python",
        "python-pip",
        "python-pillow",
        "imagemagick",
        "ttf-jetbrains-mono-nerd",
        "noto-fonts",
        // Minimal User Applications (NO compilers, NO vim/neovim, NO office)
        "kitty",
        "mousepad",
        "nano",
        "yazi",
    ];

    if cfg.kernel == KernelChoice::LinuxCachyos {
        pkgs.push("cachyos-keyring");
        pkgs.push("cachyos-mirrorlist");
    }

    // mkinitcpio requires objcopy (binutils) to assemble Unified Kernel Images for sbctl
    if cfg.enable_secure_boot {
        pkgs.push("binutils");
    }

    pkgs.extend(cfg.gpu.packages());
    pkgs
}

fn copy_system_configs(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<()> {
    let dry = cfg.dry_run;

    // Copy pacman.conf (includes multilib, and cachyos if selected)
    if !dry {
        if Path::new("/etc/pacman.conf").exists() {
            fs::copy("/etc/pacman.conf", "/mnt/etc/pacman.conf")
                .context("Failed copying /etc/pacman.conf to /mnt")?;
        }
        if Path::new("/etc/pacman.d/mirrorlist").exists() {
            fs::create_dir_all("/mnt/etc/pacman.d")?;
            fs::copy(
                "/etc/pacman.d/mirrorlist",
                "/mnt/etc/pacman.d/mirrorlist",
            )
            .context("Failed copying /etc/pacman.d/mirrorlist to /mnt")?;
        }
        if cfg.kernel == KernelChoice::LinuxCachyos
            && Path::new("/etc/pacman.d/cachyos-mirrorlist").exists()
        {
            fs::create_dir_all("/mnt/etc/pacman.d")?;
            fs::copy(
                "/etc/pacman.d/cachyos-mirrorlist",
                "/mnt/etc/pacman.d/cachyos-mirrorlist",
            )?;
        }
    }

    // Copy curated airootfs configs into /mnt
    let files_to_copy = [
        "/etc/iwd/main.conf",
        "/etc/systemd/network/20-wired.network",
        "/etc/systemd/network/25-wireless.network",
        "/etc/systemd/zram-generator.conf",
        "/etc/sudoers.d/wheel",
        "/etc/os-release",
        "/usr/local/bin/net-setup",
        "/usr/local/bin/aether-theme",
        "/usr/local/bin/aether-power",
    ];
    for path in files_to_copy {
        let _ = tx.send(InstallEvent::Log(format!("  copy {path} -> /mnt{path}")));
        if !dry && Path::new(path).exists() {
            let dst = format!("/mnt{path}");
            if let Some(parent) = Path::new(&dst).parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(path, &dst).with_context(|| format!("Failed copying {path}"))?;
        }
    }
    for bin in [
        "/mnt/usr/local/bin/net-setup",
        "/mnt/usr/local/bin/aether-theme",
        "/mnt/usr/local/bin/aether-power",
    ] {
        if !dry && Path::new(bin).exists() {
            run_logged(tx, dry, "chmod", &["755", bin])?;
        }
    }
    if !dry && Path::new("/mnt/etc/sudoers.d/wheel").exists() {
        run_logged(tx, dry, "chmod", &["440", "/mnt/etc/sudoers.d/wheel"])?;
    }

    install_pywal_target(dry, tx)?;

    // Copy /etc/skel recursively
    run_logged(tx, dry, "cp", &["-a", "/etc/skel/.", "/mnt/etc/skel/"])?;

    // Strip NVIDIA-only env vars for AMD/Intel GPUs (shipped config uses NVIDIA defaults)
    if !cfg.gpu.is_nvidia() {
        rewrite_gpu_env_block(
            "/etc/skel/.config/hypr/hyprland.lua",
            AMD_INTEL_HYPR_ENV,
            dry,
            tx,
        )?;
    }

    // Set Hyprland keyboard layout to match user's selected keymap
    if !dry {
        let hypr_path = "/mnt/etc/skel/.config/hypr/hyprland.lua";
        if Path::new(hypr_path).exists() {
            let content = fs::read_to_string(hypr_path)?;
            let updated = content.replace(
                "kb_layout    = \"us\"",
                &format!("kb_layout    = \"{}\"", cfg.keymap),
            );
            fs::write(hypr_path, updated)?;
        }
    }

    // systemd-boot automatic update pacman hook
    let boot_hook = "\
[Trigger]
Type = Package
Operation = Upgrade
Target = systemd

[Action]
Description = Updating systemd-boot EFI binaries...
When = PostTransaction
Exec = /usr/bin/bootctl update
";
    write_target_file(dry, tx, "/etc/pacman.d/hooks/95-systemd-boot.hook", boot_hook)?;

    Ok(())
}

fn configure_system_identity_and_initramfs(
    cfg: &InstallConfig,
    root_part: &str,
    tx: &Sender<InstallEvent>,
) -> Result<()> {
    let dry = cfg.dry_run;
    let zone_target = format!("/usr/share/zoneinfo/{}", cfg.timezone);

    run_logged(tx, dry, "arch-chroot", &["/mnt", "rm", "-f", "/etc/localtime"])?;
    run_logged(
        tx,
        dry,
        "arch-chroot",
        &["/mnt", "ln", "-s", &zone_target, "/etc/localtime"],
    )?;
    run_logged(tx, dry, "arch-chroot", &["/mnt", "hwclock", "--systohc"])?;

    // Locale generation
    let locale_base = cfg.locale.split_whitespace().next().unwrap_or(&cfg.locale);
    if !dry {
        let gen_path = "/mnt/etc/locale.gen";
        let current = fs::read_to_string(gen_path).unwrap_or_default();
        let needle = format!("#{locale_base} UTF-8");
        let replacement = format!("{locale_base} UTF-8");
        let mut next = if current.contains(&needle) {
            current.replace(&needle, &replacement)
        } else {
            current
        };
        if !next.contains(&replacement) {
            next.push_str(&format!("\n{replacement}\n"));
        }
        fs::write(gen_path, next)?;
    }
    run_logged(tx, dry, "arch-chroot", &["/mnt", "locale-gen"])?;
    write_target_file(dry, tx, "/etc/locale.conf", &format!("LANG={locale_base}\n"))?;
    write_target_file(
        dry,
        tx,
        "/etc/vconsole.conf",
        &format!("KEYMAP={}\n", cfg.keymap),
    )?;

    // Hostname & hosts
    write_target_file(dry, tx, "/etc/hostname", &format!("{}\n", cfg.hostname))?;
    let hosts = format!(
        "127.0.0.1   localhost\n::1         localhost\n127.0.1.1   {0}.localdomain {0}\n",
        cfg.hostname
    );
    write_target_file(dry, tx, "/etc/hosts", &hosts)?;

    // NVIDIA modprobe & mkinitcpio early module loading
    let modules = if cfg.gpu.is_nvidia() {
        write_target_file(
            dry,
            tx,
            "/etc/modprobe.d/nvidia.conf",
            "options nvidia_drm modeset=1 fbdev=1\n",
        )?;
        "MODULES=(nvidia nvidia_modeset nvidia_uvm nvidia_drm)"
    } else {
        "MODULES=()"
    };

    let mkinitcpio_conf = format!(
        "\
# Generated by {distro} installer
{modules}
BINARIES=()
FILES=()
HOOKS=(base systemd autodetect microcode modconf kms keyboard sd-vconsole block filesystems fsck)
COMPRESSION=\"zstd\"
",
        distro = distro_name()
    );
    write_target_file(dry, tx, "/etc/mkinitcpio.conf", &mkinitcpio_conf)?;

    // If Secure Boot (sbctl) is enabled, configure UKI so kernel + microcode + initramfs + cmdline
    // are signed together as a single PE binary in /boot/EFI/Linux/.
    if cfg.enable_secure_boot {
        let root_uuid = run_capture(
            dry,
            "blkid",
            &["-s", "UUID", "-o", "value", root_part],
            "00000000-0000-0000-0000-000000000000",
        )?;
        let cmdline = build_kernel_cmdline(cfg, &root_uuid);
        write_target_file(dry, tx, "/etc/kernel/cmdline", &format!("{cmdline}\n"))?;

        let kpkg = cfg.kernel.pkg_name();
        let uki_path = format!("/boot/EFI/Linux/{}-{kpkg}.efi", distro_id());
        let preset = format!(
            "\
ALL_config=\"/etc/mkinitcpio.conf\"
ALL_kver=\"/boot/vmlinuz-{kpkg}\"

PRESETS=('default')

default_image=\"/boot/initramfs-{kpkg}.img\"
default_uki=\"{uki_path}\"
default_options=\"--splash /usr/share/systemd/bootctl/splash-arch.bmp\"
"
        );
        // Note: omit splash if file doesn't exist to avoid mkinitcpio error
        let preset_clean = preset.replace(
            "default_options=\"--splash /usr/share/systemd/bootctl/splash-arch.bmp\"\n",
            "",
        );
        if !dry {
            fs::create_dir_all("/mnt/boot/EFI/Linux")?;
        }
        write_target_file(
            dry,
            tx,
            &format!("/etc/mkinitcpio.d/{kpkg}.preset"),
            &preset_clean,
        )?;
    }

    run_logged(tx, dry, "arch-chroot", &["/mnt", "mkinitcpio", "-P"])?;
    Ok(())
}

fn configure_user_and_services(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<()> {
    let dry = cfg.dry_run;

    run_logged(
        tx,
        dry,
        "arch-chroot",
        &[
            "/mnt",
            "useradd",
            "-m",
            "-G",
            "wheel,video,audio,input",
            "-s",
            "/bin/bash",
            &cfg.username,
        ],
    )?;

    // Set user and root password cleanly via chpasswd stdin
    let pass_payload = format!("{0}:{1}\nroot:{1}\n", cfg.username, cfg.password);
    run_logged_with_stdin(
        tx,
        dry,
        "arch-chroot",
        &["/mnt", "chpasswd"],
        &pass_payload,
        &format!("arch-chroot /mnt chpasswd (user '{}' + root)", cfg.username),
    )?;

    // Enable systemd-resolved stub symlink & minimal services.
    // NOTE: must be done on /mnt directly — arch-chroot bind-mounts the live
    // ISO's /etc/resolv.conf into the target, making it impossible to replace
    // from inside the chroot (rm fails EBUSY, ln fails EEXIST/same-file).
    if !dry {
        let _ = fs::remove_file("/mnt/etc/resolv.conf");
        let _ = create_symlink(
            Path::new("/run/systemd/resolve/stub-resolv.conf"),
            Path::new("/mnt/etc/resolv.conf"),
        );
    }
    run_logged(
        tx,
        dry,
        "arch-chroot",
        &[
            "/mnt",
            "systemctl",
            "enable",
            "iwd.service",
            "systemd-networkd.service",
            "systemd-resolved.service",
            "systemd-timesyncd.service",
            "bluetooth.service",
        ],
    )?;

    // Optional curated desktop config pack shipped inside the ISO
    if cfg.curated_configs {
        install_curated_configs(cfg, tx)?;
    }

    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path, dry: bool, tx: &Sender<InstallEvent>) -> Result<()> {
    if dry {
        let _ = tx.send(InstallEvent::Log(format!(
            "  [dry-run] would copy {} -> {}",
            src.display(),
            dst.display()
        )));
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &to, dry, tx)?;
        } else if ty.is_symlink() {
            let target = fs::read_link(entry.path())?;
            let _ = fs::remove_file(&to);
            create_symlink(&target, &to)?;
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

fn install_curated_configs(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<()> {
    let src = Path::new("/usr/share/aetheros/configs");
    let dst = Path::new("/mnt").join("home").join(&cfg.username);
    if !src.exists() {
        let _ = tx.send(InstallEvent::Log(
            "  [WARN] curated config pack not found in ISO, skipping".to_string(),
        ));
        return Ok(());
    }
    let _ = tx.send(InstallEvent::Log(format!(
        "  install curated desktop configs -> {}",
        dst.display()
    )));
    copy_dir_all(src, &dst, cfg.dry_run, tx)?;

    // Strip NVIDIA-only env vars for AMD/Intel GPUs (pack ships NVIDIA defaults)
    if !cfg.gpu.is_nvidia() {
        let hypr_rel = format!("/home/{}/.config/hypr/hyprland.lua", cfg.username);
        rewrite_gpu_env_block(&hypr_rel, AMD_INTEL_HYPR_ENV, cfg.dry_run, tx)?;
    }

    // Apply the user's selected keyboard layout to the curated Hyprland config
    if !cfg.dry_run {
        let hypr_path = format!("/mnt/home/{}/.config/hypr/hyprland.lua", cfg.username);
        let p = Path::new(&hypr_path);
        if p.exists() {
            let content = fs::read_to_string(p)?;
            let updated = content.replace(
                "kb_layout    = \"us\"",
                &format!("kb_layout    = \"{}\"", cfg.keymap),
            );
            fs::write(p, updated)?;
        }
    }

    // Ensure the created user owns their entire home directory & config files
    let home_in_chroot = format!("/home/{}", cfg.username);
    let owner = format!("{0}:{0}", cfg.username);
    run_logged(
        tx,
        cfg.dry_run,
        "arch-chroot",
        &["/mnt", "chown", "-R", &owner, &home_in_chroot],
    )?;
    Ok(())
}

// Runs a command but only logs a warning on failure: pywal is a nice-to-have,
// it must never abort the whole installation.
fn try_logged(tx: &Sender<InstallEvent>, dry: bool, program: &str, args: &[&str], warn: &str) {
    if let Err(e) = run_logged(tx, dry, program, args) {
        let _ = tx.send(InstallEvent::Log(format!("  [WARN] {warn}: {e}")));
    }
}

fn install_pywal_target(dry: bool, tx: &Sender<InstallEvent>) -> Result<()> {
    let _ = tx.send(InstallEvent::Log(
        "  install pywal16 into /opt/pywal16 (venv)".to_string(),
    ));
    try_logged(
        tx,
        dry,
        "arch-chroot",
        &[
            "/mnt",
            "python",
            "-m",
            "venv",
            "--system-site-packages",
            "/opt/pywal16",
        ],
        "python venv creation failed",
    );

    let staged_wheels = Path::new("/opt/aether-wheels");
    if staged_wheels.exists() && !dry {
        copy_dir_all(staged_wheels, Path::new("/mnt/tmp/aether-wheels"), dry, tx)?;
        try_logged(
            tx,
            dry,
            "arch-chroot",
            &[
                "/mnt",
                "/opt/pywal16/bin/pip",
                "install",
                "--no-deps",
                "--no-index",
                "--find-links",
                "/tmp/aether-wheels",
                "pywal16",
            ],
            "offline pywal16 wheel install failed",
        );
        let _ = fs::remove_dir_all("/mnt/tmp/aether-wheels");
    } else {
        try_logged(
            tx,
            dry,
            "arch-chroot",
            &[
                "/mnt",
                "/opt/pywal16/bin/pip",
                "install",
                "--no-deps",
                "pywal16",
            ],
            "pywal16 pip install failed (needs network)",
        );
    }

    try_logged(
        tx,
        dry,
        "arch-chroot",
        &["/mnt", "ln", "-sf", "/opt/pywal16/bin/wal", "/usr/local/bin/wal"],
        "wal symlink failed",
    );
    Ok(())
}

fn build_kernel_cmdline(cfg: &InstallConfig, root_uuid: &str) -> String {
    let mut parts = vec![
        format!("root=UUID={root_uuid}"),
        "rw".to_string(),
        "quiet".to_string(),
        "loglevel=3".to_string(),
        "systemd.show_status=auto".to_string(),
        "rd.udev.log_level=3".to_string(),
    ];
    if cfg.gpu.is_nvidia() {
        parts.push("nvidia_drm.modeset=1".to_string());
        parts.push("nvidia_drm.fbdev=1".to_string());
    }
    parts.join(" ")
}

fn configure_systemd_boot(
    cfg: &InstallConfig,
    root_part: &str,
    tx: &Sender<InstallEvent>,
) -> Result<()> {
    let dry = cfg.dry_run;
    run_logged(tx, dry, "arch-chroot", &["/mnt", "bootctl", "install"])?;

    let kpkg = cfg.kernel.pkg_name();
    let id = distro_id();
    let name = distro_name();

    let default_entry = if cfg.enable_secure_boot {
        format!("{id}-{kpkg}.efi")
    } else {
        format!("{id}.conf")
    };

    let loader_conf = format!(
        "\
default  {default_entry}
timeout  2
console-mode max
editor   no
"
    );
    write_target_file(dry, tx, "/boot/loader/loader.conf", &loader_conf)?;

    if !cfg.enable_secure_boot {
        let root_uuid = run_capture(
            dry,
            "blkid",
            &["-s", "UUID", "-o", "value", root_part],
            "00000000-0000-0000-0000-000000000000",
        )?;
        let cmdline = build_kernel_cmdline(cfg, &root_uuid);
        let entry = format!(
            "\
title   {name} ({kpkg})
linux   /vmlinuz-{kpkg}
initrd  /intel-ucode.img
initrd  /amd-ucode.img
initrd  /initramfs-{kpkg}.img
options {cmdline}
"
        );
        write_target_file(
            dry,
            tx,
            &format!("/boot/loader/entries/{id}.conf"),
            &entry,
        )?;
    }

    Ok(())
}

fn configure_secure_boot(cfg: &InstallConfig, tx: &Sender<InstallEvent>) -> Result<()> {
    let dry = cfg.dry_run;
    let kpkg = cfg.kernel.pkg_name();
    let id = distro_id();

    if cfg.kernel == KernelChoice::LinuxCachyos {
        // CachyOS keyring/mirrorlist already handled; sbctl creates keys & enrolls
    }

    run_logged(tx, dry, "arch-chroot", &["/mnt", "sbctl", "create-keys"])?;
    if let Err(err) = run_logged(
        tx,
        dry,
        "arch-chroot",
        &["/mnt", "sbctl", "enroll-keys", "-m"],
    ) {
        let _ = tx.send(InstallEvent::Log(format!(
            "  [WARN] sbctl enroll-keys -m did not complete ({err}). Ensure UEFI Setup Mode is enabled in BIOS and run 'sudo sbctl enroll-keys -m' after reboot."
        )));
    }

    let uki_rel = format!("/boot/EFI/Linux/{id}-{kpkg}.efi");
    let sign_targets = [
        "/boot/EFI/BOOT/BOOTX64.EFI",
        "/boot/EFI/systemd/systemd-bootx64.efi",
        &uki_rel,
    ];
    for target in sign_targets {
        run_logged(
            tx,
            dry,
            "arch-chroot",
            &["/mnt", "sbctl", "sign", "-s", target],
        )?;
    }

    // Ensure pacman hook re-signs all tracked EFI binaries / UKIs on kernel or systemd updates
    let sbctl_hook = "\
[Trigger]
Operation = Install
Operation = Upgrade
Type = Path
Target = usr/lib/modules/*/vmlinuz
Target = usr/lib/systemd/boot/efi/systemd-boot*.efi
Target = usr/lib/initcpio/*

[Action]
Description = Signing EFI binaries & UKIs with sbctl...
When = PostTransaction
Exec = /usr/bin/sbctl sign-all
";
    write_target_file(dry, tx, "/etc/pacman.d/hooks/99-sbctl-sign.hook", sbctl_hook)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_bloat_package_list() {
        let cfg = InstallConfig::default();
        let pkgs = build_package_list(&cfg);
        assert!(pkgs.contains(&"linux-zen"));
        assert!(pkgs.contains(&"nvidia-open-dkms"));
        assert!(pkgs.contains(&"hyprland"));
        assert!(pkgs.contains(&"rofi"));
        assert!(pkgs.contains(&"awww"));
        assert!(pkgs.contains(&"adw-gtk-theme"));
        assert!(pkgs.contains(&"nwg-look"));
        assert!(pkgs.contains(&"dconf"));
        assert!(pkgs.contains(&"python-pip"));
        assert!(pkgs.contains(&"python-pillow"));
        assert!(pkgs.contains(&"imagemagick"));
        assert!(pkgs.contains(&"kitty"));
        assert!(pkgs.contains(&"mousepad"));
        assert!(pkgs.contains(&"nano"));
        assert!(pkgs.contains(&"sbctl"));
        // Verify zero bloat exclusions and fuzzel removal
        for forbidden in [
            "fuzzel",
            "gcc",
            "clang",
            "vim",
            "neovim",
            "git",
            "steam",
            "libreoffice",
            "networkmanager",
        ] {
            assert!(
                !pkgs.contains(&forbidden),
                "Found forbidden bloat/replaced package: {forbidden}"
            );
        }
    }
}
