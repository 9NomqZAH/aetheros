# Automatically launch the TUI installer on TTY1 during live ISO boot
if [[ "$(tty)" == "/dev/tty1" && -z "${AETHER_NO_AUTOSTART:-}" ]]; then
    if [[ -x /usr/local/bin/aether-install ]]; then
        /usr/local/bin/aether-install
    fi
fi
