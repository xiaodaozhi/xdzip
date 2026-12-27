import QtQuick
import QtQuick.Controls
import QtTest
import "../ui" as Ui

Item {
    width: Ui.Theme.operationCreateWidth
    height: Ui.Theme.operationCreateClientHeight
    Ui.CreationReview {
        id: review
        width: parent.width - 2 * Ui.Theme.operationCreateContentInset
        fieldHeight: Ui.Theme.operationFormHeight(Ui.Theme.operationCreateBodySize)
        allowBatch: true
        showNames: true
        canScan: true
        options: ({paths: [], names: []})
        controller: QtObject {
            signal creationReviewed(var data)
            signal creationStarted(string id)
            signal taskQueued(string id)
            signal tasksChanged()
            signal changed()
            signal extractionChanged()
        }
    }
    TestCase {
        name: "CreationReview"
        when: windowShown
        function test_rowEdges_data() {
            return [{tag: "single", count: 1}, {tag: "scrollable", count: 8}];
        }
        function rightEdge(item) {
            return item.mapToItem(review, item.width, 0).x;
        }
        function test_rowEdges(data) {
            const names = [];
            const rows = [];
            const outputs = [];
            for (let i = 0; i < data.count; ++i) {
                names.push("project-" + i + ".zip");
                outputs.push({count: 1, size: 10});
                rows.push({index: i, path: "source/" + "long".repeat(40) + i, size: 10});
                rows.push({index: i, path: "excluded/" + i, why: "manual:"});
            }
            review.options = {paths: [], names};
            review.report = {rows, outputs, count: data.count, size: 10, skipped: data.count, risks: 0};
            const filter = findChild(review, "reviewFilter");
            tryVerify(() => filter.visible && filter.width === review.width - 2 * Ui.Theme.operationCreateCardInset);
            const edge = rightEdge(filter);
            for (const mode of [0, 1]) {
                filter.currentIndex = mode;
                for (const [listName, field] of [["reviewFiles", "reviewFileAction"],
                                                 ["reviewOutputs", "reviewOutputStatus"]]) {
                    const list = findChild(review, listName);
                    tryCompare(list, "count", data.count);
                    list.positionViewAtEnd();
                    tryVerify(() => !!list.itemAtIndex(data.count - 1));
                    const item = findChild(list.itemAtIndex(data.count - 1), field);
                    verify(item && item.visible);
                    tryVerify(() => Math.abs(rightEdge(item) - edge) < 1, 2000, field);
                    const bar = list.ScrollBar.vertical;
                    tryCompare(bar, "visible", data.count > 1);
                    if (bar.visible) {
                        verify(bar.width > 0 && bar.mapToItem(review, 0, 0).x >= edge);
                        verify(rightEdge(bar) <= review.width);
                        compare(bar.mapToItem(review, 0, 0).y, list.mapToItem(review, 0, 0).y);
                        compare(bar.height, list.height);
                    }
                }
            }
        }
    }
}
