import QtQuick
import QtTest
import "../ui" as Ui

Item {
    id: fixture
    width: 840
    height: 620
    QtObject {
        id: book
        property var records: []
        property var exported: []
        property var cleared: []
        readonly property bool recovery: false
        readonly property bool failed: false
        readonly property int limit: 1
        readonly property int retention: 7
        function exportReport(ids) { exported = ids.slice(); return true; }
        function clearRecords(ids) { cleared = ids.slice(); return true; }
    }
    Ui.TaskCenter {
        id: center
        anchors.fill: parent
        wallpaperGlass: false
        manager: QtObject {
            readonly property var taskBook: book
            readonly property var tasks: []
        }
        page: QtObject {
            function taskStatus(t) { return t.status; }
            function taskStateLabel(status) { return status; }
        }
    }
    TestCase {
        name: "TaskHistory"
        when: windowShown
        function record(id, status, age) {
            return {id: id, kind: "check", archive: id + ".zip", status: status,
                    time: Date.now() - age * 86400000};
        }
        function test_scope() {
            const category = findChild(center, "taskCategory");
            const range = findChild(center, "historyRange");
            const clear = findChild(center, "historyClear");
            const confirm = findChild(center, "historyConfirm");
            const report = findChild(center, "historyExport");
            book.records = [record("a", "failed", 0), record("b", "succeeded", 0),
                            record("c", "failed", 3), record("d", "interrupted", 0)];
            category.currentIndex = 4;
            report.click();
            compare(book.exported, ["a", "b", "c"]);
            clear.click();
            compare(center.pendingIds, book.exported);
            range.currentIndex = 1;
            verify(!center.confirming);
            compare(book.cleared, []);
            report.click();
            compare(book.exported, ["a", "b"]);
            center.selectedIds = ["b"];
            report.click();
            compare(book.exported, ["b"]);
            clear.click();
            compare(center.pendingIds, book.exported);
            findChild(center, "historyCancel").click();
            compare(book.cleared, []);
            category.currentIndex = 7;
            compare(center.selectedIds, []);
            report.click();
            compare(book.exported, ["a"]);
            clear.click();
            book.records = [record("e", "failed", 0)].concat(book.records);
            confirm.click();
            compare(book.cleared, ["a"]);
            report.click();
            compare(book.exported, ["e", "a"]);
        }
    }
}
