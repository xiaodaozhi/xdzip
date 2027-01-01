pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

ColumnLayout {
    id: root
    required property var task
    property int retryCount: 0
    property bool retryBatch: false
    property bool retryReady: false
    property string retryTarget: ""
    signal changeRetryTarget()
    signal revealOutput(string name)
    readonly property bool showFilters: task.kind === "extract" && !task.batchResults
    property int selectedGroup: 0
    readonly property var groups: {
        const list = [{label: qsTrId("ui.cb7aa46a18d2"), rows: entries}];
        if (!showFilters) return list;
        const reasons = new Map();
        for (const row of entries) {
            const key = row.status === "unfinished" ? row.errorCode || "unfinished" : row.status;
            if (!reasons.has(key)) {
                const label = row.status === "completed" ? qsTrId("ui.f28461bb49c8") :
                    row.status === "skipped" ? qsTrId("ui.71e95b289aad") :
                    row.error || row.errorCode || qsTrId("ui.6707de42c29d");
                const group = {label: label, rows: []};
                reasons.set(key, group);
                list.push(group);
            }
            reasons.get(key).rows.push(row);
        }
        return list;
    }
    property string query: ""
    readonly property var matches: {
        const term = query.trim().replace(/\\/g, "/").toLowerCase();
        const rows = (groups[selectedGroup] || groups[0]).rows;
        return term ? rows.filter(e => [e.name, e.originalName, e.error, e.errorCode].some(v => v && v.toLowerCase().includes(term))) : rows;
    }
    readonly property bool showTaskError: Boolean(task.error) && !(retryCount > 0 && task.errorCode === "cancelled")
    property bool expanded: false
    property bool statsExpanded: false
    readonly property string taskId: String(task.id || "")
    onTaskIdChanged: { expanded = false; statsExpanded = false; selectedGroup = 0; query = ""; }
    readonly property var entries: task.details || []
    readonly property var failures: entries.filter(e => e.status === "unfinished")
    readonly property bool useDetailsForFailures: !task.openError && (task.creating || !task.kind || task.kind === "create" || task.kind === "extract")
    readonly property int remaining: Math.max(0, Number(task.files || 0) - Number(task.committedFiles || 0) - Number(task.skippedFiles || 0))
    readonly property bool extractionSummary: !task.creating && !task.batchResults && (!task.kind || task.kind === "extract")
    readonly property bool entryEdit: ["rename", "delete", "comment"].includes(task.kind)
    readonly property bool countSummary: Boolean(task.creating || task.batchResults)
    readonly property string savedCaption: {
        const total = Number(task.creating ? task.outputParts || 0 : task.committedFiles || 0);
        if (countSummary) return qsTrId("ui.2e84a56c5f19", total);
        if (extractionSummary) return qsTrId("result.processedFiles", total);
        const saved = entries.filter(e => e.status === "completed");
        if (!saved.length) return qsTrId("ui.c58cdccacf5f");
        const names = saved.slice(0, 3).map(e => e.name.replace(/.*\//, "")).join(qsTrId("common.listSeparator"));
        const bytes = Number(task.creating ? task.writtenBytes || 0 : task.committedBytes || 0);
        const amount = bytes >= 1000000 ? (bytes / 1000000).toFixed(1) + " MB" : bytes >= 1000 ? (bytes / 1000).toFixed(1) + " KB" : bytes + " B";
        return qsTrId("ui.f4d4c82e77ea").arg(names).arg(total > 3 ? qsTrId("ui.afa336b07774", Number(total)) : "").arg(amount);
    }
    readonly property var metrics: root.task.batchResults ? [
        {label: qsTrId("shell.status.succeeded"), value: root.task.committedFiles || 0, icon: "status-partial-success"},
        {label: qsTrId("ui.6707de42c29d"), value: root.task.failedCount || 0, icon: "status-warning"},
        {label: qsTrId("shell.status.cancelled"), value: root.task.cancelledCount || 0, icon: "status-warning"},
        {label: qsTrId("shell.status.not-run"), value: root.task.notRunCount || 0, icon: "status-warning"}
    ].concat(root.task.creating ? [] : [
        {label: qsTrId("shell.status.duplicate"), value: root.task.skippedFiles || 0, icon: "status-skipped"}
    ]) : [
        {label: root.task.creating ? qsTrId("ui.0e65135b7f52") : qsTrId("ui.053461ce86d2"), value: root.task.creating ? root.task.outputParts || 0 : root.task.committedFiles || 0, icon: "status-partial-success"},
        {label: qsTrId("ui.fc50a99caae0"), value: root.task.skippedFiles || 0, icon: "status-skipped"},
        {label: qsTrId("ui.6707de42c29d"), value: root.task.creating ? root.task.status === "succeeded" ? 0 : 1 : root.remaining, icon: "status-warning"}
    ]
    spacing: Theme.operationResultCardGap
    ReportCard {
        objectName: "resultCounts"
        visible: !root.entryEdit
        Layout.fillWidth: true; implicitHeight: Math.max(80, summary.implicitHeight + 24)

        ColumnLayout {
            id: summary
            anchors.fill: parent; anchors.margins: Theme.operationResultCardInset
            spacing: Theme.operationResultCardGap
            GridLayout {
                id: counts
                Layout.fillWidth: true
                columns: root.task.batchResults ? Theme.operationResultBatchColumns : Theme.fontScale > 1.35 && !root.retryCount ? 1 : 3
                columnSpacing: 0; rowSpacing: Theme.operationResultCardGap
                Repeater {
                    model: root.metrics
                    delegate: Item {
                        id: metric
                        required property var modelData
                        required property int index
                        objectName: "resultMetric-" + index
                        visible: !root.task.batchResults || root.statsExpanded || index < counts.columns * Theme.operationResultCollapsedRows
                        Layout.fillWidth: true; Layout.preferredWidth: 1
                        Layout.alignment: Qt.AlignTop
                        Layout.fillHeight: root.retryCount > 0
                        implicitHeight: stat.implicitHeight
                        ColumnLayout {
                            id: stat
                            width: parent.width; height: parent.height; spacing: 5
                            GridLayout {
                                id: metricTitle
                                Layout.fillHeight: root.retryCount > 0
                                Layout.alignment: Qt.AlignHCenter
                                columns: root.retryCount > 0 && Theme.fontScale > 1.35 ? 1 : 2
                                columnSpacing: 8
                                rowSpacing: 2
                                UiIcon {
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + metric.modelData.icon + ".png"
                                    Layout.preferredWidth: 24
                                    Layout.preferredHeight: 24
                                    Layout.alignment: Qt.AlignHCenter | Qt.AlignVCenter
                                }
                                Text {
                                    text: metric.modelData.label
                                    Layout.maximumWidth: Math.max(60, metric.width - (metricTitle.columns === 1 ? 6 : 40))
                                    horizontalAlignment: Text.AlignHCenter
                                    wrapMode: Text.Wrap
                                    font.pixelSize: Math.round(Theme.operationResultBodySize)
                                    color: Theme.textSecondary
                                }
                            }
                            Text { Layout.alignment: Qt.AlignHCenter; Layout.preferredHeight: Math.round(Theme.operationResultCountSize); text: metric.modelData.value; font.family: Theme.userDataFontFamily; font.pixelSize: Math.round(Theme.operationResultCountSize); verticalAlignment: Text.AlignVCenter; lineHeight: Math.round(Theme.operationResultCountSize); lineHeightMode: Text.FixedHeight; font.bold: true; color: Theme.text }
                        }
                        Rectangle {
                            visible: counts.columns > 1 && metric.index % counts.columns < counts.columns - 1 && metric.index < root.metrics.length - 1
                            anchors.right: parent.right; height: parent.height; width: 1; color: Theme.operationCardBorder
                        }
                    }
                }
            }
            OperationButton {
                id: statsToggle
                objectName: "resultStatsToggle"
                visible: Boolean(root.task.batchResults) && root.metrics.length > counts.columns * Theme.operationResultCollapsedRows
                Layout.alignment: Qt.AlignHCenter
                checkable: true
                checked: root.statsExpanded
                onToggled: root.statsExpanded = checked
                text: checked ? qsTrId("result.collapseStats") : qsTrId("result.expandStats")
                labelSize: Theme.operationResultNoteSize
                cornerRadius: height / 2
                surfaceColor: Theme.surface
                outlineColor: Theme.operationCardBorder
                explanation: text
                contentItem: Item {
                    implicitWidth: Theme.operationControlSelectIndicatorSize
                    implicitHeight: Theme.operationControlSelectIndicatorSize
                    UiIcon {
                        objectName: "resultStatsChevron"
                        anchors.centerIn: parent
                        source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-down.png"
                        rotation: statsToggle.checked ? 180 : 0
                        width: Theme.operationControlSelectIndicatorSize
                        height: Theme.operationControlSelectIndicatorSize
                    }
                }
            }
        }
    }
    ReportCard {
        objectName: "creationTotals"
        visible: totals.available
        Layout.fillWidth: true
        implicitHeight: totals.implicitHeight + 2 * Theme.operationResultCardInset
        CreationMetrics {
            id: totals
            anchors.fill: parent
            anchors.margins: Theme.operationResultCardInset
            results: root.task.creating && root.task.kind === "create"
                ? (root.task.creationResults || [root.task]) : []
        }
    }
    Rectangle {
        objectName: "resultAlert"
        visible: root.showTaskError
        Layout.fillWidth: true
        implicitHeight: errorMessage.implicitHeight + 2 * errorMessage.anchors.margins
        color: Theme.resultWarningSurface
        radius: Theme.operationResultCardRadius

        InfoRow {
            id: errorMessage
            objectName: "resultError"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.margins: 8
            anchors.leftMargin: Theme.operationResultCardInset
            anchors.rightMargin: Theme.operationResultCardInset
            iconSource: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "status-warning.png"
            text: root.task.error || ""
            userData: true
            labelSize: Math.round(Theme.operationResultNoteSize)
            iconSize: 20
        }
    }
    ReportCard {
        objectName: "resultFailures"
        visible: (!root.useDetailsForFailures && root.failures.length > 0) || root.task.status === "failed"
        Layout.fillWidth: true; implicitHeight: failed.implicitHeight + 24

        ColumnLayout {
            id: failed
            anchors.fill: parent; anchors.margins: Theme.operationResultCardInset; spacing: 8
            Text { visible: !root.useDetailsForFailures; text: root.task.openError ? qsTrId("result.fileOpenFailed") : qsTrId("ui.3ce2b5b2c6e8"); font.pixelSize: Math.round(Theme.operationResultSectionSize); font.bold: true; color: Theme.text }
            Repeater { model: root.useDetailsForFailures ? [] : root.failures; delegate: ResultFileRow { required property var modelData; Layout.fillWidth: true; entry: modelData; showReason: true } }
            DiagnosticPanel {
                visible: root.task.status === "failed"
                Layout.fillWidth: true
                code: root.task.errorCode || ""
                subject: root.task.current || root.task.archive || ""
            }
        }
    }
    ReportCard {
        objectName: "resultDestination"
        Layout.fillWidth: true; implicitHeight: destination.implicitHeight + 24

        ColumnLayout {
            id: destination
            anchors.fill: parent; anchors.margins: Theme.operationResultCardInset; spacing: 8
            Text { text: qsTrId("ui.4a4f9c0beda1"); font.pixelSize: Math.round(Theme.operationResultSectionSize); font.bold: true; color: Theme.text }
            ReportCard {
                Layout.fillWidth: true; implicitHeight: location.implicitHeight + 20
                listSurface: true
                RowLayout {
                    id: location
                    anchors.fill: parent; anchors.margins: 10; spacing: 12
                    UiIcon { source: AssetLibrary.fileIcon("", true, false); Layout.preferredWidth: 28; Layout.preferredHeight: 28 }
                    ColumnLayout {
                        Layout.fillWidth: true; spacing: 3
                        OperationPathText { Layout.fillWidth: true; text: DiskPaths.toNativeSeparators(root.task.target || ""); textFormat: Text.PlainText; elide: Text.ElideMiddle; font.family: Theme.userDataFontFamily; font.pixelSize: Math.round(Theme.operationResultBodySize); color: Theme.text }
                        Text {
                            objectName: "resultSavedCaption"
                            Layout.fillWidth: true; wrapMode: Text.Wrap
                            visible: !root.entryEdit
                            text: root.task.externalReader ? root.savedCaption + "\n" + qsTrId("ui.92ccb53e91dc") : root.savedCaption
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Math.round(Theme.operationResultNoteSize); color: Theme.textSecondary
                        }
                    }
                }
            }
            RowLayout {
                objectName: "retryOptions"
                visible: root.retryCount > 0
                Layout.fillWidth: true
                spacing: Theme.operationResultCardGap
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Text {
                        objectName: "retryScope"
                        Layout.fillWidth: true
                        text: (root.retryBatch ? qsTrId("retry.archives") : qsTrId("retry.items")).arg(root.retryCount)
                        font.pixelSize: Math.round(Theme.operationResultBodySize)
                        color: Theme.text
                        wrapMode: Text.Wrap
                    }
                    OperationPathText {
                        id: destinationLabel
                        objectName: "retryDestination"
                        Layout.fillWidth: true
                        text: root.retryTarget ? DiskPaths.toNativeSeparators(root.retryTarget) : qsTrId("retry.original")
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                        font.family: root.retryTarget ? Theme.userDataFontFamily : Theme.uiFontFamily
                        font.pixelSize: Math.round(Theme.operationResultNoteSize)
                        color: Theme.textSecondary
                    }
                }
                OperationButton {
                    objectName: "changeRetryTarget"
                    enabled: root.retryReady
                    Layout.maximumWidth: destination.width * 0.45
                    wrapLabel: true
                    text: qsTrId("retry.choose")
                    onClicked: root.changeRetryTarget()
                }
            }
            Text {
                Layout.fillWidth: true
                text: root.task.retryError || ""
                visible: text.length > 0
                textFormat: Text.PlainText
                color: Theme.menuDanger
                wrapMode: Text.Wrap
                font.pixelSize: Math.round(Theme.operationResultNoteSize)
            }
        }
    }
    ReportCard {
        objectName: "resultDetails"
        Layout.fillWidth: true; implicitHeight: detailColumn.implicitHeight + 16

        ColumnLayout {
            id: detailColumn
            anchors.fill: parent; anchors.margins: 8; spacing: 4
            ResultDisclosureButton {
                objectName: "resultDetailsToggle"
                Layout.fillWidth: true
                recordCount: root.matches.length
                checked: root.expanded
                onToggled: root.expanded = checked
            }
            GridLayout {
                visible: root.expanded && root.showFilters
                Layout.fillWidth: true
                columns: Theme.fontScale > 1.25 ? 1 : 2
                columnSpacing: Theme.mainFileActionGap
                rowSpacing: Theme.mainFileActionGap
                OperationSelect {
                    objectName: "resultGroup"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    model: root.groups.map(g => g.label + " (" + g.rows.length + ")")
                    currentIndex: root.selectedGroup
                    onActivated: index => root.selectedGroup = index
                }
                OperationField {
                    objectName: "resultQuery"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    placeholderText: qsTrId("review.find")
                    Accessible.name: placeholderText
                    text: root.query
                    onTextChanged: root.query = text
                }
            }
            Text {
                visible: root.expanded && root.entries.length && !root.matches.length
                text: qsTrId("plan.noFiles")
                color: Theme.textSecondary
                font.pixelSize: Theme.operationSupportFontSize
                Layout.fillWidth: true
                wrapMode: Text.Wrap
            }
            ScrollView {
                id: detailsScroll
                visible: root.expanded; Layout.fillWidth: true
                // A short list fits the outer scroll view without clipping the last line.
                Layout.preferredHeight: root.showFilters && root.matches.length <= 3
                    ? rows.implicitHeight : Math.min(Theme.operationResultDetailsHeight, rows.implicitHeight)
                contentWidth: availableWidth; clip: true
                ColumnLayout {
                    id: rows
                    width: detailsScroll.availableWidth; spacing: 0
                    Repeater {
                        model: root.matches
                        delegate: ResultFileRow {
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            entry: modelData
                            actions: root.showFilters
                            onRevealOutput: root.revealOutput(modelData.name)
                            diskOutput: root.task.kind === "extract" || root.task.kind === "export-copy"
                            showBottomBorder: index < root.matches.length - 1
                            showDetailReason: root.useDetailsForFailures && modelData.status === "unfinished"
                        }
                    }
                }
            }
            Text {
                visible: root.expanded && (!root.entries.length || Number(root.task.omittedDetails) > 0)
                Layout.fillWidth: true; wrapMode: Text.Wrap
                font.family: root.entries.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                text: root.entries.length ? qsTrId("ui.c0e1b58aa792").arg(root.entries.length).arg(root.task.omittedDetails) : qsTrId("ui.aa3597f4a1f9")
                font.pixelSize: Math.round(Theme.operationResultNoteSize); color: Theme.textSecondary
            }
        }
    }
    Text {
        visible: Boolean(root.task.cleanupWarning || root.task.outcomeUncertain)
        Layout.fillWidth: true; wrapMode: Text.Wrap
        text: root.task.outcomeUncertain ? qsTrId("ui.8f708e0b80e2") : qsTrId("ui.afbab4f7c95a")
        font.pixelSize: Math.round(Theme.operationResultNoteSize); color: Theme.menuDanger
    }
}
