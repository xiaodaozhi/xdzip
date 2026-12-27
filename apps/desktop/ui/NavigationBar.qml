pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import Xdzip.Settings 1.0
import "DiskPaths.js" as DiskPaths

ColumnLayout {
    id: bar
    required property var page
    required property var reader
    property bool editing: false
    property int editingIndex: -1
    property string message: ""
    spacing: Theme.mainFileActionGap
    function edit(index) {
        editingIndex = index;
        editor.text = index < 0 ? (reader.location.split("/").filter(s => s).pop() || reader.title) : AppSettings.bookmarks[index].name;
        editing = true;
        message = "";
        editor.forceActiveFocus();
        editor.selectAll();
    }
    function commit() {
        if (!editor.text.trim()) return;
        if (AppSettings.editBookmark(editingIndex, editor.text, reader.place(false))) {
            bookmarks.currentIndex = editingIndex < 0 ? AppSettings.bookmarks.length - 1 : editingIndex;
            editing = false;
            message = "";
        } else message = qsTrId("recent.failed");
    }
    function navigate() {
        const place = AppSettings.bookmarks[bookmarks.currentIndex];
        if (!place) return;
        message = "";
        const success = page.sessionManager ? page.sessionManager.openPlace(place) : reader.visit(place);
        if (!success) message = qsTrId("nav.missing");
    }
    component Tool: ArchiveAction {
        required property string label
        implicitWidth: Theme.mainIconButtonSize
        implicitHeight: Theme.mainIconButtonSize
        Accessible.name: label
        explanation: label
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.mainFileActionGap
        Tool {
            objectName: "navigateBack"
            asset: "chevron-right"; glyphMirrored: true; label: qsTrId("nav.back")
            enabled: bar.reader.canBack && !bar.reader.busy
            onClicked: bar.reader.travel(false)
        }
        Tool {
            objectName: "navigateForward"
            asset: "chevron-right"; label: qsTrId("nav.forward")
            enabled: bar.reader.canForward && !bar.reader.busy
            onClicked: bar.reader.travel(true)
        }
        OperationSelect {
            id: bookmarks
            objectName: "directoryBookmarks"
            density: Theme.operationProgressDensity
            implicitHeight: Theme.operationFormHeight(fieldLineHeight)
            visible: !bar.editing
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            model: AppSettings.bookmarks.map(p => p.name)
            Accessible.name: qsTrId("nav.bookmarks")
            displayText: currentText || qsTrId("nav.bookmarks")
            enabled: count > 0
            onActivated: bar.navigate()
        }
        OperationField {
            id: editor
            objectName: "bookmarkName"
            density: Theme.operationProgressDensity
            visible: bar.editing
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            implicitHeight: Theme.operationFormHeight(fieldLineHeight)
            maximumLength: 160
            Accessible.name: qsTrId("ui.d44e9b3d3b31")
            onAccepted: bar.commit()
            Keys.onEscapePressed: bar.editing = false
        }
        ArchiveAction {
            visible: bar.editing
            text: qsTrId("create.savePreset")
            enabled: !!editor.text.trim()
            onClicked: bar.commit()
        }
        ArchiveAction {
            visible: !bar.editing
            objectName: "bookmarkAdd"
            text: qsTrId("nav.add")
            enabled: bar.reader.ready && !bar.reader.busy && bookmarks.count < 64
            onClicked: bar.edit(-1)
        }
        Tool {
            id: menuButton
            asset: "more"; label: qsTrId("nav.bookmarks")
            visible: !bar.editing
            onClicked: more.popup(menuButton, 0, height)
            CommandMenu {
                id: more
                CommandMenuItem {
                    text: qsTrId("ui.c771248e511f")
                    enabled: bookmarks.currentIndex >= 0
                    onTriggered: bar.navigate()
                }
                CommandMenuItem {
                    text: qsTrId("entry.edit.rename")
                    enabled: bookmarks.currentIndex >= 0
                    onTriggered: bar.edit(bookmarks.currentIndex)
                }
                CommandMenuItem {
                    text: qsTrId("wallpaper.remove")
                    enabled: bookmarks.currentIndex >= 0
                    onTriggered: if (!AppSettings.editBookmark(bookmarks.currentIndex, "", {})) bar.message = qsTrId("recent.failed")
                }
                CommandMenuSeparator {}
                CommandMenuItem {
                    text: qsTrId("nav.reopen")
                    enabled: !!bar.page.sessionManager
                    onTriggered: bar.page.reopenLast()
                }
                CommandMenuItem {
                    text: qsTrId("nav.restore")
                    enabled: AppSettings.recentEnabled
                    checkable: true
                    checked: AppSettings.restoreSession
                    onTriggered: {
                        AppSettings.setRestoreSession(!AppSettings.restoreSession);
                        if (bar.page.sessionManager) bar.page.sessionManager.saveWorkspace();
                    }
                }
            }
        }
        Tool { label: qsTrId("tabs.closeCommand"); asset: "close"; onClicked: if (bar.editing) bar.editing = false; else { bar.message = ""; bar.page.showNavigation = false; } }
    }
    OperationPathText {
        visible: !bar.editing && !!text
        Layout.fillWidth: true
        font.pixelSize: Theme.mainSummarySize
        color: Theme.textSecondary
        text: {
            const p = AppSettings.bookmarks[bookmarks.currentIndex];
            return p ? [DiskPaths.toNativeSeparators(p.source || "")].concat((p.layers || []).map(l => l.name)).concat([p.folder]).filter(s => s).join(" / ") : "";
        }
    }
    Text {
        visible: !!text
        Layout.fillWidth: true
        color: Theme.menuDanger
        font.pixelSize: Theme.mainSummarySize
        text: bar.message
        wrapMode: Text.Wrap
    }
}
