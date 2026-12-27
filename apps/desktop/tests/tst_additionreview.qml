import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    id: fixture
    width: 800
    height: 760

    QtObject {
        id: browser
        property string sessionId: "1"
        property string directoryId: ""
        property string title: "editable.zip"
        property string location: ""
        property bool busy: false
        property bool canUpdateArchive: true
        property bool inputActionsEnabled: true
        property string creationError: ""
        property var creationInputs: []
        property var additionReview: ({ready: true})
        function inspectAddition(paths, session, directory) {}
        function discardAddition() {}
        function clearCreationError() {}
    }

    Ui.UpdateWindow {
        id: dialog
        owner: fixture.Window.window
        controller: browser
    }
    TestCase {
        name: "AdditionReview"
        when: windowShown
        function setLanguage(language) {
            verify(AppSettings.applyDetails(AppSettings.savedTheme, AppSettings.savedTextScale,
                language, AppSettings.savedDensity, AppSettings.recentEnabled,
                AppSettings.trayEnabled, AppSettings.openMode));
        }
        function test_destination_alignment_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const nested of [false, true])
                        rows.push({tag: language + "-" + scale + "-" + nested, language, scale, nested});
            return rows;
        }
        function test_destination_alignment(data) {
            const savedLanguage = AppSettings.language;
            try {
                setLanguage(data.language);
                Ui.Theme.fontScale = data.scale;
                browser.directoryId = data.nested ? "d1" : "";
                browser.location = data.nested ? "照片/旅行/".repeat(30) + "summer" : "";
                dialog.configure(["//server/share/report.txt"]);
                verify(waitForRendering(dialog.contentItem));
                const list = findChild(dialog, "updateInputList");
                tryVerify(() => list.itemAtIndex(0) !== null);
                const input = findChild(list.itemAtIndex(0), "updateInputName-0");
                verify(input);
                compare(input.text, "report.txt");
                compare(input.fullPath, Qt.platform.os === "windows" ? "\\\\server\\share\\report.txt" : "//server/share/report.txt");
                compare(input.Accessible.description, input.fullPath);
                const field = name => findChild(dialog, "update" + name);
                compare(field("ArchiveFrame").height, field("DirectoryFrame").height);
                for (const row of ["Archive", "Directory"]) {
                    const frame = field(row + "Frame");
                    const icon = field(row + "Icon");
                    const center = frame.height / 2;
                    verify(Math.abs(icon.mapToItem(frame, 0, icon.height / 2).y - center) <= 0.5);
                    for (const role of ["Caption", "Name"]) {
                        const label = field(row + role);
                        const longPath = data.nested && row === "Directory" && role === "Name";
                        compare(label.lineCount, 1);
                        compare(label.truncated, longPath);
                        if (longPath) continue;
                        const bounds = UiFonts.visualTextBounds(label.text, label.font, label.width, false);
                        verify(bounds.height > 0);
                        const inkCenter = label.mapToItem(frame, 0, bounds.y + bounds.height / 2).y;
                        verify(Math.abs(inkCenter - center) <= 0.5, row + role + " offset " + (inkCenter - center));
                    }
                }
            } finally {
                dialog.close();
                setLanguage(savedLanguage);
                Ui.Theme.fontScale = 1;
            }
        }
    }
}
