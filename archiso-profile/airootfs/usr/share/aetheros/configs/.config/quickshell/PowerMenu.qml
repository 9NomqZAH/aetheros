import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import QtQuick
import QtQuick.Layouts

PanelWindow {
    id: powerWin

    property bool open: false
    signal closeRequested()

    visible: open
    focusable: true
    color: "transparent"

    implicitWidth: 440
    implicitHeight: 170

    Process {
        id: sysProc
        command: []
    }

    function runAction(cmd) {
        powerWin.closeRequested();
        sysProc.command = cmd;
        sysProc.startDetached();
    }

    Rectangle {
        anchors.fill: parent
        radius: 16
        color: Qt.rgba(Theme.bgBase.r, Theme.bgBase.g, Theme.bgBase.b, 0.96)
        border.width: 2
        border.color: Theme.accent
        focus: powerWin.open

        Keys.onEscapePressed: powerWin.closeRequested()

        ColumnLayout {
            anchors {
                fill: parent
                margins: 16
            }
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    text: "◈  AetherOS Session"
                    color: Theme.fgPrimary
                    font.family: Theme.fontFamily
                    font.pixelSize: 13
                    font.bold: true
                }
                Text {
                    text: "ESC to close"
                    color: Theme.fgMuted
                    font.family: Theme.fontFamily
                    font.pixelSize: 11
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 10

                PowerTile {
                    icon: "󰍃"
                    label: "Logout"
                    tint: Theme.accentAlt
                    onTriggered: {
                        powerWin.closeRequested();
                        Hyprland.dispatch("exit");
                    }
                }
                PowerTile {
                    icon: "󰜉"
                    label: "Reboot"
                    tint: Theme.warning
                    onTriggered: powerWin.runAction(["systemctl", "reboot"])
                }
                PowerTile {
                    icon: "⏻"
                    label: "Shutdown"
                    tint: Theme.error
                    onTriggered: powerWin.runAction(["systemctl", "poweroff"])
                }
            }
        }
    }

    component PowerTile: Rectangle {
        property string icon: ""
        property string label: ""
        property color tint: Theme.accent
        signal triggered()

        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: 12
        color: tileMouse.containsMouse ? Theme.bgHover : Theme.bgSurface
        border.width: 1
        border.color: tileMouse.containsMouse ? tint : Theme.border

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 6
            Text {
                Layout.alignment: Qt.AlignHCenter
                text: icon
                color: tint
                font.family: Theme.fontFamily
                font.pixelSize: 22
            }
            Text {
                Layout.alignment: Qt.AlignHCenter
                text: label
                color: Theme.fgPrimary
                font.family: Theme.fontFamily
                font.pixelSize: 12
                font.bold: true
            }
        }

        MouseArea {
            id: tileMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: parent.triggered()
        }
    }
}
