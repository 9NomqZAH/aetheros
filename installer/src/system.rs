use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::config::{BlockDevice, PartitionInfo};

#[derive(Debug, Clone)]
pub struct PreflightStatus {
    pub is_uefi: bool,
    pub is_root: bool,
    pub network_online: bool,
    pub sbctl_setup_mode: Option<bool>,
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    Stage { title: String, percent: u16 },
    Log(String),
    Finished(Result<(), String>),
}

pub fn probe_preflight(dry_run: bool) -> PreflightStatus {
    if dry_run {
        return PreflightStatus {
            is_uefi: true,
            is_root: true,
            network_online: true,
            sbctl_setup_mode: Some(true),
        };
    }

    let is_uefi = Path::new("/sys/firmware/efi/efivars").exists();
    let is_root = Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false);

    let network_online = check_network();
    let sbctl_setup_mode = check_sbctl_setup_mode();

    PreflightStatus {
        is_uefi,
        is_root,
        network_online,
        sbctl_setup_mode,
    }
}

pub fn check_network() -> bool {
    // Quick check via ip route + DNS/TCP or ping to archlinux.org
    Command::new("ping")
        .args(["-c", "1", "-W", "2", "archlinux.org"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn check_sbctl_setup_mode() -> Option<bool> {
    let out = Command::new("sbctl").arg("status").output().ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("setup mode") {
            if lower.contains("enabled") {
                return Some(true);
            }
            if lower.contains("disabled") {
                return Some(false);
            }
        }
    }
    None
}

#[derive(Deserialize)]
struct LsblkOutput {
    blockdevices: Vec<LsblkEntry>,
}

#[derive(Deserialize)]
struct LsblkEntry {
    name: String,
    path: Option<String>,
    size: Option<String>,
    model: Option<String>,
    #[serde(rename = "type")]
    dev_type: Option<String>,
    tran: Option<String>,
    fstype: Option<String>,
    label: Option<String>,
    #[serde(default)]
    children: Vec<LsblkEntry>,
}

pub fn list_disks(dry_run: bool) -> Result<Vec<BlockDevice>> {
    if dry_run {
        return Ok(vec![
            BlockDevice {
                path: "/dev/nvme0n1".to_string(),
                name: "nvme0n1".to_string(),
                size: "1.0T".to_string(),
                model: "Samsung SSD 990 PRO (Dry-Run)".to_string(),
                tran: "nvme".to_string(),
            },
            BlockDevice {
                path: "/dev/vda".to_string(),
                name: "vda".to_string(),
                size: "64G".to_string(),
                model: "QEMU VirtIO Disk (Dry-Run)".to_string(),
                tran: "virtio".to_string(),
            },
        ]);
    }

    let out = Command::new("lsblk")
        .args(["-J", "-d", "-o", "NAME,PATH,SIZE,MODEL,TYPE,TRAN"])
        .output()
        .context("Failed to execute lsblk")?;

    if !out.status.success() {
        bail!("lsblk exited with status {}", out.status);
    }

    let parsed: LsblkOutput =
        serde_json::from_slice(&out.stdout).context("Failed to parse lsblk JSON output")?;

    let disks = parsed
        .blockdevices
        .into_iter()
        .filter(|d| d.dev_type.as_deref() == Some("disk"))
        .filter(|d| !d.name.starts_with("loop") && !d.name.starts_with("zram"))
        .map(|d| {
            let path = d.path.unwrap_or_else(|| format!("/dev/{}", d.name));
            BlockDevice {
                path,
                name: d.name,
                size: d.size.unwrap_or_else(|| "?".to_string()),
                model: d
                    .model
                    .map(|m| m.trim().to_string())
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| "Unknown".to_string()),
                tran: d.tran.unwrap_or_else(|| "-".to_string()),
            }
        })
        .collect();

    Ok(disks)
}

pub fn list_partitions(disk_path: &str, dry_run: bool) -> Result<Vec<PartitionInfo>> {
    if dry_run {
        return Ok(vec![
            PartitionInfo {
                path: format!("{disk_path}1"),
                size: "1G".to_string(),
                fstype: "vfat".to_string(),
                label: "EFI".to_string(),
            },
            PartitionInfo {
                path: format!("{disk_path}2"),
                size: "63G".to_string(),
                fstype: "ext4".to_string(),
                label: "ROOT".to_string(),
            },
        ]);
    }

    let out = Command::new("lsblk")
        .args(["-J", "-o", "NAME,PATH,SIZE,TYPE,FSTYPE,LABEL", disk_path])
        .output()
        .context("Failed to list partitions with lsblk")?;

    if !out.status.success() {
        bail!("lsblk failed on {disk_path}");
    }

    let parsed: LsblkOutput =
        serde_json::from_slice(&out.stdout).context("Failed to parse lsblk partition JSON")?;

    let mut parts = Vec::new();
    for dev in parsed.blockdevices {
        for child in dev.children {
            if child.dev_type.as_deref() == Some("part") {
                let path = child
                    .path
                    .unwrap_or_else(|| format!("/dev/{}", child.name));
                parts.push(PartitionInfo {
                    path,
                    size: child.size.unwrap_or_else(|| "?".to_string()),
                    fstype: child.fstype.unwrap_or_else(|| "unformatted".to_string()),
                    label: child.label.unwrap_or_default(),
                });
            }
        }
    }

    Ok(parts)
}

pub fn run_logged(
    tx: &Sender<InstallEvent>,
    dry_run: bool,
    program: &str,
    args: &[&str],
) -> Result<()> {
    let cmdline = format!("$ {} {}", program, args.join(" "));
    let _ = tx.send(InstallEvent::Log(cmdline));

    if dry_run {
        let _ = tx.send(InstallEvent::Log("  [dry-run] skipped execution".to_string()));
        return Ok(());
    }

    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Failed to spawn '{program}'"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_out = tx.clone();
    let out_handle = std::thread::spawn(move || {
        if let Some(out) = stdout {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_out.send(InstallEvent::Log(format!("  {line}")));
            }
        }
    });

    let tx_err = tx.clone();
    let err_handle = std::thread::spawn(move || {
        if let Some(err) = stderr {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                let _ = tx_err.send(InstallEvent::Log(format!("  [stderr] {line}")));
            }
        }
    });

    let status = child
        .wait()
        .with_context(|| format!("Failed waiting for '{program}'"))?;
    let _ = out_handle.join();
    let _ = err_handle.join();

    if !status.success() {
        bail!("Command '{program}' failed with exit status {status}");
    }
    Ok(())
}

pub fn run_logged_with_stdin(
    tx: &Sender<InstallEvent>,
    dry_run: bool,
    program: &str,
    args: &[&str],
    stdin_data: &str,
    log_label: &str,
) -> Result<()> {
    let _ = tx.send(InstallEvent::Log(format!("$ {log_label}")));
    if dry_run {
        let _ = tx.send(InstallEvent::Log("  [dry-run] skipped execution".to_string()));
        return Ok(());
    }

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Failed to spawn '{program}'"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_data.as_bytes())
            .context("Failed writing stdin to child process")?;
    }

    let out = child
        .wait_with_output()
        .with_context(|| format!("Failed waiting for '{program}'"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Command '{program}' failed: {err}");
    }
    Ok(())
}

pub fn run_capture(dry_run: bool, program: &str, args: &[&str], fallback: &str) -> Result<String> {
    if dry_run {
        return Ok(fallback.to_string());
    }
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("Failed to run '{program}'"))?;
    if !out.status.success() {
        bail!("Command '{program}' failed with status {}", out.status);
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
