import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    width: 200
    height: 100

    Window { id: ownerWindow; visible: true; width: 760; height: 600 }
    Ui.ExtractWindow {
        id: extract
        owner: ownerWindow
        controller: QtObject {
            property var extractionIntent: ({session: "dialog-test", archive: "sample.zip", all: true, archiveCount: 1, samples: []})
            property var targetCheck: ({valid: true})
            property bool busy: false
            property bool inputActionsEnabled: true
            property string sessionId: "dialog-test"
            function validOutputTypes(text, includeOnly) { return !includeOnly || text.length > 0; }
            function targetMatches(path) { return true; }
            function invalidateTarget() {}
        }
    }
    Ui.ArchiveAnalysisWindow {
        id: analysis
        owner: ownerWindow
        controller: QtObject {
            property string title: "sample.zip"
            property string sourcePath: ""
            property string sessionId: "dialog-test"
            signal analysisLoaded(var data)
            function dismissAnalysis(session) {}
        }
    }
    Ui.ChecksumWindow {
        id: checksum
        owner: ownerWindow
        controller: QtObject {
            property string title: "sample.zip"
            signal hashLoaded(var data)
        }
    }

    TestCase {
        name: "DialogGeometry"
        when: windowShown

        function test_roles_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const dark of [false, true])
                        cases.push({tag: [language, scale, dark ? "dark" : "light"].join("-"), language, scale, dark});
            return cases;
        }

        function measureFooter(dialog, scale) {
            const actions = findChild(dialog, "operationFooterActions");
            const footer = actions.parent;
            const client = findChild(dialog, "operationClientArea");
            const buttons = actions.children.filter(button => button.visible && button.minimumWidth > 0);
            verify(buttons.length >= 2);
            // The first visible frame can precede the layout pass for a newly shown action.
            tryVerify(() => footer.height >= 52
                && Math.abs(footer.mapToItem(client, 0, footer.height).y - client.height) <= 1
                && buttons.every((button, index) => button.height === actions.height
                    && (index === 0 || button.x >= buttons[index - 1].x + buttons[index - 1].width)));
            for (let index = 0; index < buttons.length; ++index) {
                const button = buttons[index];
                compare(button.height, actions.height);
                verify(button.height >= 32);
                verify(button.width >= (button.primary ? 94 : 77));
                compare(button.contentItem.font.pixelSize, Math.round(13 * scale));
                compare(button.background.radius, 5);
                if (index > 0)
                    fuzzyCompare(button.x - buttons[index - 1].x - buttons[index - 1].width, 10, 0.5);
            }
            fuzzyCompare(footer.width - actions.x - actions.width, 18, 0.5);
            fuzzyCompare(actions.y, 10, 0.5);
            fuzzyCompare(footer.height, Math.max(52, actions.height + 20), 0.5);
            if (scale === 1) {
                const metrics = () => buttons.map(button =>
                    [button.text, button.width, button.implicitWidth, button.contentItem.lineCount]);
                tryVerify(() => footer.height === 52, 2000,
                          dialog.objectName + " footer " + footer.height + ": " + JSON.stringify(metrics()));
            }
            return footer.height;
        }

        function test_roles(data) {
            const previousLanguage = AppSettings.language;
            const previousScale = Ui.Theme.fontScale;
            const previousDark = Ui.Theme.dark;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                Ui.Theme.dark = data.dark;
                extract.present();
                const extractFooter = measureFooter(extract, data.scale);
                extract.close();

                analysis.session = analysis.controller.sessionId;
                const summary = {name: "", size: 1024, known_size: 1024, packed_size: 512, files: 1, ratio_percent: 50};
                analysis.report = {total: summary, directories: [summary]};
                analysis.present();
                const analysisFooter = measureFooter(analysis, data.scale);
                analysis.close();

                checksum.present();
                checksum.report = {entries: [{path: "project/说明.txt", digest: "b".repeat(64)}]};
                const select = findChild(checksum, "hashAlgorithm");
                const choose = findChild(checksum, "hashChoose");
                const verifyManifest = findChild(checksum, "hashVerify");
                tryVerify(() => select.height >= Math.max(28, select.fieldLineHeight + 8)
                    && select.height === choose.height && select.height === verifyManifest.height);
                compare(select.font.pixelSize, Math.round(13 * data.scale));
                const checksumFooter = measureFooter(checksum, data.scale);
                // At standard text size, all three windows use the same footer geometry.
                if (data.scale === 1) {
                    compare(analysisFooter, extractFooter);
                    compare(checksumFooter, extractFooter);
                }
            } finally {
                extract.close();
                analysis.close();
                checksum.close();
                verify(setLanguage(previousLanguage));
                Ui.Theme.fontScale = previousScale;
                Ui.Theme.dark = previousDark;
            }
        }
    }
}
