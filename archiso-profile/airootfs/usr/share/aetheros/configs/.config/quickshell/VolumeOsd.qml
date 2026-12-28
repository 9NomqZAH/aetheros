import Quickshell
import Quickshell.Services.Pipewire
import QtQuick
import QtQuick.Layouts

Scope {
    id: osdScope

    property bool showOsd: false
    property bool initialized: false

    PwObjectTracker {
        objects: [ Pipewire.defaultAudioSink ]
    }

    readonly property var sinkAudio: Pipewire.defaultAudioSink ? Pipewire.defaultAudioSink.audio : null
    readonly property double currentVol: sinkAudio ? (sinkAudio.volume || 0) : 0
    readonly property bool currentMuted: sinkAudio ? (sinkAudio.muted === true) : false

    onCurrentVolChanged: triggerOsd()
    onCurrentMutedChanged: triggerOsd()

    function triggerOsd() {
        if (!initialized) return;
        showOsd = true;
        hideTimer.restart();
    }

    Timer {
        id: initGrace
        interval: 1200
        running: true
        repeat: false
        onTriggered: osdScope.initialized = true
    }

    Timer {
        id: hideTimer
        interval: 1500
        running: false
        repeat: false
        onTriggered: osdScope.showOsd = false
    }

    PanelWindow {
        visible: osdScope.showOsd
        anchors {
            bottom: true
        }
        margins.bottom: 42
        implicitWidth: 260
        implicitHeight: 52
        color: "transparent"

        Rectangle {
            anchors.fill: parent
            radius: 14
            color: Qt.rgba(Theme.bgBase.r, Theme.bgBase.g, Theme.bgBase.b, 0.94)
            border.width: 1
            border.color: osdScope.currentMuted ? Theme.error : Theme.accent

            RowLayout {
                anchors {
                    fill: parent
                    leftMargin: 14
                    rightMargin: 14
                }
                spacing: 10

                Text {
                    text: osdScope.currentMuted ? "󰖁" : "󰕾"
                    color: osdScope.currentMuted ? Theme.error : Theme.accent
                    font.family: Theme.fontFamily
                    font.pixelSize: 16
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 8
                    radius: 4
                    color: Theme.bgElevated

                    Rectangle {
                        anchors {
                            left: parent.left
                            top: parent.top
                            bottom: parent.bottom
                        }
                        width: osdScope.currentMuted ? 0 : Math.min(parent.width, parent.width * Math.min(1.0, osdScope.currentVol))
                        radius: 4
                        color: Theme.accent
                        Behavior on width { NumberAnimation { duration: 100 } }
                    }
                }

                Text {
                    text: osdScope.currentMuted ? "MUTE" : (Math.round(osdScope.currentVol * 100) + "%")
                    color: Theme.fgPrimary
                    font.family: Theme.fontFamily
                    font.pixelSize: 12
                    font.bold: true
                    Layout.minimumWidth: 38
                    horizontalAlignment: Text.AlignRight
                }
            }
        }
    }
}
