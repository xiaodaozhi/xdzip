import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    width: 856
    height: 360

    Ui.EntryEncodingBar {
        id: bar
        x: 12
        y: 24
        label: qsTrId("editor.write")
        options: ["UTF-8", "UTF-8 BOM", "UTF-16LE BOM", "UTF-16BE BOM", "UTF-16LE", "UTF-16BE",
            "GB18030", "Big5", "Shift_JIS", "Windows-1252"]
    }
    SignalSpy { id: applySpy; target: bar; signalName: "applyRequested" }
    SignalSpy { id: dismissSpy; target: bar; signalName: "dismiss" }

    TestCase {
        name: "EntryEncodingBar"
        when: windowShown

        function test_layout_and_actions_data() {
            return [
                {tag: "save-zh-CN-normal", language: "zh-CN", read: false, scale: 1, width: 804, dark: false},
                {tag: "read-zh-CN-large", language: "zh-CN", read: true, scale: 1.5, width: 392, dark: true},
                {tag: "read-zh-CN-medium", language: "zh-CN", read: true, scale: 1.25, width: 392, dark: false},
                {tag: "save-en-US-medium", language: "en-US", read: false, scale: 1.25, width: 392, dark: true},
                {tag: "save-en-US-large", language: "en-US", read: false, scale: 1.5, width: 392, dark: false},
                {tag: "read-en-US-normal", language: "en-US", read: true, scale: 1, width: 804, dark: true}
            ];
        }

        function test_layout_and_actions(data) {
            const originalLanguage = AppSettings.language;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            const codec = findChild(bar, "editorEncoding");
            const label = findChild(bar, "editorEncodingLabel");
            const apply = findChild(bar, "editorApply");
            const close = findChild(bar, "editorEncodingClose");
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                Ui.Theme.dark = data.dark;
                bar.width = data.width;
                bar.label = data.read ? qsTrId("editor.read") : qsTrId("editor.write");
                bar.currentIndex = 0;
                bar.canApply = !data.read;
                applySpy.clear();
                dismissSpy.clear();

                tryVerify(() => codec.height === apply.height && codec.height === bar.controlHeight &&
                    codec.x >= label.x + label.width && apply.mapToItem(bar, apply.width, 0).x <= bar.width &&
                    codec.width >= codec.widestOption + codec.leftPadding + codec.rightPadding);
                const bodySize = Ui.Theme.mainToolbarSize;
                compare(codec.font.pixelSize, bodySize);
                compare(codec.contentItem.font.pixelSize, bodySize);
                compare(label.font.pixelSize, bodySize);
                compare(codec.Accessible.name, bar.label);
                fuzzyCompare(codec.x - label.x - label.width, Ui.Theme.entryViewerFindGap, 1);
                compare(close.width, close.height);
                compare(close.background.radius, close.width / 2);
                verify(codec.width >= codec.widestOption + codec.leftPadding + codec.rightPadding,
                    "codec=" + codec.width + " required=" + (codec.widestOption + codec.leftPadding + codec.rightPadding) +
                    " bar=" + bar.width + " label=" + label.width + " apply=" + apply.width);
                verify(!label.truncated && label.width > 0);

                mouseClick(codec);
                tryVerify(() => codec.popup.opened);
                const menu = codec.popup.contentItem;
                tryVerify(() => menu.itemAtIndex(2));
                const longestLabel = findChild(menu.itemAtIndex(2), "editorEncodingOption-2Label");
                compare(longestLabel.font.pixelSize, bodySize);
                verify(!longestLabel.truncated, "Menu label width " + longestLabel.width +
                    ", natural width " + longestLabel.implicitWidth + ", measured widest " + codec.widestOption +
                    ", menu width " + menu.width);
                verify(menu.contentHeight > menu.height);
                keyClick(Qt.Key_End);
                keyClick(Qt.Key_Return);
                tryCompare(codec.popup, "opened", false);
                compare(bar.currentIndex, bar.options.length - 1);
                if (!bar.canApply) {
                    verify(!apply.enabled);
                    mouseClick(apply);
                    compare(applySpy.count, 0);
                    bar.canApply = true;
                }
                mouseClick(apply);
                compare(applySpy.count, 1);
                compare(applySpy.signalArguments[0][0], bar.currentIndex);
                mouseMove(label);
                tryCompare(close, "opacity", 1);
                mouseClick(close);
                compare(dismissSpy.count, 1);
            } finally {
                codec.popup.close();
                verify(setLanguage(originalLanguage));
                Ui.Theme.fontScale = 1;
                Ui.Theme.dark = false;
            }
        }
    }
}
