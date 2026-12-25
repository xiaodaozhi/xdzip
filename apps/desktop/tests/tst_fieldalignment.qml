import QtQuick
import QtQuick.Layouts
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    width: 760
    height: 250
    RowLayout {
        id: row
        width: parent.width
        Ui.OperationFieldLabel {
            id: caption
            text: qsTrId("update.archive")
            font.pixelSize: field.font.pixelSize
        }
        Ui.OperationField {
            id: field
            Layout.preferredWidth: 160
            text: "editable.zip"
        }
        Ui.OperationSelect {
            id: select
            Layout.preferredWidth: 165
            model: [qsTrId("update.archive"), "editable.zip"]
            optionFonts: ["", Ui.Theme.userDataFontFamily]
        }
        Ui.OperationSelect {
            id: custom
            Layout.preferredWidth: 150
            editable: true
            model: ["1024"]
        }
    }
    TestCase {
        name: "FieldAlignment"
        when: windowShown
        function setLanguage(language) {
            verify(AppSettings.applyDetails(AppSettings.savedTheme, AppSettings.savedTextScale,
                language, AppSettings.savedDensity, AppSettings.recentEnabled,
                AppSettings.trayEnabled, AppSettings.openMode));
        }
        function test_long_selection_keeps_full_value() {
            const original = select.model;
            const longValue = "Project ".repeat(40);
            try {
                select.model = [longValue];
                select.currentIndex = 0;
                tryCompare(select, "currentText", longValue);
                tryVerify(() => select.contentItem.text.startsWith("Project")
                    && select.contentItem.text.length < longValue.length);
                verify(select.contentItem.contentWidth <= select.contentItem.width + 1);
                compare(select.displayText, longValue);
            } finally {
                select.model = original;
            }
        }
        function test_editing_preserves_baseline() {
            field.forceActiveFocus();
            tryCompare(field, "activeFocus", true);
            waitForPolish(row);
            wait(0);
            const baseline = field.baselineOffset;
            const height = field.height;
            const original = field.text;
            try {
                for (const text of ["A", "gy", "1234", "文件"]) {
                    field.text = text;
                    wait(0);
                    compare(field.height, height);
                    compare(field.baselineOffset, baseline);
                }
            } finally {
                field.text = original;
                row.forceActiveFocus();
            }
        }
        function test_alignment_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const density of [1, Ui.Theme.operationCreateDensity])
                        cases.push({tag: language + "-" + scale + "-" + density, language, scale, density});
            return cases;
        }
        function test_alignment(data) {
            const original = AppSettings.language;
            try {
                setLanguage(data.language);
                Ui.Theme.fontScale = data.scale;
                field.density = select.density = custom.density = data.density;
                for (const choice of [0, 1]) {
                    select.currentIndex = choice;
                    waitForPolish(row);
                    compare(select.height, field.height);
                    compare(custom.height, field.height);
                    const center = field.y + field.height / 2;
                    for (const label of [caption, field, select.contentItem, custom.contentItem]) {
                        const bounds = UiFonts.visualTextBounds(label.text, label.font, label.width, false);
                        verify(bounds.height > 0);
                        tryVerify(() => {
                            const origin = label === caption ? 0 : label.cursorRectangle.y;
                            const y = label.mapToItem(row, 0, origin + bounds.y + bounds.height / 2).y;
                            return Math.abs(y - center) <= 1;
                        }, 1000, label.text);
                    }
                }
            } finally {
                Ui.Theme.fontScale = 1;
                setLanguage(original);
            }
        }
    }
}
