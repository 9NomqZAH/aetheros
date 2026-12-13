use serde::{Deserialize, Serialize};

pub fn distro_name() -> &'static str {
    option_env!("AETHER_DISTRO_NAME").unwrap_or("AetherOS")
}

pub fn distro_id() -> &'static str {
    option_env!("AETHER_DISTRO_ID").unwrap_or("aetheros")
}

pub fn default_hostname() -> &'static str {
    option_env!("AETHER_DEFAULT_HOSTNAME").unwrap_or("aetheros")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KernelChoice {
    LinuxZen,
    LinuxCachyos,
}

impl KernelChoice {
    pub fn label(self) -> &'static str {
        match self {
            Self::LinuxZen => "linux-zen (Default: Low-latency desktop & gaming)",
            Self::LinuxCachyos => "linux-cachyos (CachyOS repo + BORE scheduler)",
        }
    }

    pub fn pkg_name(self) -> &'static str {
        match self {
            Self::LinuxZen => "linux-zen",
            Self::LinuxCachyos => "linux-cachyos",
        }
    }

    pub fn headers_pkg(self) -> &'static str {
        match self {
            Self::LinuxZen => "linux-zen-headers",
            Self::LinuxCachyos => "linux-cachyos-headers",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuProfile {
    NvidiaOpen,
    NvidiaProprietary,
    AmdIntel,
}

impl GpuProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::NvidiaOpen => "NVIDIA Open DKMS (RTX 20xx/16xx+ + Wayland + 32-bit Vulkan)",
            Self::NvidiaProprietary => "NVIDIA Proprietary DKMS (GTX 900/10xx + Wayland + 32-bit)",
            Self::AmdIntel => "AMD / Intel Open Source (Mesa + RADV/ANV + 32-bit Vulkan)",
        }
    }

    pub fn is_nvidia(self) -> bool {
        matches!(self, Self::NvidiaOpen | Self::NvidiaProprietary)
    }

    pub fn packages(self) -> Vec<&'static str> {
        match self {
            Self::NvidiaOpen => vec![
                "nvidia-open-dkms",
                "nvidia-utils",
                "lib32-nvidia-utils",
                "nvidia-settings",
                "egl-wayland",
                "libva-nvidia-driver",
                "mesa",
                "lib32-mesa",
                "vulkan-icd-loader",
                "lib32-vulkan-icd-loader",
                "vulkan-tools",
            ],
            Self::NvidiaProprietary => vec![
                "nvidia-dkms",
                "nvidia-utils",
                "lib32-nvidia-utils",
                "nvidia-settings",
                "egl-wayland",
                "libva-nvidia-driver",
                "mesa",
                "lib32-mesa",
                "vulkan-icd-loader",
                "lib32-vulkan-icd-loader",
                "vulkan-tools",
            ],
            Self::AmdIntel => vec![
                "mesa",
                "lib32-mesa",
                "vulkan-radeon",
                "lib32-vulkan-radeon",
                "vulkan-intel",
                "lib32-vulkan-intel",
                "vulkan-icd-loader",
                "lib32-vulkan-icd-loader",
                "vulkan-tools",
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartitionMode {
    AutoExt4,
    Manual,
}

impl PartitionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::AutoExt4 => "Automatic ext4 (Wipe disk: 1G FAT32 EFI + ext4 Root)",
            Self::Manual => "Manual Partitioning (Run cfdisk & select EFI/Root partitions)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockDevice {
    pub path: String,
    pub name: String,
    pub size: String,
    pub model: String,
    pub tran: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionInfo {
    pub path: String,
    pub size: String,
    pub fstype: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct InstallConfig {
    pub dry_run: bool,
    pub disk: String,
    pub partition_mode: PartitionMode,
    pub manual_efi_part: String,
    pub manual_root_part: String,
    pub format_manual_efi: bool,
    pub kernel: KernelChoice,
    pub gpu: GpuProfile,
    pub enable_secure_boot: bool,
    pub keymap: String,
    pub locale: String,
    pub timezone: String,
    pub hostname: String,
    pub username: String,
    pub password: String,
    pub curated_configs: bool,
}

impl Default for InstallConfig {
    fn default() -> Self {
        Self {
            dry_run: false,
            disk: String::new(),
            partition_mode: PartitionMode::AutoExt4,
            manual_efi_part: String::new(),
            manual_root_part: String::new(),
            format_manual_efi: false,
            kernel: KernelChoice::LinuxZen,
            gpu: GpuProfile::NvidiaOpen,
            enable_secure_boot: true,
            keymap: "us".to_string(),
            locale: "en_US.UTF-8".to_string(),
            timezone: "UTC".to_string(),
            hostname: default_hostname().to_string(),
            username: "aether".to_string(),
            password: String::new(),
            curated_configs: true,
        }
    }
}

pub const PRESET_KEYMAPS: &[&str] = &["us", "it", "uk", "de", "fr", "es"];
pub const PRESET_LOCALES: &[&str] = &[
    "en_US.UTF-8",
    "it_IT.UTF-8",
    "en_GB.UTF-8",
    "de_DE.UTF-8",
    "fr_FR.UTF-8",
    "es_ES.UTF-8",
];
pub const PRESET_TIMEZONES: &[&str] = &[
    "UTC",
    "Europe/Rome",
    "Europe/London",
    "Europe/Berlin",
    "America/New_York",
    "America/Los_Angeles",
    "Asia/Tokyo",
];

/// Compute partition device path from parent disk path (handles nvme/mmcblk/loop `p` suffix).
pub fn partition_path(disk: &str, number: u8) -> String {
    let needs_p = disk
        .chars()
        .last()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false);
    if needs_p {
        format!("{disk}p{number}")
    } else {
        format!("{disk}{number}")
    }
}

pub fn validate_username(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("Username cannot be empty");
    }
    if name == "root" {
        return Err("Username cannot be 'root'");
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_lowercase() && first != '_' {
        return Err("Username must start with a lowercase letter or '_'");
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return Err("Username may only contain lowercase letters, digits, '_', or '-'");
    }
    Ok(())
}

pub fn validate_hostname(host: &str) -> Result<(), &'static str> {
    if host.is_empty() || host.len() > 63 {
        return Err("Hostname must be 1..63 characters");
    }
    if host.starts_with('-') || host.ends_with('-') {
        return Err("Hostname cannot start or end with '-'");
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("Hostname may only contain ASCII letters, digits, and '-'");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_partition_path() {
        assert_eq!(partition_path("/dev/sda", 1), "/dev/sda1");
        assert_eq!(partition_path("/dev/vda", 2), "/dev/vda2");
        assert_eq!(partition_path("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
        assert_eq!(partition_path("/dev/mmcblk0", 2), "/dev/mmcblk0p2");
    }

    #[test]
    fn test_validate_username() {
        assert!(validate_username("aether").is_ok());
        assert!(validate_username("dev_01").is_ok());
        assert!(validate_username("").is_err());
        assert!(validate_username("root").is_err());
        assert!(validate_username("Admin").is_err());
        assert!(validate_username("1user").is_err());
    }

    #[test]
    fn test_validate_hostname() {
        assert!(validate_hostname("aetheros").is_ok());
        assert!(validate_hostname("arch-box-01").is_ok());
        assert!(validate_hostname("").is_err());
        assert!(validate_hostname("-bad").is_err());
        assert!(validate_hostname("bad_host").is_err());
    }
}
