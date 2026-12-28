use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Gauge, List, ListItem, Paragraph, Wrap},
    Frame,
};

use crate::config::{
    distro_name, BlockDevice, GpuProfile, InstallConfig, KernelChoice, PartitionInfo,
    PartitionMode, PRESET_KEYMAPS, PRESET_LOCALES, PRESET_TIMEZONES,
};
use crate::system::PreflightStatus;

const ACCENT: Color = Color::Rgb(122, 162, 247);
const CYAN: Color = Color::Rgb(125, 207, 255);
const GREEN: Color = Color::Rgb(158, 206, 106);
const YELLOW: Color = Color::Rgb(224, 175, 104);
const RED: Color = Color::Rgb(247, 118, 142);
const FG: Color = Color::Rgb(192, 202, 245);
const MUTED: Color = Color::Rgb(86, 95, 137);
const BG_PANEL: Color = Color::Rgb(15, 17, 26);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    Welcome,
    Disk,
    ManualPartitions,
    Kernel,
    Gpu,
    Desktop,
    SecureBoot,
    LocaleTime,
    Account,
    Summary,
    Installing,
    Done,
}

impl WizardStep {
    pub fn index(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Disk | Self::ManualPartitions => 1,
            Self::Kernel => 2,
            Self::Gpu => 3,
            Self::Desktop => 4,
            Self::SecureBoot => 5,
            Self::LocaleTime => 6,
            Self::Account => 7,
            Self::Summary => 8,
            Self::Installing | Self::Done => 9,
        }
    }
}

pub const STEP_LABELS: &[&str] = &[
    "1. Welcome",
    "2. Storage",
    "3. Kernel",
    "4. GPU Stack",
    "5. Desktop",
    "6. Secure Boot",
    "7. Locale & Time",
    "8. Account",
    "9. Review",
    "10. Install",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleField {
    Keymap,
    Locale,
    Timezone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountField {
    Hostname,
    Username,
    Password,
    ConfirmPassword,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualField {
    EfiPartition,
    RootPartition,
    FormatEfiToggle,
}

pub struct AppState {
    pub step: WizardStep,
    pub cfg: InstallConfig,
    pub preflight: PreflightStatus,
    pub disks: Vec<BlockDevice>,
    pub selected_disk_idx: usize,
    pub disk_focus_mode: bool, // false = selecting disk, true = selecting AutoExt4 vs Manual
    pub partitions: Vec<PartitionInfo>,
    pub manual_field: ManualField,
    pub manual_efi_idx: usize,
    pub manual_root_idx: usize,
    pub kernel_idx: usize,
    pub gpu_idx: usize,
    pub desktop_idx: usize,
    pub sb_idx: usize,
    pub locale_field: LocaleField,
    pub keymap_idx: usize,
    pub locale_idx: usize,
    pub timezone_idx: usize,
    pub account_field: AccountField,
    pub password_confirm: String,
    pub error_banner: Option<String>,
    // Install state
    pub install_stage: String,
    pub install_percent: u16,
    pub install_logs: Vec<String>,
    pub install_result: Option<Result<(), String>>,
    pub done_choice: usize, // 0 = Reboot, 1 = Exit to shell
    pub should_quit: bool,
    pub reboot_on_exit: bool,
}

impl AppState {
    pub fn new(cfg: InstallConfig, preflight: PreflightStatus, disks: Vec<BlockDevice>) -> Self {
        let mut s = Self {
            step: WizardStep::Welcome,
            cfg,
            preflight,
            disks,
            selected_disk_idx: 0,
            disk_focus_mode: false,
            partitions: Vec::new(),
            manual_field: ManualField::EfiPartition,
            manual_efi_idx: 0,
            manual_root_idx: 1,
            kernel_idx: 0,
            gpu_idx: 0,
            desktop_idx: 0,
            sb_idx: 0,
            locale_field: LocaleField::Keymap,
            keymap_idx: 0,
            locale_idx: 0,
            timezone_idx: 0,
            account_field: AccountField::Hostname,
            password_confirm: String::new(),
            error_banner: None,
            install_stage: "Initializing...".to_string(),
            install_percent: 0,
            install_logs: Vec::new(),
            install_result: None,
            done_choice: 0,
            should_quit: false,
            reboot_on_exit: false,
        };
        if let Some(first) = s.disks.first() {
            s.cfg.disk = first.path.clone();
        }
        s
    }

    pub fn sync_selections_to_cfg(&mut self) {
        if let Some(d) = self.disks.get(self.selected_disk_idx) {
            self.cfg.disk = d.path.clone();
        }
        self.cfg.kernel = match self.kernel_idx {
            0 => KernelChoice::LinuxZen,
            _ => KernelChoice::LinuxCachyos,
        };
        self.cfg.gpu = match self.gpu_idx {
            0 => GpuProfile::NvidiaOpen,
            1 => GpuProfile::NvidiaProprietary,
            _ => GpuProfile::AmdIntel,
        };
        self.cfg.enable_secure_boot = self.sb_idx == 0;
        self.cfg.curated_configs = self.desktop_idx == 0;
        self.cfg.keymap = PRESET_KEYMAPS[self.keymap_idx].to_string();
        self.cfg.locale = PRESET_LOCALES[self.locale_idx].to_string();
        self.cfg.timezone = PRESET_TIMEZONES[self.timezone_idx].to_string();

        if self.cfg.partition_mode == PartitionMode::Manual {
            self.cfg.manual_efi_part = self
                .partitions
                .get(self.manual_efi_idx)
                .map(|p| p.path.clone())
                .unwrap_or_default();
            self.cfg.manual_root_part = self
                .partitions
                .get(self.manual_root_idx)
                .map(|p| p.path.clone())
                .unwrap_or_default();
        }
    }
}

pub fn render(f: &mut Frame, state: &AppState) {
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(BG_PANEL)), area);

    let root_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(3),
        ])
        .split(area);

    render_header(f, root_chunks[0], state);

    let body_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(22), Constraint::Min(40)])
        .split(root_chunks[1]);

    render_sidebar(f, body_chunks[0], state);
    render_main(f, body_chunks[1], state);
    render_footer(f, root_chunks[2], state);

    if let Some(err) = &state.error_banner {
        render_error_popup(f, area, err);
    }
}

fn render_header(f: &mut Frame, area: Rect, state: &AppState) {
    let dry_badge = if state.cfg.dry_run {
        Span::styled(
            " [DRY-RUN] ",
            Style::default().fg(BG_PANEL).bg(YELLOW).add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw("")
    };

    let title = Line::from(vec![
        Span::styled(
            format!("  {} ", distro_name()),
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "System Installer  ",
            Style::default().fg(FG).add_modifier(Modifier::BOLD),
        ),
        dry_badge,
        Span::styled(
            "  |  Zero-Bloat Wayland & Gaming Arch",
            Style::default().fg(MUTED),
        ),
    ]);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(ACCENT));
    let para = Paragraph::new(title).block(block);
    f.render_widget(para, area);
}

fn render_sidebar(f: &mut Frame, area: Rect, state: &AppState) {
    let current = state.step.index();
    let items: Vec<ListItem> = STEP_LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let (prefix, style) = if i == current {
                (
                    "> ",
                    Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
                )
            } else if i < current {
                ("* ", Style::default().fg(GREEN))
            } else {
                ("  ", Style::default().fg(MUTED))
            };
            ListItem::new(Line::from(Span::styled(format!("{prefix}{label}"), style)))
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .title(" Steps ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED)),
    );
    f.render_widget(list, area);
}

fn render_footer(f: &mut Frame, area: Rect, state: &AppState) {
    let help = match state.step {
        WizardStep::Welcome => "Enter: Start  |  n: Wi-Fi Setup (net-setup)  |  r: Refresh Checks  |  q: Exit",
        WizardStep::Disk => "Up/Down: Select  |  Tab: Toggle Disk/Mode  |  Enter: Next  |  Esc: Back",
        WizardStep::ManualPartitions => "Up/Down: Change Field  |  Left/Right: Select Partition  |  c: Run cfdisk  |  Enter: Next  |  Esc: Back",
        WizardStep::Kernel
        | WizardStep::Gpu
        | WizardStep::Desktop
        | WizardStep::SecureBoot => {
            "Up/Down: Choose Option  |  Enter: Next  |  Esc: Back"
        }
        WizardStep::LocaleTime => "Up/Down: Field  |  Left/Right: Cycle Value  |  Enter: Next  |  Esc: Back",
        WizardStep::Account => "Up/Down/Tab: Switch Field  |  Type: Edit  |  Enter: Next  |  Esc: Back",
        WizardStep::Summary => "Enter / y: Begin Installation (Writes to Disk)  |  Esc: Back",
        WizardStep::Installing => "Installing... Please wait until completion.",
        WizardStep::Done => "Left/Right: Select Action  |  Enter: Confirm",
    };

    let para = Paragraph::new(Line::from(Span::styled(
        format!(" {help}"),
        Style::default().fg(FG),
    )))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED)),
    );
    f.render_widget(para, area);
}

fn render_error_popup(f: &mut Frame, area: Rect, msg: &str) {
    let popup_area = centered_rect(70, 25, area);
    f.render_widget(Clear, popup_area);
    let para = Paragraph::new(vec![
        Line::from(Span::styled(
            "Validation / Action Required",
            Style::default().fg(RED).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(msg, Style::default().fg(FG))),
        Line::from(""),
        Line::from(Span::styled(
            "Press Enter or Esc to dismiss.",
            Style::default().fg(MUTED),
        )),
    ])
    .wrap(Wrap { trim: true })
    .alignment(Alignment::Center)
    .block(
        Block::default()
            .title(" Notice ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(RED))
            .style(Style::default().bg(BG_PANEL)),
    );
    f.render_widget(para, popup_area);
}

fn render_main(f: &mut Frame, area: Rect, state: &AppState) {
    match state.step {
        WizardStep::Welcome => render_welcome(f, area, state),
        WizardStep::Disk => render_disk(f, area, state),
        WizardStep::ManualPartitions => render_manual_partitions(f, area, state),
        WizardStep::Kernel => render_radio_step(
            f,
            area,
            "Select Kernel",
            "Choose your kernel. Smart default is linux-zen for low-latency gaming & Wayland.",
            &[
                (
                    KernelChoice::LinuxZen.label(),
                    "Official Arch repo, seamless DKMS compatibility, fast boot.",
                ),
                (
                    KernelChoice::LinuxCachyos.label(),
                    "Automatically configures CachyOS repo, keyring & BORE scheduler.",
                ),
            ],
            state.kernel_idx,
        ),
        WizardStep::Gpu => render_radio_step(
            f,
            area,
            "Select GPU & Gaming Driver Profile",
            "Drivers & Vulkan 32-bit stack ONLY (no Steam/Lutris preinstalled).",
            &[
                (
                    GpuProfile::NvidiaOpen.label(),
                    "Recommended for RTX 20/30/40/50 & GTX 16-series. Enables modeset=1 fbdev=1.",
                ),
                (
                    GpuProfile::NvidiaProprietary.label(),
                    "Use for GTX 900/10-series GPUs requiring closed kernel modules.",
                ),
                (
                    GpuProfile::AmdIntel.label(),
                    "Mesa + RADV/ANV Vulkan + lib32-mesa. Strips NVIDIA-specific env vars.",
                ),
            ],
            state.gpu_idx,
        ),
        WizardStep::Desktop => render_desktop(f, area, state),
        WizardStep::SecureBoot => render_secure_boot(f, area, state),
        WizardStep::LocaleTime => render_locale_time(f, area, state),
        WizardStep::Account => render_account(f, area, state),
        WizardStep::Summary => render_summary(f, area, state),
        WizardStep::Installing => render_installing(f, area, state),
        WizardStep::Done => render_done(f, area, state),
    }
}

fn status_badge<'a>(ok: bool, yes: &'a str, no: &'a str) -> Span<'a> {
    if ok {
        Span::styled(format!("[OK] {yes}"), Style::default().fg(GREEN))
    } else {
        Span::styled(format!("[WARN] {no}"), Style::default().fg(YELLOW))
    }
}

fn render_welcome(f: &mut Frame, area: Rect, state: &AppState) {
    let pf = &state.preflight;
    let sb_span = match pf.sbctl_setup_mode {
        Some(true) => Span::styled("[OK] UEFI Setup Mode Enabled (Ready for sbctl)", Style::default().fg(GREEN)),
        Some(false) => Span::styled("[INFO] Setup Mode Disabled (Clear keys in BIOS for sbctl)", Style::default().fg(YELLOW)),
        None => Span::styled("[INFO] sbctl status unavailable", Style::default().fg(MUTED)),
    };

    let lines = vec![
        Line::from(Span::styled(
            "        /\\          ▄▀█ █▀▀ ▀█▀ █ █ █▀▀ █▀█ █▀█ █▀",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "       /  \\         █▀█ ██▄  █  █▀█ ██▄ █▀▄ █▄█ ▄█",
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "      / /\\ \\",
            Style::default().fg(ACCENT),
        )),
        Line::from(Span::styled(
            "    _/ /  \\ \\_      Arch • Hyprland • Quickshell",
            Style::default().fg(FG),
        )),
        Line::from(Span::styled(
            "   /__ \\  / __\\     Wayland • Gaming • Adaptive GTK",
            Style::default().fg(MUTED),
        )),
        Line::from(Span::styled(
            "       \\/",
            Style::default().fg(ACCENT),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("Welcome to {}!", distro_name()),
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled("Pre-flight System Checks:", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
        Line::from(vec![
            Span::raw("  Boot Mode:     "),
            status_badge(pf.is_uefi, "UEFI x86_64", "Legacy BIOS detected (systemd-boot requires UEFI!)"),
        ]),
        Line::from(vec![
            Span::raw("  Privileges:    "),
            status_badge(pf.is_root, "Running as root", "Not root (run as root or use --dry-run)"),
        ]),
        Line::from(vec![
            Span::raw("  Network:       "),
            status_badge(pf.network_online, "Online (archlinux.org reachable)", "Offline — press 'n' for Wi-Fi setup"),
        ]),
        Line::from(vec![Span::raw("  Secure Boot:   "), sb_span]),
        Line::from(""),
        Line::from(Span::styled(
            "Press Enter to continue with pre-selected smart defaults.",
            Style::default().fg(GREEN),
        )),
    ];

    let para = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" Welcome ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn render_disk(f: &mut Frame, area: Rect, state: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(6)])
        .split(area);

    let disk_items: Vec<ListItem> = if state.disks.is_empty() {
        vec![ListItem::new(Span::styled(
            "No physical disks detected!",
            Style::default().fg(RED),
        ))]
    } else {
        state
            .disks
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let mark = if i == state.selected_disk_idx { "[x]" } else { "[ ]" };
                let style = if i == state.selected_disk_idx {
                    Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(FG)
                };
                ListItem::new(Span::styled(
                    format!("{mark} {:<14} {:>7}  ({:<6}) {}", d.path, d.size, d.tran, d.model),
                    style,
                ))
            })
            .collect()
    };

    let disk_border = if !state.disk_focus_mode { ACCENT } else { MUTED };
    let disk_list = List::new(disk_items).block(
        Block::default()
            .title(" Target Disk (Tab to switch focus) ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(disk_border)),
    );
    f.render_widget(disk_list, chunks[0]);

    let modes = [PartitionMode::AutoExt4, PartitionMode::Manual];
    let mode_items: Vec<ListItem> = modes
        .iter()
        .map(|m| {
            let active = state.cfg.partition_mode == *m;
            let mark = if active { "[x]" } else { "[ ]" };
            let style = if active {
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(FG)
            };
            ListItem::new(Span::styled(format!("{mark} {}", m.label()), style))
        })
        .collect();

    let mode_border = if state.disk_focus_mode { ACCENT } else { MUTED };
    let mode_list = List::new(mode_items).block(
        Block::default()
            .title(" Partitioning Mode ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(mode_border)),
    );
    f.render_widget(mode_list, chunks[1]);
}

fn render_manual_partitions(f: &mut Frame, area: Rect, state: &AppState) {
    let efi_str = state
        .partitions
        .get(state.manual_efi_idx)
        .map(|p| format!("{} ({}, {})", p.path, p.size, p.fstype))
        .unwrap_or_else(|| "<None found — press 'c' to run cfdisk>".to_string());
    let root_str = state
        .partitions
        .get(state.manual_root_idx)
        .map(|p| format!("{} ({}, {})", p.path, p.size, p.fstype))
        .unwrap_or_else(|| "<None found — press 'c' to run cfdisk>".to_string());
    let fmt_str = if state.cfg.format_manual_efi {
        "[x] Format EFI as FAT32 (mkfs.fat -F32)"
    } else {
        "[ ] Keep existing EFI filesystem (do not format)"
    };

    let rows = [
        (ManualField::EfiPartition, "EFI System Partition (/boot):", efi_str),
        (ManualField::RootPartition, "Root Partition (/, formatted ext4):", root_str),
        (ManualField::FormatEfiToggle, "Format EFI Partition?:", fmt_str.to_string()),
    ];

    let mut lines = vec![
        Line::from(Span::styled(
            format!("Manual Partitioning on {}", state.cfg.disk),
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Press 'c' to open cfdisk, then select EFI (>=512M) and Root partitions with Left/Right.",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
    ];

    for (field, label, val) in rows {
        let selected = state.manual_field == field;
        let prefix = if selected { "> " } else { "  " };
        let style = if selected {
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{label:<38}"), style),
            Span::styled(val, Style::default().fg(GREEN)),
        ]));
    }

    let para = Paragraph::new(lines).block(
        Block::default()
            .title(" Manual Partitions ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn render_radio_step(
    f: &mut Frame,
    area: Rect,
    title: &str,
    subtitle: &str,
    options: &[(&str, &str)],
    selected_idx: usize,
) {
    let mut lines = vec![
        Line::from(Span::styled(subtitle, Style::default().fg(MUTED))),
        Line::from(""),
    ];

    for (i, (label, desc)) in options.iter().enumerate() {
        let active = i == selected_idx;
        let mark = if active { "[x]" } else { "[ ]" };
        let style = if active {
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG)
        };
        lines.push(Line::from(Span::styled(format!("{mark} {label}"), style)));
        lines.push(Line::from(Span::styled(
            format!("    {desc}"),
            Style::default().fg(MUTED),
        )));
        lines.push(Line::from(""));
    }

    let para = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(format!(" {title} "))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn render_desktop(f: &mut Frame, area: Rect, state: &AppState) {
    render_radio_step(
        f,
        area,
        "Desktop Configuration",
        "Choose how the graphical environment is configured for the installed system.",
        &[
            (
                "AetherOS Curated Configs (Recommended)",
                "Polished Quickshell + Hyprland rice: Rofi Wayland, awww wallpapers, custom perceptual palette engine (GTK2/3/4/Quickshell/Kitty), nano & nwg-look.",
            ),
            (
                "Stock Defaults",
                "Keeps the minimal /etc/skel defaults shipped with the installer.",
            ),
        ],
        state.desktop_idx,
    );
}

fn render_secure_boot(f: &mut Frame, area: Rect, state: &AppState) {
    let setup_note = match state.preflight.sbctl_setup_mode {
        Some(true) => "UEFI Setup Mode is ENABLED. Keys will be enrolled and UKI/systemd-boot signed automatically.",
        Some(false) => "WARNING: UEFI Setup Mode appears DISABLED. Key enrollment requires Setup Mode in BIOS (you can still create/sign and enroll later, or skip).",
        None => "Secure Boot uses sbctl + Unified Kernel Image (UKI) + pacman auto-sign hook.",
    };

    render_radio_step(
        f,
        area,
        "Secure Boot (sbctl)",
        setup_note,
        &[
            (
                "Enable & Sign with sbctl (Default)",
                "Runs sbctl create-keys, enroll-keys -m, signs UKI (kernel+initramfs) & systemd-boot, adds pacman hook.",
            ),
            (
                "Skip Secure Boot Setup",
                "Installs standard systemd-boot loader entries without sbctl key enrollment.",
            ),
        ],
        state.sb_idx,
    );
}

fn render_locale_time(f: &mut Frame, area: Rect, state: &AppState) {
    let rows = [
        (LocaleField::Keymap, "Console & Hyprland Keymap:", PRESET_KEYMAPS[state.keymap_idx]),
        (LocaleField::Locale, "System Locale:", PRESET_LOCALES[state.locale_idx]),
        (LocaleField::Timezone, "Timezone:", PRESET_TIMEZONES[state.timezone_idx]),
    ];

    let mut lines = vec![
        Line::from(Span::styled(
            "Use Up/Down to select a setting and Left/Right to cycle values.",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
    ];

    for (field, label, val) in rows {
        let active = state.locale_field == field;
        let prefix = if active { "> " } else { "  " };
        let style = if active {
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{label:<30}"), style),
            Span::styled(format!("< {val} >"), Style::default().fg(GREEN)),
        ]));
        lines.push(Line::from(""));
    }

    let para = Paragraph::new(lines).block(
        Block::default()
            .title(" Locale, Keyboard & Timezone ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn render_account(f: &mut Frame, area: Rect, state: &AppState) {
    let masked_pw: String = "*".repeat(state.cfg.password.chars().count());
    let masked_confirm: String = "*".repeat(state.password_confirm.chars().count());

    let fields = [
        (AccountField::Hostname, "Hostname:", state.cfg.hostname.as_str()),
        (AccountField::Username, "Username (sudo wheel):", state.cfg.username.as_str()),
        (AccountField::Password, "Password (also root):", masked_pw.as_str()),
        (AccountField::ConfirmPassword, "Confirm Password:", masked_confirm.as_str()),
    ];

    let mut lines = vec![
        Line::from(Span::styled(
            "Configure hostname and primary sudo-enabled user account.",
            Style::default().fg(MUTED),
        )),
        Line::from(""),
    ];

    for (field, label, val) in fields {
        let active = state.account_field == field;
        let prefix = if active { "> " } else { "  " };
        let cursor = if active { "_" } else { "" };
        let style = if active {
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{prefix}{label:<26}"), style),
            Span::styled(format!("{val}{cursor}"), Style::default().fg(GREEN)),
        ]));
        lines.push(Line::from(""));
    }

    let para = Paragraph::new(lines).block(
        Block::default()
            .title(" Hostname & User Account ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn render_summary(f: &mut Frame, area: Rect, state: &AppState) {
    let cfg = &state.cfg;
    let storage = match cfg.partition_mode {
        PartitionMode::AutoExt4 => format!("Auto wipe {} (1G FAT32 EFI + ext4 Root)", cfg.disk),
        PartitionMode::Manual => format!(
            "Manual (EFI={}, Root={}, FormatEFI={})",
            cfg.manual_efi_part, cfg.manual_root_part, cfg.format_manual_efi
        ),
    };

    let user_summary = format!("{} (sudo/wheel)", cfg.username);
    let lines = vec![
        Line::from(Span::styled(
            "Review Configuration Before Installing",
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        kv("Storage:", &storage),
        kv("Kernel:", cfg.kernel.label()),
        kv("GPU Stack:", cfg.gpu.label()),
        kv(
            "Secure Boot:",
            if cfg.enable_secure_boot {
                "Enabled (sbctl + UKI + pacman hook)"
            } else {
                "Skipped"
            },
        ),
        kv("Keymap:", &cfg.keymap),
        kv("Locale:", &cfg.locale),
        kv("Timezone:", &cfg.timezone),
        kv("Hostname:", &cfg.hostname),
        kv("User:", &user_summary),
        kv(
            "Desktop Configs:",
            if cfg.curated_configs {
                "AetherOS curated pack"
            } else {
                "Stock defaults"
            },
        ),
        kv("Desktop & Apps:", "Hyprland, Quickshell, Rofi, awww, aether-theme, Kitty, Mousepad, Nano, Yazi, nwg-look"),
        kv("Networking:", "iwd + systemd-networkd + systemd-resolved"),
        Line::from(""),
        Line::from(Span::styled(
            "WARNING: Proceeding will format target filesystems!",
            Style::default().fg(YELLOW).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Press Enter or 'y' to begin installation.",
            Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
        )),
    ];

    let para = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" Summary ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn kv<'a>(k: &'a str, v: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::styled(format!("  {k:<17} "), Style::default().fg(MUTED)),
        Span::styled(v, Style::default().fg(FG)),
    ])
}

fn render_installing(f: &mut Frame, area: Rect, state: &AppState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(8)])
        .split(area);

    let gauge = Gauge::default()
        .block(
            Block::default()
                .title(format!(" {} ", state.install_stage))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT)),
        )
        .gauge_style(Style::default().fg(CYAN).bg(Color::Rgb(30, 34, 48)))
        .percent(state.install_percent.min(100));
    f.render_widget(gauge, chunks[0]);

    let visible_lines = chunks[1].height.saturating_sub(2) as usize;
    let total = state.install_logs.len();
    let skip = total.saturating_sub(visible_lines);
    let log_lines: Vec<Line> = state.install_logs[skip..]
        .iter()
        .map(|l| Line::from(Span::styled(l.as_str(), Style::default().fg(FG))))
        .collect();

    let log_para = Paragraph::new(log_lines).block(
        Block::default()
            .title(" Installer Output ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(MUTED)),
    );
    f.render_widget(log_para, chunks[1]);
}

fn render_done(f: &mut Frame, area: Rect, state: &AppState) {
    let mut lines = Vec::new();
    match &state.install_result {
        Some(Ok(())) => {
            lines.push(Line::from(Span::styled(
                format!("{} installed successfully!", distro_name()),
                Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Remove your installation USB after rebooting.",
                Style::default().fg(FG),
            )));
        }
        Some(Err(err)) => {
            lines.push(Line::from(Span::styled(
                "Installation Failed",
                Style::default().fg(RED).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(err.as_str(), Style::default().fg(RED))));
        }
        None => {}
    }

    lines.push(Line::from(""));
    let opt0 = if state.done_choice == 0 {
        Span::styled("[ Reboot Now ]", Style::default().fg(BG_PANEL).bg(CYAN).add_modifier(Modifier::BOLD))
    } else {
        Span::styled("  Reboot Now  ", Style::default().fg(FG))
    };
    let opt1 = if state.done_choice == 1 {
        Span::styled("[ Exit to Shell ]", Style::default().fg(BG_PANEL).bg(CYAN).add_modifier(Modifier::BOLD))
    } else {
        Span::styled("  Exit to Shell  ", Style::default().fg(FG))
    };
    lines.push(Line::from(vec![opt0, Span::raw("    "), opt1]));

    let para = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .title(" Finished ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT)),
    );
    f.render_widget(para, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
