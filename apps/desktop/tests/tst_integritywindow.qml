import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    Window { id: ownerWindow; visible: true; width: 1000; height: 760 }
    Ui.IntegrityWindow {
        id: task
        owner: ownerWindow
        sampleData: true
        archiveName: "北境旅行.zip"
        destination: "下载 / 北境旅行.zip"
        currentFile: "旅途瞬间-08.jpg"
        processedSummary: "已读取 46.5 MB / 77.5 MB"
        fileCountSummary: "18 / 30 个文件"
        speedSummary: "6.2 MB/s"
        remainingSummary: "约 5 秒"
        phaseSummary: "读取并校验"
        resultSummary: "界面预览已结束，未执行校验。"
        fraction: 0.6; totalKnown: true; stopping: false
    }
    SignalSpy { id: cancelSpy; target: task; signalName: "cancelRequested" }
    SignalSpy { id: outputSpy; target: task; signalName: "openOutputRequested" }
    Item {
        id: taskCapture
        parent: task.contentItem
        // Quick Test crops the window image using item dimensions in pixels.
        width: Math.ceil(task.contentItem.width * Screen.devicePixelRatio)
        height: Math.ceil(task.contentItem.height * Screen.devicePixelRatio)
    }
    TestCase {
        name: "IntegrityWindow"; when: windowShown
        function init() {
            Ui.Theme.dark = false; Ui.Theme.fontScale = 1;
            task.sampleData = true; task.resultTask = ({}); task.errorSummary = "";
            task.taskStatus = "running"; task.totalKnown = true;
            cancelSpy.clear(); outputSpy.clear(); task.present();
            waitForRendering(task.contentItem);
        }
        function cleanup() { task.close(); Ui.Theme.fontScale = 1; }
        function test_native_shared_layout() {
            compare(task.transientParent, ownerWindow);
            compare(Boolean(task.flags & Qt.FramelessWindowHint), task.waylandFrame);
            const client = findChild(task, "operationClientArea");
            compare(client.width, 491);
            verify(client.height > 0 && client.height <= Math.min(600, Screen.desktopAvailableHeight - 80));
            compare(task.heading, "正在检查压缩包");
            compare(findChild(task, "progressLabel").text, "60%");
            const note = findChild(task, "taskBodyNote");
            compare(note.text, "界面预览，不执行实际校验。");
            compare(note.parent, findChild(task, "taskBodyContent"));
            const bodyText = task.timingHint.labelItem.mapToItem(task.contentItem, 0, 0);
            const noteText = note.labelItem.mapToItem(task.contentItem, 0, 0);
            compare(bodyText.x, noteText.x);
            verify(bodyText.y < noteText.y);
            task.sampleData = false;
            task.resultTask = ({kind: "check", format: "ZIP"});
            compare(note.text, qsTrId("integrity.readOnlyNote"));
            waitForRendering(task.contentItem);
            verify(TestFixture.screenshotReady(taskCapture));
            grabImage(taskCapture).save("integrity-progress.png");
        }
        function test_unknown_total_is_indeterminate() {
            task.totalKnown = false;
            compare(findChild(task, "progressLabel").text, "总量未知");
            compare(findChild(task, "progressFill").width, 0);
        }
        function test_close_and_cancel_are_distinct() {
            task.close(); compare(cancelSpy.count, 0);
            task.present();
            const cancel = findChild(task, "cancelButton");
            compare(cancel.text, "取消检查");
            mouseClick(cancel);
            compare(cancelSpy.count, 1); compare(outputSpy.count, 0);
        }
        function test_terminal_never_claims_saved_files() {
            task.taskStatus = "succeeded";
            compare(task.heading, "检查完成");
            verify(!findChild(task, "taskResultPanel").visible);
            verify(!findChild(task, "cancelButton").visible);
            task.taskStatus = "cancelled";
            compare(task.heading, "检查已取消");
            compare(outputSpy.count, 0);
        }
        function test_object_path_and_result_text_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    cases.push({tag: language + "-" + scale, language, scale});
            return cases;
        }
        function test_object_path_and_result_text(data) {
            const originalLanguage = AppSettings.language;
            const originalDestination = task.destination;
            const originalSummary = task.resultSummary;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                task.sampleData = false;
                task.destination = "C:/Downloads/Archive-check/Diagnostics/2026/December/Windows-function-monitoring.zip";
                const displayedPath = Qt.platform.os === "windows" ? task.destination.replace(/\//g, "\\") : task.destination;
                const path = findChild(task, "taskDestinationCard").valueItem;
                tryCompare(path, "truncated", true);
                compare(path.elide, Text.ElideMiddle);
                compare(path.lineCount, 1);
                compare(path.text, displayedPath);
                compare(path.Accessible.name, displayedPath);

                task.resultSummary = qsTrId("integrity.result").arg(123).arg(0);
                task.taskStatus = "succeeded";
                const result = findChild(task, "currentFileCard").valueItem;
                compare(result.text, task.resultSummary);
                compare(result.font.pixelSize, Math.round(12 * data.scale));
                compare(result.elide, Text.ElideNone);
                compare(path.lineCount, 1);
            } finally {
                task.destination = originalDestination;
                task.resultSummary = originalSummary;
                verify(setLanguage(originalLanguage));
            }
        }
        function test_large_type_and_dark() {
            Ui.Theme.dark = true; Ui.Theme.fontScale = 2;
            waitForRendering(task.contentItem);
            const cancel = findChild(task, "cancelButton");
            const client = findChild(task, "operationClientArea");
            const top = cancel.mapToItem(client, 0, 0);
            verify(top.y >= 0 && top.y + cancel.height <= client.height);
            verify(cancel.width >= cancel.contentItem.implicitWidth);
            verify(TestFixture.screenshotReady(task.contentItem));
            grabImage(task.contentItem).save("integrity-progress-large-dark.png");
        }
        function test_real_check_password_and_failure() {
            task.sampleData = false;
            task.resultTask = ({kind: "check", format: "ZIP"});
            task.taskStatus = "waiting_password";
            compare(task.heading, qsTrId("password.waiting"));
            verify(!findChild(task, "openOutputButton").visible);
            task.taskStatus = "failed";
            task.errorSummary = "integrity_error";
            verify(findChild(task, "checkFailureEntry").visible);
            verify(findChild(task, "checkFailureEntry").text.includes(task.currentFile));
            verify(!findChild(task, "taskResultPanel").visible);
            const note = findChild(task, "taskBodyNote");
            compare(note.text, qsTrId("integrity.readOnlyNote"));
            task.resultTask = ({kind: "check", format: "TAR"});
            compare(note.text, qsTrId("integrity.tarNote"));
            for (const format of ["ISO", "UDF"]) {
                task.resultTask = ({kind: "check", format: format});
                compare(note.text, qsTrId("integrity.discImageNote").arg(format));
                verify(!findChild(task, "taskResultPanel").visible);
                verify(!findChild(task, "openOutputButton").visible);
            }
            task.resultTask = ({kind: "check", format: "LZMA"});
            compare(note.text, qsTrId("integrity.structuralNote").arg("LZMA"));
            task.resultTask = ({kind: "check", format: "XZ"});
            compare(note.text, qsTrId("integrity.declaredCheckNote"));
        }
    }
}
