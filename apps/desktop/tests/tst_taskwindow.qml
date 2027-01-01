import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    id: fixture
    Window {
        id: ownerWindow
        width: 1000
        height: 760
        visible: true
    }
    Ui.OperationTasks {
        id: presenter
        controller: QtObject {
            readonly property var extractionIntent: ({})
            readonly property var passwordPrompt: ({})
            readonly property bool runtimeAvailable: true
            readonly property bool ready: false
            signal tasksChanged()
        }
    }
    Ui.TaskWindow {
        id: task
        owner: ownerWindow
        archiveName: "北境旅行.zip"
        destination: "下载 / 北境旅行"
        currentFile: "旅途瞬间-08.jpg"
        processedSummary: task.totalKnown ? qsTr("已处理 46.5 MB / 77.5 MB") : qsTr("已处理 46.5 MB")
        fileCountSummary: "18 / 30 个文件"
        speedSummary: "6.2 MB/s"
        remainingSummary: "约 5 秒"
        phaseSummary: "写入文件"
        fraction: 0.6
        totalKnown: true
        stopping: false
    }
    Item {
        id: taskCapture
        parent: task.contentItem
        // Quick Test crops the window image using item dimensions in pixels.
        width: Math.ceil(task.contentItem.width * Screen.devicePixelRatio)
        height: Math.ceil(task.contentItem.height * Screen.devicePixelRatio)
    }
    SignalSpy {
        id: cancelSpy
        target: task
        signalName: "cancelRequested"
    }
    SignalSpy { id: pauseSpy; target: task; signalName: "pauseRequested" }
    Component {
        id: mixedMetricRow
        Row {
            Ui.TaskMetric { objectName: "metricFirst"; width: 120; heading: "A"; value: "6.2 MB/s"; valueSize: 18 }
            Ui.TaskMetric { objectName: "metricSecond"; width: 120; heading: "B"; value: "约 5 秒"; valueSize: 18 }
            Ui.TaskMetric { objectName: "metricThird"; width: 120; heading: "C"; value: "写入文件"; valueSize: 18 }
        }
    }
    TestCase {
        name: "TaskWindow"
        when: windowShown

        function init() {
            Ui.Theme.dark = false;
            Ui.Theme.fontScale = 1;
            task.fraction = 0.6;
            task.totalKnown = true;
            task.currentFile = "旅途瞬间-08.jpg";
            task.currentFileUserData = true;
            task.stopping = false;
            cancelSpy.clear();
            task.show();
        }
        function cleanup() {
            findChild(task, "taskScroll").contentItem.contentY = 0;
            task.close();
        }

        function test_maintenance_titles() {
            const previous = presenter.taskSnapshot;
            try {
                for (const [mode, label] of [[1, "desktop.undo"], [2, "desktop.redo"], [4, "manage.duplicates"],
                                             [5, "manage.sync"], [6, "manage.sync"]]) {
                    for (const terminal of [false, true]) {
                        presenter.taskSnapshot = {maintenance: mode, kind: mode === 4 ? "delete" : "update",
                                                  status: terminal ? "succeeded" : "running", terminal: terminal};
                        compare(presenter.taskLabel(presenter.taskSnapshot), qsTrId(label));
                        compare(presenter.taskWindow.title, qsTrId(label));
                    }
                }
            } finally {
                presenter.taskSnapshot = previous;
            }
        }
        function test_result_recenters_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const {tag, scale} of test_retry_controls_data())
                    rows.push({tag: language + "-" + tag, language, scale});
            rows.push({tag: "top-left", language: "zh-CN", scale: 1, edge: true});
            return rows;
        }
        function test_result_recenters(data) {
            if (task.waylandFrame) skip("The compositor places Wayland windows");
            const original = Qt.rect(ownerWindow.x, ownerWindow.y, ownerWindow.width, ownerWindow.height);
            const previousLanguage = AppSettings.language;
            task.close();
            try {
                progressLanguage(data.language);
                // Quick Test can initially place the owner partly outside the work area.
                const area = TestFixture.workArea(ownerWindow);
                // Offset the owner so centering on the screen would fail the normal case.
                const w = Math.min(original.width, area.width - 80);
                const h = Math.min(original.height, area.height - 80);
                TestFixture.setWindowGeometry(ownerWindow, data.edge
                    ? Qt.rect(area.x + 64, area.y + 64, 240, 120)
                    : Qt.rect(area.x + (area.width - w) / 2 + 20, area.y + (area.height - h) / 2, w, h));
                const positioned = () => {
                    const owner = TestFixture.windowFrame(ownerWindow);
                    const frame = TestFixture.windowFrame(task);
                    // Fractional DPR can round the integer frame position by one logical pixel.
                    // An oversized frame must start at the work-area edge on the affected axis.
                    const minX = area.x;
                    const minY = area.y;
                    const maxX = minX + Math.max(0, area.width - frame.width);
                    const maxY = minY + Math.max(0, area.height - frame.height);
                    const centeredX = owner.x + Math.trunc((owner.width - frame.width) / 2);
                    const centeredY = owner.y + Math.trunc((owner.height - frame.height) / 2);
                    const expectedX = data.edge ? minX : Math.max(minX, Math.min(maxX, centeredX));
                    const expectedY = data.edge ? minY : Math.max(minY, Math.min(maxY, centeredY));
                    return task.height === task.surfaceHeight && Math.abs(frame.x - expectedX) <= 1
                        && Math.abs(frame.y - expectedY) <= 1;
                };
                Ui.Theme.fontScale = data.scale;
                task.creating = true;
                task.taskStatus = "running";
                task.present();
                verify(waitForRendering(task.contentItem));
                tryVerify(positioned, 5000, "Progress window placement");
                task.x += 30;
                task.y += 20;
                const movedX = task.x;
                const movedY = task.y;
                task.fraction = 0.9;
                task.currentFile = "another.txt";
                verify(waitForRendering(task.contentItem));
                compare(task.x, movedX);
                compare(task.y, movedY);
                task.present();
                compare(task.x, movedX);
                compare(task.y, movedY);
                task.taskStatus = "succeeded";
                verify(waitForRendering(task.contentItem));
                tryVerify(positioned, 5000, "Result window placement");
                task.x += 30;
                task.y += 20;
                task.hide();
                task.present();
                tryVerify(positioned, 5000, "Reopened result window placement");
            } finally {
                TestFixture.setWindowGeometry(ownerWindow, original);
                progressLanguage(previousLanguage);
                task.creating = false;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
                Ui.Theme.fontScale = 1;
            }
        }
        function test_result_filter_keeps_retry_scope() {
            const previous = task.resultTask;
            const retryCount = task.retryCount;
            task.close();
            try {
                task.taskStatus = "failed";
                task.retryCount = 2;
                task.resultTask = {id:"review", kind:"extract", terminal:true, files:"3", committedFiles:"1",
                    details:[{name:"docs/saved.txt", status:"completed"},
                        {name:"docs/first.txt", status:"unfinished", errorCode:"disk_full", error:"Disk full"},
                        {name:"second.txt", status:"unfinished", errorCode:"integrity_error", error:"Invalid data"}]};
                task.present();
                const panel = findChild(task,"taskResultPanel");
                const toggle = findChild(task,"resultDetailsToggle");
                toggle.click();
                const group = findChild(task,"resultGroup");
                tryCompare(group,"count",4);
                group.activateOption(2);
                tryCompare(toggle,"recordCount",1);
                compare(panel.matches[0].errorCode,"disk_full");
                const query = findChild(task,"resultQuery");
                query.text = "SECOND";
                tryCompare(toggle,"recordCount",0);
                group.activateOption(0);
                tryCompare(toggle,"recordCount",1);
                compare(panel.matches[0].name,"second.txt");
                query.text = "docs\\";
                tryCompare(toggle,"recordCount",2);
                compare(panel.retryCount,2);
                toggle.click();
            } finally {
                task.close();
                task.retryCount = retryCount;
                task.resultTask = previous;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
            }
        }
        function test_result_details_keep_position_data() {
            return test_result_recenters_data().filter(row => !row.edge);
        }
        function test_result_details_keep_position(data) {
            if (task.waylandFrame) skip("The compositor places Wayland windows");
            const previousLanguage = AppSettings.language;
            const previousResult = task.resultTask;
            task.close();
            try {
                progressLanguage(data.language);
                Ui.Theme.fontScale = data.scale;
                task.taskStatus = "cancelled";
                task.resultTask = {id: "cancelled-extraction", kind: "extract", terminal: true,
                                   files: 1, details: [{name: "unfinished.bin", size: "9437184",
                                                       status: "unfinished"}]};
                task.present();
                const toggle = findChild(task, "resultDetailsToggle");
                const body = findChild(task, "taskBodyContent");
                tryVerify(() => toggle.visible && toggle.width > 0 && !toggle.checked);
                verify(waitForRendering(task.contentItem));
                tryCompare(task, "height", task.surfaceHeight);
                task.x += 30;
                task.y += 20;
                const moved = TestFixture.windowFrame(task);
                const collapsedHeight = task.height;
                const collapsedContentHeight = body.implicitHeight;

                toggle.click();
                tryVerify(() => toggle.checked && body.implicitHeight > collapsedContentHeight
                    && task.height === task.surfaceHeight);
                if (data.scale < 1.5)
                    verify(task.height > collapsedHeight);
                compare(TestFixture.windowFrame(task).x, moved.x);
                compare(TestFixture.windowFrame(task).y, moved.y);

                toggle.click();
                tryVerify(() => !toggle.checked && task.height === collapsedHeight);
                compare(TestFixture.windowFrame(task), moved);
            } finally {
                task.close();
                progressLanguage(previousLanguage);
                task.resultTask = previousResult;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
                Ui.Theme.fontScale = 1;
            }
        }
        function test_rates_require_measured_progress() {
            const snapshot = {status: "running", kind: "extract", totalKnown: false,
                              elapsedMs: "4000", writtenBytes: "200", decodedBytes: "400", declaredBytes: "1000"};
            presenter.taskSnapshot = snapshot;
            compare(presenter.remainingTime(), "");
            compare(presenter.averageSpeed(), "50 B/s");
            presenter.taskSnapshot = Object.assign({}, snapshot, {totalKnown: true});
            compare(presenter.remainingTime(), qsTrId("ui.d6c40aaea130").arg(6));
            presenter.taskSnapshot = Object.assign({}, snapshot, {totalKnown: true, status: "paused"});
            compare(presenter.remainingTime(), "");
            compare(presenter.averageSpeed(), "");
            presenter.taskSnapshot = Object.assign({}, snapshot, {totalKnown: true, base_elapsedMs: "3500"});
            compare(presenter.remainingTime(), "");
            presenter.taskSnapshot = Object.assign({}, snapshot, {totalKnown: true, base_elapsedMs: "2000",
                base_decodedBytes: "300", base_writtenBytes: "100"});
            compare(presenter.remainingTime(), qsTrId("ui.d6c40aaea130").arg(12));
            presenter.taskSnapshot = Object.assign({}, snapshot, {kind: "check", totalKnown: true, verifiedBytes: "1000"});
            compare(presenter.remainingTime(), "");
            presenter.taskSnapshot = {};
        }

        function test_pause_and_queue_data() {
            return test_retry_controls_data();
        }
        function test_pause_and_queue(data) {
            const previous = task.resultTask;
            try {
                Ui.Theme.fontScale = data.scale;
                task.taskStatus = "queued";
                task.resultTask = {position: 1, queueSize: 3, blocker: "waiting_password"};
                const up = findChild(task, "moveTaskUp");
                const down = findChild(task, "moveTaskDown");
                const pause = findChild(task, "pauseTaskButton");
                tryVerify(() => down.visible && down.enabled && !up.enabled);
                verify(!findChild(task, "taskProgressBar").visible && !pause.visible);
                compare(findChild(task, "taskQueueReason").text, qsTrId("tasks.waitPassword"));
                task.resultTask = {position: 3, queueSize: 3, blocker: "paused"};
                verify(!down.enabled && up.enabled);
                compare(findChild(task, "taskQueueReason").text, qsTrId("tasks.waitPaused"));
                task.resultTask = {canPause: true};
                task.taskStatus = "running";
                pauseSpy.clear();
                tryVerify(() => pause.visible && pause.width > 0 && pause.enabled);
                mouseClick(pause);
                compare(pauseSpy.signalArguments[0][0], true);
                task.taskStatus = "pausing";
                verify(!pause.enabled);
                task.taskStatus = "paused";
                tryVerify(() => pause.enabled && pause.primary);
                mouseClick(pause);
                compare(pauseSpy.signalArguments[1][0], false);
                task.resultTask = {errorCode: "space_low"};
                compare(pause.text, qsTrId("diagnostic.recheck"));
                verify(waitForRendering(task.contentItem));
                verify(TestFixture.screenshotReady(task.contentItem));
                grabImage(task.contentItem).save("task-low-space-" + data.tag + ".png");
                mouseClick(pause);
                compare(pauseSpy.signalArguments[2][0], false);
                task.resultTask = {};
                for (const phase of ["waiting", "waiting_password", "committing", "cleaning", "verifying", "failed"]) {
                    task.taskStatus = phase;
                    verify(!pause.visible);
                }
                task.resultTask = {};
                task.taskStatus = "running";
                verify(!pause.visible);
            } finally {
                task.resultTask = previous;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
            }
        }

        function test_retry_controls_data() {
            return [{tag: "100", scale: 1}, {tag: "125", scale: 1.25}, {tag: "150", scale: 1.5}];
        }
        function test_retry_controls(data) {
            const previous = task.resultTask;
            try {
                Ui.Theme.fontScale = data.scale;
                task.taskStatus = "failed";
                task.resultTask = {id: "42", target: "output", kind: "extract", terminal: true,
                                   committedFiles: 136, skippedFiles: 1, files: 200};
                task.retryCount = 63;
                task.retryReady = true;
                const retry = findChild(task, "retryExtractionButton");
                const change = findChild(task, "changeRetryTarget");
                const scope = findChild(task, "retryScope");
                const open = findChild(task, "openOutputButton");
                tryVerify(() => retry.visible && retry.enabled && change.visible);
                tryVerify(() => retry.x >= open.x + open.width && retry.width > 0);
                tryVerify(() => scope.mapToItem(change, scope.width, 0).x <= 0);
                task.retryTarget = "output/" + "folder/".repeat(60) + "second";
                tryVerify(() => findChild(task, "retryDestination").truncated);
                task.retryReady = false;
                verify(!retry.enabled && !change.enabled);
                task.resultTask = {id: "43", kind: "extract"};
                compare(task.retryTarget, "");
                task.retryCount = 0;
                verify(!retry.visible && !change.visible);
            } finally {
                task.retryCount = 0;
                task.retryReady = false;
                task.retryTarget = "";
                task.resultTask = previous;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
            }
        }

        function test_result_alert_layout_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const dark of [false, true])
                    for (const {tag, scale} of test_retry_controls_data())
                        rows.push({tag: language + (dark ? "-dark-" : "-light-") + tag, language, dark, scale});
            return rows;
        }

        function test_result_alert_layout(data) {
            const previous = task.resultTask;
            const previousLanguage = AppSettings.language;
            try {
                progressLanguage(data.language);
                Ui.Theme.dark = data.dark;
                Ui.Theme.fontScale = data.scale;
                task.taskStatus = "failed";
                const warning = qsTrId("ui.6adbf73c75b1");
                const failed = {kind: "extract", terminal: true, status: "failed",
                                files: 3, committedFiles: 2, current: "sample.pdf",
                                errorCode: "integrity_error", error: [warning, warning, warning].join(" ")};
                task.resultTask = failed;
                const alert = findChild(task, "resultAlert");
                const card = findChild(task, "resultFailures");
                const counts = findChild(task, "resultCounts");
                const destination = findChild(task, "resultDestination");
                const message = findChild(alert, "resultError");
                const gap = Ui.Theme.operationResultCardGap;
                verify(alert.visible && card.visible);
                compare(alert.parent, card.parent);
                compare(alert.radius, Ui.Theme.operationResultCardRadius);
                compare(alert.color, Ui.Theme.resultWarningSurface);
                tryVerify(() => alert.width > 0 && alert.width === card.width && alert.x === card.x);
                tryVerify(() => card.y === alert.y + alert.height + gap);
                tryVerify(() => message.labelItem.lineCount > 1
                          && message.y >= 0 && message.y + message.height <= alert.height);

                task.resultTask = Object.assign({}, failed, {error: ""});
                verify(!alert.visible && card.visible);
                tryVerify(() => card.y === counts.y + counts.height + gap);

                task.taskStatus = "cancelled";
                task.resultTask = Object.assign({}, failed, {status: "cancelled", errorCode: "write_failed"});
                verify(alert.visible && !card.visible);
                tryVerify(() => destination.y === alert.y + alert.height + gap);
            } finally {
                progressLanguage(previousLanguage);
                task.resultTask = previous;
                task.taskStatus = Qt.binding(() => task.stopping ? "cancelling" : "running");
            }
        }

        function test_mixed_font_metric_baselines_align() {
            const row = createTemporaryObject(mixedMetricRow, fixture);
            verify(row !== null);
            const values = ["metricFirst", "metricSecond", "metricThird"].map(name =>
                findChild(findChild(row, name), "taskMetricValue"));
            verify(values.every(item => item !== null));
            verify(values.every(item => item.font.family === Ui.Theme.userDataFontFamily));
            const natural = values.map(item => item.mapToItem(row, 0, 0).y + item.baselineOffset);
            verify(Math.max(...natural) - Math.min(...natural) <= 0.5,
                   "System-font task values must share a baseline: " + natural.join(", "));
            // Different font metrics model platform-specific fallback while keeping the row size fixed.
            values[0].font.pixelSize = 12;
            values[1].font.pixelSize = 18;
            values[2].font.pixelSize = 24;
            wait(0);
            const offsets = values.map(item => item.baselineOffset);
            verify(Math.max(...offsets) - Math.min(...offsets) > 0.5);
            const baselines = values.map(item => item.mapToItem(row, 0, 0).y + item.baselineOffset);
            verify(Math.max(...baselines) - Math.min(...baselines) <= 0.5,
                   "Mixed font metrics must share a baseline: " + baselines.join(", "));
        }

        function test_current_export_path() {
            const card = findChild(task, "currentFileCard");
            const path = "docs/目录/file.txt";
            try {
                task.currentFile = path;
                task.operationKind = "export-copy";
                compare(card.valueItem.text, Qt.platform.os === "windows" ? "docs\\目录\\file.txt" : path);
                task.operationKind = "check";
                compare(card.valueItem.text, path);
            } finally {
                task.operationKind = Qt.binding(() => task.creating ? "create" : "extract");
            }
        }

        function test_current_file_and_placeholder_families() {
            const card = findChild(task, "currentFileCard");
            verify(card !== null);
            compare(card.valueItem.font.family, Ui.Theme.userDataFontFamily);
            task.currentFileUserData = false;
            compare(card.valueItem.font.family, Ui.Theme.uiFontFamily);
        }

        function test_native_window_close_does_not_cancel() {
            compare(task.transientParent, ownerWindow);
            compare(task.modality, Qt.NonModal);
            compare(Boolean(task.flags & Qt.FramelessWindowHint), task.waylandFrame);
            task.close();
            compare(task.visible, false);
            compare(cancelSpy.count, 0);
            task.present();
            compare(task.visible, true);
            verify(isFinite(task.x) && isFinite(task.y));
            compare(task.stopping, false);
        }
        function test_progress_font_sizes_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale}));
        }
        function test_progress_font_sizes(data) {
            Ui.Theme.fontScale = data.scale;
            const body = Math.round(13 * data.scale);
            compare(findChild(task, "processedLabel").font.pixelSize, body);
            for (const name of ["taskDestinationCard", "currentFileCard"]) {
                const card = findChild(task, name);
                compare(card.labelSize, body, name);
                compare(card.valueItem.font.pixelSize, Math.round(14 * data.scale), name);
            }
        }
        function test_alignment_data() {
            return [{tag: "light", dark: false, scale: 1},
                    {tag: "dark", dark: true, scale: 1},
                    {tag: "large-type", dark: false, scale: 2}];
        }
        function test_alignment(data) {
            Ui.Theme.dark = data.dark;
            Ui.Theme.fontScale = data.scale;
            waitForRendering(task.contentItem);
            const first = task.timingHint;
            const second = findChild(task, "taskBodyNote");
            compare(first.iconItem.status, Image.Ready);
            compare(second.iconItem.status, Image.Ready);
            const icon1 = first.iconItem.mapToItem(task.contentItem, first.iconItem.width / 2, 0);
            const icon2 = second.iconItem.mapToItem(task.contentItem, second.iconItem.width / 2, 0);
            const label1 = first.labelItem.mapToItem(task.contentItem, 0, 0);
            const label2 = second.labelItem.mapToItem(task.contentItem, 0, 0);
            compare(icon1.x, icon2.x);
            compare(label1.x, label2.x);
            compare(first.iconItem.width, second.iconItem.width);
            verify(first.labelItem.height >= first.labelItem.contentHeight);
            verify(second.labelItem.height >= second.labelItem.contentHeight);
            verify(TestFixture.screenshotReady(task.contentItem));
            grabImage(task.contentItem).save("task-window-" + data.tag + ".png");
        }
        function test_large_type_actions_remain_reachable() {
            Ui.Theme.fontScale = 2;
            waitForRendering(task.contentItem);
            const scroll = findChild(task, "taskScroll");
            const flickable = scroll.contentItem;
            verify(flickable.contentHeight > flickable.height);
            flickable.contentY = flickable.contentHeight - flickable.height;
            waitForRendering(task.contentItem);
            const button = findChild(task, "cancelButton");
            const client = findChild(task, "operationClientArea");
            const point = button.mapToItem(client, button.width / 2, button.height / 2);
            verify(point.y > 0 && point.y < client.height);
            verify(TestFixture.screenshotReady(task.contentItem));
            grabImage(task.contentItem).save("task-window-large-type-bottom.png");
            mouseClick(button);
            compare(cancelSpy.count, 1);
        }
        function test_unknown_total_never_shows_percentage() {
            task.totalKnown = false;
            const label = findChild(task, "progressLabel");
            compare(label.text, "总量未知");
            compare(findChild(task, "progressFill").width, 0);
            compare(findChild(task, "processedLabel").text, "已处理 46.5 MB");
        }

        function test_open_progress_recolors_with_accent() {
            const previousAccent = AppSettings.accentPreset;
            const fill = findChild(task, "progressFill");
            const label = findChild(task, "progressLabel");
            task.fraction = 1;
            try {
                verify(AppSettings.applyAccentPreset("blue"), AppSettings.error);
                compare(fill.gradient.stops[0].color, "#237bf4");
                verify(AppSettings.applyAccentPreset("violet"), AppSettings.error);
                compare(fill.gradient.stops[0].color, "#684bb4");
                compare(fill.gradient.stops[1].color, "#533897");
                compare(label.text, "100%");
                Ui.Theme.dark = true;
                compare(fill.gradient.stops[0].color, "#7b58c5");
                compare(fill.gradient.stops[1].color, "#6444a7");
                compare(label.color, "#f8faff");
                const filledLabel = findChild(task, "progressFilledLabel");
                for (const dark of [false, true]) {
                    Ui.Theme.dark = dark;
                    verify(AppSettings.applyAccentPreset("orange"), AppSettings.error);
                    compare(fill.gradient.stops[0].color, dark ? "#ff8e34" : "#ff9838");
                    compare(filledLabel.color, "#1c1107");
                    verify(filledLabel.visible);
                    verify(AppSettings.applyAccentPreset("yellow"), AppSettings.error);
                    compare(fill.gradient.stops[0].color, dark ? "#f5d043" : "#f8d950");
                    compare(filledLabel.color, "#211809");
                    verify(filledLabel.visible);
                }
            } finally {
                verify(AppSettings.applyAccentPreset(previousAccent), AppSettings.error);
            }
        }

        function progressLanguage(language) {
            verify(AppSettings.applyDetails(AppSettings.savedTheme, AppSettings.savedTextScale,
                                            language, AppSettings.savedDensity,
                                            AppSettings.recentEnabled, AppSettings.trayEnabled,
                                            AppSettings.openMode), AppSettings.error);
        }

        function hasInk(image, left, right, top, bottom, color) {
            const red = Math.round(color.r * 255);
            const green = Math.round(color.g * 255);
            const blue = Math.round(color.b * 255);
            for (let y = top; y < bottom; ++y) {
                for (let x = left; x < right; ++x) {
                    if (Math.abs(image.red(x, y) - red) <= 16
                            && Math.abs(image.green(x, y) - green) <= 16
                            && Math.abs(image.blue(x, y) - blue) <= 16)
                        return true;
                }
            }
            return false;
        }

        function test_centered_progress_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const dark of [false, true])
                    for (const scale of [1, 1.25, 1.5])
                        rows.push({tag: language + "-" + (dark ? "dark" : "light") + "-" + scale,
                                   language, dark, scale});
            return rows;
        }
        function test_centered_progress(data) {
            const previousLanguage = AppSettings.language;
            const viewport = findChild(task, "taskScroll").contentItem;
            const previousScroll = viewport.contentY;
            progressLanguage(data.language);
            try {
                Ui.Theme.dark = data.dark;
                Ui.Theme.fontScale = data.scale;
                task.fraction = 0.5;
                const bar = findChild(task, "taskProgressBar");
                const fill = findChild(task, "progressFill");
                const label = findChild(task, "progressLabel");
                verify(waitForRendering(bar));
                const barTop = bar.mapToItem(viewport.contentItem, 0, 0).y;
                if (barTop + bar.height > viewport.contentY + viewport.height) {
                    viewport.contentY = barTop;
                    verify(waitForRendering(bar));
                }
                if (data.scale === 1)
                    compare(bar.height, 28);
                verify(bar.height > label.contentHeight);
                compare(bar.background.radius, 5);
                compare(fill.radius, 5);
                compare(fill.width, bar.width / 2);
                compare(label.text, "50%");
                compare(label.font.pixelSize, Math.round(16 * data.scale));
                const center = label.mapToItem(bar, label.width / 2, label.height / 2);
                compare(center.x, bar.width / 2);
                compare(center.y, bar.height / 2);

                verify(TestFixture.screenshotReady(taskCapture));
                const image = grabImage(taskCapture);
                if (data.scale === 1 && data.language === "zh-CN")
                    image.save("task-progress-" + data.tag + "-50.png");
                const scale = image.width / task.contentItem.width;
                const origin = bar.mapToItem(task.contentItem, 0, 0);
                const midpoint = Math.round((origin.x + bar.width / 2) * scale);
                const textHalf = Math.ceil(label.contentWidth * scale / 2);
                const top = Math.ceil(origin.y * scale);
                const bottom = Math.floor((origin.y + bar.height) * scale);
                const filledInk = data.dark ? Qt.color("#F8FAFF") : Qt.color("#FFFFFF");
                const trackInk = data.dark ? Qt.color("#F8FAFF") : Qt.color("#253654");
                verify(hasInk(image, midpoint - textHalf, midpoint, top, bottom, filledInk),
                       "The filled half of the centered percentage must show light ink.");
                verify(hasInk(image, midpoint, midpoint + textHalf, top, bottom, trackInk),
                       "The unfilled half of the centered percentage must use the track ink.");
                // Changing the value moves the fill boundary without moving the label.
                for (const fraction of [0, 0.25, 0.75, 1]) {
                    task.fraction = fraction;
                    compare(fill.width, bar.width * fraction);
                    compare(label.text, fraction * 100 + "%");
                    compare(label.mapToItem(bar, label.width / 2, label.height / 2), center);
                }
                task.totalKnown = false;
                compare(fill.width, 0);
                compare(label.text, data.language === "zh-CN" ? "总量未知" : "Unknown total");
                verify(bar.height >= label.contentHeight);
                compare(label.mapToItem(bar, label.width / 2, label.height / 2).x, center.x);
            } finally {
                viewport.contentY = previousScroll;
                progressLanguage(previousLanguage);
            }
        }
        function test_body_note_scrolls_and_footer_keeps_its_actions_data() {
            return test_centered_progress_data();
        }
        function test_body_note_scrolls_and_footer_keeps_its_actions(data) {
            const previousLanguage = AppSettings.language;
            progressLanguage(data.language);
            try {
                Ui.Theme.dark = data.dark;
                Ui.Theme.fontScale = data.scale;
                waitForRendering(task.contentItem);
                const button = findChild(task, "cancelButton");
                const client = findChild(task, "operationClientArea");
                const footer = findChild(task, "taskFooter");
                const note = findChild(task, "taskBodyNote");
                const body = findChild(task, "taskBodyContent");
                const flick = findChild(task, "taskScroll").contentItem;
                compare(note.parent, body);
                compare(note.text, qsTrId("ui.188180d3d3d3"));
                compare(note.labelItem.font.pixelSize, 12 * data.scale);
                const buttonCenter = button.mapToItem(client, 0, button.height / 2);
                verify(Math.abs(buttonCenter.y - footer.y - footer.height / 2) <= 1);
                verify(buttonCenter.y < client.height);
                flick.contentY = Math.max(0, flick.contentHeight - flick.height);
                tryVerify(() => note.mapToItem(client, 0, note.height).y <= footer.y + 1);
                compare(button.mapToItem(client, 0, button.height / 2), buttonCenter);
            } finally {
                progressLanguage(previousLanguage);
            }
        }
        function test_filename_is_plain_text() {
            task.currentFile = "目录/<b>不能作为富文本</b>/图片.jpg";
            const card = findChild(task, "currentFileCard");
            compare(card.valueItem.textFormat, Text.PlainText);
            compare(card.valueItem.text, task.currentFile);
        }
        function test_cancel_is_explicit_and_not_completion() {
            const button = findChild(task, "cancelButton");
            // Activate the control independently of the current scroll position.
            button.clicked();
            compare(cancelSpy.count, 1);
            compare(task.visible, true);
            task.stopping = true;
            compare(button.enabled, false);
            task.close();
            task.present();
            compare(task.stopping, true);
            compare(cancelSpy.count, 1);
        }
    }
}
