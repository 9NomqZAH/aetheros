//@ pragma UseQApplication
import Quickshell
import QtQuick

ShellRoot {
    id: shellRoot

    property bool powerMenuOpen: false

    Variants {
        model: Quickshell.screens

        TopBar {
            required property var modelData
            screen: modelData
            onPowerClicked: shellRoot.powerMenuOpen = !shellRoot.powerMenuOpen
        }
    }

    NotificationPopup {
        id: notifications
    }

    VolumeOsd {
        id: volumeOsd
    }

    PowerMenu {
        id: powerMenu
        open: shellRoot.powerMenuOpen
        onCloseRequested: shellRoot.powerMenuOpen = false
    }
}
