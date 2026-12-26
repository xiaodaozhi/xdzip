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
    property var report: ({})
    readonly property var rows: report.entries || []
    readonly property color verifiedInk: Theme.dark ? "#72d7b6" : "#087355"
    readonly property bool exported: !!report.directory

    function scan(path: string, directory: string) {
        if (!path.length || loading) return;
        const expected = directory.length ? report.fingerprint : "";
        source = path;
        loading = true;
        report = {};
        if (!controller.requestRecovery(path, directory, expected)) {
            loading = false;
            report = {error: qsTrId("recovery.error")};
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
            source = "";
            report = {};
        } else choose.forceActiveFocus();
    }
    Connections {
        target: root.controller
        function onRecoveryLoaded(data) {
            if (!root.loading) return;
            root.loading = false;
            root.report = data;
            list.positionViewAtBeginning();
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
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ColumnLayout {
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
                    text: root.source ? DiskPaths.toNativeSeparators(root.source) : root.title
                    font.family: root.source ? Theme.userDataFontFamily : Theme.uiFontFamily
                    font.weight: root.source ? Font.Normal : Font.DemiBold
                }
                OperationButton {
                    id: choose
                    objectName: "recoveryChoose"
                    enabled: !root.loading
                    text: qsTrId("recovery.choose")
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
                Caption {
                    anchors.centerIn: parent
                    width: parent.width - 2 * Theme.operationCardInset
                    visible: !root.rows.length
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    color: root.report.error ? Theme.menuDanger : Theme.textSecondary
                    text: root.report.error || (root.loading ? qsTrId("recovery.busy") : qsTrId("recovery.hint"))
                }
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: 1
                    visible: root.rows.length > 0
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
                            Caption { text: qsTrId("recovery.verified") + "  " + (root.report.verified || 0); color: root.verifiedInk }
                            Item { Layout.fillWidth: true }
                            Caption { text: qsTrId("recovery.unverified") + "  " + (root.report.unverified || 0) }
                            Item { Layout.fillWidth: true }
                            Caption { text: qsTrId("recovery.failed") + "  " + (root.report.failed || 0); color: Theme.menuDanger }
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
                                            text: DiskPaths.toNativeSeparators(entry.modelData.output)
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
                visible: root.rows.length > 0 && !root.exported
                wrapMode: Text.Wrap
                text: qsTrId("recovery.hint")
            }
        }
        OperationFooter {
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "recoveryClose"
                text: root.loading ? qsTrId("common.cancel") : qsTrId("tabs.closeCommand")
                onClicked: root.close()
            }
            OperationFooterButton {
                objectName: "recoveryExport"
                primary: true
                enabled: !root.loading && !!root.report.verified
                text: qsTrId("recovery.export")
                onClicked: {
                    const directory = root.controller.chooseTarget("", root);
                    if (directory) root.scan(root.source, directory);
                }
            }
        }
    }
}
