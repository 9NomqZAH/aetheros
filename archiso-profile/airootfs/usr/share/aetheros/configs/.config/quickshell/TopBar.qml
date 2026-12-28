import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Services.Pipewire
import Quickshell.Services.SystemTray
import Quickshell.Widgets
import QtQuick
import QtQuick.Layouts

PanelWindow {
    id: barWin

    signal powerClicked()

    anchors {
        top: true
        left: true
        right: true
    }

    implicitHeight: 44
    color: "transparent"

    property bool quickPanelOpen: false
    property int cpuUsage: 0
    property int memUsage: 0
    property string netLabel: "Offline"
    property bool netOnline: false
    property double prevIdle: 0
    property double prevTotal: 0

    PwObjectTracker {
        objects: [ Pipewire.defaultAudioSink ]
    }

    readonly property var sinkAudio: Pipewire.defaultAudioSink ? Pipewire.defaultAudioSink.audio : null
    readonly property int volPercent: sinkAudio ? Math.round((sinkAudio.volume || 0) * 100) : 0
    readonly property bool isMuted: sinkAudio ? (sinkAudio.muted === true) : false

    function isWorkspaceOccupied(wsId) {
        if (!Hyprland.workspaces || !Hyprland.workspaces.values) return false;
        const arr = Hyprland.workspaces.values;
        for (let i = 0; i < arr.length; i++) {
            if (arr[i].id === wsId) return true;
        }
        return false;
    }

    function updateCpu() {
        try {
            const txt = procStatFile.text();
            if (!txt) return;
            const firstLine = txt.split("\n")[0].trim();
            const parts = firstLine.split(/\s+/).slice(1).map(Number);
            if (parts.length < 4) return;
            const idle = parts[3] + (parts[4] || 0);
            const total = parts.reduce((a, b) => a + b, 0);
            if (barWin.prevTotal > 0 && total > barWin.prevTotal) {
                const dIdle = idle - barWin.prevIdle;
                const dTotal = total - barWin.prevTotal;
                barWin.cpuUsage = Math.max(0, Math.min(100, Math.round(100 * (1 - dIdle / dTotal))));
            }
            barWin.prevIdle = idle;
            barWin.prevTotal = total;
        } catch (e) {}
    }

    function updateMem() {
        try {
            const txt = memInfoFile.text();
            if (!txt) return;
            let total = 0;
            let avail = 0;
            const lines = txt.split("\n");
            for (let i = 0; i < lines.length; i++) {
                if (lines[i].startsWith("MemTotal:")) total = parseInt(lines[i].replace(/\D+/g, ""), 10);
                else if (lines[i].startsWith("MemAvailable:")) avail = parseInt(lines[i].replace(/\D+/g, ""), 10);
            }
            if (total > 0) {
                barWin.memUsage = Math.max(0, Math.min(100, Math.round(((total - avail) / total) * 100)));
            }
        } catch (e) {}
    }

    FileView {
        id: procStatFile
        path: "/proc/stat"
        blockLoading: true
        onLoaded: barWin.updateCpu()
    }

    FileView {
        id: memInfoFile
        path: "/proc/meminfo"
        blockLoading: true
        onLoaded: barWin.updateMem()
    }

    Process {
        id: netProbe
        command: [
            "sh", "-c",
            "dev=$(ip -o -4 route show default 2>/dev/null | awk '{print $5; exit}'); " +
            "if [ -z \"$dev\" ]; then echo 'OFF'; exit 0; fi; " +
            "ssid=$(iwctl station \"$dev\" show 2>/dev/null | awk -F'Connected network' '/Connected network/{gsub(/^[ \\t]+|[ \\t]+$/,\"\",$2); print $2}'); " +
            "if [ -n \"$ssid\" ]; then echo \"W:$ssid\"; else echo \"E:$dev\"; fi"
        ]
        stdout: StdioCollector {
            onStreamFinished: {
                const out = this.text.trim();
                if (!out || out === "OFF") {
                    barWin.netOnline = false;
                    barWin.netLabel = "Offline";
                } else if (out.startsWith("W:")) {
                    barWin.netOnline = true;
                    barWin.netLabel = out.slice(2);
                } else if (out.startsWith("E:")) {
                    barWin.netOnline = true;
                    barWin.netLabel = out.slice(2);
                }
            }
        }
    }

    Timer {
        interval: 3000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            procStatFile.reload();
            barWin.updateCpu();
            memInfoFile.reload();
            barWin.updateMem();
        }
    }

    Timer {
        interval: 5000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: netProbe.running = true
    }

    SystemClock {
        id: sysClock
        precision: SystemClock.Minutes
    }

    Process {
        id: cmdRunner
        command: []
    }

    function runDetached(cmdList) {
        cmdRunner.command = cmdList;
        cmdRunner.startDetached();
    }

    // Floating sleek top bar container
    Rectangle {
        anchors {
            fill: parent
            topMargin: 6
            leftMargin: 10
            rightMargin: 10
        }
        radius: 12
        color: Qt.rgba(Theme.bgBase.r, Theme.bgBase.g, Theme.bgBase.b, 0.88)
        border.width: 1
        border.color: Theme.border

        Behavior on color { ColorAnimation { duration: 200 } }
        Behavior on border.color { ColorAnimation { duration: 200 } }

        RowLayout {
            anchors {
                fill: parent
                leftMargin: 8
                rightMargin: 8
            }
            spacing: 8

            // LEFT: Launcher + Workspaces + Active Window
            RowLayout {
                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                spacing: 6

                // AetherOS Brand Pill
                Rectangle {
                    id: launcherBtn
                    implicitHeight: 26
                    implicitWidth: launcherRow.implicitWidth + 16
                    radius: 8
                    color: launcherMouse.containsMouse ? Theme.bgHover : Theme.bgElevated
                    border.width: 1
                    border.color: launcherMouse.containsMouse ? Theme.accent : Theme.border

                    RowLayout {
                        id: launcherRow
                        anchors.centerIn: parent
                        spacing: 6
                        Text {
                            text: "◈"
                            color: Theme.accent
                            font.family: Theme.fontFamily
                            font.pixelSize: 14
                            font.bold: true
                        }
                        Text {
                            text: "Aether"
                            color: Theme.fgPrimary
                            font.family: Theme.fontFamily
                            font.pixelSize: 12
                            font.bold: true
                        }
                    }

                    MouseArea {
                        id: launcherMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: barWin.runDetached(["rofi", "-show", "drun"])
                    }
                }

                // Hyprland Workspaces
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: wsRow.implicitWidth + 8
                    radius: 8
                    color: Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border

                    RowLayout {
                        id: wsRow
                        anchors.centerIn: parent
                        spacing: 4

                        Repeater {
                            model: [1, 2, 3, 4, 5, 6, 7, 8, 9]

                            delegate: Rectangle {
                                required property int modelData
                                readonly property bool isActive: Hyprland.focusedWorkspace ? (Hyprland.focusedWorkspace.id === modelData) : false
                                readonly property bool occupied: barWin.isWorkspaceOccupied(modelData)

                                visible: modelData <= 5 || isActive || occupied
                                implicitHeight: 20
                                implicitWidth: isActive ? 28 : 20
                                radius: 6
                                color: isActive ? Theme.accent : (wsMouse.containsMouse ? Theme.bgHover : "transparent")

                                Behavior on implicitWidth { NumberAnimation { duration: 150 } }
                                Behavior on color { ColorAnimation { duration: 150 } }

                                Text {
                                    anchors.centerIn: parent
                                    text: modelData
                                    color: isActive ? Theme.accentFg : (occupied ? Theme.fgPrimary : Theme.fgMuted)
                                    font.family: Theme.fontFamily
                                    font.pixelSize: 11
                                    font.bold: isActive || occupied
                                }

                                MouseArea {
                                    id: wsMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: Hyprland.dispatch("workspace " + modelData)
                                }
                            }
                        }
                    }
                }

                // Active Window Title
                Rectangle {
                    visible: Hyprland.activeToplevel !== null
                    implicitHeight: 26
                    implicitWidth: Math.min(260, winTitleText.implicitWidth + 18)
                    radius: 8
                    color: Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border

                    Text {
                        id: winTitleText
                        anchors {
                            verticalCenter: parent.verticalCenter
                            left: parent.left
                            right: parent.right
                            leftMargin: 9
                            rightMargin: 9
                        }
                        text: Hyprland.activeToplevel ? (Hyprland.activeToplevel.title || Hyprland.activeToplevel.appId || "") : ""
                        color: Theme.fgSecondary
                        font.family: Theme.fontFamily
                        font.pixelSize: 11.5
                        elide: Text.ElideRight
                    }
                }
            }

            Item { Layout.fillWidth: true }

            // CENTER: Clock & Quick Control Center Toggle
            Rectangle {
                Layout.alignment: Qt.AlignCenter
                implicitHeight: 26
                implicitWidth: clockRow.implicitWidth + 20
                radius: 8
                color: clockMouse.containsMouse || barWin.quickPanelOpen ? Theme.bgHover : Theme.bgElevated
                border.width: 1
                border.color: barWin.quickPanelOpen ? Theme.accent : Theme.border

                RowLayout {
                    id: clockRow
                    anchors.centerIn: parent
                    spacing: 7
                    Text {
                        text: "󰥔"
                        color: Theme.info
                        font.family: Theme.fontFamily
                        font.pixelSize: 13
                    }
                    Text {
                        text: Qt.formatDateTime(sysClock.date, "ddd dd MMM  HH:mm")
                        color: Theme.fgPrimary
                        font.family: Theme.fontFamily
                        font.pixelSize: 12
                        font.bold: true
                    }
                }

                MouseArea {
                    id: clockMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: barWin.quickPanelOpen = !barWin.quickPanelOpen
                }
            }

            Item { Layout.fillWidth: true }

            // RIGHT: Theme Switcher, Audio, Network, CPU/RAM, Tray, Power
            RowLayout {
                Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                spacing: 6

                // Dynamic Theme / Wallpaper Pill
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: themeRow.implicitWidth + 14
                    radius: 8
                    color: themeMouse.containsMouse ? Theme.bgHover : Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border

                    RowLayout {
                        id: themeRow
                        anchors.centerIn: parent
                        spacing: 5
                        Text {
                            text: "󰸉"
                            color: Theme.accentAlt
                            font.family: Theme.fontFamily
                            font.pixelSize: 13
                        }
                        Text {
                            text: Theme.mode === "light" ? "Light" : "Dark"
                            color: Theme.fgSecondary
                            font.family: Theme.fontFamily
                            font.pixelSize: 11
                            font.bold: true
                        }
                    }

                    MouseArea {
                        id: themeMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        cursorShape: Qt.PointingHandCursor
                        onClicked: mouse => {
                            if (mouse.button === Qt.RightButton) {
                                barWin.runDetached(["aether-theme", "--toggle-mode"]);
                            } else {
                                barWin.runDetached(["aether-theme", "--pick"]);
                            }
                        }
                    }
                }

                // PipeWire Volume Pill
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: volRow.implicitWidth + 14
                    radius: 8
                    color: volMouse.containsMouse ? Theme.bgHover : Theme.bgSurface
                    border.width: 1
                    border.color: barWin.isMuted ? Theme.error : Theme.border

                    RowLayout {
                        id: volRow
                        anchors.centerIn: parent
                        spacing: 5
                        Text {
                            text: barWin.isMuted ? "󰖁" : (barWin.volPercent > 50 ? "󰕾" : "󰖀")
                            color: barWin.isMuted ? Theme.error : Theme.accent
                            font.family: Theme.fontFamily
                            font.pixelSize: 13
                        }
                        Text {
                            text: barWin.isMuted ? "MUTE" : (barWin.volPercent + "%")
                            color: barWin.isMuted ? Theme.error : Theme.fgPrimary
                            font.family: Theme.fontFamily
                            font.pixelSize: 11.5
                            font.bold: true
                        }
                    }

                    MouseArea {
                        id: volMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (barWin.sinkAudio) barWin.sinkAudio.muted = !barWin.sinkAudio.muted;
                        }
                        onWheel: wheel => {
                            if (!barWin.sinkAudio) return;
                            const delta = wheel.angleDelta.y > 0 ? 0.05 : -0.05;
                            barWin.sinkAudio.volume = Math.max(0.0, Math.min(1.5, (barWin.sinkAudio.volume || 0) + delta));
                        }
                    }
                }

                // Network Pill
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: Math.min(150, netRow.implicitWidth + 14)
                    radius: 8
                    color: netMouse.containsMouse ? Theme.bgHover : Theme.bgSurface
                    border.width: 1
                    border.color: barWin.netOnline ? Theme.border : Theme.error

                    RowLayout {
                        id: netRow
                        anchors.centerIn: parent
                        spacing: 5
                        Text {
                            text: barWin.netOnline ? "󰖩" : "󰖪"
                            color: barWin.netOnline ? Theme.success : Theme.error
                            font.family: Theme.fontFamily
                            font.pixelSize: 13
                        }
                        Text {
                            text: barWin.netLabel
                            color: barWin.netOnline ? Theme.fgPrimary : Theme.error
                            font.family: Theme.fontFamily
                            font.pixelSize: 11.5
                            elide: Text.ElideRight
                            Layout.maximumWidth: 100
                        }
                    }

                    MouseArea {
                        id: netMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: barWin.runDetached(["kitty", "-e", "net-setup"])
                    }
                }

                // CPU & Memory Telemetry Pill
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: sysRow.implicitWidth + 14
                    radius: 8
                    color: Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border

                    RowLayout {
                        id: sysRow
                        anchors.centerIn: parent
                        spacing: 8
                        Text {
                            text: "󰻠 " + barWin.cpuUsage + "%"
                            color: Theme.success
                            font.family: Theme.fontFamily
                            font.pixelSize: 11
                            font.bold: true
                        }
                        Text {
                            text: "󰍛 " + barWin.memUsage + "%"
                            color: Theme.warning
                            font.family: Theme.fontFamily
                            font.pixelSize: 11
                            font.bold: true
                        }
                    }
                }

                // System Tray
                Rectangle {
                    visible: SystemTray.items && SystemTray.items.values && SystemTray.items.values.length > 0
                    implicitHeight: 26
                    implicitWidth: trayRow.implicitWidth + 10
                    radius: 8
                    color: Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border

                    RowLayout {
                        id: trayRow
                        anchors.centerIn: parent
                        spacing: 6

                        Repeater {
                            model: SystemTray.items

                            delegate: Item {
                                required property var modelData
                                implicitWidth: 18
                                implicitHeight: 18

                                IconImage {
                                    anchors.fill: parent
                                    source: modelData.icon
                                }

                                MouseArea {
                                    anchors.fill: parent
                                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: mouse => {
                                        if (mouse.button === Qt.MiddleButton) {
                                            modelData.secondaryActivate();
                                        } else if (mouse.button === Qt.RightButton && modelData.hasMenu) {
                                            modelData.display(barWin, mapToItem(null, mouse.x, mouse.y).x, barWin.implicitHeight);
                                        } else {
                                            modelData.activate();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Power Pill
                Rectangle {
                    implicitHeight: 26
                    implicitWidth: 28
                    radius: 8
                    color: pwrMouse.containsMouse ? Theme.error : Theme.bgElevated
                    border.width: 1
                    border.color: Theme.error

                    Text {
                        anchors.centerIn: parent
                        text: "⏻"
                        color: pwrMouse.containsMouse ? Theme.accentFg : Theme.error
                        font.family: Theme.fontFamily
                        font.pixelSize: 13
                        font.bold: true
                    }

                    MouseArea {
                        id: pwrMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: barWin.powerClicked()
                    }
                }
            }
        }
    }

    // Sleek Quick Control Center Drop-Down (toggled via Clock)
    PanelWindow {
        id: quickPanel
        screen: barWin.screen
        visible: barWin.quickPanelOpen
        anchors {
            top: true
        }
        margins.top: 52
        implicitWidth: 320
        implicitHeight: quickCol.implicitHeight + 28
        color: "transparent"

        Rectangle {
            anchors.fill: parent
            radius: 14
            color: Qt.rgba(Theme.bgBase.r, Theme.bgBase.g, Theme.bgBase.b, 0.95)
            border.width: 1
            border.color: Theme.accent

            ColumnLayout {
                id: quickCol
                anchors {
                    top: parent.top
                    left: parent.left
                    right: parent.right
                    margins: 14
                }
                spacing: 10

                Text {
                    text: Qt.formatDateTime(sysClock.date, "dddd, dd MMMM yyyy")
                    color: Theme.accent
                    font.family: Theme.fontFamily
                    font.pixelSize: 13
                    font.bold: true
                }

                Rectangle {
                    Layout.fillWidth: true
                    height: 1
                    color: Theme.border
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    rowSpacing: 8
                    columnSpacing: 8

                    QuickActionBtn {
                        Layout.fillWidth: true
                        icon: "󰸉"
                        label: "Wallpaper"
                        onClicked: {
                            barWin.quickPanelOpen = false;
                            barWin.runDetached(["aether-theme", "--pick"]);
                        }
                    }

                    QuickActionBtn {
                        Layout.fillWidth: true
                        icon: Theme.mode === "light" ? "󰖔" : "󰖨"
                        label: Theme.mode === "light" ? "Dark Mode" : "Light Mode"
                        onClicked: barWin.runDetached(["aether-theme", "--toggle-mode"])
                    }

                    QuickActionBtn {
                        Layout.fillWidth: true
                        icon: "󰏘"
                        label: "GTK Look"
                        onClicked: {
                            barWin.quickPanelOpen = false;
                            barWin.runDetached(["nwg-look"]);
                        }
                    }

                    QuickActionBtn {
                        Layout.fillWidth: true
                        icon: "󰖩"
                        label: "Wi-Fi Setup"
                        onClicked: {
                            barWin.quickPanelOpen = false;
                            barWin.runDetached(["kitty", "-e", "net-setup"]);
                        }
                    }
                }
            }
        }
    }

    component QuickActionBtn: Rectangle {
        property string icon: ""
        property string label: ""
        signal clicked()

        implicitHeight: 36
        radius: 9
        color: btnMouse.containsMouse ? Theme.bgHover : Theme.bgElevated
        border.width: 1
        border.color: btnMouse.containsMouse ? Theme.accent : Theme.border

        RowLayout {
            anchors.centerIn: parent
            spacing: 6
            Text {
                text: icon
                color: Theme.accent
                font.family: Theme.fontFamily
                font.pixelSize: 13
            }
            Text {
                text: label
                color: Theme.fgPrimary
                font.family: Theme.fontFamily
                font.pixelSize: 11.5
                font.bold: true
            }
        }

        MouseArea {
            id: btnMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: parent.clicked()
        }
    }
}
