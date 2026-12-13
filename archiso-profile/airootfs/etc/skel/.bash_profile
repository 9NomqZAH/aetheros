# Auto-start Hyprland on TTY1 login (zero display manager bloat)
[[ -f ~/.bashrc ]] && . ~/.bashrc

if [[ -z "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" && "$(tty)" == "/dev/tty1" ]]; then
    exec Hyprland --i-am-really-stupid
fi
