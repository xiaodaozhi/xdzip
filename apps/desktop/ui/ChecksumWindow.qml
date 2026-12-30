pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "checksumWindow"
    required property var controller
    signal dismissed()
    title: qsTrId("hash.title")
    modality: Qt.WindowModal
    clientWidth: Theme.operationChecksumWidth
    requestedHeight: Math.min(Math.ceil(body.implicitHeight + 2 * Theme.confirmationContentInset + footer.implicitHeight),
                              Theme.operationChecksumClientHeight,
                              Screen.desktopAvailableHeight - Theme.confirmationScreenMargin)
    property string session: ""
    property bool selection: false
    property var inputs: []
    property bool loading: false
    property string manifest: ""
    property var candidates: []
    readonly property var candidate: candidates[choice.currentIndex] || null
    property string output: ""
    property string problem: ""
    property var report: ({})
    readonly property var rows: report.entries || []
    readonly property bool local: !session.length
    readonly property var algorithms: ["sha256", "sha512", "blake3", "sha1", "md5", "crc32"]
    readonly property string algorithm: algorithms[method.currentIndex] || "sha256"
    readonly property bool canCompute: !local || inputs.length > 0
    readonly property string sourceName: local ? (inputs.length ? inputs[0] : "") : controller.title
    readonly property font pathFont: Qt.font({family: Theme.userDataFontFamily, pixelSize: Math.round(Theme.operationResultBodySize)})
    readonly property font digestFont: UiFonts.editorTextFont(Theme.operationSupportFontSize)
    readonly property real rowTextGap: Theme.operationAddingSourceListVerticalInset
    readonly property real rowHeight: Math.max(Theme.operationInputRowHeight,
        Math.ceil(pathMetrics.height + digestMetrics.height + rowTextGap + 2 * Theme.operationControlVerticalInset))

    FontMetrics { id: pathMetrics; font: root.pathFont }
    FontMetrics { id: digestMetrics; font: root.digestFont }

    function openFor(archive: bool, selected: bool) {
        session = archive ? controller.sessionId : "";
        if (archive && !session.length) return;
        selection = selected;
        method.currentIndex = 0;
        present();
        closeButton.forceActiveFocus();
        if (archive) start("", "", !selected);
    }
    function verifyCandidate() {
        if (!candidate || loading) return;
        method.currentIndex = algorithms.indexOf(candidate.algorithm);
        start(candidate.id, "", true);
    }
    function run(check: string, save: string) {
        start(check, save, false);
    }
    function start(check: string, save: string, discover: bool) {
        if (loading) return;
        manifest = discover && candidate ? candidate.name : check;
        output = save;
        problem = "";
        report = {};
        loading = true;
        if (!controller.requestHash(session, selection, check.length ? [] : inputs, algorithm, check, save, discover)) {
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
            candidates = [];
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
            if (data.candidates) {
                root.candidates = data.candidates;
                choice.currentIndex = 0;
                if (root.candidate) method.currentIndex = root.algorithms.indexOf(root.candidate.algorithm);
            }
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

    component CopyButton: ArchiveAction {
        id: copy
        Layout.preferredWidth: Theme.operationControlCompactIconButtonSize
        Layout.preferredHeight: Layout.preferredWidth
        explanation: qsTrId("desktop.copy")
        Accessible.name: explanation
        contentItem: Item {
            implicitHeight: Theme.operationControlCompactIconGlyphSize
            implicitWidth: implicitHeight
            Item {
                objectName: "hashCopyGlyph"
                anchors.centerIn: parent
                width: Theme.operationControlCompactIconGlyphSize
                height: width
                opacity: copy.enabled ? 1 : 0.5
                Rectangle {
                    width: parent.width * 0.65
                    height: parent.height * 0.72
                    anchors.top: parent.top
                    anchors.left: parent.left
                    radius: 2
                    antialiasing: true
                    color: "transparent"
                    border.color: Theme.text
                }
                Rectangle {
                    width: parent.width * 0.65
                    height: parent.height * 0.72
                    anchors.bottom: parent.bottom
                    anchors.right: parent.right
                    radius: 2
                    antialiasing: true
                    color: Qt.tint(Theme.surface, (copy.background as Rectangle).color)
                    border.color: Theme.text
                }
            }
        }
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ColumnLayout {
            id: body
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
                    implicitContentWidthPolicy: ComboBox.WidestText
                    Accessible.name: qsTrId("hash.algorithm")
                    Layout.preferredWidth: Math.max(146 * Theme.fontScale, implicitWidth)
                    Layout.preferredHeight: root.controlHeight
                    onActivated: if (root.manifest.length || root.canCompute) root.run(root.candidates.length ? "" : root.manifest, "")
                }
                OperationButton {
                    visible: root.candidates.length > 0
                    enabled: !root.loading
                    text: qsTrId("hash.compute")
                    Layout.preferredHeight: root.controlHeight
                    onClicked: root.run("", "")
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
                    text: root.candidates.length ? qsTrId("hash.browse") : qsTrId("hash.verify")
                    Layout.preferredHeight: root.controlHeight
                    onClicked: root.chooseManifest(false)
                }
            }
            RowLayout {
                visible: root.candidates.length > 0
                Layout.fillWidth: true
                spacing: Theme.operationResultCardGap
                OperationSelect {
                    id: choice
                    objectName: "hashCandidates"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredHeight: Math.max(implicitHeight, verifyCandidateButton.implicitHeight)
                    enabled: !root.loading
                    Accessible.name: qsTrId("hash.verify")
                    model: root.candidates.map(c => (c.internal ? qsTrId("hash.inside") : qsTrId("hash.beside")).arg(c.name))
                    onActivated: {
                        if (root.candidate) method.currentIndex = root.algorithms.indexOf(root.candidate.algorithm);
                        root.report = {};
                        root.problem = "";
                        root.manifest = "";
                        root.output = "";
                    }
                }
                OperationButton {
                    id: verifyCandidateButton
                    objectName: "hashVerifyCandidate"
                    Layout.preferredHeight: choice.Layout.preferredHeight
                    enabled: !!root.candidate && !root.loading
                    text: qsTrId("hash.start")
                    onClicked: root.verifyCandidate()
                }
            }
            ReportCard {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                implicitHeight: results.implicitHeight + 2 * Theme.operationResultCardInset

                ColumnLayout {
                    id: results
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
                            text: root.candidate?.internal && root.manifest === root.candidate.name ? root.manifest : DiskPaths.toNativeSeparators(root.manifest || root.output || root.sourceName)
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.operationResultBodySize
                            color: Theme.textSecondary
                            horizontalAlignment: Text.AlignRight
                        }
                    }
                    Text {
                        visible: root.candidates.length > 0
                        Layout.fillWidth: true
                        font.pixelSize: Theme.operationSupportFontSize
                        color: Theme.textSecondary
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                        text: qsTrId("hash.scope")
                    }
                    ReportCard {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: 0
                        implicitHeight: root.rows.length ? root.rows.length * root.rowHeight + 2 * Theme.operationAddingSourceListVerticalInset
                            : hint.implicitHeight + 2 * Theme.operationResultCardInset
                        listSurface: true
                        Text {
                            id: hint
                            anchors.centerIn: parent
                            width: parent.width - 2 * Theme.operationCardInset
                            visible: !root.rows.length
                            text: root.problem || (root.loading ? qsTrId("hash.busy") : root.candidate
                                ? (root.candidate.internal ? qsTrId("hash.members") : qsTrId("hash.fileOnly"))
                                : qsTrId("hash.hint"))
                            font.pixelSize: root.problem ? Theme.operationResultBodySize : Theme.operationSupportFontSize
                            color: root.problem ? Theme.menuDanger : Theme.textSecondary
                            horizontalAlignment: Text.AlignHCenter
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                        }
                        ScrollView {
                            anchors.fill: parent
                            anchors.margins: Theme.operationAddingSourceListVerticalInset
                            clip: true
                            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                            ScrollBar.vertical.policy: ScrollBar.AsNeeded
                            ListView {
                                id: list
                                objectName: "hashRows"
                                clip: true
                                boundsBehavior: Flickable.StopAtBounds
                                model: root.rows
                                delegate: Item {
                                    id: row
                                    required property int index
                                    required property var modelData
                                    readonly property bool failed: modelData.status === "missing" || modelData.status === "mismatch"
                                    width: list.width
                                    height: root.rowHeight
                                    Rectangle {
                                        objectName: "hashRowDivider"
                                        visible: row.index + 1 < list.count
                                        anchors.bottom: parent.bottom
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.leftMargin: Theme.operationAddingSourceListInset
                                        anchors.rightMargin: anchors.leftMargin
                                        height: 1
                                        color: Theme.operationCardBorder
                                    }
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: Theme.operationAddingSourceListInset
                                        anchors.rightMargin: anchors.leftMargin
                                        spacing: Theme.operationAddingRowGap
                                        UiIcon {
                                            source: AssetLibrary.fileIcon(row.modelData.path, false, false)
                                            Layout.preferredWidth: Theme.operationAddingSourceIconSize
                                            Layout.preferredHeight: Theme.operationAddingSourceIconSize
                                            Accessible.ignored: true
                                        }
                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            spacing: root.rowTextGap
                                            OperationPathText {
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                font: root.pathFont
                                                color: Theme.text
                                                text: root.local ? DiskPaths.toNativeSeparators(row.modelData.path) : row.modelData.path
                                            }
                                            OperationPathText {
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                font: root.digestFont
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
                                        CopyButton {
                                            objectName: "hashCopy" + row.index
                                            enabled: !!row.modelData.digest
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
            id: footer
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
