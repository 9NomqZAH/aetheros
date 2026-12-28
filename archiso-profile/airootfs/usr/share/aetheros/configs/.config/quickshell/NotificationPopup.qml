import Quickshell
import Quickshell.Services.Notifications
import QtQuick
import QtQuick.Layouts

Scope {
    id: notifScope

    NotificationServer {
        id: server
        actionsSupported: true
        bodyMarkupSupported: false
        imageSupported: true
        persistenceSupported: false

        onNotification: notification => {
            notification.tracked = true;
        }
    }

    PanelWindow {
        id: popupWin
        visible: server.trackedNotifications.values.length > 0

        anchors {
            top: true
            right: true
        }
        margins {
            top: 54
            right: 12
        }

        implicitWidth: 340
        implicitHeight: Math.min(540, notifCol.implicitHeight + 8)
        color: "transparent"

        ColumnLayout {
            id: notifCol
            anchors {
                top: parent.top
                left: parent.left
                right: parent.right
            }
            spacing: 8

            Repeater {
                model: server.trackedNotifications

                delegate: Rectangle {
                    id: card
                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: cardCol.implicitHeight + 22
                    radius: 12
                    color: Qt.rgba(Theme.bgSurface.r, Theme.bgSurface.g, Theme.bgSurface.b, 0.94)
                    border.width: 1
                    border.color: modelData.urgency === NotificationUrgency.Critical ? Theme.error : Theme.accent

                    Timer {
                        interval: (modelData.expireTimeout > 0 ? modelData.expireTimeout : 5000)
                        running: true
                        repeat: false
                        onTriggered: modelData.expire()
                    }

                    ColumnLayout {
                        id: cardCol
                        anchors {
                            top: parent.top
                            left: parent.left
                            right: parent.right
                            margins: 11
                        }
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            Text {
                                Layout.fillWidth: true
                                text: (modelData.appName ? modelData.appName + " — " : "") + (modelData.summary || "Notification")
                                color: Theme.accent
                                font.family: Theme.fontFamily
                                font.pixelSize: 12
                                font.bold: true
                                elide: Text.ElideRight
                            }
                            Text {
                                text: "✕"
                                color: Theme.fgMuted
                                font.family: Theme.fontFamily
                                font.pixelSize: 12
                            }
                        }

                        Text {
                            visible: modelData.body && modelData.body.length > 0
                            Layout.fillWidth: true
                            text: modelData.body || ""
                            color: Theme.fgPrimary
                            font.family: Theme.fontFamily
                            font.pixelSize: 11.5
                            wrapMode: Text.Wrap
                        }
                    }

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: modelData.dismiss()
                    }
                }
            }
        }
    }
}
