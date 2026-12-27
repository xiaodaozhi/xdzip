pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "recoveryWindow"
    required property var controller
    title: qsTrId("recovery.title")
    modality: Qt.WindowModal
    clientWidth: Theme.operationChecksumWidth
    requestedHeight: Math.min(Theme.operationChecksumClientHeight,
                              Screen.desktopAvailableHeight - Theme.confirmationScreenMargin)
    property string source: ""
    property bool loading: false
    property bool saving: false
    property string notice: ""
    property var report: ({})
    readonly property bool hasResults: rows.length > 0
    readonly property var rows: report.entries || []
    readonly property color verifiedInk: Theme.dark ? "#72d7b6" : "#087355"
    readonly property bool exported: !!report.directory

    function scan(path: string, directory: string) {
        if (!path.length || loading) return;
        const expected = directory.length ? report.fingerprint : "";
        notice = "";
        saving = directory.length > 0;
        source = path;
        loading = true;
        report = {};
        closeAction.forceActiveFocus();
        if (!controller.requestRecovery(path, directory, expected)) {
            loading = false;
            report = {error: qsTrId("recovery.error")};
            choose.forceActiveFocus();
        }
    }
    function resultLabel(row: var): string {
        if (row.status === "verified")
            return row.reason ? qsTrId("recovery.writeFailed") : row.output ? qsTrId("recovery.saved") : qsTrId("recovery.verified");
        if (row.reason === "encrypted") return qsTrId("search.encrypted");
        if (row.reason === "unsafe_name") return qsTrId("recovery.unsafe");
        if (row.reason === "truncated") return qsTrId("recovery.truncated");
        if (row.reason === "integrity_error") return qsTrId("recovery.damaged");
        return row.status === "failed" ? qsTrId("recovery.failed") : qsTrId("recovery.unverified");
    }
    onVisibleChanged: {
        if (!visible) {
            if (loading) controller.cancelRecovery();
            loading = false;
            saving = false;
            notice = "";
            source = "";
            report = {};
        } else if (loading) closeAction.forceActiveFocus();
        else choose.forceActiveFocus();
    }
    Connections {
        target: root.controller
        function onRecoveryLoaded(data) {
            if (!root.loading) return;
            root.loading = false;
            root.report = data;
            list.positionViewAtBeginning();
            if (root.hasResults) {
                if (data.verified) saveAction.forceActiveFocus();
                else reselect.forceActiveFocus();
            } else choose.forceActiveFocus();
        }
    }
    component Caption: Text {
        font.pixelSize: Theme.operationResultBodySize
        textFormat: Text.PlainText
        color: Theme.textSecondary
        verticalAlignment: Text.AlignVCenter
    }
    component FileLabel: OperationPathText {
        Layout.fillWidth: true
        font.family: Theme.userDataFontFamily
        font.pixelSize: Theme.operationResultBodySize
        color: Theme.text
        verticalAlignment: Text.AlignVCenter
    }
    component CenteredLabel: Caption {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ScrollView {
            id: start
            visible: !root.hasResults
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            Item {
                width: start.availableWidth
                height: Math.max(start.availableHeight, hero.implicitHeight + 2 * Theme.confirmationContentInset)
                ColumnLayout {
                    id: hero
                    anchors.centerIn: parent
                    width: parent.width - 2 * Theme.confirmationContentInset
                    spacing: Theme.confirmationSectionGap
                    Item {
                        Layout.alignment: Qt.AlignHCenter
                        implicitWidth: Theme.operationHeaderIconSize
                        implicitHeight: implicitWidth
                        BusyIndicator {
                            anchors.fill: parent
                            running: root.loading
                            visible: running
                        }
                        UiIcon {
                            visible: !root.loading
                            anchors.fill: parent
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "file-archive.png"
                            UiIcon {
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                width: Theme.operationControlIndicatorSize
                                height: width
                                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "status-warning.png"
                            }
                        }
                    }
                    CenteredLabel {
                        objectName: "recoveryHeading"
                        font.pixelSize: Theme.operationHeaderTitleSize
                        font.weight: Font.DemiBold
                        color: Theme.text
                        text: root.loading ? (root.saving ? qsTrId("recovery.saving") : qsTrId("recovery.busy"))
                            : qsTrId("recovery.heading")
                    }
                    FileLabel {
                        visible: root.source.length > 0
                        horizontalAlignment: Text.AlignHCenter
                        text: DiskPaths.toNativeSeparators(root.source)
                    }
                    CenteredLabel {
                        id: explanation
                        objectName: "recoveryExplanation"
                        color: root.report.error || root.notice ? Theme.menuDanger : Theme.textSecondary
                        text: root.notice || root.report.error || (root.loading
                            ? (root.saving ? qsTrId("recovery.hint") : qsTrId("recovery.checking"))
                            : qsTrId("recovery.intro"))
                    }
                    OperationButton {
                        id: choose
                        objectName: "recoveryChoose"
                        visible: !root.loading
                        Layout.alignment: Qt.AlignHCenter
                        primary: true
                        text: qsTrId("recovery.choose")
                        onClicked: root.scan(root.controller.chooseRecoveryFile(root), "")
                        onActiveFocusChanged: if (activeFocus) Qt.callLater(() => root.revealFocus(start))
                    }
                    CenteredLabel {
                        visible: !root.loading && explanation.text !== text
                        text: qsTrId("recovery.onlyZip")
                        font.pixelSize: Theme.operationResultNoteSize
                    }
                }
            }
        }
        ColumnLayout {
            visible: root.hasResults
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            Layout.margins: Theme.confirmationContentInset
            spacing: Theme.confirmationSectionGap
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.operationResultCardGap
                FileLabel {
                    objectName: "recoverySource"
                    text: DiskPaths.toNativeSeparators(root.source)
                    font.weight: Font.DemiBold
                }
                OperationButton {
                    id: reselect
                    objectName: "recoveryReselect"
                    text: qsTrId("recovery.reselect")
                    onClicked: root.scan(root.controller.chooseRecoveryFile(root), "")
                }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                color: Theme.surface
                radius: Theme.operationControlRadius
                border.color: Theme.operationCardBorder
                clip: true
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 1
                    spacing: 0
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: totals.implicitHeight + 2 * Theme.operationResultCardGap
                        radius: Theme.operationControlRadius
                        color: Theme.operationCard
                        RowLayout {
                            id: totals
                            anchors.centerIn: parent
                            width: parent.width - 2 * Theme.operationCardInset
                            spacing: Theme.operationResultCardGap
                            CenteredLabel {
                                objectName: "recoveryGoodCount"
                                color: (root.exported ? root.report.exported : root.report.verified) ? root.verifiedInk : Theme.textSecondary
                                text: root.exported ? qsTrId("recovery.saved") + "  " + (root.report.exported || 0)
                                    : qsTrId("recovery.verified") + "  " + (root.report.verified || 0)
                            }
                            CenteredLabel {
                                text: root.exported ? qsTrId("recovery.unrecoverable") + "  " + ((root.report.unverified || 0) + (root.report.failed || 0))
                                    : qsTrId("recovery.unverified") + "  " + (root.report.unverified || 0)
                            }
                            CenteredLabel {
                                objectName: "recoveryFailedCount"
                                color: (root.exported ? root.report.write_failed : root.report.failed) ? Theme.menuDanger : Theme.textSecondary
                                text: root.exported ? qsTrId("recovery.writeFailed") + "  " + (root.report.write_failed || 0)
                                    : qsTrId("recovery.broken") + "  " + (root.report.failed || 0)
                            }
                        }
                    }
                    ScrollView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: 0
                        clip: true
                        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                        ListView {
                            id: list
                            objectName: "recoveryRows"
                            clip: true
                            model: root.rows
                            delegate: Item {
                                id: entry
                                required property var modelData
                                required property int index
                                width: ListView.view.width
                                height: content.implicitHeight + 2 * Theme.operationResultCardGap
                                Rectangle {
                                    visible: entry.index > 0
                                    x: Theme.operationCardInset
                                    width: parent.width - 2 * x
                                    height: 1
                                    color: Theme.border
                                }
                                RowLayout {
                                    id: content
                                    anchors.centerIn: parent
                                    width: parent.width - 2 * Theme.operationCardInset
                                    spacing: Theme.operationResultCardGap
                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        spacing: Theme.operationControlVerticalInset
                                        FileLabel {
                                            text: entry.modelData.name || ("#" + entry.modelData.offset)
                                        }
                                        FileLabel {
                                            visible: !!entry.modelData.output && entry.modelData.name !== entry.modelData.output
                                            text: DiskPaths.toNativeSeparators(entry.modelData.output || "")
                                            color: Theme.textSecondary
                                        }
                                    }
                                    Caption {
                                        text: root.resultLabel(entry.modelData)
                                        color: entry.modelData.status === "unverified" ? Theme.textSecondary
                                            : entry.modelData.status === "failed" || entry.modelData.reason ? Theme.menuDanger : root.verifiedInk
                                    }
                                }
                            }
                        }
                    }
                }
            }
            FileLabel {
                visible: root.exported
                objectName: "recoveryOutput"
                text: DiskPaths.toNativeSeparators(root.report.directory || "")
                color: Theme.textSecondary
            }
            Caption {
                Layout.fillWidth: true
                objectName: "recoveryResultHint"
                visible: !root.exported || !!root.notice
                wrapMode: Text.Wrap
                color: root.notice ? Theme.menuDanger : Theme.textSecondary
                text: root.notice || (root.report.verified ? qsTrId("recovery.hint") : qsTrId("recovery.none"))
            }
        }
        OperationFooter {
            Layout.fillWidth: true
            OperationFooterButton {
                id: closeAction
                objectName: "recoveryClose"
                text: root.loading ? qsTrId("common.cancel") : qsTrId("tabs.closeCommand")
                onClicked: root.close()
            }
            OperationFooterButton {
                id: saveAction
                objectName: "recoveryExport"
                visible: root.hasResults && !!root.report.verified
                primary: true
                text: root.exported ? qsTrId("recovery.open") : qsTrId("recovery.export", root.report.verified || 0)
                onClicked: {
                    if (root.exported) {
                        root.notice = root.controller.openRecoveryDirectory() ? "" : qsTrId("recovery.openFailed");
                        return;
                    }
                    const directory = root.controller.chooseTarget("", root);
                    if (directory) root.scan(root.source, directory);
                }
            }
        }
    }
    DropArea {
        objectName: "recoveryDrop"
        anchors.fill: parent
        enabled: !root.loading
        onEntered: drag => {
            drag.accepted = drag.hasUrls && drag.urls.length === 1 && !!(drag.supportedActions & Qt.CopyAction);
        }
        onDropped: drop => {
            const path = root.controller.recoveryDropPath(drop.urls);
            if (!path) {
                root.notice = qsTrId("recovery.dropError");
                drop.accepted = false;
                return;
            }
            drop.accept(Qt.CopyAction);
            root.scan(path, "");
        }
        Rectangle {
            anchors.fill: parent
            visible: parent.containsDrag
            color: Qt.rgba(Theme.selection.r, Theme.selection.g, Theme.selection.b, 0.9)
            border.color: Theme.accentInk
            radius: Theme.operationControlRadius
            Caption {
                anchors.centerIn: parent
                color: Theme.text
                text: qsTrId("recovery.choose")
            }
        }
    }
}
