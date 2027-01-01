import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    Window {
        id: host
        property string archive
        width: 900
        height: 592
        visible: true
        color: Ui.Theme.surface

        Ui.DiscoveryPanel {
            id: panel
            anchors.fill: parent
            anchors.margins: Ui.Theme.mainPaneInset
            owner: host
            sessions: null
            controller: QtObject {
                id: reader
                property bool busy: false
                property bool ready: true
                property int selectedCount: 0
                property var query
                property var target
                property bool cancelled: false
                function cancelDiscovery() { cancelled = true; }
                function discoverySourceValid(place) { return place.stamp === "fresh"; }
                signal discoveryProgress(var report)
                signal discoveryLoaded(var report)
                function discover(options, path) { query = options; return true; }
                function place(selection) { return {source: "C:/Archives/" + host.archive}; }
                function visit(place) { target = place; return true; }
            }
        }
    }
    TestCase {
        name: "DiscoveryLayout"
        when: windowShown

        function test_cancel_and_source_change() {
            panel.present("", false);
            panel.run("");
            const item = {path: "doc.txt", id: "1", place: {source: reader.place(false).source, layers: [], stamp: "old"}};
            const batch = {partial: true, offset: 0, rows: [item], scanned: 1, sources: 1, count: 1};
            reader.discoveryProgress(batch);
            compare(panel.results.length, 1);
            panel.cancelScan();
            verify(reader.cancelled);
            reader.discoveryProgress(batch);
            reader.discoveryLoaded({rows: [item], count: 1});
            compare(panel.results.length, 0);
            panel.run("");
            reader.discoveryLoaded({rows: [item], count: 1});
            reader.target = null;
            panel.visit(item, false);
            compare(reader.target, null);
            verify(panel.opened && !!panel.problem);
            panel.dismiss();
            compare(panel.results.length, 0);
            compare(Object.keys(panel.chosen).length, 0);
        }
        function test_search_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const dark of [false, true])
                        cases.push({tag: language + "-" + scale + "-" + dark, language, scale, dark});
            return cases;
        }

        function test_search(data) {
            const previous = AppSettings.language;
            const originalScale = Ui.Theme.fontScale;
            const originalDark = Ui.Theme.dark;
            const language = locale => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, locale, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(language(data.language));
                Ui.Theme.fontScale = data.scale;
                Ui.Theme.dark = data.dark;
                host.width = data.scale === 1 ? 900 : 832;
                host.height = data.scale === 1 ? 592 : 496;
                const zh = data.language === "zh-CN";
                host.archive = zh ? "旅行计划.zip" : "notes.zip";
                const query = zh ? "日出" : "second";
                panel.present("ext:txt", false);
                const needle = findChild(panel, "discoveryNeedle");
                const run = findChild(panel, "runDiscovery");
                const results = findChild(panel, "discoveryResults");
                const order = findChild(panel, "discoveryOrder");
                verify(waitForRendering(host.contentItem));
                compare(needle.height, run.height);
                compare(needle.height, findChild(panel, "discoveryFilter").height);
                verify(needle.width > panel.width / 2);
                verify(order.width >= Ui.Theme.mainDiscoveryOrderMinimumWidth);
                tryCompare(order.contentItem, "text", order.currentText, 400);
                verify(order.mapToItem(panel, order.width, 0).x <= panel.width);
                if (data.scale === 1) {
                    verify(TestFixture.screenshotReady(host.contentItem));
                    grabImage(host.contentItem).save("empty-" + data.tag + ".png");
                }
                host.requestActivate();
                tryVerify(() => host.active);
                findChild(panel, "discoveryDepth").currentIndex = 1;
                needle.text = query;
                mouseClick(run);
                compare(reader.query.needle, query);
                compare(reader.query.depth, 1);
                compare(reader.query.filter, "ext:txt");
                const place = {source: reader.place(false).source, layers: []};
                const rows = zh ? [
                    {path: "行程安排.txt", id: "4", place, hit: {line: 12, column: 9, excerpt: "清晨抵达湖边，等待日出。"}},
                    {path: "攻略/拍摄地点.txt", id: "5", place,
                     hit: {line: 34, column: 0, excerpt: "日出前半小时，沿步道前往东侧观景台。"}},
                    {path: "备忘录/装备清单.txt", id: "6", place: {source: place.source, layers: [{name: "摄影资料.zip"}]},
                     hit: {line: 8, column: 2, excerpt: "拍摄日出时，记得带上三脚架和备用电池。"}}
                ] : [
                    {path: "notes.txt", id: "4", place, hit: {line: 1, column: 0, excerpt: "second"}},
                    {path: "docs/meeting.txt", id: "5", place,
                     hit: {line: 34, column: 13, excerpt: "Schedule the second review for Friday."}},
                    {path: "releases/log.txt", id: "6", place: {source: place.source, layers: [{name: "project.zip"}]},
                     hit: {line: 8, column: 9, excerpt: "<script> second & final"}}
                ];
                rows[0].hits = [rows[0].hit, {line: 27, column: 2, highlight: 2, shown: query.length,
                    excerpt: zh ? "记录日出时间和天气。" : "A second stop at the lake."}];
                reader.target = null;
                reader.discoveryProgress({partial: true, rows: rows.slice(0, 1), offset: 0, count: 1, sources: 1, scanned: 4});
                tryCompare(results, "count", 1);
                verify(panel.pending);
                reader.discoveryProgress({partial: true, rows: rows.slice(1), offset: 1, count: 3, sources: 2, scanned: 20});
                tryCompare(results, "count", 3);
                compare(results.currentIndex, 0);
                reader.discoveryLoaded({rows, count: 3, scanned: 24, omitted: 1,
                    issues: [{kind: "password", name: "private.txt"}]});
                tryCompare(results, "count", 3);
                verify(waitForRendering(host.contentItem));
                const row = results.currentItem;
                verify(row && row.width <= results.width);
                compare(findChild(row, "discoveryMatch").text, query);
                compare(findChild(row, "discoverySource").text, host.archive);
                const next = results.itemAtIndex(1);
                verify(!!next);
                compare(next.height, row.height);
                for (const item of [row, next]) {
                    const name = findChild(item, "discoveryFileName");
                    const source = findChild(item, "discoverySource");
                    const snippet = findChild(item, "discoverySnippet");
                    compare(name.font.weight, Font.Normal);
                    verify(name.width > 0 && source.width > 0);
                    verify(name.mapToItem(item, name.width, 0).x < source.mapToItem(item, 0, 0).x);
                    verify(Math.abs(name.mapToItem(item, 0, name.height / 2).y
                                    - source.mapToItem(item, 0, source.height / 2).y) <= 1);
                    const excerpt = findChild(item, "discoveryExcerpt");
                    const coordinate = findChild(item, "discoveryCoordinate");
                    verify(Math.abs(excerpt.mapToItem(item, 0, 0).x - name.mapToItem(item, 0, 0).x) <= 1);
                    verify(excerpt.width > 0 && excerpt.x + excerpt.width < coordinate.x);
                    verify(Math.abs(coordinate.mapToItem(item, coordinate.width, 0).x
                                    - (item.width - item.rightPadding)) <= 1);
                    compare(item.height - snippet.mapToItem(item, 0, snippet.height).y,
                            2 * Ui.Theme.mainDiscoveryRowInset);
                }
                compare(next.y - row.y, row.height);
                const locate = findChild(row, "discoveryLocate");
                verify(locate.visible && locate.mapToItem(row, locate.width, 0).x <= row.width);
                verify(TestFixture.screenshotReady(host.contentItem));
                grabImage(host.contentItem).save("results-" + data.tag + ".png");
                const expand = findChild(row, "discoveryExpand");
                verify(expand.visible);
                mouseClick(expand);
                tryVerify(() => row.expanded && row.height > next.height);
                results.forceActiveFocus();
                keyClick(Qt.Key_Down);
                tryCompare(row, "selectedHit", 1);
                if (data.scale === 1) {
                    verify(TestFixture.screenshotReady(host.contentItem));
                    grabImage(host.contentItem).save("expanded-" + data.tag + ".png");
                }
                keyClick(Qt.Key_Return);
                compare(panel.pending, false);
                compare(results.currentIndex, 0);
                verify(reader.target !== null);
                compare(panel.suspended, true);
                compare(reader.target.focusHit.line, 27);
                panel.resume();
                tryVerify(() => results.activeFocus);
                compare(row.selectedHit, 1);
                verify(row.expanded);
                compare(needle.text, query);
                keyClick(Qt.Key_Up);
                tryCompare(row, "selectedHit", 0);
                mouseClick(expand);
                tryVerify(() => !row.expanded);
                reader.target = null;
                if (data.scale === 1.5) {
                    mouseClick(order);
                    tryVerify(() => order.popup.opened);
                    verify(order.popup.width >= order.width);
                    keyClick(Qt.Key_Escape);
                    tryVerify(() => !order.popup.visible);
                }
                const skipped = findChild(panel, "discoveryIssues");
                mouseClick(skipped);
                tryCompare(results, "count", 1);
                mouseClick(skipped);
                tryCompare(results, "count", 3);
                const toggle = findChild(panel, "toggleInventory");
                mouseClick(toggle);
                const save = findChild(panel, "saveInventory");
                tryVerify(() => save.visible && save.width > 0);
                verify(waitForRendering(host.contentItem));
                verify(save.mapToItem(panel, save.width, 0).x <= panel.width);
                compare(save.height, findChild(panel, "inventoryFormat").height);
                if (data.scale === 1.5) {
                    verify(TestFixture.screenshotReady(host.contentItem));
                    grabImage(host.contentItem).save("inventory-" + data.tag + ".png");
                }
                mouseClick(toggle);
                verify(waitForRendering(host.contentItem));
                if (data.scale === 1.5) {
                    mouseClick(findChild(results.currentItem, "discoveryLocate"));
                    compare(reader.target.focusId, "4");
                    compare(reader.target.focusHit, null);
                } else if (data.scale === 1.25) {
                    results.forceActiveFocus();
                    tryVerify(() => results.activeFocus);
                    keyClick(Qt.Key_Down);
                    tryCompare(results, "currentIndex", 1);
                    keyClick(Qt.Key_Return);
                    tryVerify(() => reader.target !== null, 500);
                    compare(reader.target.focusId, "5");
                    compare(reader.target.focusHit.line, 34);
                } else {
                    if (data.dark)
                        mouseDoubleClickSequence(results.currentItem, results.currentItem.width / 3, results.currentItem.height / 3);
                    else mouseClick(findChild(results.currentItem, "discoveryOpen"));
                    compare(reader.target.focusId, "4");
                    compare(reader.target.focusHit.line, rows[0].hit.line);
                }
            } finally {
                panel.dismiss();
                Ui.Theme.fontScale = originalScale;
                Ui.Theme.dark = originalDark;
                language(previous);
            }
        }
    }
}
