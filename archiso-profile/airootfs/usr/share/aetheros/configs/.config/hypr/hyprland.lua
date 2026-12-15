-- ==============================================================================
-- Hyprland Configuration - AetherOS Curated Experience (Lua)
-- Dynamic Pywal theming, Rofi Wayland, awww wallpaper daemon, polished rice.
-- ==============================================================================

-- GPU environment (NVIDIA defaults; aether-install rewrites this block for AMD/Intel)
-- AETHER_GPU_ENV_BEGIN
hl.env("XDG_SESSION_TYPE", "wayland")
hl.env("XDG_CURRENT_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_DESKTOP", "Hyprland")
hl.env("QT_QPA_PLATFORM", "wayland;xcb")
hl.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
hl.env("MOZ_ENABLE_WAYLAND", "1")
hl.env("ELECTRON_OZONE_PLATFORM_HINT", "auto")
hl.env("XCURSOR_SIZE", "24")
hl.env("LIBVA_DRIVER_NAME", "nvidia")
hl.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
hl.env("GBM_BACKEND", "nvidia-drm")
hl.env("NVD_BACKEND", "direct")
-- AETHER_GPU_ENV_END

-- VirtualBox/VMware (vmwgfx) cannot import dmabuf buffers: force software GL
-- for clients or every GPU app dies on wl_surface.attach.
local function aether_gpu_driver()
    for i = 0, 7 do
        local f = io.open("/sys/class/drm/card" .. i .. "/device/uevent")
        if f then
            local content = f:read("*a")
            f:close()
            local driver = content:match("DRIVER=(%w+)")
            if driver then return driver end
        end
    end
end
if aether_gpu_driver() == "vmwgfx" then
    hl.env("LIBGL_ALWAYS_SOFTWARE", "1")
end

-- Load dynamic Pywal palette (with TokyoNight fallback)
local home = os.getenv("HOME") or ""
local wal_ok, wal_colors = pcall(dofile, home .. "/.cache/wal/colors-hyprland.lua")
local c = (wal_ok and type(wal_colors) == "table") and wal_colors or {
    active1  = "rgba(7aa2f7ee)",
    active2  = "rgba(bb9af7ee)",
    inactive = "rgba(41486888)",
}

-- Monitor (auto-detect preferred resolution & refresh rate)
hl.monitor({
    output   = "",
    mode     = "preferred",
    position = "auto",
    scale    = 1,
})

-- Core apps
local terminal  = "kitty"
local launcher  = "rofi -show drun"
local editor    = "mousepad"
local files     = "kitty -e yazi"
local wallpick  = "aether-theme --pick"
local powermenu = "aether-power"

-- Autostart essential daemons + wallpaper & Pywal initialization
hl.on("hyprland.start", function ()
    hl.exec_cmd("awww-daemon")
    hl.exec_cmd("waybar")
    hl.exec_cmd("mako")
    hl.exec_cmd("systemctl --user start hyprpolkitagent")
    hl.exec_cmd("aether-theme --init")
end)

-- Input
hl.config({
    input = {
        kb_layout    = "us",
        kb_options   = "caps:escape",
        follow_mouse = 1,
        sensitivity  = 0,
        touchpad = {
            natural_scroll = true,
            scroll_factor  = 0.4,
        },
    },
})

-- General appearance (dynamically themed by Pywal)
hl.config({
    general = {
        gaps_in                 = 6,
        gaps_out                = 10,
        border_size             = 2,
        resize_on_border        = true,
        extend_border_grab_area = 15,
        col = {
            active_border   = { colors = { c.active1, c.active2 }, angle = 45 },
            inactive_border = c.inactive,
        },
        layout        = "dwindle",
        allow_tearing = true,
    },

    decoration = {
        rounding         = 12,
        active_opacity   = 1.0,
        inactive_opacity = 0.96,
        blur = {
            enabled  = true,
            size     = 5,
            passes   = 2,
            vibrancy = 0.2,
        },
        shadow = {
            enabled      = true,
            range        = 12,
            render_power = 3,
            color        = 0x66000000,
        },
    },
})

-- Animations
hl.curve("snappy", { type = "bezier", points = { { 0.16, 1 }, { 0.3, 1 } } })
hl.curve("smooth", { type = "bezier", points = { { 0.22, 1 }, { 0.36, 1 } } })

hl.animation({ leaf = "windows",          enabled = true, speed = 3, bezier = "snappy", style = "popin 85%" })
hl.animation({ leaf = "fade",             enabled = true, speed = 2, bezier = "snappy" })
hl.animation({ leaf = "workspaces",       enabled = true, speed = 3, bezier = "snappy", style = "slide" })
hl.animation({ leaf = "specialWorkspace", enabled = true, speed = 3, bezier = "smooth", style = "slidevert 85%" })
hl.animation({ leaf = "border",           enabled = true, speed = 3, bezier = "smooth" })

hl.config({
    dwindle = {
        preserve_split = true,
    },

    misc = {
        force_default_wallpaper        = 0,
        disable_hyprland_logo          = true,
        disable_splash_rendering       = true,
        vrr                            = 1,
        exit_window_retains_fullscreen = true,
    },

    xwayland = {
        force_zero_scaling = true,
    },
})

-- Window rules
hl.window_rule({
    name     = "polkit-agent",
    match    = { class = "^(org.kde.polkit-kde-authentication-agent-1|hyprpolkitagent)$" },
    float    = true,
    size     = { 480, 320 },
    rounding = 14,
})

hl.window_rule({
    name     = "nwg-look",
    match    = { class = "^(nwg-look)$" },
    float    = true,
    size     = { 760, 560 },
    rounding = 12,
})

hl.window_rule({
    name  = "rofi-float",
    match = { class = "^rofi$" },
    float = true,
})

hl.window_rule({
    name     = "xwayland-rounding",
    match    = { xwayland = false, title = ".*" },
    rounding = 10,
})

-- Keybindings
local mainMod = "SUPER"

hl.bind(mainMod .. " + Return", hl.dsp.exec_cmd(terminal))
hl.bind(mainMod .. " + Space",  hl.dsp.exec_cmd(launcher))
hl.bind(mainMod .. " + D",      hl.dsp.exec_cmd(launcher))
hl.bind(mainMod .. " + W",      hl.dsp.exec_cmd(wallpick))
hl.bind(mainMod .. " + X",      hl.dsp.exec_cmd(powermenu))
hl.bind(mainMod .. " + E",      hl.dsp.exec_cmd(editor))
hl.bind(mainMod .. " + F",      hl.dsp.exec_cmd(files))
hl.bind(mainMod .. " + Q",      hl.dsp.window.close())
hl.bind(mainMod .. " + SHIFT + E", hl.dsp.exit())
hl.bind(mainMod .. " + V",      hl.dsp.window.float({ action = "toggle" }))
hl.bind(mainMod .. " + M",      hl.dsp.window.fullscreen({ mode = "fullscreen" }))
hl.bind(mainMod .. " + P",      hl.dsp.window.pseudo())
hl.bind(mainMod .. " + J",      hl.dsp.layout("togglesplit"))
hl.bind(mainMod .. " + Tab",    hl.dsp.focus({ workspace = "back_and_forth" }))
hl.bind(mainMod .. " + grave",  hl.dsp.workspace.toggle_special("scratchpad"))

-- Focus movement (Vim keys & Arrows)
for _, dir in ipairs({ "left", "right", "up", "down" }) do
    hl.bind(mainMod .. " + " .. dir, hl.dsp.focus({ direction = dir }))
    hl.bind(mainMod .. " + SHIFT + " .. dir, hl.dsp.window.move({ direction = dir }))
end

hl.bind(mainMod .. " + H", hl.dsp.focus({ direction = "left" }))
hl.bind(mainMod .. " + L", hl.dsp.focus({ direction = "right" }))
hl.bind(mainMod .. " + K", hl.dsp.focus({ direction = "up" }))

-- Workspaces 1-9
for i = 1, 9 do
    hl.bind(mainMod .. " + " .. i,         hl.dsp.focus({ workspace = i }))
    hl.bind(mainMod .. " + SHIFT + " .. i, hl.dsp.window.move({ workspace = i }))
end

-- Mouse bindings
hl.bind(mainMod .. " + mouse:272", hl.dsp.window.drag(),   { mouse = true })
hl.bind(mainMod .. " + mouse:273", hl.dsp.window.resize(), { mouse = true })

-- Multimedia keys (PipeWire via wpctl)
hl.bind("XF86AudioRaiseVolume",  hl.dsp.exec_cmd("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+"), { locked = true, repeating = true })
hl.bind("XF86AudioLowerVolume",  hl.dsp.exec_cmd("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"),      { locked = true, repeating = true })
hl.bind("XF86AudioMute",         hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"),     { locked = true, repeating = true })
hl.bind("XF86MonBrightnessUp",   hl.dsp.exec_cmd("brightnessctl set 5%+"),                           { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd("brightnessctl set 5%-"),                           { locked = true, repeating = true })
