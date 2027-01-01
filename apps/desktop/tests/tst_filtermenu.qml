import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    Window {
        id: host
        width: 960
        height: 620
        color: Ui.Theme.surface
        visible: true
        Ui.ArchiveToolbar {
            id: toolbar
            width: parent.width
            canOpen: true
            canSearch: true
            canInspect: true
            hasSelection: false
            queryParser: QtObject {
                function searchConditions(text) {
                    if (!text.startsWith("ext:")) return {ranges: [[0, text.length]]};
                    return {ranges: [[0, 7], [8, text.length]]};
                }
            }
        }
    }

    TestCase {
        name: "FilterMenu"
        when: windowShown
        function test_conditions_data() {
            const cases = [];
            for (const locale of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const dark of [false, true])
                        cases.push({tag: locale + "-" + scale + "-" + dark, locale, scale, dark});
            return cases;
        }
        function test_conditions(data) {
            const previous = AppSettings.language;
            const originalScale = Ui.Theme.fontScale;
            const originalDark = Ui.Theme.dark;
            const language = locale => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, locale, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            const menu = findChild(toolbar, "archiveFilterMenu");
            const field = findChild(toolbar, "archiveSearch");
            const filter = findChild(toolbar, "archiveFilters");
            const exclusion = data.locale === "zh-CN" ? '-"旅行 计划"' : '-"travel plan"';
            try {
                verify(language(data.locale));
                Ui.Theme.fontScale = data.scale;
                Ui.Theme.dark = data.dark;
                host.requestActivate();
                tryVerify(() => host.active);
                toolbar.clearSearch();
                verify(TestFixture.screenshotReady(host.contentItem));
                const height = toolbar.height;
                const count = menu.count;
                toolbar.showSearch("ext:txt " + exclusion);
                compare(toolbar.height, height);
                mouseClick(filter);
                tryCompare(menu, "opened", true);
                compare(menu.width, 240 * data.scale);
                const top = menu.contentItem.mapToItem(host.contentItem, 0, 0).y - menu.topPadding;
                verify(top >= field.mapToItem(host.contentItem, 0, field.height).y);
                verify(top + menu.height <= host.height);
                if (data.scale === 1.5) verify(menu.contentItem.interactive);
                menu.contentItem.forceLayout();
                for (let i = 0; i < menu.count; ++i) {
                    const item = menu.itemAt(i);
                    const y = item.mapToItem(menu.contentItem, 0, 0).y;
                    if (y < menu.contentItem.height - 0.5)
                        verify(y + item.height <= menu.contentItem.height + 1,
                               i + " at " + y + " height " + item.height + " viewport " + menu.contentItem.height);
                }
                compare(menu.count, count + 2);
                const edit = menu.itemAt(0);
                compare(edit.text, "ext:txt");
                compare(menu.itemAt(1).text, exclusion);
                compare(edit.height, menu.itemAt(3).height);
                verify(Math.abs(edit.labelSize / Ui.Theme.mainTableSize - 1) <= 0.05);
                const remove = findChild(edit, "removeSearchCondition");
                verify(remove && remove.visible && remove.x + remove.width <= edit.width);
                verify(TestFixture.screenshotReady(host.contentItem));
                grabImage(host.contentItem).save("menu-" + data.tag + ".png");
                mouseClick(edit);
                tryCompare(menu, "visible", false);
                tryCompare(field, "selectedText", "ext:txt");
                verify(field.activeFocus);
                mouseClick(filter);
                tryCompare(menu, "opened", true);
                mouseClick(remove);
                tryCompare(field, "text", exclusion);
                tryCompare(menu, "visible", false);
                mouseClick(filter);
                tryCompare(menu, "opened", true);
                menu.itemAt(0).forceActiveFocus();
                keyClick(Qt.Key_Delete);
                tryCompare(field, "text", "");
                tryCompare(menu, "visible", false);
                compare(toolbar.height, height);
                compare(menu.count, count);
                mouseClick(filter);
                tryCompare(menu, "opened", true);
                menu.focusBoundary(false);
                compare(menu.itemAt(menu.currentIndex).subMenu.objectName, "searchConditions");
                keyClick(Qt.Key_Right);
                tryVerify(() => findChild(toolbar, "searchConditions").opened);
                keyClick(Qt.Key_Left);
                tryVerify(() => !findChild(toolbar, "searchConditions").visible);
            } finally {
                menu.close();
                toolbar.clearSearch();
                Ui.Theme.fontScale = originalScale;
                Ui.Theme.dark = originalDark;
                language(previous);
            }
        }
    }
}
