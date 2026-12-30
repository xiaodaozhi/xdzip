import QtQuick
import QtQuick.Controls
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    width: Ui.Theme.operationCreateWidth
    height: Ui.Theme.operationCreateClientHeight
    Ui.OperationSelect { id: format; visible: false; alignCapHeight: true }
    Ui.CreationReview {
        id: review
        width: parent.width - 2 * Ui.Theme.operationCreateContentInset
        fieldHeight: format.implicitHeight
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
        function test_preview_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    cases.push({tag: language + "-" + scale, language, scale});
            return cases;
        }
        function test_preview(data) {
            const previous = AppSettings.language;
            const originalScale = Ui.Theme.fontScale;
            const language = locale => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, locale, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(language(data.language));
                Ui.Theme.fontScale = data.scale;
                review.report = ({});
                const heading = findChild(review, "reviewHeading");
                const button = findChild(review, "reviewScan");
                verify(heading && button);
                const center = item => {
                    const sample = data.language === "en-US" ? "H" : item.text;
                    const ink = UiFonts.visualTextBounds(sample, item.font, item.width, false);
                    return item.mapToItem(review, 0, ink.y + ink.height / 2).y;
                };
                tryVerify(() => heading.lineCount === 1 &&
                    Math.abs(center(heading) - center(button.contentItem)) <= 0.5,
                    3000, "Creation preview title and button glyphs must align");
                review.report = {rows: [{path: "Packing list.txt", size: 54}, {path: "Route notes.txt", size: 272},
                                         {path: "notes.tmp", why: "*.tmp"}],
                                 outputs: [{count: 2}], count: 2, size: 326, skipped: 1, risks: 0};
                const list = findChild(review, "reviewFiles");
                tryCompare(list, "count", 2);
                tryVerify(() => !!list.itemAtIndex(1));
                verify(TestFixture.screenshotReady(review));
                let saved = false;
                verify(review.grabToImage(result => {
                    saved = result.saveToFile("creation-" + data.tag + ".png");
                }));
                tryVerify(() => saved, 5000, "Creation preview screenshot was not saved");
                const first = findChild(list.itemAtIndex(0), "reviewFileAction");
                const last = findChild(list.itemAtIndex(1), "reviewFileAction");
                const gap = last.mapToItem(review, 0, 0).y - first.mapToItem(review, 0, first.height).y;
                const bottom = review.height - last.mapToItem(review, 0, last.height).y;
                compare(gap, Ui.Theme.operationCreatePreviewRowGap);
                compare(bottom, Ui.Theme.operationCreateCardInset);
                for (let i = 0; i < list.count; ++i) {
                    const row = list.itemAtIndex(i);
                    const name = findChild(row, "reviewFileName");
                    const size = findChild(row, "reviewFileSize");
                    compare(name.font.weight, Font.Normal);
                    verify(size.visible && !size.truncated);
                    verify(Math.abs(name.mapToItem(row, 0, name.height / 2).y - row.height / 2) <= 1);
                    verify(Math.abs(size.mapToItem(row, 0, size.height / 2).y - row.height / 2) <= 1);
                }
            } finally {
                Ui.Theme.fontScale = originalScale;
                verify(language(previous));
            }
        }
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
                    const row = list.itemAtIndex(data.count - 1);
                    const item = findChild(row, field);
                    if (listName === "reviewFiles") {
                        const name = findChild(row, "reviewFileName");
                        const size = findChild(row, "reviewFileSize");
                        tryVerify(() => name.width > 0 && name.mapToItem(row, name.width, 0).x < item.x);
                        compare(size.visible, mode === 0);
                        if (size.visible) verify(!size.truncated && name.truncated);
                    }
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
