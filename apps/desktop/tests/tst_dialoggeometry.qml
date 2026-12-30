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
            property string copiedDigest: ""
            signal hashLoaded(var data)
            function copyDigest(value) { copiedDigest = value; }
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
                const digest = "b".repeat(64);
                checksum.report = {verified: true, failed: 1, entries: [
                    {path: "project/说明.txt", digest, status: "ok"},
                    {path: "docs/report.txt", expected: digest, status: "missing"}
                ]};
                const select = findChild(checksum, "hashAlgorithm");
                const choose = findChild(checksum, "hashChoose");
                const verifyManifest = findChild(checksum, "hashVerify");
                tryVerify(() => select.height >= Math.max(28, select.fieldLineHeight + 8)
                    && select.height === choose.height && select.height === verifyManifest.height);
                compare(select.font.pixelSize, Math.round(13 * data.scale));
                const list = findChild(checksum, "hashRows");
                tryVerify(() => list.count === 2 && list.itemAtIndex(0) && list.itemAtIndex(1));
                const screenHeight = checksum.Screen.desktopAvailableHeight;
                verify(screenHeight > 0, "Missing screen height: " + screenHeight);
                const heightLimit = Math.min(Ui.Theme.operationChecksumClientHeight,
                    screenHeight - Ui.Theme.confirmationScreenMargin);
                const dimensions = () => "list=" + list.height + " content=" + list.contentHeight +
                    " screen=" + screenHeight + " requested=" + checksum.requestedHeight +
                    " height=" + checksum.height + " surfaceHeight=" + checksum.surfaceHeight +
                    " limit=" + heightLimit + " fontScale=" + data.scale;
                const capped = () => checksum.requestedHeight >= heightLimit - 1 ||
                    (checksum.waylandFrame && checksum.surfaceHeight >= checksum.screenAvailableHeight - 1);
                tryVerify(() => checksum.height === checksum.surfaceHeight &&
                    (Math.abs(list.height - list.contentHeight) <= 1 ||
                     (list.contentHeight > list.height && capped())), 5000, dimensions());
                verify(checksum.requestedHeight <= heightLimit + 1, dimensions());
                if (list.contentHeight - list.height > 1) {
                    verify(capped() && list.height > 0, dimensions());
                    list.positionViewAtEnd();
                    tryVerify(() => list.atYEnd && list.itemAtIndex(1));
                    const lastCopy = findChild(list.itemAtIndex(1), "hashCopy1");
                    verify(lastCopy && !lastCopy.enabled, dimensions());
                    const lastPoint = lastCopy.mapToItem(list, 0, 0);
                    verify(lastPoint.y >= -1 && lastPoint.y + lastCopy.height <= list.height + 1, dimensions());
                    list.positionViewAtBeginning();
                    tryVerify(() => list.atYBeginning && list.itemAtIndex(0));
                }
                verify(checksum.requestedHeight <= Ui.Theme.operationChecksumClientHeight);
                verify(list.itemAtIndex(0).height < Math.ceil(Ui.Theme.operationResultBodySize * 3.3) + 20);
                const copy = findChild(list.itemAtIndex(0), "hashCopy0");
                compare(copy.text, "");
                compare(copy.Accessible.name, qsTrId("desktop.copy"));
                fuzzyCompare(copy.width, copy.height, 0.5);
                compare(copy.height, Ui.Theme.operationControlCompactIconButtonSize);
                const copyGlyph = findChild(copy, "hashCopyGlyph");
                verify(copyGlyph.visible);
                compare(copyGlyph.width, Ui.Theme.operationControlCompactIconGlyphSize);
                compare(copy.background.border.width, 0);
                verify(findChild(list.itemAtIndex(0), "hashRowDivider").visible);
                verify(!findChild(list.itemAtIndex(1), "hashRowDivider").visible);
                verify(!findChild(list.itemAtIndex(1), "hashCopy1").enabled);
                checksum.controller.copiedDigest = "";
                mouseClick(copy);
                compare(checksum.controller.copiedDigest, digest);
                mouseMove(copy, copy.width / 2, copy.height / 2);
                tryCompare(copy, "hovered", true);
                compare(copy.background.color, Ui.Theme.controlHover);
                mouseMove(list, 3, list.height - 3);
                tryCompare(copy, "hovered", false);
                compare(copy.background.color, Qt.rgba(0, 0, 0, 0));
                const checksumFooter = measureFooter(checksum, data.scale);
                checksum.candidates = [
                    {name: "folder/".repeat(50) + "SHA256SUMS", algorithm: "sha256", internal: true},
                    {name: "sample.zip.sfv", algorithm: "crc32", internal: false}
                ];
                const choices = findChild(checksum, "hashCandidates");
                const start = findChild(checksum, "hashVerifyCandidate");
                tryVerify(() => choices.visible && choices.width > 0
                    && choices.height === start.height && start.height === select.height
                    && start.mapToItem(verifyManifest, start.width, 0).x === verifyManifest.width);
                choices.activateOption(1);
                compare(checksum.algorithm, "crc32");
                compare(checksum.rows.length, 0);
                verify(start.enabled);
                verify(!findChild(checksum, "hashSave").visible);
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

        function test_checksum_scrolls_many_results() {
            try {
                checksum.present();
                checksum.report = {entries: Array.from({length: 40}, (_, i) => ({path: "file-" + i + ".txt", digest: "8".repeat(128)}))};
                const list = findChild(checksum, "hashRows");
                tryVerify(() => list.height > 0 && list.contentHeight > list.height);
                verify(checksum.requestedHeight <= Ui.Theme.operationChecksumClientHeight);
                list.positionViewAtEnd();
                tryVerify(() => list.atYEnd && list.itemAtIndex(39));
                const lastCopy = findChild(list.itemAtIndex(39), "hashCopy39");
                checksum.controller.copiedDigest = "";
                lastCopy.forceActiveFocus();
                tryCompare(lastCopy, "activeFocus", true);
                keyClick(Qt.Key_Space);
                compare(checksum.controller.copiedDigest, "8".repeat(128));
                measureFooter(checksum, Ui.Theme.fontScale);
            } finally {
                checksum.close();
            }
        }
    }
}
