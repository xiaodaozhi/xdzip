#include "BrowserController.h"
#include "UiPreferences.h"
#include "UiText.h"
#include "visual_audit.h"
#include <QQmlApplicationEngine>
#include <QQmlIncubationController>
#include <QScopeGuard>
#include <QtTest>
#include <qpa/qplatformnativeinterface.h>
#ifdef Q_OS_WIN
#include <QtGui/qscreen_platform.h>
#include <qt_windows.h>
#endif

QT_BEGIN_NAMESPACE
class QOffscreenPlatformNativeInterface;
QT_END_NAMESPACE

void checkScreenWorkspace(QQuickItem *(*findItem)(QQuickItem *, const QString &)) {
    const bool simulate = qEnvironmentVariableIsSet("XDZIP_TEST_SCREEN_TRANSITIONS");
    const auto audit = qEnvironmentVariable("XDZIP_VISUAL_AUDIT");
    const auto restore = qScopeGuard([] { initializeUiText("zh-CN"); });
    for (const auto &language : {QStringLiteral("zh-CN"), QStringLiteral("en-US")}) {
        QVERIFY(initializeUiText(language));
        QQmlApplicationEngine engine;
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        auto *prefs = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(window && prefs);
        const auto reset = qScopeGuard([&] { prefs->cancelPreview(); });
        auto *controller = window->findChild<BrowserController *>();
        QVERIFY(controller);
        controller->openPath(QStringLiteral(XDZIP_FIXTURES "/visual-main.zip"));
        QTRY_VERIFY(controller->ready() && !controller->busy());
        QVERIFY(QTest::qWaitForWindowExposed(window));
        window->resize(window->minimumSize());
        QTRY_COMPARE(window->size(), window->minimumSize());
        auto *search = findItem(window->contentItem(), "archiveSearch");
        auto *menu = window->findChild<QObject *>("archiveExtractMenu");
        QVERIFY(search && menu);
        window->requestActivate();
        QTRY_VERIFY(window->isActive());
        search->forceActiveFocus();
        QTRY_VERIFY(search->hasActiveFocus());
        QVERIFY(QMetaObject::invokeMethod(menu, "open"));
        QTRY_VERIFY(menu->property("visible").toBool());
        auto *content = menu->property("contentItem").value<QQuickItem *>();
        QVERIFY(content);
        const auto screens = QGuiApplication::screens();
        if (simulate) {
            QCOMPARE(screens.size(), 2);
            QCOMPARE(screens.first()->devicePixelRatio(), 1.);
            QCOMPARE(screens.last()->devicePixelRatio(), 1.5);
        }
        QList<QScreen *> route{window->screen()};
        if (simulate || QGuiApplication::platformName() == "windows") {
            for (auto *candidate : screens) {
                const auto area = candidate->availableGeometry().size();
                const auto minimum = window->minimumSize() + QSize(32, 32);
                if (!qFuzzyCompare(candidate->devicePixelRatio(),
                                   route.first()->devicePixelRatio()) &&
                    area.expandedTo(minimum) == area) {
                    route << candidate << window->screen();
                    break;
                }
            }
        }
        if (simulate)
            QCOMPARE(route.size(), 3);
        for (const double scale : {1., 1.25, 1.5}) {
            prefs->preview("light", scale);
            for (auto *screen : route) {
                if (simulate) {
                    window->setScreen(screen);
                    // The offscreen plugin has no WM_GETDPISCALEDSIZE dispatch.
                    // Supply the client rectangle that the native policy hands to Qt.
                    window->setGeometry(
                        QRect(screen->availableGeometry().topLeft() + QPoint(12, 12),
                              window->minimumSize()));
                }
#ifdef Q_OS_WIN
                if (!simulate && route.size() > 1) {
                    // QWindow::setPosition also requests a size at the old DPI.
                    // Move only, leaving WM_GETDPISCALEDSIZE to the native frame.
                    const auto hwnd = reinterpret_cast<HWND>(window->winId());
                    auto *native = screen->nativeInterface<QNativeInterface::QWindowsScreen>();
                    QVERIFY(native && native->handle());
                    MONITORINFO info{};
                    info.cbSize = sizeof(info);
                    RECT frame{};
                    QVERIFY(GetMonitorInfoW(native->handle(), &info) &&
                            GetWindowRect(hwnd, &frame));
                    const auto &work = info.rcWork;
                    const int x = (work.left + work.right - (frame.right - frame.left)) / 2;
                    const int y = (work.top + work.bottom - (frame.bottom - frame.top)) / 2;
                    QVERIFY(SetWindowPos(hwnd, nullptr, x, y, 0, 0,
                                         SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER));
                    QTRY_COMPARE(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL), native->handle());
                }
#endif
                QTRY_COMPARE(window->screen(), screen);
                QTRY_COMPARE(window->devicePixelRatio(), screen->devicePixelRatio());
                // Check the rendered layout after pending DPI and resize events.
                QSignalSpy rendered(window, &QQuickWindow::frameSwapped);
                window->update();
                QTRY_VERIFY(!rendered.isEmpty());
                QTRY_COMPARE(window->size(), window->minimumSize());
                QTRY_COMPARE(menu->property("width").toDouble(), 240 * scale);
                QTRY_COMPARE(menu->property("font").value<QFont>().pixelSize(), qRound(13 * scale));
                QTRY_VERIFY(menu->property("visible").toBool());
                QTRY_VERIFY(content->mapToScene(QPointF()).x() >= 0 &&
                            content->mapToScene(QPointF()).x() + content->width() <=
                                window->width() + .5);
                qInfo() << language << "text" << scale << "DPR" << window->devicePixelRatio()
                        << "client" << window->size() << "menu"
                        << menu->property("width").toDouble();
                qreal right = 0;
                for (const auto *name : {"archiveOpen", "archiveNew", "archiveTest", "archiveMore",
                                         "archiveSearch", "archiveExtract"}) {
                    auto *item = findItem(window->contentItem(), name);
                    QVERIFY2(item && item->isVisible() && item->width() > 0, name);
                    const auto x = [item] { return item->mapToScene(QPointF()).x(); };
                    QTRY_VERIFY2(x() + .5 >= right && x() + item->width() <= window->width() + .5,
                                 name);
                    right = x() + item->width();
                }
                for (const int index : {0, 1, 4}) {
                    QQuickItem *row = nullptr;
                    QVERIFY(QMetaObject::invokeMethod(
                        menu, "itemAt", Q_RETURN_ARG(QQuickItem *, row), Q_ARG(int, index)));
                    QVERIFY(row);
                    auto *label = findItem(row, "Label");
                    QVERIFY(label);
                    QTRY_VERIFY(!label->property("truncated").toBool());
                }
            }
            if (!audit.isEmpty())
                QVERIFY(visual_audit::save(
                    window, audit, QStringLiteral("narrow-%1-%2").arg(language).arg(scale)));
        }
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!menu->property("visible").toBool());
        QTRY_VERIFY(search->hasActiveFocus());
        if (auto *incubator = engine.incubationController())
            QTRY_COMPARE(incubator->incubatingObjectCount(), 0);
        if (!simulate || language != "en-US")
            continue;

        // This dedicated CTest process owns the Qt offscreen integration. Never change
        // a native desktop. Fail if this Qt build lacks the plugin's test hook.
        QCOMPARE(QGuiApplication::platformName(), "offscreen");
        auto *iface = QGuiApplication::platformNativeInterface();
        QVERIFY(iface);
        using Configure = void (*)(const QJsonObject &, QOffscreenPlatformNativeInterface *);
        auto configure =
            reinterpret_cast<Configure>(iface->nativeResourceForIntegration("setConfiguration"));
        QVERIFY(configure);
        QFile file("icon-screens.json");
        QVERIFY(file.open(QIODevice::ReadOnly));
        auto config = QJsonDocument::fromJson(file.readAll()).object();
        auto displays = config.value("screens").toArray();
        QCOMPARE(displays.size(), 2);
        const auto apply = [&] {
            config.insert("screens", displays);
            configure(config, reinterpret_cast<QOffscreenPlatformNativeInterface *>(iface));
        };
        auto *second = screens.last();
        window->setScreen(second);
        window->setGeometry(
            QRect(second->availableGeometry().topLeft() + QPoint(24, 120), window->minimumSize()));
        QTRY_COMPARE(window->screen(), second);
        auto *dialog = window->findChild<QQuickWindow *>("settingsWindow");
        QVERIFY(dialog && QMetaObject::invokeMethod(dialog, "configure"));
        QVERIFY(QTest::qWaitForWindowExposed(dialog));
        QTRY_COMPARE(dialog->screen(), second);
        QTRY_VERIFY(!dialog->property("centerPending").toBool());
        QTRY_COMPARE(dialog->height(), 532);
        const auto inside = [](QWindow *w) {
            return w->screen()
                ->availableGeometry()
                .adjusted(-1, -1, 1, 1)
                .contains(w->frameGeometry());
        };
        QTRY_VERIFY(inside(dialog));
        const auto original = displays.last().toObject();
        auto shortArea = original;
        shortArea.insert("height", 840);
        displays[1] = shortArea;
        apply();
        QTRY_COMPARE(second->availableGeometry().height(), 560);
        QTRY_COMPARE(dialog->height(), 480);
        qInfo() << "Reduced work area" << second->availableGeometry() << "settings"
                << dialog->size();
        QTRY_VERIFY(inside(dialog) && inside(window));
        displays[1] = original;
        apply();
        QTRY_COMPARE(dialog->height(), 532);
        QTRY_VERIFY(inside(dialog));
        const auto moved = dialog->framePosition() + QPoint(12, 10);
        dialog->setFramePosition(moved);
        QTRY_COMPARE(dialog->framePosition(), moved);
        displays.removeLast();
        apply();
        QTRY_COMPARE(QGuiApplication::screens().size(), 1);
        for (auto *w : {window, dialog}) {
            QTRY_COMPARE(w->screen(), screens.first());
            QTRY_VERIFY(w->isVisible() && inside(w));
            QTRY_COMPARE(w->devicePixelRatio(), 1.);
        }
        QTRY_COMPARE(dialog->size(), QSize(612, 532));
        qInfo() << "After removal" << screens.first()->availableGeometry() << "main"
                << window->frameGeometry() << "settings" << dialog->frameGeometry();
    }
}
