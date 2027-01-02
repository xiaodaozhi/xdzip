pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQml.Models
import Xdzip.Settings 1.0

// The archive root is independent of the host file system, even for nested archives.
OperationField {
    id: field
    required property var model
    required property string folder
    required property var navigate
    property bool local: false
    property string fullPath: ""
    property bool invalid: false
    readonly property bool keepFocusOnEnter: invalid
    readonly property string displayPath: local ? folder : "/" + folder.replace(/\/+$/, "")
    signal finished()
    visible: false
    z: 3
    placeholderText: qsTrId("browse.path")
    Accessible.name: qsTrId("browse.path")
    Accessible.description: invalid ? qsTrId("nav.missing") : ""
    CommandTooltip {
        requested: field.visible && field.invalid
        text: qsTrId("nav.missing")
    }
    onTextEdited: invalid = false
    function editPath() {
        if (!model) return;
        invalid = false;
        text = displayPath;
        visible = true;
        forceActiveFocus(Qt.ShortcutFocusReason);
        selectAll();
    }
    function dismiss() {
        visible = false;
        invalid = false;
        finished();
    }
    onActiveFocusChanged: if (!activeFocus) visible = false
    onFolderChanged: if (visible) visible = false
    onModelChanged: if (visible) visible = false
    Keys.onEscapePressed: dismiss()
    Keys.priority: Keys.BeforeItem
    Keys.onTabPressed: {
        if (!model) return;
        const value = model.completeFolder(text);
        if (value !== text) {
            text = local ? value : "/" + value;
            cursorPosition = text.length;
            invalid = false;
        }
    }
    onAccepted: {
        const openFolder = navigate;
        if (model && text.trim().length && typeof openFolder === "function" && openFolder(text)) dismiss();
        else {
            invalid = true;
            selectAll();
        }
    }
    function showChoices(item, x, y) {
        const separator = local && Qt.platform.os === "windows" ? "\\" : "/";
        const levels = [];
        let path = displayPath;
        const minimum = !local ? 1 : path.startsWith("\\\\") ? path.split(separator).slice(0,4).join(separator).length
            : Qt.platform.os === "windows" ? 3 : 1;
        while (path.length > minimum && levels.length < 64) {
            path = path.substring(0, Math.max(minimum, path.lastIndexOf(separator)));
            levels.push(path);
        }
        choices.parents = levels;
        choices.popup(item, x, y);
    }
    CommandMenu {
        id: choices
        property var parents: []
        CommandMenuItem { text: qsTrId("browse.editPath"); shortcutLabel: Qt.platform.os === "osx" ? "⌘L" : "Ctrl+L"; onTriggered: Qt.callLater(field.editPath) }
        CommandMenuItem { text: qsTrId("browse.copyPath"); onTriggered: AppSettings.copyPath(field.displayPath) }
        CommandMenuItem {
            text: qsTrId("doc.copy")
            commandVisible: !field.local && field.fullPath.length > 0
            onTriggered: AppSettings.copyPath(field.fullPath)
        }
        CommandMenuItem {
            text: qsTrId("recovery.open")
            commandVisible: field.local
            enabled: choices.visible && field.local && AppSettings.revealPath(field.displayPath, false)
            onTriggered: AppSettings.revealPath(field.displayPath, true)
        }
        Instantiator {
            model: choices.parents
            delegate: CommandMenuItem {
                required property string modelData
                text: modelData
                userData: true
                onTriggered: AppSettings.copyPath(modelData)
            }
            onObjectAdded: (index, item) => choices.insertItem(index + 2, item)
            onObjectRemoved: (index, item) => choices.removeItem(item)
        }
    }
}
