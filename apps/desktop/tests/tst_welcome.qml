import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui
import "../ui/ArchiveFormats.js" as Formats

Item {
    id: surface
    width: 1024; height: 542
    WallpaperView {
        id: backdrop
        visible: false
        anchors.fill: parent
        blurSigma: Ui.Theme.wallpaperBlurSigma
        baseColor: Ui.Theme.surface
    }
    Ui.WelcomePage { id: page; anchors.fill: parent }
    SignalSpy { id: openSpy; target: page; signalName: "openRequested" }
    SignalSpy { id: createSpy; target: page; signalName: "createRequested" }
    SignalSpy { id: recoverySpy; target: page; signalName: "recoveryRequested" }
    SignalSpy { id: hashSpy; target: page; signalName: "hashRequested" }
    SignalSpy { id: formatsSpy; target: page; signalName: "formatsRequested" }
    SignalSpy { id: cancelSpy; target: page; signalName: "cancelRequested" }
    Component {
        id: narrowAction
        Ui.WelcomeAction {
            width: 185
            height: implicitHeight
            title: "Create archive"
            description: "Add files or folders"
            asset: "new"
        }
    }
    Component {
        id: singleLine
        Text { visible: false; textFormat: Text.PlainText }
    }
    TestCase {
        name: "WelcomePage"; when: windowShown
        function init() { Ui.Theme.dark = false; Ui.Theme.fontScale = 1; page.message=""; page.canOpen = true; page.busy = false; page.externalOpening = false; openSpy.clear(); createSpy.clear(); }
        function cleanup() { Ui.Theme.fontScale = 1; surface.width = 1024; }
        function test_brand_wordmark_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale}));
        }
        function test_brand_wordmark(data) {
            surface.width = 832;
            Ui.Theme.fontScale = data.scale;
            const brand = findChild(page, "welcomeBrandWordmark");
            const headline = findChild(page, "welcomeHeadline");
            tryCompare(brand, "status", Image.Ready);
            verify(brand.source.toString().endsWith("brand-wordmark-light.svg"));
            // ColumnLayout rounds preferred heights to logical-pixel boundaries.
            tryVerify(() => Math.abs(brand.height - 26 * data.scale) <= 0.5);
            verify(waitForPolish(brand.parent));
            const center = brand.mapToItem(page, brand.width / 2, 0);
            fuzzyCompare(center.x, page.width / 2, 0.5);
            compare(center.y, Ui.Theme.welcomeContentTopInset);
            verify(brand.mapToItem(page, 0, brand.height).y < headline.mapToItem(page, 0, 0).y);
            Ui.Theme.dark = true;
            tryCompare(brand, "status", Image.Ready);
            verify(brand.source.toString().endsWith("brand-wordmark-dark.svg"));
        }
        function test_action_title_alignment_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale}));
        }
        function test_action_title_alignment(data) {
            surface.width = 832;
            Ui.Theme.fontScale = data.scale;
            const open = findChild(page, "welcomeOpen");
            const create = findChild(page, "welcomeCreate");
            const openTitle = findChild(open, "welcomeActionTitle");
            const createTitle = findChild(create, "welcomeActionTitle");
            verify(waitForPolish(open.contentItem));
            verify(waitForPolish(create.contentItem));
            verify(openTitle.width > 0 && createTitle.width > 0);
            fuzzyCompare(openTitle.mapToItem(open, 0, 0).y, open.topPadding, 0.5);
            fuzzyCompare(createTitle.mapToItem(create, 0, 0).y, create.topPadding, 0.5);
            fuzzyCompare(openTitle.mapToItem(page, 0, openTitle.baselineOffset).y,
                         createTitle.mapToItem(page, 0, createTitle.baselineOffset).y, 0.5);
            compareIconWithTitleLine(open, openTitle, openTitle.text);
            compareIconWithTitleLine(create, createTitle, createTitle.text);
        }
        function compareIconWithTitleLine(action, title, firstLine) {
            const icon = findChild(action, "welcomeActionIcon");
            const reference = createTemporaryObject(singleLine, surface, {font: title.font, text: firstLine});
            verify(icon && reference && reference.contentHeight > 0);
            const iconCenter = icon.mapToItem(action, 0, icon.height / 2).y;
            const titleCenter = title.mapToItem(action, 0, reference.contentHeight / 2).y;
            fuzzyCompare(iconCenter, titleCenter, 0.5);
        }
        function test_wrapped_title_icon_alignment() {
            Ui.Theme.fontScale = 1.5;
            const action = createTemporaryObject(narrowAction, surface);
            verify(action);
            const title = findChild(action, "welcomeActionTitle");
            tryCompare(title, "lineCount", 2);
            compareIconWithTitleLine(action, title, "Create");
        }
        function test_actions_and_states_data() { return [{tag:"light", dark:false}, {tag:"dark", dark:true}]; }
        function test_actions_and_states(data) {
            Ui.Theme.dark = data.dark;
            const open = findChild(page, "welcomeOpen");
            const create = findChild(page, "welcomeCreate");
            mouseMove(page, 0, 0);
            const recent = findChild(page, "welcomeRecentToggle");
            const recentBackground = findChild(page, "welcomeRecentBackground");
            compare(open.background.color, Ui.Theme.accent);
            verify(!recentBackground.visible);
            mouseMove(open, open.width / 2, open.height / 2);
            compare(open.background.color, Ui.Theme.accentHover);
            compare(recentBackground.color, Ui.Theme.accent);
            mouseMove(recent, recent.width / 2, recent.height / 2);
            compare(open.background.color, Ui.Theme.accent);
            compare(recentBackground.color, Ui.Theme.accentHover);
            mouseMove(open, open.width / 2, open.height / 2);
            mousePress(open, open.width / 2, open.height / 2);
            compare(open.background.color, Ui.Theme.accentPressed);
            mouseRelease(open, open.width / 2, open.height / 2);
            compare(openSpy.count, 1);
            page.focusOpen();
            keyClick(Qt.Key_Space);
            compare(openSpy.count, 2);
            create.forceActiveFocus(Qt.TabFocusReason);
            keyClick(Qt.Key_Space);
            compare(createSpy.count, 1);
            page.canOpen = false;
            page.busy = true;
            verify(findChild(open, "welcomeBusyIndicator").running);
            compare(open.background.color, Ui.Theme.accentDisabled);
            mouseClick(open);
            compare(openSpy.count, 2);
        }
        function test_opening_overlay_data() {
            return [{tag: "light", dark: false, scale: 1, height:542}, {tag: "dark", dark: true, scale: 1, height:542},
                    {tag: "large", dark: true, scale: 1.5, height:542}, {tag:"short",dark:false,scale:1.5,height:160}];
        }
        function test_external_open_hides_welcome_until_cancel_or_failure() {
            page.externalOpening = true;
            page.busy = true;
            const content = findChild(page, "welcomeContent");
            const overlay = findChild(page, "welcomeOpeningOverlay");
            verify(!content.visible);
            verify(overlay.visible);
            verify(waitForRendering(overlay));
            verify(TestFixture.screenshotReady(page));
            grabImage(page).save("welcome-external-opening.png");
            page.busy = false;
            page.externalOpening = false;
            verify(content.visible);
            verify(!overlay.visible);
        }
        function test_opening_overlay(data) {
            Ui.Theme.dark = data.dark; Ui.Theme.fontScale = data.scale;
            surface.height = data.height;
            page.openingName = "very-long-name.zip";
            page.canOpen = false; page.busy = true;
            cancelSpy.clear();
            const overlay = findChild(page, "welcomeOpeningOverlay");
            const card = findChild(page, "welcomeOpeningCard");
            const cancel = findChild(page, "welcomeOpeningCancel");
            const progress = findChild(page, "welcomeOpeningProgress");
            tryVerify(() => overlay.visible && cancel.visible && cancel.width > 0);
            verify(waitForRendering(card));
            verify(progress.indeterminate);
            verify(card.width <= page.width && card.height <= page.height);
            const bottom = cancel.mapToItem(card, 0, cancel.height);
            verify(bottom.y <= card.height, "Cancel must remain reachable");
            verify(Math.abs(card.height-bottom.y-Ui.Theme.welcomeOpeningInset)<1);
            verify(TestFixture.screenshotReady(page));
            grabImage(page).save("welcome-opening-" + data.tag + ".png");
            mouseClick(cancel, cancel.width / 2, cancel.height / 2);
            compare(cancelSpy.count, 1);
            verify(!cancel.enabled);
            mouseClick(cancel);
            compare(cancelSpy.count,1);
            const count = openSpy.count;
            mouseClick(findChild(page, "welcomeOpen"));
            compare(openSpy.count, count);
            verify(TestFixture.screenshotReady(page));
            grabImage(page).save("welcome-opening-" + data.tag + ".png");
            page.busy = false;
            surface.height=542;
            verify(!overlay.visible);
        }
        function test_large_type_scroll() {
            Ui.Theme.fontScale = 2;
            const open = findChild(page, "welcomeOpen");
            const create = findChild(page, "welcomeCreate");
            tryVerify(() => open.height > 124 && create.height === open.height);
            verify(open.contentItem.height >= open.contentItem.implicitHeight);
        }
        function checkNeutral(fill, expected) {
            compare(fill.r, fill.g);
            compare(fill.g, fill.b);
            compare(fill, expected);
        }
        function test_format_buttons_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    for (const dark of [false, true])
                        rows.push({tag: language + "-" + scale + "-" + (dark ? "dark" : "light"), language, scale, dark});
            return rows;
        }
        function setLanguage(language) {
            verify(AppSettings.applyDetails(AppSettings.savedTheme, AppSettings.savedTextScale,
                language, AppSettings.savedDensity, AppSettings.recentEnabled,
                AppSettings.trayEnabled, AppSettings.openMode));
        }
        function test_format_buttons(data) {
            const savedLanguage = AppSettings.language;
            try {
                setLanguage(data.language);
                Ui.Theme.dark = data.dark;
                Ui.Theme.fontScale = data.scale;
                surface.width = 832;
                const row = findChild(page, "welcomeFormats");
                const recovery = findChild(row, "welcomeRecovery");
                const hash = findChild(row, "welcomeHash");
                const settings = findChild(row, "welcomeFormatsSettings");
                verify(waitForPolish(row));
                verify(waitForRendering(page));
                tryVerify(() => {
                    page.revealAction(settings);
                    const top = settings.mapToItem(page, 0, 0).y;
                    return top >= 0 && top + settings.height <= page.height;
                });
                // A fresh press ends native hover restoration after the test window is shown.
                mouseClick(page, 1, 1);
                page.focusCreate();
                const summary = findChild(row, "welcomeFormatSummary");
                let previous = summary;
                for (const [button, spy] of [[recovery, recoverySpy], [hash, hashSpy], [settings, formatsSpy]]) {
                    spy.clear();
                    verify(previous.x + previous.width <= button.x);
                    verify(button.x + button.width <= row.width + 0.5);
                    previous = button;
                    compare(button.contentItem.text, button.text);
                    compare(button.contentItem.color, Ui.Theme.text);
                    fuzzyCompare(button.y + button.height / 2, summary.y + summary.height / 2, 0.5);
                    fuzzyCompare(button.height, Math.max(23, button.contentItem.implicitHeight + 4), 0.5);
                    compare(button.background.border.width, 0);
                    compare(button.contentItem.horizontalAlignment, Text.AlignHCenter);
                    fuzzyCompare(button.width, button.contentItem.implicitWidth + 2 * Ui.Theme.welcomeFormatButtonInset, 1);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonSurface);
                    mouseMove(button, button.width / 2, button.height / 2);
                    tryCompare(button, "hovered", true);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonHover);
                    mousePress(button, button.width / 2, button.height / 2);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonPressed);
                    mouseRelease(button, button.width / 2, button.height / 2);
                    compare(spy.count, 1);
                    mouseMove(page, 0, 0);
                    tryCompare(button, "hovered", false);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonSurface);
                    page.focusCreate();
                    button.forceActiveFocus(Qt.TabFocusReason);
                    compare(button.background.border.width, 0);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonHover);
                    keyClick(Qt.Key_Space);
                    compare(spy.count, 2);
                }
                page.canOpen = false;
                for (const button of [recovery, hash]) {
                    verify(!button.enabled);
                    compare(button.contentItem.color, Ui.Theme.textSecondary);
                    checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonDisabled);
                }
                verify(settings.enabled);
            } finally {
                setLanguage(savedLanguage);
            }
        }
        function test_format_button_glass_data() {
            return [{tag: "light", dark: false}, {tag: "dark", dark: true}];
        }
        function test_format_button_glass(data) {
            Ui.Theme.dark = data.dark;
            page.focusCreate();
            mouseClick(page, 1, 1);
            const names = ["welcomeRecovery", "welcomeHash", "welcomeFormatsSettings"];
            const buttons = names.map(name => findChild(page, name));
            const scroll = findChild(page, "welcomeContent").contentItem;
            const oldHeight = surface.height;
            try {
                page.wallpaperBackdrop = backdrop;
                surface.height = 350;
                verify(waitForRendering(page));
                function checkGlass() {
                    for (const button of buttons) {
                        const glass = findChild(button, button.objectName + "Glass");
                        verify(glass.visible && glass.blurred);
                        compare(glass.backdrop, backdrop);
                        compare(glass.backdropOffset, button.mapToItem(backdrop, 0, 0));
                        compare(glass.radius, button.cornerRadius);
                        fuzzyCompare(glass.tint.a, Ui.Theme.wallpaperGlassTint, 0.001);
                        compare(glass.tint.r, glass.tint.g);
                        compare(glass.tint.g, glass.tint.b);
                        compare(button.background.color, "#00000000");
                        compare(button.background.border.width, 0);
                    }
                }
                checkGlass();
                surface.width = 832;
                verify(waitForRendering(page));
                page.revealAction(buttons[2]);
                tryVerify(() => scroll.contentY > 0);
                checkGlass();
            } finally {
                page.wallpaperBackdrop = null;
                surface.height = oldHeight;
                scroll.contentY = 0;
            }
            for (const button of buttons) {
                const glass = findChild(button, button.objectName + "Glass");
                verify(!glass.visible && !glass.backdrop);
                checkNeutral(button.background.color, Ui.Theme.welcomeFormatButtonSurface);
            }
        }
        function test_format_summary_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale: scale}));
        }
        function test_format_summary(data) {
            Ui.Theme.fontScale = data.scale;
            surface.width = 832;
            const summary = findChild(page, "welcomeFormatSummary");
            const button = findChild(page, "welcomeFormatsSettings");
            const labels = Formats.formatGroups.filter(group => group.id !== "installer-metadata")
                .reduce((all, group) => all.concat(group.labels), []);
            compare(page.readableFormatCount, new Set(labels).size);
            compare(summary.text, qsTrId("welcome.formatSummary", page.readableFormatCount));
            compare(summary.color, Ui.Theme.textSecondary);
            compare(summary.font.weight, Font.Normal);
            tryVerify(() => summary.font.pixelSize === Math.round(13 * data.scale));
            verify(waitForPolish(summary.parent));
            verify(summary.mapToItem(button, summary.width, 0).x <= 0);
        }
        function test_feedback_preserves_top_anchors_data() {
            const cases=[];
            for (const scale of [1,1.25,1.5])
                for (const language of ["zh-CN","en-US"])
                    cases.push({tag:language+scale,dark:language==="en-US",language:language,scale:scale});
            return cases;
        }
        function test_feedback_preserves_top_anchors(data) {
            Ui.Theme.dark=data.dark; Ui.Theme.fontScale=data.scale;
            const headline=findChild(page,"welcomeHeadline"), open=findChild(page,"welcomeOpen");
            verify(waitForPolish(headline.parent));
            waitForRendering(page,100);
            const headlineY=headline.mapToItem(page,0,0).y, openY=open.mapToItem(page,0,0).y;
            page.message=(data.language==="zh-CN"?"暂不支持此压缩包的卷布局、加密或压缩方法。":"Unsupported archive layout, encryption or compression method. ").repeat(8);
            const feedback=findChild(page,"welcomeFeedback"), icon=findChild(page,"welcomeFeedbackIcon");
            tryVerify(()=>feedback.visible && feedback.lineCount>1 && icon.status===Image.Ready);
            compare(headline.mapToItem(page,0,0).y,headlineY);
            compare(open.mapToItem(page,0,0).y,openY);
            compare(feedback.color,Ui.Theme.menuDanger);
            verify(icon.visible);
            waitForRendering(page,100);
            verify(TestFixture.screenshotReady(page));
            grabImage(page).save("welcome-feedback-"+data.tag+".png");
            surface.height=800;
            verify(waitForPolish(headline.parent));
            waitForRendering(page,100);
            compare(headline.parent.y,Ui.Theme.welcomeContentTopInset);
            // Fractional native DPR may round the text baseline by one pixel on resize.
            // Error-only movement above remains an exact comparison.
            verify(Math.abs(headline.mapToItem(page,0,0).y-headlineY)<=1);
            page.message="";
            surface.height=542;
        }
    }
}
