pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import Xdzip.Settings 1.0

// A few shared labels show explanatory prose instead of a path in their result state.
Text {
    id: label
    property bool pathMode: true
    property string fullPath: text
    property bool pathActions: pathMode
    property var customMenu: null
    Layout.minimumWidth: 0
    textFormat: Text.PlainText
    wrapMode: pathMode ? Text.NoWrap : Text.WrapAnywhere
    maximumLineCount: pathMode ? 1 : 2147483647
    elide: pathMode ? Text.ElideMiddle : Text.ElideNone
    Accessible.name: pathMode ? fullPath : text
    activeFocusOnTab: pathActions && fullPath.length > 0
    Keys.onShortcutOverride: event => {
        if (pathActions && event.matches(StandardKey.Copy)) event.accepted = true;
    }
    Keys.onPressed: event => {
        if (!pathActions) return;
        if (event.matches(StandardKey.Copy)) {
            AppSettings.copyPath(fullPath);
            event.accepted = true;
        } else if (event.key === Qt.Key_Menu || event.key === Qt.Key_Return || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
            showMenu();
            event.accepted = true;
        }
    }
    function showMenu() {
        if (!pathActions || !fullPath.length) return;
        const showCustom = customMenu;
        if (typeof showCustom === "function") {
            showCustom();
            return;
        }
        const menu = pathCommands.createObject(label) as CommandMenu;
        menu.popup(label, 0, height);
    }
    Component {
        id: pathCommands
        CommandMenu {
            onClosed: destroy()
            CommandMenuItem {
                text: qsTrId("desktop.copy")
                onTriggered: AppSettings.copyPath(label.fullPath)
            }
            CommandMenuItem {
                text: qsTrId("recovery.open")
                enabled: AppSettings.revealPath(label.fullPath, false)
                onTriggered: AppSettings.revealPath(label.fullPath, true)
            }
        }
    }
    TapHandler {
        acceptedButtons: Qt.RightButton
        enabled: label.pathActions && label.fullPath.length > 0
        onTapped: label.showMenu()
    }
    HoverHandler { id: hover; enabled: label.pathMode && (label.truncated || label.text !== label.fullPath) }
    CommandTooltip {
        userData: true
        singleLine: true
        deferMeasurement: true
        requested: (hover.hovered || label.activeFocus) && label.pathMode && (label.truncated || label.text !== label.fullPath)
        text: label.fullPath
    }
}
