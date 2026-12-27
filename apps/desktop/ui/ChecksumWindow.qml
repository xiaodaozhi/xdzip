pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "checksumWindow"
    required property var controller
    signal dismissed()
    title: qsTrId("hash.title")
    modality: Qt.WindowModal
    clientWidth: Theme.operationChecksumWidth
    requestedHeight: Math.min(Theme.operationChecksumClientHeight,
                              Screen.desktopAvailableHeight - Theme.confirmationScreenMargin)
    property string session: ""
    property bool selection: false
    property var inputs: []
    property bool loading: false
    property string manifest: ""
    property string output: ""
    property string problem: ""
    property var report: ({})
    readonly property var rows: report.entries || []
    readonly property bool local: !session.length
    readonly property var algorithms: ["sha256", "sha512", "blake3", "sha1", "md5", "crc32"]
    readonly property string algorithm: algorithms[method.currentIndex] || "sha256"
    readonly property bool canCompute: !local || inputs.length > 0
    readonly property string sourceName: local ? (inputs.length ? inputs[0] : "") : controller.title

    function openFor(archive: bool, selected: bool) {
        session = archive ? controller.sessionId : "";
        if (archive && !session.length) return;
        selection = selected;
        method.currentIndex = 0;
        present();
        closeButton.forceActiveFocus();
        if (archive) run("", "");
    }
    function run(check: string, save: string) {
        if (loading) return;
        manifest = check;
        output = save;
        problem = "";
        report = {};
        loading = true;
        if (!controller.requestHash(session, selection, check.length ? [] : inputs, algorithm, check, save)) {
            loading = false;
            problem = qsTrId("hash.error");
        }
    }
    function chooseFiles() {
        const paths = controller.chooseHashFiles(root);
        if (!paths.length) return;
        inputs = paths;
        run("", "");
    }
    function chooseManifest(save: bool) {
        const file = controller.chooseManifest(save, algorithm === "crc32" ? "sfv" : algorithm, sourceName, root);
        if (!file.length) return;
        if (!save) {
            const extension = file.split(".").pop().toLowerCase();
            const index = algorithms.indexOf(extension === "sfv" ? "crc32" : extension === "b3" ? "blake3" : extension);
            if (index >= 0) method.currentIndex = index;
        }
        run(save ? "" : file, save ? file : "");
    }
    onVisibleChanged: {
        if (!visible) {
            if (loading) controller.cancelHash();
            loading = false;
            report = {};
            inputs = [];
            session = "";
            manifest = "";
            output = "";
            problem = "";
            dismissed();
        }
    }
    Connections {
        target: root.controller
        function onHashLoaded(data) {
            if (!root.loading) return;
            root.loading = false;
            root.problem = data.error || "";
            root.report = data;
            list.positionViewAtBeginning();
        }
    }

    component Caption: Text {
        font.pixelSize: Theme.operationResultBodySize
        color: Theme.textSecondary
        textFormat: Text.PlainText
        elide: Text.ElideRight
        maximumLineCount: 1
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
                OperationSelect {
                    id: method
                    objectName: "hashAlgorithm"
                    enabled: !root.loading
                    model: ["SHA-256", "SHA-512", "BLAKE3", "SHA-1", "MD5", "CRC32"]
                    density: Theme.operationProgressDensity
                    implicitContentWidthPolicy: ComboBox.WidestText
                    Accessible.name: qsTrId("hash.algorithm")
                    Layout.preferredWidth: Math.max(146 * Theme.fontScale, implicitWidth)
                    Layout.preferredHeight: root.controlHeight
                    onActivated: if (root.manifest.length || root.canCompute) root.run(root.manifest, "")
                }
                Item { Layout.fillWidth: true }
                OperationButton {
                    id: files
                    objectName: "hashChoose"
                    visible: root.local
                    enabled: !root.loading
                    text: qsTrId("hash.files")
                    Layout.preferredHeight: root.controlHeight
                    onClicked: root.chooseFiles()
                }
                OperationButton {
                    id: verify
                    objectName: "hashVerify"
                    visible: !root.selection
                    enabled: !root.loading
                    text: qsTrId("hash.verify")
                    Layout.preferredHeight: root.controlHeight
                    onClicked: root.chooseManifest(false)
                }
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                radius: Theme.operationResultCardRadius
                color: Theme.operationCard
                border.color: Theme.operationCardBorder
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: Theme.operationResultCardInset
                    spacing: Theme.operationResultCardGap
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.operationResultCardGap
                        Caption {
                            font.weight: Font.DemiBold
                            color: root.report.failed > 0 ? Theme.menuDanger : Theme.text
                            text: root.loading ? qsTrId("hash.busy") : root.rows.length
                                ? root.report.verified ? qsTrId("hash.summary").arg(root.rows.length).arg(root.report.failed)
                                : root.output.length ? qsTrId("hash.saved") : qsTrId("hash.count").arg(root.rows.length)
                                : qsTrId("hash.title")
                        }
                        OperationPathText {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            text: DiskPaths.toNativeSeparators(root.manifest || root.output || root.sourceName)
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.operationResultBodySize
                            color: Theme.textSecondary
                            horizontalAlignment: Text.AlignRight
                        }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: 0
                        color: Theme.surface
                        radius: Theme.operationControlRadius
                        border.color: Theme.operationCardBorder
                        Text {
                            anchors.centerIn: parent
                            width: parent.width - 2 * Theme.operationCardInset
                            visible: !root.rows.length
                            text: root.problem || (root.loading ? qsTrId("hash.busy") : qsTrId("hash.hint"))
                            font.pixelSize: Theme.operationResultBodySize
                            color: root.problem ? Theme.menuDanger : Theme.textSecondary
                            horizontalAlignment: Text.AlignHCenter
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        ScrollView {
                            anchors.fill: parent
                            anchors.margins: Theme.operationControlVerticalInset
                            clip: true
                            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                            ListView {
                                id: list
                                objectName: "hashRows"
                                clip: true
                                model: root.rows
                                snapMode: ListView.SnapToItem
                                readonly property real rowHeight: Math.ceil(Theme.operationResultBodySize * 3.3) + 20
                                delegate: Item {
                                    id: row
                                    required property int index
                                    required property var modelData
                                    readonly property bool failed: modelData.status === "missing" || modelData.status === "mismatch"
                                    width: list.width
                                    height: Math.max(list.rowHeight, list.height / Math.max(1, Math.floor(list.height / list.rowHeight)))
                                    Rectangle {
                                        visible: row.index > 0
                                        x: Theme.operationResultCardInset
                                        width: parent.width - 2 * x
                                        height: 1
                                        color: Theme.border
                                    }
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: Theme.operationResultCardInset
                                        anchors.rightMargin: Theme.operationCardInset
                                        spacing: Theme.operationResultCardGap
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            spacing: Theme.operationControlVerticalInset
                                            OperationPathText {
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                font.family: Theme.userDataFontFamily
                                                font.pixelSize: Theme.operationResultBodySize
                                                color: Theme.text
                                                text: root.local ? DiskPaths.toNativeSeparators(row.modelData.path) : row.modelData.path
                                            }
                                            OperationPathText {
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                font.family: Theme.userDataFontFamily
                                                font.pixelSize: Theme.operationResultBodySize
                                                color: Theme.textSecondary
                                                text: row.modelData.digest || row.modelData.expected || ""
                                            }
                                        }
                                        Caption {
                                            visible: root.report.verified === true
                                            text: row.modelData.status === "missing" ? qsTrId("hash.missing")
                                                : row.failed ? qsTrId("hash.mismatch") : qsTrId("hash.ok")
                                            color: row.failed ? Theme.menuDanger : Theme.accentInk
                                        }
                                        OperationButton {
                                            objectName: "hashCopy" + row.index
                                            enabled: !!row.modelData.digest
                                            text: qsTrId("desktop.copy")
                                            onClicked: root.controller.copyDigest(row.modelData.digest)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        OperationFooter {
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "hashSave"
                visible: !root.loading && !root.manifest.length && (root.rows.length > 0 || root.output.length > 0)
                text: qsTrId("hash.save")
                onClicked: root.chooseManifest(true)
            }
            OperationFooterButton {
                id: closeButton
                objectName: "hashClose"
                primary: true
                text: root.loading ? qsTrId("common.cancel") : qsTrId("tabs.closeCommand")
                onClicked: root.close()
            }
        }
    }
    readonly property real controlHeight: Math.max(method.implicitHeight, files.implicitHeight, verify.implicitHeight)
}
