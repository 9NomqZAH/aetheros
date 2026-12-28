pragma Singleton
import Quickshell
import Quickshell.Io
import QtQuick

Singleton {
    id: root

    property string mode: "dark"
    property color bgBase: "#0d1018"
    property color bgSurface: "#151926"
    property color bgElevated: "#1d2335"
    property color bgHover: "#262e45"
    property color border: "#323d5e"
    property color fgPrimary: "#dce4fa"
    property color fgSecondary: "#a7b3d6"
    property color fgMuted: "#6c789c"
    property color accent: "#7aa2f7"
    property color accentHover: "#8fb3fa"
    property color accentFg: "#0d1018"
    property color accentAlt: "#bb9af7"
    property color success: "#9ece6a"
    property color warning: "#e0af68"
    property color error: "#f7768e"
    property color info: "#7dcfff"

    readonly property string fontFamily: "JetBrainsMono Nerd Font"

    function applyJson() {
        try {
            const raw = colorFile.text();
            if (!raw || raw.trim().length === 0) return;
            const data = JSON.parse(raw);
            if (data.mode) root.mode = data.mode;
            if (data.bg_base) root.bgBase = data.bg_base;
            if (data.bg_surface) root.bgSurface = data.bg_surface;
            if (data.bg_elevated) root.bgElevated = data.bg_elevated;
            if (data.bg_hover) root.bgHover = data.bg_hover;
            if (data.border) root.border = data.border;
            if (data.fg_primary) root.fgPrimary = data.fg_primary;
            if (data.fg_secondary) root.fgSecondary = data.fg_secondary;
            if (data.fg_muted) root.fgMuted = data.fg_muted;
            if (data.accent) root.accent = data.accent;
            if (data.accent_hover) root.accentHover = data.accent_hover;
            if (data.accent_fg) root.accentFg = data.accent_fg;
            if (data.accent_alt) root.accentAlt = data.accent_alt;
            if (data.success) root.success = data.success;
            if (data.warning) root.warning = data.warning;
            if (data.error) root.error = data.error;
            if (data.info) root.info = data.info;
        } catch (e) {
            console.warn("Theme.qml: failed parsing colors.json:", e);
        }
    }

    FileView {
        id: colorFile
        path: (Quickshell.env("HOME") || "") + "/.cache/aether/colors.json"
        watchChanges: true
        blockLoading: true
        onLoaded: root.applyJson()
        onFileChanged: {
            colorFile.reload();
            root.applyJson();
        }
    }

    Component.onCompleted: root.applyJson()
}
