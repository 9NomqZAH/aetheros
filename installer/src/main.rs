mod config;
mod install;
mod system;
mod ui;

use std::io;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

use config::{
    validate_hostname, validate_username, InstallConfig, PartitionMode, PRESET_KEYMAPS,
    PRESET_LOCALES, PRESET_TIMEZONES,
};
use install::execute_install;
use system::{list_disks, list_partitions, probe_preflight, InstallEvent};
use ui::{
    render, AccountField, AppState, LocaleField, ManualField, WizardStep,
};

fn main() -> Result<()> {
    let dry_run = std::env::args().any(|a| a == "--dry-run");
    let mut cfg = InstallConfig::default();
    cfg.dry_run = dry_run;

    let preflight = probe_preflight(dry_run);
    let disks = list_disks(dry_run).unwrap_or_default();
    let mut state = AppState::new(cfg, preflight, disks);

    // Ensure terminal is cleanly restored even if a panic occurs
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        original_hook(info);
    }));

    let mut terminal = init_terminal()?;
    let run_res = run_event_loop(&mut terminal, &mut state);
    restore_terminal()?;

    if state.reboot_on_exit && !state.cfg.dry_run {
        let _ = Command::new("systemctl").arg("reboot").status();
    }

    run_res
}

fn init_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn suspend_for_command(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    program: &str,
    args: &[&str],
) -> Result<()> {
    restore_terminal()?;
    let _ = Command::new(program).args(args).status();
    *terminal = init_terminal()?;
    Ok(())
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut AppState,
) -> Result<()> {
    let mut install_rx: Option<mpsc::Receiver<InstallEvent>> = None;

    while !state.should_quit {
        if let Some(rx) = &install_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    InstallEvent::Stage { title, percent } => {
                        state.install_stage = title;
                        state.install_percent = percent;
                    }
                    InstallEvent::Log(line) => {
                        state.install_logs.push(line);
                        if state.install_logs.len() > 2000 {
                            state.install_logs.drain(0..500);
                        }
                    }
                    InstallEvent::Finished(res) => {
                        state.install_result = Some(res);
                        state.step = WizardStep::Done;
                    }
                }
            }
        }

        terminal.draw(|f| render(f, state))?;

        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                if state.error_banner.is_some() {
                    if matches!(key.code, KeyCode::Enter | KeyCode::Esc) {
                        state.error_banner = None;
                    }
                    continue;
                }

                handle_key(terminal, state, key.code, &mut install_rx)?;
            }
        }
    }

    Ok(())
}

fn handle_key(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    state: &mut AppState,
    code: KeyCode,
    install_rx: &mut Option<mpsc::Receiver<InstallEvent>>,
) -> Result<()> {
    match state.step {
        WizardStep::Welcome => match code {
            KeyCode::Enter => {
                if state.disks.is_empty() {
                    state.error_banner = Some("No target disks detected.".to_string());
                } else {
                    state.step = WizardStep::Disk;
                }
            }
            KeyCode::Char('n') => {
                if !state.cfg.dry_run {
                    suspend_for_command(terminal, "net-setup", &[])?;
                    state.preflight = probe_preflight(state.cfg.dry_run);
                }
            }
            KeyCode::Char('r') => {
                state.preflight = probe_preflight(state.cfg.dry_run);
                state.disks = list_disks(state.cfg.dry_run).unwrap_or_default();
            }
            KeyCode::Char('q') | KeyCode::Esc => state.should_quit = true,
            _ => {}
        },
        WizardStep::Disk => match code {
            KeyCode::Tab => state.disk_focus_mode = !state.disk_focus_mode,
            KeyCode::Up => {
                if state.disk_focus_mode {
                    state.cfg.partition_mode = PartitionMode::AutoExt4;
                } else if state.selected_disk_idx > 0 {
                    state.selected_disk_idx -= 1;
                }
            }
            KeyCode::Down => {
                if state.disk_focus_mode {
                    state.cfg.partition_mode = PartitionMode::Manual;
                } else if state.selected_disk_idx + 1 < state.disks.len() {
                    state.selected_disk_idx += 1;
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                if state.cfg.partition_mode == PartitionMode::Manual {
                    state.partitions =
                        list_partitions(&state.cfg.disk, state.cfg.dry_run).unwrap_or_default();
                    state.manual_efi_idx = 0;
                    state.manual_root_idx = usize::from(state.partitions.len() > 1);
                    state.step = WizardStep::ManualPartitions;
                } else {
                    state.step = WizardStep::Kernel;
                }
            }
            KeyCode::Esc => state.step = WizardStep::Welcome,
            _ => {}
        },
        WizardStep::ManualPartitions => match code {
            KeyCode::Up => {
                state.manual_field = match state.manual_field {
                    ManualField::EfiPartition => ManualField::FormatEfiToggle,
                    ManualField::RootPartition => ManualField::EfiPartition,
                    ManualField::FormatEfiToggle => ManualField::RootPartition,
                };
            }
            KeyCode::Down | KeyCode::Tab => {
                state.manual_field = match state.manual_field {
                    ManualField::EfiPartition => ManualField::RootPartition,
                    ManualField::RootPartition => ManualField::FormatEfiToggle,
                    ManualField::FormatEfiToggle => ManualField::EfiPartition,
                };
            }
            KeyCode::Left => match state.manual_field {
                ManualField::EfiPartition if !state.partitions.is_empty() => {
                    state.manual_efi_idx = state.manual_efi_idx.saturating_sub(1);
                }
                ManualField::RootPartition if !state.partitions.is_empty() => {
                    state.manual_root_idx = state.manual_root_idx.saturating_sub(1);
                }
                ManualField::FormatEfiToggle => {
                    state.cfg.format_manual_efi = !state.cfg.format_manual_efi;
                }
                _ => {}
            },
            KeyCode::Right | KeyCode::Char(' ') => match state.manual_field {
                ManualField::EfiPartition if !state.partitions.is_empty() => {
                    if state.manual_efi_idx + 1 < state.partitions.len() {
                        state.manual_efi_idx += 1;
                    }
                }
                ManualField::RootPartition if !state.partitions.is_empty() => {
                    if state.manual_root_idx + 1 < state.partitions.len() {
                        state.manual_root_idx += 1;
                    }
                }
                ManualField::FormatEfiToggle => {
                    state.cfg.format_manual_efi = !state.cfg.format_manual_efi;
                }
                _ => {}
            },
            KeyCode::Char('c') => {
                if !state.cfg.dry_run && !state.cfg.disk.is_empty() {
                    let disk = state.cfg.disk.clone();
                    suspend_for_command(terminal, "cfdisk", &[&disk])?;
                    state.partitions =
                        list_partitions(&disk, state.cfg.dry_run).unwrap_or_default();
                    state.manual_efi_idx = 0;
                    state.manual_root_idx = usize::from(state.partitions.len() > 1);
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                if state.cfg.manual_efi_part.is_empty() || state.cfg.manual_root_part.is_empty() {
                    state.error_banner =
                        Some("Please create/select both an EFI and a Root partition.".to_string());
                } else if state.cfg.manual_efi_part == state.cfg.manual_root_part {
                    state.error_banner =
                        Some("EFI and Root partitions must be different.".to_string());
                } else {
                    state.step = WizardStep::Kernel;
                }
            }
            KeyCode::Esc => state.step = WizardStep::Disk,
            _ => {}
        },
        WizardStep::Kernel => match code {
            KeyCode::Up => state.kernel_idx = state.kernel_idx.saturating_sub(1),
            KeyCode::Down => {
                if state.kernel_idx < 1 {
                    state.kernel_idx += 1;
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                state.step = WizardStep::Gpu;
            }
            KeyCode::Esc => {
                state.step = if state.cfg.partition_mode == PartitionMode::Manual {
                    WizardStep::ManualPartitions
                } else {
                    WizardStep::Disk
                };
            }
            _ => {}
        },
        WizardStep::Gpu => match code {
            KeyCode::Up => state.gpu_idx = state.gpu_idx.saturating_sub(1),
            KeyCode::Down => {
                if state.gpu_idx < 2 {
                    state.gpu_idx += 1;
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                state.step = WizardStep::Desktop;
            }
            KeyCode::Esc => state.step = WizardStep::Kernel,
            _ => {}
        },
        WizardStep::Desktop => match code {
            KeyCode::Up => state.desktop_idx = state.desktop_idx.saturating_sub(1),
            KeyCode::Down => {
                if state.desktop_idx < 1 {
                    state.desktop_idx += 1;
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                state.step = WizardStep::SecureBoot;
            }
            KeyCode::Esc => state.step = WizardStep::Gpu,
            _ => {}
        },
        WizardStep::SecureBoot => match code {
            KeyCode::Up => state.sb_idx = state.sb_idx.saturating_sub(1),
            KeyCode::Down => {
                if state.sb_idx < 1 {
                    state.sb_idx += 1;
                }
            }
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                state.step = WizardStep::LocaleTime;
            }
            KeyCode::Esc => state.step = WizardStep::Desktop,
            _ => {}
        },
        WizardStep::LocaleTime => match code {
            KeyCode::Up => {
                state.locale_field = match state.locale_field {
                    LocaleField::Keymap => LocaleField::Timezone,
                    LocaleField::Locale => LocaleField::Keymap,
                    LocaleField::Timezone => LocaleField::Locale,
                };
            }
            KeyCode::Down | KeyCode::Tab => {
                state.locale_field = match state.locale_field {
                    LocaleField::Keymap => LocaleField::Locale,
                    LocaleField::Locale => LocaleField::Timezone,
                    LocaleField::Timezone => LocaleField::Keymap,
                };
            }
            KeyCode::Left => match state.locale_field {
                LocaleField::Keymap => {
                    state.keymap_idx =
                        (state.keymap_idx + PRESET_KEYMAPS.len() - 1) % PRESET_KEYMAPS.len();
                }
                LocaleField::Locale => {
                    state.locale_idx =
                        (state.locale_idx + PRESET_LOCALES.len() - 1) % PRESET_LOCALES.len();
                }
                LocaleField::Timezone => {
                    state.timezone_idx =
                        (state.timezone_idx + PRESET_TIMEZONES.len() - 1) % PRESET_TIMEZONES.len();
                }
            },
            KeyCode::Right => match state.locale_field {
                LocaleField::Keymap => {
                    state.keymap_idx = (state.keymap_idx + 1) % PRESET_KEYMAPS.len();
                }
                LocaleField::Locale => {
                    state.locale_idx = (state.locale_idx + 1) % PRESET_LOCALES.len();
                }
                LocaleField::Timezone => {
                    state.timezone_idx = (state.timezone_idx + 1) % PRESET_TIMEZONES.len();
                }
            },
            KeyCode::Enter => {
                state.sync_selections_to_cfg();
                state.step = WizardStep::Account;
            }
            KeyCode::Esc => state.step = WizardStep::SecureBoot,
            _ => {}
        },
        WizardStep::Account => match code {
            KeyCode::Up => {
                state.account_field = match state.account_field {
                    AccountField::Hostname => AccountField::ConfirmPassword,
                    AccountField::Username => AccountField::Hostname,
                    AccountField::Password => AccountField::Username,
                    AccountField::ConfirmPassword => AccountField::Password,
                };
            }
            KeyCode::Down | KeyCode::Tab => {
                state.account_field = match state.account_field {
                    AccountField::Hostname => AccountField::Username,
                    AccountField::Username => AccountField::Password,
                    AccountField::Password => AccountField::ConfirmPassword,
                    AccountField::ConfirmPassword => AccountField::Hostname,
                };
            }
            KeyCode::Backspace => match state.account_field {
                AccountField::Hostname => {
                    state.cfg.hostname.pop();
                }
                AccountField::Username => {
                    state.cfg.username.pop();
                }
                AccountField::Password => {
                    state.cfg.password.pop();
                }
                AccountField::ConfirmPassword => {
                    state.password_confirm.pop();
                }
            },
            KeyCode::Char(c) if !c.is_control() => match state.account_field {
                AccountField::Hostname => state.cfg.hostname.push(c),
                AccountField::Username => state.cfg.username.push(c),
                AccountField::Password => state.cfg.password.push(c),
                AccountField::ConfirmPassword => state.password_confirm.push(c),
            },
            KeyCode::Enter => {
                if let Err(e) = validate_hostname(&state.cfg.hostname) {
                    state.error_banner = Some(e.to_string());
                } else if let Err(e) = validate_username(&state.cfg.username) {
                    state.error_banner = Some(e.to_string());
                } else if state.cfg.password.is_empty() {
                    state.error_banner = Some("Password cannot be empty.".to_string());
                } else if state.cfg.password != state.password_confirm {
                    state.error_banner = Some("Passwords do not match.".to_string());
                } else {
                    state.sync_selections_to_cfg();
                    state.step = WizardStep::Summary;
                }
            }
            KeyCode::Esc => state.step = WizardStep::LocaleTime,
            _ => {}
        },
        WizardStep::Summary => match code {
            KeyCode::Enter | KeyCode::Char('y') => {
                state.step = WizardStep::Installing;
                state.install_logs.clear();
                state.install_percent = 0;
                let (tx, rx) = mpsc::channel();
                *install_rx = Some(rx);
                let cfg_clone = state.cfg.clone();
                std::thread::spawn(move || execute_install(cfg_clone, tx));
            }
            KeyCode::Esc => state.step = WizardStep::Account,
            _ => {}
        },
        WizardStep::Installing => {}
        WizardStep::Done => match code {
            KeyCode::Left | KeyCode::Up => state.done_choice = 0,
            KeyCode::Right | KeyCode::Down => state.done_choice = 1,
            KeyCode::Enter => {
                state.reboot_on_exit = state.done_choice == 0;
                state.should_quit = true;
            }
            _ => {}
        },
    }

    Ok(())
}
