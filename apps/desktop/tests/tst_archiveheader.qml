import QtQuick
import QtTest
import "../ui" as Ui

Item {
    width: 1160
    height: 300
    Ui.ArchiveToolbar {
        id: toolbar
        width: parent.width
        canOpen: true
        canSearch: true
        canInspect: true
        hasSelection: true
    }
    SignalSpy {
        id: openSpy
        target: toolbar
        signalName: "openRequested"
    }
    SignalSpy {
        id: searchSpy
        target: toolbar
        signalName: "searchRequested"
    }
    TestCase {
        name: "ArchiveHeader"
        when: windowShown
        function cleanup() {
            Ui.Theme.fontScale = 1;
        }
        function test_controls_align_and_fit_data() {
            return [
                {
                    tag: "normal",
                    scale: 1,
                    width: 1024
                },
                {
                    tag: "medium",
                    scale: 1.25,
                    width: 832
                },
                {
                    tag: "larger",
                    scale: 1.5,
                    width: 832
                },
                {
                    tag: "large",
                    scale: 2,
                    width: 832
                }
            ];
        }
        function test_controls_align_and_fit(data) {
            Ui.Theme.fontScale = data.scale;
            toolbar.width = data.width;
            const open = findChild(toolbar, "archiveOpen");
            const search = findChild(toolbar, "archiveSearch");
            // Font changes and RowLayout polishing complete on different frames on Cocoa.
            // Wait for the observable layout state, not a platform-dependent fixed delay.
            tryCompare(open, "height", toolbar.controlHeight);
            tryCompare(search, "height", toolbar.controlHeight);
            tryVerify(() => search.mapToItem(toolbar, search.width, 0).x < toolbar.width);
            const op = open.mapToItem(toolbar, 0, 0);
            const sp = search.mapToItem(toolbar, 0, 0);
            verify(Math.abs(op.y + open.height / 2 - sp.y - search.height / 2) < 0.5, "Open y/height=" + op.y + "/" + open.height + "; search=" + sp.y + "/" + search.height);
            verify(op.x + open.width < sp.x);
            verify(open.contentItem.height >= open.contentItem.implicitHeight);
            const extract = findChild(toolbar, "archiveExtract");
            tryCompare(extract, "height", toolbar.controlHeight);
            tryVerify(() => extract.mapToItem(toolbar, extract.width, 0).x <= toolbar.width - 11, 5000, "Extract right=" + extract.mapToItem(toolbar, extract.width, 0).x + "; toolbar=" + toolbar.width);
            const icon = findChild(open, "actionIcon");
            const label = findChild(open, "actionLabel");
            const recent = findChild(toolbar, "toolbarRecentToggle");
            compare(recent.width, Math.round(22 * data.scale) * 0.8);
            tryVerify(() => Math.abs(recent.mapToItem(toolbar, 0, 0).x - label.mapToItem(toolbar, label.width, 0).x - Math.round(6 * data.scale) * 0.5) < 0.01);
            tryVerify(() => Math.abs(icon.mapToItem(open, 0, icon.height / 2).y - open.height / 2) < 0.5);
            tryVerify(() => Math.abs(label.mapToItem(open, 0, label.height / 2).y - open.height / 2) < 0.5);
            verify(Math.abs(icon.width - 32 * 1024 / 1548) < 0.01);
            compare(label.font.pixelSize, 12 * data.scale);
            verify(extract.enabled);
            verify(findChild(extract, "actionSplitIndicator").visible);
            compare(findChild(extract, "actionLabel").opacity, 1);
            compare(findChild(extract, "actionBackground").opacity, 1);
        }
        function test_open_disclosure_hover() {
            const open = findChild(toolbar, "archiveOpen");
            const recent = findChild(toolbar, "toolbarRecentToggle");
            const openBackground = findChild(open, "toolbarOpenBackground");
            const recentBackground = findChild(recent, "toolbarRecentBackground");
            mouseMove(toolbar, toolbar.width - 1, 0);
            tryCompare(recentBackground, "visible", false);
            mouseMove(open);
            tryCompare(open, "hovered", true);
            tryCompare(recentBackground, "visible", true);
            compare(openBackground.color, Ui.Theme.controlHover);
            compare(recentBackground.color, Ui.Theme.controlHover);
            mouseMove(recent);
            tryCompare(recent, "hovered", true);
            compare(openBackground.color, Qt.rgba(0, 0, 0, 0));
            compare(recentBackground.color, Ui.Theme.controlHover);
        }
        function test_more_button_and_menu_data() {
            return test_controls_align_and_fit_data();
        }

        function test_more_button_and_menu(data) {
            Ui.Theme.fontScale = data.scale;
            toolbar.width = data.width;
            const more = findChild(toolbar, "archiveMore");
            const menu = findChild(more, "archiveMoreMenu");
            const icon = findChild(more, "actionIcon");
            const background = more.background;
            tryCompare(more, "height", toolbar.controlHeight);
            compare(more.width, more.height);
            mouseMove(more);
            tryCompare(background, "color", Ui.Theme.controlHover);
            compare(background.width, background.height);
            const center = icon.mapToItem(background, icon.width / 2, icon.height / 2);
            verify(Math.abs(center.x - background.width / 2) <= 0.5);
            verify(Math.abs(center.y - background.height / 2) <= 0.5);

            mouseClick(more);
            tryCompare(menu, "opened", true);
            compare(menu.width, 240 * data.scale);
            compare(menu.font.pixelSize, Math.round(13 * data.scale));
            menu.close();
            tryCompare(menu, "visible", false);
        }

        function test_real_action_and_search() {
            const open = findChild(toolbar, "archiveOpen");
            const search = findChild(toolbar, "archiveSearch");
            openSpy.clear();
            mouseClick(open);
            compare(openSpy.count, 1);
            search.forceActiveFocus();
            search.text = "notes";
            searchSpy.clear();
            keyClick(Qt.Key_Return);
            compare(searchSpy.signalArguments[0][0], "notes");
            tryCompare(search, "activeFocus", false);
            search.forceActiveFocus();
            keyClick(Qt.Key_Escape);
            tryCompare(search, "activeFocus", false);
            compare(search.text, "notes");
            compare(searchSpy.count, 1);
        }
        function test_delayed_query_and_immediate_commit() {
            const search = findChild(toolbar, "archiveSearch");
            toolbar.queryParser = { searchConditions: text => text === "bad" ? {} : {ranges: []} };
            try {
                toolbar.clearSearch();
                search.forceActiveFocus();
                searchSpy.clear();
                keyClick(Qt.Key_B);
                keyClick(Qt.Key_A);
                keyClick(Qt.Key_D);
                wait(300);
                compare(searchSpy.count, 0);
                keyClick(Qt.Key_Backspace);
                compare(searchSpy.count, 0);
                tryCompare(searchSpy, "count", 1);
                compare(searchSpy.signalArguments[0][0], "ba");
                keyClick(Qt.Key_C);
                keyClick(Qt.Key_Return);
                compare(searchSpy.count, 2);
                compare(searchSpy.signalArguments[1][0], "bac");
                wait(300);
                compare(searchSpy.count, 2);
            } finally {
                toolbar.queryParser = null;
                toolbar.clearSearch();
            }
        }
        function test_search_font_follows_user_text() {
            const search = findChild(toolbar, "archiveSearch");
            search.clear();
            compare(search.font.family, Ui.Theme.userDataFontFamily);
            search.text = "稻草/日本語";
            compare(search.font.family, Ui.Theme.userDataFontFamily);
            search.clear();
            compare(search.font.family, Ui.Theme.userDataFontFamily);
        }
    }
}
