pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: root
    required property var controller
    required property var options
    required property real fieldHeight
    required property bool allowBatch
    required property bool showNames
    required property bool canScan
    readonly property bool separate: allowBatch && split.checked
    readonly property string project: mode.currentIndex === 1 ? ".gitignore" : mode.currentIndex === 2 ? ruleFile.text.trim() : ""
    readonly property bool requiredReview: mode.currentIndex > 0 || reviewed || Object.keys(omitted).length > 0
    readonly property bool valid: (mode.currentIndex !== 2 || project.length > 0) && (!report.outputs || report.outputs.every(item => item.count > 0))
    readonly property string signature: JSON.stringify([options, project])
    property bool reviewed: false
    property bool scanning: false
    property var omitted: ({})
    property var report: ({})
    property bool running: false
    property bool stopping: false
    property bool done: false
    property var outcomes: []
    property int current: -1
    property string ticket: ""
    readonly property bool retryable: outcomes.some(item => item.status !== "succeeded")
    signal submitItem(int index)
    signal finished()
    implicitHeight: content.implicitHeight + 2 * Theme.operationCreateCardInset
    radius: Theme.operationResultCardRadius
    color: Theme.operationCard
    border.color: Theme.operationCardBorder
    readonly property string sourceKey: JSON.stringify([options.paths, separate])
    onSourceKeyChanged: omitted = ({})
    onSignatureChanged: if (!running) invalidate()
    signal reveal()
    function invalidate() {
        if (scanning) controller.cancelCreationPreview();
        scanning = false;
        report = ({});
        outcomes = [];
        done = false;
    }
    function reset() {
        invalidate();
        reviewed = false;
        split.checked = false;
        mode.currentIndex = 0;
        ruleFile.clear();
        omitted = ({});
    }
    function scan() {
        if (!canScan || running || scanning) return;
        invalidate();
        reviewed = true;
        scanning = true;
        controller.clearCreationError();
        controller.previewCreation(Object.assign({}, options, {project, omitted}));
    }
    function toggle(item) {
        const next = Object.assign({}, omitted);
        const excluded = next[item.index] || [];
        next[item.index] = excluded.includes(item.path) ? excluded.filter(p => p !== item.path) : excluded.concat([item.path]);
        omitted = next;
        scan();
    }
    function start() {
        if (!report.outputs || running) return;
        if (!done) outcomes = report.outputs.map(item => ({name:item.name, status:"not-run"}));
        running = true;
        reveal();
        stopping = false;
        done = false;
        current = -1;
        advance();
    }
    function advance() {
        if (!running) return;
        let i = current + 1;
        while (i < outcomes.length && outcomes[i].status === "succeeded") ++i;
        if (stopping || i === outcomes.length) {
            running = false;
            done = true;
            finished();
            reveal();
            return;
        }
        current = i;
        ticket = "";
        controller.clearCreationError();
        submitItem(i);
        Qt.callLater(observe);
    }
    function stop() {
        stopping = true;
        if (ticket) controller.cancelTask(ticket);
    }
    function observe() {
        if (!running || current < 0 || controller.busy || controller.taskStarting) return;
        const task = ticket ? controller.tasks.find(item => item.id === ticket) : null;
        if (task && !task.terminal) return;
        if (!task && !controller.creationError && !stopping) return;
        const status = task ? task.status : stopping ? "cancelled" : "failed";
        const next = outcomes.slice();
        next[current] = {name: task && task.archive ? task.archive : options.names[current],
                         status, error: task ? task.error : controller.creationError};
        outcomes = next;
        if (status === "cancelled") stopping = true;
        advance();
    }
    Connections {
        target: root.controller
        function onCreationReviewed(data) {
            if (!root.scanning) return;
            root.scanning = false;
            root.report = data;
            Qt.callLater(function() { if (root.visible) root.reveal(); });
            filter.currentIndex = data.risks ? 2 : 0;
        }
        function onCreationStarted(id) {
            if (!root.running) return;
            root.ticket = id;
            if (root.stopping) root.controller.cancelTask(id);
            Qt.callLater(root.observe);
        }
        function onTaskQueued(id) {
            if (!root.running) return;
            root.ticket = id;
            if (root.stopping) root.controller.cancelTask(id);
        }
        function onTasksChanged() { if (root.running) Qt.callLater(root.observe); }
        function onChanged() { if (root.running) Qt.callLater(root.observe); }
        function onExtractionChanged() { if (root.running) Qt.callLater(root.observe); }
    }
    function sizeText(bytes) {
        return bytes >= 1000000 ? (bytes / 1000000).toFixed(1) + " MB" : bytes >= 1000 ? (bytes / 1000).toFixed(1) + " KB" : bytes + " B";
    }
    function reason(row) {
        if (row.why === "metadata") return qsTrId("plan.auto");
        if (row.why === "empty") return qsTrId("plan.noFiles");
        if (row.why === "manual:") return qsTrId("plan.excluded");
        if (row.why) return row.why.replace(/^manual:/, "");
        if (row.risk === "key") return qsTrId("plan.key");
        if (row.risk === "config") return qsTrId("plan.config");
        if (row.risk === "repo") return qsTrId("plan.repo");
        return "";
    }
    // Keep the full content width even when the list needs a scroll bar.
    component ReviewScrollBar: ScrollBar {
        required property ListView list
        parent: root
        x: content.x + content.width
        y: content.y + list.y
        width: Math.min(implicitWidth, Theme.operationCreateCardInset)
        height: list.height
        visible: list.visible && size < 1
    }
    component Note: Text {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Theme.textSecondary
        font.pixelSize: Theme.operationCreateNoteSize
    }
    component PathLabel: Text {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        textFormat: Text.PlainText
        elide: Text.ElideMiddle
        maximumLineCount: 1
        font.family: Theme.userDataFontFamily
        font.pixelSize: Theme.operationCreateBodySize
        color: Theme.text
        Accessible.name: text
        ToolTip.visible: truncated && hover.hovered
        ToolTip.text: text
        HoverHandler { id: hover }
    }
    ColumnLayout {
        id: content
        anchors.fill: parent
        anchors.margins: Theme.operationCreateCardInset
        spacing: Theme.mainToolbarContentGap
        RowLayout {
            Layout.fillWidth: true
            Text {
                id: reviewHeading
                objectName: "reviewHeading"
                Layout.fillWidth: true
                Layout.fillHeight: true
                text: qsTrId("plan.review")
                font.bold: true
                font.pixelSize: Theme.operationCreateBodySize
                color: Theme.text
                wrapMode: Text.Wrap
                OperationTextMetrics {
                    id: headingMetrics
                    font: reviewHeading.font
                    text: reviewHeading.text
                    elide: Qt.ElideNone
                    elideWidth: reviewHeading.width
                    alignCapHeight: true
                }
                transform: Translate {
                    y: reviewHeading.lineCount === 1 ? headingMetrics.topInset(reviewHeading.height)
                        : Math.max(0, (reviewHeading.height - reviewHeading.contentHeight) / 2)
                }
            }
            BusyIndicator {
                visible: root.scanning || root.running
                running: visible
                Layout.preferredWidth: root.fieldHeight
                Layout.preferredHeight: root.fieldHeight
            }
            OperationButton {
                objectName: "reviewScan"
                text: root.scanning ? qsTrId("common.cancel") : root.report.outputs ? qsTrId("addition.recheck") : qsTrId("plan.preview")
                enabled: root.scanning || (root.canScan && (mode.currentIndex !== 2 || root.project.length > 0))
                onClicked: root.scanning ? root.invalidate() : root.scan()
            }
        }
        OperationCheck {
            id: split
            objectName: "reviewSeparate"
            visible: root.allowBatch
            Layout.maximumWidth: content.width
            density: Theme.operationCreateDensity
            text: qsTrId("plan.separate")
            Accessible.name: text
        }
        OperationSelect {
            id: mode
            objectName: "reviewRuleMode"
            Layout.fillWidth: true
            implicitHeight: root.fieldHeight
            model: [qsTrId("plan.manual"), qsTrId("plan.git"), qsTrId("plan.custom")]
            Accessible.name: currentText
        }
        OperationField {
            id: ruleFile
            objectName: "reviewRuleFile"
            visible: mode.currentIndex === 2
            Layout.fillWidth: true
            implicitHeight: root.fieldHeight
            maximumLength: 255
            placeholderText: ".xdzipignore"
            Accessible.name: qsTrId("plan.custom")
        }
        Note {
            visible: root.showNames && root.options.paths.length > 0 && !root.options.names.length
            text: qsTrId("plan.badName")
            color: Theme.menuDanger
        }
        ListView {
            id: outputs
            objectName: "reviewOutputs"
            visible: root.showNames && count > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(contentHeight, 4 * root.fieldHeight)
            clip: true
            model: root.options.names
            ScrollBar.vertical: ReviewScrollBar { list: outputs }
            delegate: RowLayout {
                required property string modelData
                required property int index
                readonly property var result: root.outcomes[index]
                readonly property var item: root.report.outputs ? root.report.outputs[index] : null
                width: ListView.view.width
                height: root.fieldHeight
                PathLabel { text: parent.result ? parent.result.name : parent.modelData }
                Note {
                    objectName: "reviewOutputStatus"
                    Layout.fillWidth: false
                    visible: text.length > 0
                    Layout.maximumWidth: outputs.width * 0.42
                    text: parent.result ? (parent.result.status === "succeeded" ? qsTrId("shell.status.succeeded")
                        : parent.result.status === "failed" ? qsTrId("shell.status.failed")
                        : parent.result.status === "cancelled" ? qsTrId("shell.status.cancelled") : qsTrId("shell.status.not-run"))
                        : parent.item ? (parent.item.conflict ? qsTrId("plan.conflicts") : !parent.item.count ? qsTrId("plan.noFiles") : root.sizeText(parent.item.size) + (parent.item.parts ? " / ~" + parent.item.parts : "")) : ""
                    color: parent.result && parent.result.status === "failed" || parent.item && parent.item.conflict ? Theme.menuDanger : Theme.textSecondary
                }
            }
        }
        Note {
            visible: root.running || root.done
            text: root.running ? qsTrId("shell.processing").arg(root.current+1).arg(root.outcomes.length)
                : qsTrId("shell.summary").arg(root.outcomes.filter(x => x.status === "succeeded").length)
                    .arg(root.outcomes.filter(x => x.status === "failed").length)
                    .arg(root.outcomes.filter(x => x.status === "cancelled" || x.status === "not-run").length)
        }
        Note {
            visible: root.done && root.retryable
            text: root.outcomes.filter(item => !!item.error).map(item => item.error)[0] || ""
            color: Theme.menuDanger
        }
        Note {
            visible: !!root.report.error || (!!root.report.outputs && !root.valid)
            text: root.report.error || qsTrId("plan.noFiles")
            color: Theme.menuDanger
        }
        Note {
            visible: !!root.report.outputs && root.report.outputs.some(item => item.conflict)
            text: qsTrId("plan.conflicts")
            color: Theme.menuDanger
        }
        Note {
            visible: !!root.report.outputs
            text: !visible ? "" : qsTrId("plan.totals").arg(root.report.count).arg(root.sizeText(root.report.size)).arg(root.report.skipped).arg(root.report.risks)
        }
        OperationSelect {
            id: filter
            objectName: "reviewFilter"
            visible: !!root.report.rows
            Layout.fillWidth: true
            implicitHeight: root.fieldHeight
            model: [qsTrId("plan.files"),qsTrId("plan.excluded"),qsTrId("plan.sensitive")]
            Accessible.name: currentText
        }
        ListView {
            id: files
            objectName: "reviewFiles"
            visible: !!root.report.rows
            Layout.fillWidth: true
            spacing: Theme.operationCreatePreviewRowGap
            Layout.preferredHeight: count ? Math.min(contentHeight, 5 * root.fieldHeight + 4 * spacing) : root.fieldHeight
            clip: true
            model: (root.report.rows || []).filter(row => filter.currentIndex === 2 ? !!row.risk : filter.currentIndex === 1 ? !!row.why : !row.why)
            ScrollBar.vertical: ReviewScrollBar { list: files }
            Note { visible: !files.count; text: qsTrId("plan.noFiles") }
            delegate: RowLayout {
                required property var modelData
                id: row
                width: ListView.view.width
                height: Math.max(root.fieldHeight, implicitHeight)
                spacing: Theme.mainToolbarGroupGap
                UiIcon {
                    source: AssetLibrary.fileIcon(row.modelData.path, !!row.modelData.dir, false)
                    Layout.preferredWidth: Theme.mainViewIconSize
                    Layout.preferredHeight: Layout.preferredWidth
                    Accessible.ignored: true
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 0
                    PathLabel { objectName: "reviewFileName"; text: row.modelData.path }
                    PathLabel {
                        visible: text.length > 0
                        font.pixelSize: Theme.operationCreateNoteSize
                        color: row.modelData.risk ? Theme.menuDanger : Theme.textSecondary
                        font.family: row.modelData.risk ? Qt.application.font.family : Theme.userDataFontFamily
                        text: [root.separate ? root.options.names[row.modelData.index] : "",
                            root.reason(row.modelData)].filter(Boolean).join(qsTrId("common.separator"))
                    }
                }
                PathLabel {
                    objectName: "reviewFileSize"
                    Layout.fillWidth: false
                    visible: !row.modelData.dir && !row.modelData.why
                    font.pixelSize: Theme.operationCreateNoteSize
                    color: Theme.textSecondary
                    text: visible ? root.sizeText(row.modelData.size) : ""
                }
                OperationButton {
                    objectName: "reviewFileAction"
                    visible: !row.modelData.why || row.modelData.why === "manual:"
                    text: row.modelData.why ? qsTrId("plan.restore") : qsTrId("plan.omit")
                    onClicked: root.toggle(row.modelData)
                }
            }
        }
    }
}
