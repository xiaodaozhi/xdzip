#include "AppQuitGuard.h"
#include "ApplicationSessions.h"
#include "AssociationProbe.h"
#include "BrowserController.h"
#include "BuildInfo.h"
#include "CliRequestBroker.h"
#include "DesktopIntegration.h"
#include "DesktopProbe.h"
#include "DocumentPreview.h"
#include "FileAssociations.h"
#include "FileOpenRouter.h"
#include "FocusDismissPolicy.h"
#include "InstalledRuntimeGuard.h"
#include "LinuxFrame.h"
#include "PasswordAccessibility.h"
#include "PopupPresentation.h"
#include "ShellActionRequest.h"
#include "ShellIntegration.h"
#include "ShellProbe.h"
#include "SingleInstance.h"
#include "UiFont.h"
#include "UiFonts.h"
#include "UiPreferences.h"
#include "UiText.h"
#include "UpdateController.h"
#include "ViewerProcesses.h"
#include <cstring>
#ifdef Q_OS_WIN
#include "WindowsStoreUpdate.h"
#endif
#include <QUuid>
#ifdef Q_OS_LINUX
#include "UpdateProbeDiagnostics.h"
#endif
#include "WindowActivation.h"
#include "WindowHoverPolicy.h"
#include "WindowsAssociationDescriptions.h"
#include <QApplication>
#include <QEvent>
#include <QFontDatabase>
#include <QIcon>
#include <QMessageBox>
#include <QPointer>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QResource>
#include <QSaveFile>
#include <QSslSocket>
#include <QTimer>
#ifdef Q_OS_MACOS
#include <future>
#include <system_error>
#endif
#include <cstdio>
#include <cstring>
#include <memory>
#ifdef XDZIP_NATIVE_UPDATE_FIXTURE
#include "tests/native_update_fixture.h"
#endif
#ifdef XDZIP_NATIVE_MAC_UPDATE_FIXTURE
#include "tests/mac_product_update_fixture.h"
#endif
#ifdef Q_OS_WIN
#include <qt_windows.h>
#endif
#ifdef Q_OS_MACOS
#include "MacUpdateProvider.h"
#endif

#ifdef Q_OS_MACOS
void integrateMacTitlebar(QQuickWindow *window);
bool verifyMacTitlebar(QQuickWindow *window);
bool verifyMacDesktopMenus();
void showMacWindowAfterLaunch(QQuickWindow *window);
#endif

int main(int argc, char *argv[]) {
    if (argc == 4 && std::strcmp(argv[1], "--internal-document-preview") == 0)
        return runDocumentWorker(argc, argv);
    if (BuildInfo::printVersionIfRequested(argc, argv))
        return 0;
    if (argc == 2 && std::strcmp(argv[1], "--cli-installation-json") == 0) {
        QCoreApplication core(argc, argv);
        const auto bytes =
            QJsonDocument(UpdateController::cliInstallationInfo()).toJson(QJsonDocument::Compact);
        std::fwrite(bytes.constData(), 1, size_t(bytes.size()), stdout);
        std::fputc('\n', stdout);
        return 0;
    }
    QApplication application(argc, argv);
#ifdef Q_OS_LINUX
    if (LinuxFrame::clientFrameAvailable())
        QQuickWindow::setDefaultAlphaBuffer(true);
#endif
    installPasswordAccessibility();
    application.setApplicationName(QStringLiteral("xdzip"));
    Q_INIT_RESOURCE(ui);
    WindowActivation::install(&application);
    const auto args = application.arguments();
    // Setup invokes these metadata-only commands while it owns the update gate.
    // Exact command matching keeps normal file and task launches behind the guard.
    const bool shellIntegrationCommand =
        args.size() == 2 &&
        (args.at(1) == "--register-shell-integration" ||
         args.at(1) == "--remove-shell-integration" || args.at(1) == "--sync-shell-integration" ||
         args.at(1) == "--uninstall-shell-integration");
    if (shellIntegrationCommand) {
        if (!initializeUiText())
            return 5;
        UiPreferences preferences;
        ShellIntegration integration(&preferences);
        const bool desired =
            args.at(1) == "--register-shell-integration" ||
            (args.at(1) == "--sync-shell-integration" && preferences.shellEnabled());
        if (!integration.registerExplicitly(desired))
            return 13;
        if ((args.at(1) == "--register-shell-integration" ||
             args.at(1) == "--remove-shell-integration") &&
            !preferences.setShellEnabled(desired))
            return 13;
        return 0;
    }
    InstalledRuntimeGuard installedRuntime;
    if (!installedRuntime.acquire()) {
        if (args.size() == 3 && args.at(1) == "--shell-request") {
            ShellActionRequest::readFile(args.at(2));
            if (initializeUiText())
                QMessageBox::critical(nullptr, QStringLiteral("xdzip"),
                                      qtTrId("sessions.unavailable"));
        }
        return 11;
    }
    FileOpenRouter fileOpens;
    application.installEventFilter(&fileOpens);
    const bool viewer = ViewerProcesses::childLaunch(args);
    const bool literalPaths = args.contains(QStringLiteral("--"));
    const auto probeArgument = literalPaths ? -1 : args.indexOf(QStringLiteral("--desktop-probe"));
    const auto updateProbeArgument =
        literalPaths ? -1 : args.indexOf(QStringLiteral("--update-probe"));
    const auto cliArgument = literalPaths ? -1 : args.indexOf(QStringLiteral("--cli-request"));
    if (cliArgument >= 0 && cliArgument + 1 >= args.size())
        return 2;
    const auto cliRequest = cliArgument >= 0 ? args.at(cliArgument + 1) : QString{};
    const bool smokeTest = !literalPaths && args.contains(QStringLiteral("--smoke-test"));
    const auto shellArgument = literalPaths ? -1 : args.indexOf(QStringLiteral("--shell-request"));
    QJsonObject shellRequest;
    if (shellArgument >= 0) {
        if (shellArgument + 1 < args.size())
            shellRequest = ShellActionRequest::readFile(args.at(shellArgument + 1));
        if (shellRequest.isEmpty()) {
            if (!initializeUiText())
                return 5;
            QMessageBox::critical(nullptr, QStringLiteral("xdzip"),
                                  qtTrId("shell.requestRejected"));
            return 2;
        }
    }
    const bool shellLaunch = !shellRequest.isEmpty();
    QStringList startupPaths;
    if (!smokeTest && probeArgument < 0 && updateProbeArgument < 0 && cliArgument < 0 &&
        !shellLaunch) {
        const auto start = literalPaths ? args.indexOf(QStringLiteral("--")) + 1 : 1;
        for (int i = start; i < args.size(); ++i) {
            if (literalPaths || !args.at(i).startsWith(QLatin1Char('-')))
                startupPaths.append(QFileInfo(args.at(i)).absoluteFilePath());
        }
    }
    const auto shellProbe = shellLaunch && !qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH")
                                ? qEnvironmentVariable("XDZIP_SHELL_PROBE")
                                : QString{};
    const auto instanceNamespace =
        shellProbe.isEmpty()
            ? QString{}
            : QStringLiteral("shell-probe-") +
                  qEnvironmentVariable("XDZIP_SHELL_NAMESPACE", QUuid::createUuid().toString());
    SingleInstance instance;
    const bool interactive = !viewer && !smokeTest && probeArgument < 0 &&
                             updateProbeArgument < 0 &&
                             qEnvironmentVariableIsEmpty("XDZIP_ASSOCIATION_PROBE");
    if (interactive) {
        const auto election =
            instance.start(startupPaths, instanceNamespace, 15000, cliRequest, shellRequest);
        if (election == SingleInstance::Forwarded)
            return 0;
        if (election == SingleInstance::Failed) {
            if (!initializeUiText())
                return 5;
            QMessageBox::critical(nullptr, QStringLiteral("xdzip"), qtTrId("sessions.unavailable"));
            return 12;
        }
    }
    for (const auto &path : startupPaths)
        fileOpens.enqueue(path);
    FocusDismissPolicy::install(&application);
    WindowHoverPolicy::install(&application);
    application.setApplicationName(QStringLiteral("xdzip"));
    application.setApplicationVersion(BuildInfo::version());
    application.setDesktopFileName(QStringLiteral("xdzip"));
    QQuickStyle::setStyle(QStringLiteral("Basic"));
    if (!initializeUiText())
        return 5;
#ifdef Q_OS_WIN
    if (interactive && qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH") &&
        qEnvironmentVariableIsEmpty("XDZIP_LANGUAGE"))
        syncInstalledAssociationDescriptions(qtTrId("association.typeDescription"));
#endif
    if (!installUiFont())
        return 5;
    if (updateProbeArgument >= 0) {
        if (updateProbeArgument + 1 >= args.size() ||
            qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH"))
            return 8;
#ifdef Q_OS_LINUX
        UpdateProbeNetwork probeNetwork;
        UpdateController updates(nullptr, &probeNetwork);
#else
        UpdateController updates;
#endif
        const auto report = args.at(updateProbeArgument + 1);
        bool done = false;
        const auto finish = [&](bool timeout) {
            if (done || (!timeout && (updates.state() == "idle" || updates.busy())))
                return;
            done = true;
            QJsonObject result{
                {"schema_version", 1},
                {"state", updates.state()},
                {"error", timeout ? QStringLiteral("probe_timeout") : updates.errorCode()},
                {"candidate", updates.candidateVersion()},
                {"trusted", updates.trusted()},
                {"ssl_supported", QSslSocket::supportsSsl()},
                {"ssl_backend", QSslSocket::activeBackend()},
                {"version", BuildInfo::version()},
                {"build", BuildInfo::buildNumber()}};
#ifdef Q_OS_LINUX
            const auto diagnostics = probeNetwork.evidence.report(updates.errorCode(), timeout);
            for (auto item = diagnostics.constBegin(); item != diagnostics.constEnd(); ++item)
                result.insert(item.key(), item.value());
#endif
            QSaveFile file(report);
            const auto bytes = QJsonDocument(result).toJson();
            const bool written = file.open(QIODevice::WriteOnly) &&
                                 file.write(bytes) == bytes.size() && file.commit();
            application.exit(written && !timeout && updates.state() != "error" ? 0 : 13);
        };
        QObject::connect(&updates, &UpdateController::changed, &application, [&] {
#ifdef Q_OS_LINUX
            // Allow the network manager to publish its bounded response record first.
            QTimer::singleShot(0, &application, [&] { finish(false); });
#else
            finish(false);
#endif
        });
        QTimer::singleShot(60000, &application, [&] { finish(true); });
        QTimer::singleShot(0, &updates, &UpdateController::check);
        return application.exec();
    }
#ifdef Q_OS_MACOS
    application.setWindowIcon(QIcon(QStringLiteral(":/xdzip/assets/app-icon-macos.png")));
#else
    application.setWindowIcon(QIcon(QStringLiteral(":/xdzip/assets/app-icon.png")));
#endif
#ifdef Q_OS_MACOS
    // Font enumeration can run alongside QML loading; Qt serializes font database access.
    std::future<void> fontDatabaseWarmup;
    if (!viewer && QGuiApplication::platformName() == QStringLiteral("cocoa")) {
        try {
            fontDatabaseWarmup = std::async(std::launch::async, [] { QFontDatabase::families(); });
        } catch (const std::system_error &) {
            // Qt will initialize the database lazily if a worker cannot be started.
        }
    }
#endif
    PopupPresentation::configureRendering();
    std::unique_ptr<ViewerProcesses> viewers;
    QQmlApplicationEngine engine;
    auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
    if (viewer)
        return ViewerProcesses::runChild(engine);
    if (interactive)
        viewers = std::make_unique<ViewerProcesses>(settings);
    ShellIntegration shellIntegration(settings);
    engine.rootContext()->setContextProperty(QStringLiteral("ShellIntegrationService"),
                                             &shellIntegration);
#ifdef XDZIP_NATIVE_MAC_UPDATE_FIXTURE
    UpdateController updates(nullptr, macProductUpdateFixtureTransport(&application));
#elif defined(XDZIP_NATIVE_UPDATE_FIXTURE)
#ifdef Q_OS_WIN
    UpdateController updates(nullptr, nativeUpdateFixtureTransport(&application), {}, {},
                             [] { return true; });
#else
    UpdateController updates(nullptr, nativeUpdateFixtureTransport(&application));
#endif
#else
    UpdateController updates;
#endif
    FileAssociations associations;
    engine.rootContext()->setContextProperty(QStringLiteral("FileAssociationService"),
                                             &associations);
    engine.rootContext()->setContextProperty(QStringLiteral("UpdateService"), &updates);
    engine.setInitialProperties({{QStringLiteral("visible"), false}});
    QObject::connect(
        &engine, &QQmlApplicationEngine::objectCreationFailed, &application,
        [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    if (!shellLaunch)
        engine.load(QUrl(QStringLiteral("qrc:/xdzip/ui/Browser.qml")));
#ifdef Q_OS_MACOS
    if (fontDatabaseWarmup.valid())
        fontDatabaseWarmup.wait();
#endif
    if (!shellLaunch && engine.rootObjects().isEmpty())
        return 1;
#ifdef Q_OS_MACOS
    if (!shellLaunch)
        integrateMacTitlebar(qobject_cast<QQuickWindow *>(engine.rootObjects().first()));
#endif
    auto *mainWindow =
        shellLaunch ? nullptr : qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    auto *controller = mainWindow ? mainWindow->findChild<BrowserController *>() : nullptr;
    if (!shellLaunch && !controller)
        return 1;
    // Start only after the browser submits its first frame. This overlaps the
    // viewer startup with archive listing, before the first row is activated.
    if (mainWindow && viewers &&
        (settings->builtinText() || settings->builtinImages() || settings->builtinPdf()))
        QObject::connect(mainWindow, &QQuickWindow::frameSwapped, viewers.get(),
                         &ViewerProcesses::prepare,
                         Qt::ConnectionType(Qt::QueuedConnection | Qt::SingleShotConnection));
#ifdef Q_OS_WIN
    if (mainWindow) {
        auto *fonts = engine.singletonInstance<UiFonts *>("Xdzip.Settings", "UiFonts");
        QObject::connect(
            mainWindow, &QQuickWindow::frameSwapped, fonts,
            [settings, fonts] {
                fonts->prepareRecentFonts(settings->recentArchives(), settings->textScale());
            },
            Qt::ConnectionType(Qt::QueuedConnection | Qt::SingleShotConnection));
    }
#endif
    if (!interactive)
        fileOpens.attach(controller, mainWindow);
    if (controller)
        installAssociationProbe(controller, mainWindow);
    AppQuitGuard guard;
    guard.window = mainWindow;
    guard.controller = controller;
    application.installEventFilter(&guard);
#ifdef Q_OS_MACOS
    bool macUpdateJoined = false;
    setMacUpdateCommitCallback(&guard, [&] {
        if (!macUpdateJoined || !macUpdateInstallationCommitted())
            return;
        guard.quitHandler = {};
        guard.controller = nullptr;
        for (auto *window : QGuiApplication::allWindows())
            if (window->property("sessionManager").isValid())
                window->setProperty("allowManagedClose", true);
        QApplication::setQuitOnLastWindowClosed(true);
    });
#endif
    QObject::connect(&updates, &UpdateController::exitBarrierReached, &application, [&] {
#ifdef Q_OS_MACOS
        // Joining Rust does not commit Sparkle. Failed or cancelled native
        // handoffs still need the normal quit/helper observation barrier.
        macUpdateJoined = true;
#else
        guard.quitHandler = {};
        guard.controller = nullptr;
        for (auto *window : QGuiApplication::allWindows())
            if (window->property("sessionManager").isValid())
                window->setProperty("allowManagedClose", true);
        QApplication::setQuitOnLastWindowClosed(true);
#endif
    });
    QObject::connect(&updates, &UpdateController::quitForUpdate, &application, [&] {
        guard.quitHandler = {};
        guard.controller = nullptr;
        application.quit();
    });
    if (!interactive)
        QObject::connect(controller, &BrowserController::readyToClose, &application,
                         &QApplication::quit, Qt::QueuedConnection);
#ifdef Q_OS_WIN
    if (interactive && qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH") &&
        qEnvironmentVariableIsEmpty("XDZIP_LANGUAGE")) {
        QObject::connect(settings, &UiPreferences::savedChanged, &application,
                         [settings, language = settings->activeLanguage()]() mutable {
                             const auto current = settings->activeLanguage();
                             if (language == current)
                                 return;
                             language = current;
                             syncInstalledAssociationDescriptions(
                                 qtTrId("association.typeDescription"));
                         });
    }
#endif
    auto configureUpdateNetwork = [&] {
        updates.configureNetwork(settings->proxyMode(), settings->proxyAddress(),
                                 settings->mirrorAddress());
    };
    QObject::connect(settings, &UiPreferences::savedChanged, &updates, configureUpdateNetwork);
    configureUpdateNetwork();
    if (interactive)
        shellIntegration.refresh();
    DesktopIntegration desktop(mainWindow, controller, settings, interactive);
    std::unique_ptr<ApplicationSessions> sessions;
    if (interactive) {
        QApplication::setQuitOnLastWindowClosed(false);
        sessions = std::make_unique<ApplicationSessions>(&engine, settings);
        if (mainWindow)
            sessions->adopt(mainWindow);
        sessions->setDesktop(&desktop);
        updates.setSessions(sessions.get());
        QObject::connect(sessions.get(), &ApplicationSessions::closing, &instance,
                         &SingleInstance::stopAccepting);
        guard.quitHandler = [&] {
#ifdef Q_OS_MACOS
            if (macUpdateJoined && !macUpdateInstallationCommitted()) {
                sessions->requestQuit();
                return;
            }
#endif
            if (!sessions->isClosing())
                desktop.requestQuit();
        };
        QObject::connect(
            sessions.get(), &ApplicationSessions::readyToQuit, &application,
            [&] {
                const auto quit = [&] {
                    guard.quitHandler = {};
                    guard.controller = nullptr;
                    application.quit();
                };
#ifdef Q_OS_MACOS
                if (deferMacUpdateQuit(quit))
                    return;
#endif
                quit();
            },
            Qt::QueuedConnection);
        fileOpens.attach([&](const QString &path) { sessions->openPath(path); });
        instance.attach([&](const QStringList &paths) { sessions->open(paths); });
        if (mainWindow && startupPaths.isEmpty() && shellProbe.isEmpty() && probeArgument < 0)
            QTimer::singleShot(0, sessions.get(), &ApplicationSessions::restoreWorkspace);
        installCliRequests(&instance, &updates, sessions.get());
        if (!shellProbe.isEmpty())
            installShellProbe(sessions.get(), shellProbe);
        instance.attachShell(
            [&](const QJsonObject &request) { return sessions->shellAction(request); });
#ifdef Q_OS_WIN
        if (BuildInfo::packaged())
            watchWindowsStoreUpdates(sessions.get());
#endif
    }
    std::unique_ptr<DesktopProbe> probe;
#ifdef XDZIP_NATIVE_MAC_UPDATE_FIXTURE
    installMacProductUpdateFixture(&updates, sessions.get(), settings, mainWindow);
#elif defined(XDZIP_NATIVE_UPDATE_FIXTURE)
    installNativeUpdateFixture(&updates, sessions.get(), settings, mainWindow);
#endif
    if (probeArgument >= 0) {
        if (probeArgument + 1 >= application.arguments().size() ||
            qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH"))
            return 8;
        const auto fixture = application.arguments().at(probeArgument + 1);
        if (!QFileInfo(fixture).isFile())
            return 8;
        probe = std::make_unique<DesktopProbe>(
            controller, qobject_cast<QQuickWindow *>(engine.rootObjects().first()), fixture,
            &application);
    }
    if (smokeTest) {
        if (application.windowIcon().isNull() || application.windowIcon().pixmap(64, 64).isNull())
            return 4;
#ifdef Q_OS_MACOS
        if (QGuiApplication::platformName() == QStringLiteral("cocoa") &&
            !engine.rootObjects().first()->property("integratedTitlebar").toBool())
            return 3;
#endif
        // Exercise startup, real receiver wakeup and shutdown, not just QML construction.
        QTimer::singleShot(500, &application, [&application, &engine] {
#ifdef Q_OS_WIN
            if (QGuiApplication::platformName() == QStringLiteral("windows")) {
                QVariantMap nativeFrame;
                auto *frame =
                    engine.rootObjects().first()->findChild<QObject *>("windowsNativeFrame");
                if (!frame ||
                    !QMetaObject::invokeMethod(frame, "diagnostics",
                                               Q_RETURN_ARG(QVariantMap, nativeFrame)) ||
                    !nativeFrame.value("attached").toBool() ||
                    !nativeFrame.value("resizeStyle").toBool() ||
                    nativeFrame.value("topInsetPixels").toInt() != 1) {
                    QCoreApplication::exit(7);
                    return;
                }
            }
#endif
#ifdef Q_OS_MACOS
            if (!verifyMacDesktopMenus() ||
                !verifyMacTitlebar(qobject_cast<QQuickWindow *>(engine.rootObjects().first()))) {
                QCoreApplication::exit(6);
                return;
            }
#endif
#ifdef Q_OS_MACOS
            if (QGuiApplication::platformName() == QStringLiteral("cocoa")) {
                auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
                window->resize(window->width() + 8, window->height() + 8);
                QTimer::singleShot(400, &application, [&application, window] {
                    if (!verifyMacTitlebar(window)) {
                        QCoreApplication::exit(6);
                        return;
                    }
                    window->requestActivate();
                    QTimer::singleShot(400, &application, [&application, window] {
                        if (!verifyMacTitlebar(window)) {
                            QCoreApplication::exit(6);
                            return;
                        }
                        application.quit();
                    });
                });
                return;
            }
#endif
            application.quit();
        });
        QTimer::singleShot(10000, &application, [] { QCoreApplication::exit(2); });
    }
    // Allow queued platform launch events to join the same startup intent path.
    // Do not wait for archive I/O: large files show the cancellable loading card.
#ifdef Q_OS_MACOS
    if (mainWindow)
        showMacWindowAfterLaunch(mainWindow);
#else
    if (mainWindow)
        QTimer::singleShot(0, mainWindow, &QWindow::show);
#endif
    const auto result = application.exec();
    viewers.reset();
#ifdef Q_OS_MACOS
    setMacUpdateCommitCallback(nullptr, {});
#endif
    instance.release(); // All joins are complete; a restart must elect a new primary.
    // Window close completes the existing task decision and runtime join barrier first.
    // Relaunch only the application, never replay diagnostic flags or a previously opened file.
    if (result == 0 && ((sessions && sessions->restartRequested()) ||
                        (!sessions && !engine.rootObjects().isEmpty() &&
                         engine.rootObjects().first()->property("restartAfterClose").toBool()))) {
        qint64 restartedPid = 0;
        if (!QProcess::startDetached(QCoreApplication::applicationFilePath(), QStringList{},
                                     QString{}, &restartedPid))
            return 6;
#ifdef Q_OS_WIN
        if (restartedPid > 0)
            AllowSetForegroundWindow(static_cast<DWORD>(restartedPid));
#endif
    }
    return result;
}
