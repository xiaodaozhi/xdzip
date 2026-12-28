import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    width: 200
    height: 100

    Ui.ArchiveAnalysisWindow {
        id: analysis
        controller: QtObject {
            property string sessionId: "analysis-fixture"
            property string sourcePath: ""
            property string title: "sample.zip"
            signal analysisLoaded(var data)
            function dismissAnalysis(session) {}
        }
    }

    TestCase {
        name: "AnalysisRows"
        when: windowShown

        function test_alignment_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    cases.push({tag: language + "-" + scale, language, scale});
            return cases;
        }

        function test_alignment(data) {
            const previousLanguage = AppSettings.language;
            const previousScale = Ui.Theme.fontScale;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                const file = {name: "agents", id: "1", parent: "", size: 301, known_size: 301,
                              packed_size: 256, ratio_percent: 85, files: 1};
                analysis.session = analysis.controller.sessionId;
                analysis.report = {total: file, directories: [file], types: [file], largest: [file],
                                   low_savings: [file],
                                   duplicate_candidates: [{crc32: "af45", files: 2, examples: [file]}]};
                analysis.present();

                const mode = findChild(analysis, "analysisMode");
                const header = findChild(analysis, "analysisListHeader");
                const inset = Ui.Theme.operationControlHorizontalInset;
                verify(mode && header && analysis.ready);
                compare(mode.font.pixelSize, Math.round(13 * data.scale));
                tryVerify(() => Math.abs(mode.height - Math.max(28, mode.fieldLineHeight + 8)) <= 1);
                compare(findChild(analysis, "analysisArchiveName").font.pixelSize, 20 * data.scale);
                for (const view of [0, 1, 2, 3, 4]) {
                    mode.currentIndex = view;
                    let row;
                    tryVerify(() => (row = header.parent.children.find(
                        child => child.objectName === "analysisEntry0")) && row.width > 0, 5000,
                              "Missing analysis row for mode " + view);
                    const [marker, name, size, ratio, arrow] = row.contentItem.children;
                    const [heading, sizeHeading, ratioHeading] = header.children;
                    const start = item => item.mapToItem(row, 0, 0).x;
                    const end = item => item.mapToItem(row, item.width, 0).x;

                    tryVerify(() => Math.abs(start(marker.visible ? marker : name) - inset) <= 0.5
                        && Math.abs(row.width - end(arrow) - inset) <= 0.5
                        && Math.abs(start(heading) + heading.leftPadding - start(name)) <= 0.5
                        && Math.abs(end(sizeHeading) - end(size)) <= 0.5
                        && Math.abs(end(ratioHeading) - end(ratio)) <= 0.5);
                    compare(row.background.width, row.width);
                    fuzzyCompare(start(marker.visible ? marker : name), inset, 0.5);
                    fuzzyCompare(row.width - end(arrow), inset, 0.5);
                    fuzzyCompare(start(heading) + heading.leftPadding, start(name), 0.5);
                    fuzzyCompare(end(sizeHeading), end(size), 0.5);
                    fuzzyCompare(end(ratioHeading), end(ratio), 0.5);
                }
            } finally {
                analysis.close();
                verify(setLanguage(previousLanguage));
                Ui.Theme.fontScale = previousScale;
            }
        }
    }
}
