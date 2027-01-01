pragma ComponentBehavior: Bound
import QtQuick
import "ArchiveFormats.js" as ArchiveFormats
import "DiskPaths.js" as DiskPaths
import QtQuick.Controls
import QtQuick.Layouts

OperationWindow {
    id: root
    objectName: "taskWindow"
    onTerminalChanged: requestCenter()
    onInQueueChanged: requestCenter()
    onOperationKindChanged: requestCenter()
    readonly property real density: Theme.operationProgressDensity
    function unit(value: real): real { return value * density; }
    function fontSize(size: real): int { return Math.round(Theme.controlFontSize(size, density)); }
    clientWidth: Theme.operationProgressWidth
    requestedHeight: Math.min(Math.ceil(taskContent.implicitHeight + footer.implicitHeight), Theme.operationResultClientHeight, root.screenAvailableHeight - 80)
    property bool creating: false
    property string operationKind: creating ? "create" : "extract"
    readonly property bool checking: operationKind === "check"
    property string maintenanceHeading: ""
    readonly property bool entryEdit: maintenanceHeading.length > 0 || ["rename", "delete", "comment"].includes(operationKind)
    readonly property string entryEditHeading: maintenanceHeading.length > 0 ? maintenanceHeading : operationKind === "comment"
        ? (terminal ? qsTrId("archive.comment.title") : qsTrId("archive.comment.saving"))
        : operationKind === "rename"
        ? (terminal ? qsTrId("entry.edit.renameResult") : qsTrId("entry.edit.renaming"))
        : (terminal ? qsTrId("entry.edit.deleteResult") : qsTrId("entry.edit.deleting"))
    property bool sampleData: false
    title: operationKind === "copy-entries" ? (terminal ? qsTrId("copyEntries.result") : qsTrId("copyEntries.progress")) : operationKind === "volumes" ? qsTrId("volumes.title") : operationKind === "convert" ? qsTrId("convert.archive") : entryEdit ? entryEditHeading : operationKind === "move" ? (terminal ? qsTrId("move.result") : qsTrId("move.progress")) : operationKind === "update" ? (terminal ? qsTrId("update.result") : qsTrId("update.progress")) : operationKind === "export" || operationKind === "export-copy" ? (terminal ? qsTrId("export.result") : qsTrId("export.preparing")) : checking ? sampleData ? qsTrId("ui.09fb2202dff9") : qsTrId("ui.06840dd516fe") : sampleData ? qsTrId("ui.cbd8ddd9b2b3") : terminal ? creating ? qsTrId("ui.ecabd6e05c84") : qsTrId("ui.7525c4c57b28") : creating ? qsTrId("ui.7d33a8f142f9") : qsTrId("ui.60483c3431b0")
    allowMinimize: true
    required property string archiveName
    required property string destination
    required property string currentFile
    property bool currentFileUserData: true
    required property real fraction
    required property bool totalKnown
    required property bool stopping
    property string taskStatus: stopping ? "cancelling" : "running"
    property string errorSummary: ""
    property bool cleanupWarning: false
    property bool outcomeUncertain: false
    property string resultSummary: ""
    property string processedSummary: qsTrId("ui.730a0e3c817a")
    property string fileCountSummary: qsTrId("ui.0c98ac32e82f")
    property string speedSummary: qsTrId("ui.f4199761edc9")
    property string remainingSummary: qsTrId("ui.f4199761edc9")
    property string phaseSummary: qsTrId("ui.b53be09930f4")
    property var resultTask: ({})
    property int retryCount: 0
    property bool retryBatch: false
    property bool retryReady: false
    property string retryTarget: ""
    signal changeRetryTarget()
    signal revealOutput(string name)
    signal retryRequested()
    onRetryCountChanged: if (!retryCount) retryTarget = ""
    readonly property string resultId: String(resultTask.id || "")
    onResultIdChanged: retryTarget = ""
    readonly property bool terminal: ["succeeded", "failed", "cancelled"].includes(taskStatus)
    readonly property bool largeType: Theme.fontScale > 1.35
    readonly property string diagnosticCode: resultTask.errorCode || ""
    readonly property bool lowSpace: diagnosticCode === "space_low" && taskStatus === "paused"
    readonly property bool paused: taskStatus === "paused" || taskStatus === "pausing"
    readonly property bool inQueue: taskStatus === "queued" && Number(resultTask.position || 0) > 0
    signal moveRequested(int step)
    signal pauseRequested(bool paused)
    signal cancelRequested()
    signal openOutputRequested()
    signal conflictRequested()
    signal passwordRequested()
    Connections {
        target: root
        function onActiveFocusItemChanged() { root.revealFocus(scroll); }
    }
    readonly property alias timingHint: timingHint
    readonly property string heading: inQueue ? qsTrId("ui.402ce5b3351f")
        : taskStatus === "paused" ? qsTrId("tasks.paused")
        : taskStatus === "pausing" ? qsTrId("tasks.pausing")
        : operationKind === "copy-entries" ? (terminal ? qsTrId("copyEntries.result") : qsTrId("copyEntries.progress")) : operationKind === "volumes" ? qsTrId("volumes.title") : operationKind === "convert" ? qsTrId("convert.archive") : entryEdit ? entryEditHeading : operationKind === "move" ? (terminal ? qsTrId("move.result") : qsTrId("move.progress")) : operationKind === "update" ? (terminal ? qsTrId("update.result") : qsTrId("update.progress")) : operationKind === "export" || operationKind === "export-copy" ? (terminal ? qsTrId("export.result") : qsTrId("export.preparing")) : checking ? taskStatus === "succeeded" ? qsTrId("ui.67ec0b18537f") : taskStatus === "failed" ? qsTrId("ui.b327e25dbc82") : taskStatus === "cancelled" ? qsTrId("ui.ce9bc029cc7e") : stopping ? qsTrId("ui.619dd70cb582") : taskStatus === "waiting_password" ? qsTrId("password.waiting") : taskStatus === "queued" ? qsTrId("ui.56bbef5868e7") : qsTrId("ui.2ef948f6a64e") : taskStatus === "succeeded" ? (creating ? qsTrId("ui.b58663721975") : qsTrId("ui.49e8128e1a96"))
        : taskStatus === "failed" ? (creating ? qsTrId("ui.b5926b78a037") : Number(resultTask.committedFiles || 0) > 0 ? qsTrId("ui.cf06124d3ffd") : qsTrId("ui.5bef0b169e84")) : taskStatus === "cancelled" ? qsTrId("ui.6f96c2add214")
        : taskStatus === "waiting" ? qsTrId("ui.00b405cb9dd9") : taskStatus === "waiting_password" ? qsTrId("password.waiting") : stopping ? qsTrId("ui.af48159f380f")
        : taskStatus === "queued" ? qsTrId("ui.402ce5b3351f") : taskStatus === "verifying" ? qsTrId("ui.ceecf5089636") : (creating ? qsTrId("ui.34ee864936c6") : qsTrId("ui.09eb6850c88c"))
    ColumnLayout {
        anchors.fill: parent; spacing: 0
        ScrollView {
            id: scroll
            objectName: "taskScroll"
            Layout.fillWidth: true; Layout.fillHeight: true
            contentWidth: availableWidth; clip: true
            ColumnLayout {
                id: taskContent
                property bool revealDetails: false
                onImplicitHeightChanged: if (revealDetails) {
                    revealDetails = false;
                    Qt.callLater(function() {
                        const view = scroll.contentItem;
                        view.contentY = view.originY + Math.max(0, taskContent.implicitHeight - view.height);
                    });
                }
                objectName: "taskBodyContent"
                width: scroll.availableWidth; spacing: Theme.operationHeaderBodyGap
                OperationHeader {
                    Layout.fillWidth: true
                    source: "qrc:/xdzip/assets/" + (root.terminal ? root.taskStatus === "succeeded" ? "success-large" : root.taskStatus === "cancelled" ? "cancelled-large" : "document-warning" : root.checking ? (Theme.dark ? "dark/document-check" : "document-check") : root.creating ? (Theme.dark ? "dark/archive-add-large" : "archive-add-large") : "document-download") + ".png"
                    title: root.heading
                    subtitle: root.checking ? root.archiveName : root.entryEdit && root.terminal
                        ? (root.taskStatus === "succeeded" ? qsTrId("entry.edit.saved")
                           : root.taskStatus === "cancelled" ? qsTrId("entry.edit.cancelled")
                           : qsTrId("entry.edit.failed"))
                        : root.terminal ? root.creating ? root.taskStatus === "succeeded" ? qsTrId("ui.d7776832f17e") : root.outcomeUncertain ? qsTrId("ui.c96310851765") : qsTrId("ui.bd737a972601") : qsTrId("ui.d78e5fd4e099") : root.archiveName
                    subtitleUserData: root.checking || !root.terminal
                }
                ColumnLayout {
                    objectName: "operationHeaderBody"
                    visible: !root.terminal || root.checking
                    Layout.fillWidth: true
                    Layout.leftMargin: root.unit(Theme.operationProgressContentInset); Layout.rightMargin: root.unit(Theme.operationProgressContentInset)
                    Layout.bottomMargin: root.unit(12); spacing: root.unit(12)
                    TaskPathCard {
                        objectName: "taskDestinationCard"
                        visible: !root.inQueue || root.destination.length > 0
                        density: root.density; Layout.fillWidth: true
                        heading: root.checking ? qsTrId("ui.c0dbe7153a05") : root.creating ? qsTrId("ui.e31cccd7bba0") : qsTrId("ui.8d7e2c47b34e")
                        value: DiskPaths.toNativeSeparators(root.destination)
                        iconSource: "qrc:/xdzip/assets/folder.png"
                    }
                    DiagnosticPanel {
                        Layout.fillWidth: true
                        visible: root.lowSpace || root.diagnosticCode === "space_unavailable"
                            || (root.checking && root.taskStatus === "failed")
                        code: root.diagnosticCode
                        canOpen: root.lowSpace && !root.resultTask.openPath && root.destination.length > 0
                        onOpenRequested: root.openOutputRequested()
                    }
                    Rectangle {
                        objectName: "taskQueueCard"
                        visible: root.inQueue
                        Layout.fillWidth: true
                        implicitHeight: queueContent.implicitHeight + root.unit(38)
                        color: Theme.taskPanel
                        border.color: Theme.taskBorder
                        radius: Theme.controlRadius
                        ColumnLayout {
                            id: queueContent
                            anchors.fill: parent
                            anchors.margins: root.unit(19)
                            spacing: root.unit(8)
                            Text {
                                objectName: "taskQueuePosition"
                                Layout.fillWidth: true
                                text: qsTrId("tasks.position").arg(root.resultTask.position || 0).arg(root.resultTask.queueSize || 0)
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                font.pixelSize: root.fontSize(Theme.operationMetricValueSize)
                                font.weight: Font.DemiBold
                                color: Theme.text
                            }
                            Text {
                                objectName: "taskQueueReason"
                                Layout.fillWidth: true
                                text: root.resultTask.blocker === "path" ? qsTrId("center.path")
                                    : root.resultTask.blocker === "budget" ? qsTrId("center.budget")
                                    : root.resultTask.blocker === "paused" ? qsTrId("tasks.waitPaused")
                                    : root.resultTask.blocker === "waiting_password" ? qsTrId("tasks.waitPassword")
                                    : root.resultTask.blocker === "waiting" ? qsTrId("tasks.waitConflict")
                                    : qsTrId("tasks.waitTurn")
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                font.pixelSize: root.fontSize(Theme.operationBodySize)
                                color: Theme.textSecondary
                            }
                            RowLayout {
                                visible: Number(root.resultTask.queueSize || 0) > 1
                                Layout.topMargin: root.unit(8)
                                spacing: root.unit(10)
                                OperationButton {
                                    objectName: "moveTaskUp"
                                    text: qsTrId("tasks.up")
                                    enabled: Number(root.resultTask.position || 0) > 1
                                    onClicked: root.moveRequested(-1)
                                }
                                OperationButton {
                                    objectName: "moveTaskDown"
                                    text: qsTrId("tasks.down")
                                    enabled: Number(root.resultTask.position || 0) < Number(root.resultTask.queueSize || 0)
                                    onClicked: root.moveRequested(1)
                                }
                            }
                        }
                    }
                    ReportCard {
                        visible: !root.inQueue
                        Layout.fillWidth: true; implicitHeight: progressColumn.implicitHeight + root.unit(38)
                        color: root.checking && root.terminal ? Theme.operationCard : Theme.taskPanel
                        border.color: root.checking && root.terminal ? Theme.operationCardBorder : Theme.taskBorder
                        radius: root.checking && root.terminal ? Theme.operationResultCardRadius : Theme.controlRadius
                        ColumnLayout {
                            id: progressColumn
                            anchors.fill: parent; anchors.margins: root.unit(19); spacing: root.unit(11)
                            ProgressBar {
                                id: progress
                                objectName: "taskProgressBar"
                                Layout.fillWidth: true
                                padding: 0
                                value: Number.isFinite(root.fraction) ? Math.max(0, Math.min(1, root.fraction)) : 0
                                indeterminate: !root.totalKnown
                                Accessible.name: root.maintenanceHeading.length > 0 ? root.maintenanceHeading : root.entryEdit
                                    ? (root.operationKind === "rename" ? qsTrId("entry.edit.renameProgress") : qsTrId("entry.edit.deleteProgress"))
                                    : root.checking ? qsTrId("ui.928c432129ac") : root.creating ? qsTrId("ui.317cb00c1275") : qsTrId("ui.fcef101b1132")
                                Accessible.description: indeterminate ? progressLabel.text : ""
                                background: Rectangle {
                                    implicitHeight: Theme.taskProgressMinimumHeight
                                    radius: Theme.taskProgressRadius
                                    color: Theme.taskTrack
                                }
                                contentItem: Item {
                                    id: progressContent
                                    readonly property bool splitText: Theme.progressText !== Theme.progressFillText
                                    implicitHeight: Math.ceil(progressLabel.contentHeight) + 2 * Theme.taskProgressTextInset
                                    Rectangle {
                                        id: progressFill
                                        objectName: "progressFill"
                                        width: progress.indeterminate ? 0 : progressContent.width * progress.position
                                        height: progressContent.height
                                        radius: Theme.taskProgressRadius
                                        gradient: Gradient {
                                            orientation: Gradient.Horizontal
                                            GradientStop { position: 0; color: Theme.progressStart }
                                            GradientStop {
                                                position: 1
                                                color: {
                                                    // Sample the end of the visible portion of a full-track gradient.
                                                    const start = Theme.progressStart;
                                                    const end = Theme.progressEnd;
                                                    const fraction = progress.position;
                                                    return Qt.rgba(start.r + (end.r - start.r) * fraction,
                                                                   start.g + (end.g - start.g) * fraction,
                                                                   start.b + (end.b - start.b) * fraction, 1);
                                                }
                                            }
                                        }
                                    }
                                    // Complementary clips keep the two copies aligned without overpainting glyph edges.
                                    Item {
                                        id: progressRemainder
                                        x: progressContent.splitText ? progressFill.width : 0
                                        width: progressContent.width - x
                                        height: progressContent.height
                                        clip: x > 0
                                        Text {
                                            id: progressLabel
                                            objectName: "progressLabel"
                                            x: -progressRemainder.x
                                            width: progressContent.width
                                            height: progressContent.height
                                            horizontalAlignment: Text.AlignHCenter
                                            verticalAlignment: Text.AlignVCenter
                                            textFormat: Text.PlainText
                                            text: progress.indeterminate ? qsTrId("ui.d80cf5192559") : Math.floor(progress.value * 100) + "%"
                                            font.family: progress.indeterminate ? Theme.uiFontFamily : Theme.userDataFontFamily
                                            font.pixelSize: Math.round(progress.indeterminate ? Theme.taskProgressUnknownSize : Theme.taskProgressPercentageSize)
                                            font.weight: Font.DemiBold
                                            font.features: ({ "tnum": 1 })
                                            color: Theme.progressText
                                            Accessible.ignored: true
                                        }
                                    }
                                    Item {
                                        anchors.top: progressFill.top
                                        anchors.bottom: progressFill.bottom
                                        width: progressFill.width
                                        visible: width > 0 && progressContent.splitText
                                        clip: true
                                        Text {
                                            objectName: "progressFilledLabel"
                                            width: progressLabel.width
                                            height: progressLabel.height
                                            horizontalAlignment: progressLabel.horizontalAlignment
                                            verticalAlignment: progressLabel.verticalAlignment
                                            textFormat: progressLabel.textFormat
                                            text: progressLabel.text
                                            font: progressLabel.font
                                            color: Theme.progressFillText
                                            Accessible.ignored: true
                                        }
                                    }
                                }
                            }
                            GridLayout {
                                Layout.fillWidth: true; columns: root.largeType ? 1 : 2; rowSpacing: root.unit(8)
                                Text { Layout.fillWidth: true; Layout.preferredHeight: Math.max(1, lineCount) * lineHeight; lineHeight: Math.round(root.unit(Theme.operationProgressBodyLineHeight) * Theme.fontScale); lineHeightMode: Text.FixedHeight; objectName: "processedLabel"; text: root.processedSummary; textFormat: Text.PlainText; font.family: Theme.userDataFontFamily; font.pixelSize: root.fontSize(Theme.operationBodySize); color: Theme.textSecondary; wrapMode: Text.Wrap }
                                Text { Layout.preferredHeight: lineHeight; lineHeight: Math.round(root.unit(Theme.operationProgressBodyLineHeight) * Theme.fontScale); lineHeightMode: Text.FixedHeight; text: root.fileCountSummary; textFormat: Text.PlainText; font.family: Theme.userDataFontFamily; font.pixelSize: root.fontSize(Theme.operationBodySize); color: Theme.textSecondary }
                            }
                            Rectangle { visible: !root.paused; Layout.fillWidth: true; implicitHeight: 1; color: Theme.taskBorder }
                            GridLayout {
                                visible: !root.paused
                                Layout.fillWidth: true; columns: root.largeType ? 1 : 5; columnSpacing: root.unit(18); rowSpacing: root.unit(12)
                                TaskMetric { density: root.density; Layout.fillWidth: true; Layout.preferredWidth: 1; heading: root.checking ? qsTrId("ui.21e080cef726") : qsTrId("ui.725c2dd76eaa"); value: root.stopping ? "" : root.speedSummary; labelSize: root.fontSize(Theme.operationMetricLabelSize); valueSize: root.fontSize(Theme.operationMetricValueSize) }
                                Rectangle { visible: !root.largeType; Layout.fillHeight: true; implicitWidth: 1; color: Theme.taskBorder }
                                TaskMetric { density: root.density; Layout.fillWidth: true; Layout.preferredWidth: 1; heading: root.checking && root.terminal && root.resultTask.format === "ZIP" ? qsTrId("integrity.elapsed") : qsTrId("ui.8db1c6ec1423"); value: root.stopping || !root.totalKnown ? "" : root.remainingSummary; labelSize: root.fontSize(Theme.operationMetricLabelSize); valueSize: root.fontSize(Theme.operationMetricValueSize) }
                                Rectangle { visible: !root.largeType; Layout.fillHeight: true; implicitWidth: 1; color: Theme.taskBorder }
                                TaskMetric { density: root.density; Layout.fillWidth: true; Layout.preferredWidth: 1; heading: qsTrId("ui.30b7a5d7edaa"); value: root.stopping ? qsTrId("ui.684398ae6c51") : root.phaseSummary; labelSize: root.fontSize(Theme.operationMetricLabelSize); valueSize: root.fontSize(Theme.operationMetricValueSize) }
                            }
                        }
                    }
                    TaskPathCard { density: root.density;
                        Layout.fillWidth: true; objectName: "currentFileCard"
                        visible: !root.inQueue
                        summary: root.terminal
                        valueSize: root.checking && root.terminal ? Math.round(Theme.operationSupportFontSize) : root.fontSize(Theme.operationPathFontSize)
                        heading: root.terminal ? root.checking ? qsTrId("ui.7c5569c38a3c") : qsTrId("ui.bb7ef73495dd") : qsTrId("ui.33e19add5200")
                        value: root.checking && root.terminal ? root.resultSummary : root.outcomeUncertain ? qsTrId("ui.e43731762133") : root.terminal ? root.resultSummary
                            : root.operationKind === "export-copy" ? DiskPaths.toNativeSeparators(root.currentFile) : root.currentFile
                        valueUserData: root.terminal ? root.resultSummary.length > 0 : !root.outcomeUncertain && root.currentFileUserData
                        iconSource: root.terminal ? "qrc:/xdzip/assets/" + (root.taskStatus === "succeeded" ? "success-large" : root.taskStatus === "cancelled" ? "cancelled-large" : "document-warning") + ".png" : AssetLibrary.fileIcon(root.currentFile, root.currentFile.endsWith("/"), false)
                    }
                    ReportCard {
                        Layout.fillWidth: true
                        visible: !!root.errorSummary || (root.checking && root.terminal && root.taskStatus !== "succeeded" && !!root.currentFile)
                        implicitHeight: failureDetail.implicitHeight + 2 * inset
                        ColumnLayout {
                            id: failureDetail
                            anchors.fill: parent
                            anchors.margins: parent.inset
                            spacing: Theme.operationResultCardGap
                            OperationPathText {
                                id: stopped
                                objectName: "checkFailureEntry"
                                Layout.fillWidth: true
                                visible: root.checking && root.terminal && root.taskStatus !== "succeeded" && !!root.currentFile
                                text: qsTrId("integrity.stoppedAt").arg(root.currentFile)
                                color: Theme.textSecondary
                                font.family: root.currentFileUserData ? Theme.userDataFontFamily : Theme.uiFontFamily
                                font.pixelSize: Theme.operationSupportFontSize
                            }
                            Text {
                                id: failureText
                                Layout.fillWidth: true
                                visible: !!root.errorSummary
                                text: root.errorSummary
                                textFormat: Text.PlainText
                                font.family: Theme.userDataFontFamily
                                color: Theme.menuDanger
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationSupportFontSize
                            }
                        }
                    }
                    Text { Layout.fillWidth: true; visible: root.cleanupWarning; text: qsTrId("ui.6739af981bf5"); color: Theme.menuDanger; wrapMode: Text.Wrap; font.pixelSize: Theme.operationSupportFontSize }
                    InfoRow { id: timingHint; visible: !root.inQueue && !root.paused; Layout.fillWidth: true; text: qsTrId("ui.77ec1e1ef2e8"); labelSize: root.fontSize(Theme.operationMetricLabelSize); lineFactor: 1.4; iconSize: Theme.operationSupportIconSize }
                }
                OperationResultPanel {
                    objectName: "taskResultPanel"
                    visible: root.terminal && !root.checking
                    Layout.fillWidth: true
                    Layout.leftMargin: root.unit(Theme.operationProgressContentInset)
                    Layout.rightMargin: root.unit(Theme.operationProgressContentInset)
                    Layout.bottomMargin: 12
                    task: root.resultTask
                    retryCount: root.retryCount
                    retryBatch: root.retryBatch
                    retryTarget: root.retryTarget
                    retryReady: root.retryReady
                    onChangeRetryTarget: root.changeRetryTarget()
                    onRevealOutput: name => root.revealOutput(name)
                    onExpandedChanged: taskContent.revealDetails = expanded
                }
                InfoRow {
                    objectName: "taskBodyNote"
                    visible: text.length > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: root.unit(Theme.operationProgressContentInset)
                    Layout.rightMargin: root.unit(Theme.operationProgressContentInset)
                    Layout.bottomMargin: root.unit(12)
                    labelSize: Theme.operationSupportFontSize
                    iconSize: Theme.operationSupportIconSize
                    text: {
                        if (root.inQueue) return "";
                        if (root.paused)
                            return qsTrId("tasks.holdsQueue");
                        if (root.checking) {
                            if (root.sampleData)
                                return qsTrId("ui.13c5ccd127db");
                            const format = root.resultTask.format;
                            if (format === "TAR")
                                return qsTrId("integrity.tarNote");
                            if (ArchiveFormats.discImageFormats.includes(format))
                                return qsTrId("integrity.discImageNote").arg(format);
                            if (ArchiveFormats.structureOnlyFormats.includes(format))
                                return qsTrId("integrity.structuralNote").arg(format);
                            if (ArchiveFormats.declaredCheckFormats.includes(format))
                                return qsTrId("integrity.declaredCheckNote");
                            return qsTrId("integrity.readOnlyNote");
                        }
                        if (!root.terminal)
                            return qsTrId("ui.188180d3d3d3");
                        if (root.creating && root.taskStatus !== "succeeded" && !root.outcomeUncertain && !root.cleanupWarning)
                            return qsTrId("ui.f49c93812dd8");
                        return "";
                    }
                }
            }
        }
        OperationFooter {
            id: footer
            objectName: "taskFooter"
            Layout.fillWidth: true
            OperationFooterButton { text: root.terminal ? qsTrId("ui.3fd47edce45b") : qsTrId("ui.26867436321f"); onClicked: root.close() }
            OperationFooterButton { visible: root.taskStatus === "waiting"; text: qsTrId("ui.26bd480adc53"); primary: true; onClicked: root.conflictRequested() }
            OperationFooterButton { visible: root.taskStatus === "waiting_password"; text: qsTrId("password.open"); primary: true; onClicked: root.passwordRequested() }
            OperationFooterButton { objectName: "openOutputButton"; visible: root.terminal && !root.checking && !root.entryEdit; enabled: !root.resultTask.openPath || root.taskStatus === "succeeded"; text: root.resultTask.openPath ? qsTrId("action.openExtractedFile") : qsTrId("ui.aee023c587c7"); onClicked: root.openOutputRequested() }
            OperationFooterButton {
                objectName: "retryExtractionButton"
                visible: root.terminal && root.retryCount > 0
                enabled: root.retryReady
                text: qsTrId("retry.action")
                primary: true
                onClicked: root.retryRequested()
            }
            OperationFooterButton {
                objectName: "pauseTaskButton"
                visible: (root.taskStatus === "running" && root.resultTask.canPause === true)
                    || root.taskStatus === "paused" || root.taskStatus === "pausing"
                enabled: root.taskStatus !== "pausing"
                primary: root.taskStatus === "paused"
                text: root.lowSpace ? qsTrId("diagnostic.recheck") : primary ? qsTrId("tasks.resume") : qsTrId("tasks.pause")
                onClicked: root.pauseRequested(root.taskStatus === "running")
            }
            OperationFooterButton {
                objectName: "cancelButton"
                visible: !root.terminal
                text: root.stopping ? qsTrId("ui.8a99be840844")
                    : root.checking ? qsTrId("ui.4d761bdef85f")
                    : root.maintenanceHeading.length > 0 ? qsTrId("common.cancel")
                    : root.operationKind === "comment" ? qsTrId("archive.comment.cancelSave")
                    : root.operationKind === "rename" ? qsTrId("entry.edit.cancelRename")
                    : root.operationKind === "delete" ? qsTrId("entry.edit.cancelDelete")
                    : qsTrId("ui.537d17f1c531")
                enabled: !root.stopping
                onClicked: root.cancelRequested()
            }
        }
    }
}
