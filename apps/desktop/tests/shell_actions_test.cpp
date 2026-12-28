#include "ApplicationSessions.h"
#include "DesktopIntegration.h"
#include "PasswordAccessibility.h"
#include "ShellBatchController.h"
#include "ShellIntegration.h"
#include "SingleInstance.h"
#include "UiPreferences.h"
#include "UiText.h"
#include "shell/MenuModel.h"
#include "test_environment.h"
#include "test_fonts.h"
#include <QAccessible>
#include <QApplication>
#include <QClipboard>
#include <QDesktopServices>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickStyle>
#include <QScopeGuard>
#include <QScreen>
#include <QSettings>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>
#ifdef Q_OS_UNIX
#include <signal.h>
#endif

class UrlRecorder : public QObject {
    Q_OBJECT
  public:
    int count = 0;
    QUrl last;
  public slots:
    void opened(const QUrl &url) {
        last = url;
        ++count;
    }
};
class ShellTest : public QObject {
    Q_OBJECT
    static void write(const QString &path, const QByteArray &bytes) {
        QFile file(path);
        QVERIFY(file.open(QIODevice::WriteOnly));
        QCOMPARE(file.write(bytes), bytes.size());
    }
    static ShellActionRequest request(const QString &action, const QStringList &paths) {
        return ShellActionRequest::parse(
            {{"schema_version", 1},
             {"id", QUuid::createUuid().toString(QUuid::WithoutBraces)},
             {"action", action},
             {"paths", QJsonArray::fromStringList(paths)}});
    }
  private slots:
    void initTestCase() {
        Q_INIT_RESOURCE(ui);
        QQuickStyle::setStyle("Basic");
        QVERIFY(initializeUiText("zh-CN"));
        test_fonts::prepare();
        QVERIFY(test_fonts::install());
    }
    void registeredCandidatesPreserveEntryPointBoundaries() {
        QTemporaryDir source;
        QVERIFY(source.isValid());
        BrowserController controller;
        const auto candidate = [&](const QString &name, bool drop, bool shell) {
            const auto path = source.filePath(name);
            write(path, "not an archive");
            QCOMPARE(controller.canOpenDroppedUrls({QUrl::fromLocalFile(path)}), drop);
            QCOMPARE(
                xdzip_shell::archiveCandidate(xdzip_shell::fs::u8path(path.toUtf8().toStdString())),
                shell);
        };
        candidate("archive.ZIP", true, true);
        candidate("archive.TAR.GZ", true, true);
        candidate("archive.TGZ", true, true);
        candidate("archive.gz", true, true);
        for (const auto &suffix : {"ZIPX", "XPI", "APK", "IPA", "CBZ"})
            candidate(QStringLiteral("archive.") + suffix, true, true);
        for (const auto &suffix :
             {"bz2", "bz", "tar.bz2", "tar.bz", "tbz", "tbz2", "lzma", "tar.lzma", "tlz", "lz",
              "tar.lz", "xz", "tar.xz", "txz", "lz4", "tar.lz4", "zst", "tar.zst", "tzst"})
            candidate(QStringLiteral("archive.") + suffix, true, true);
        candidate("archive.7z.001", true, true);
        candidate("archive.zip.exe", false, false);
        candidate("archive.zip.txt", false, false);
        candidate(QString::fromUtf8("中文.zip"), true, true);
        const auto directory = source.filePath("directory.zip");
        QVERIFY(QDir().mkdir(directory));
        QVERIFY(!controller.canOpenDroppedUrls({QUrl::fromLocalFile(directory)}));
        QVERIFY(!xdzip_shell::archiveCandidate(
            xdzip_shell::fs::u8path(directory.toUtf8().toStdString())));
        QVERIFY(xdzip_shell::archiveMime("application/x-gzip"));
        QVERIFY(xdzip_shell::archiveMime("application/x-rar-compressed"));
        QVERIFY(!xdzip_shell::archiveMime("application/octet-stream"));
        QVERIFY(!xdzip_shell::archiveMime("application/zip; charset=utf-8"));
    }
    void menuActionsFollowSelection() {
        QTemporaryDir source;
        QVERIFY(source.isValid());
        const auto file = source.filePath("notes.txt"), folder = source.filePath("folder.zip"),
                   archive = source.filePath("a.ZIP"), volume = source.filePath("b.7z.001");
        QVERIFY(QDir().mkdir(folder));
        const QStringList single{"zip", "7z", "create"};
        const QStringList multiple{"zip", "7z", "create", "separate-zip"};
        const QStringList extract{"extract-here", "extract-smart", "extract-to"};
        const QStringList batch{"extract-here", "extract-smart", "extract-separate", "extract-to"};
        const auto check = [&](const QStringList &paths, const QStringList &expected) {
            ShellBatchController panel;
            panel.begin(request("choose", paths));
            QStringList actions;
            for (const auto &entry : panel.actions())
                actions.append(entry.toMap().value("action").toString());
            QCOMPARE(actions, expected);
            if (!expected.contains("extract-separate")) {
                panel.choose("extract-separate");
                QVERIFY(panel.choosing());
                QVERIFY(panel.m_jobs.isEmpty());
            }
        };
        check({file}, single);
        check({folder}, single);
        check({archive}, single + extract);
        check({volume}, single + extract);
        check({file, folder}, multiple);
        check({archive, volume}, multiple + batch);
        check({archive, file}, multiple);
        check({file, archive}, multiple);
        check({archive, folder, volume}, multiple);
    }
    void boundedRequestAndNativeHandoff() {
        QTemporaryDir source;
        const auto path = source.filePath(QString::fromUtf8("中文 & notes.txt"));
        write(path, "payload");
        auto req = request("zip", {path});
        QVERIFY(req.valid());
        const auto marker = source.filePath("protocol");
        const auto nativeMarker = xdzip_shell::fs::u8path(marker.toUtf8().toStdString());
        QVERIFY(!xdzip_shell::protocolMarker(nativeMarker));
        write(marker, "1\n");
        QVERIFY(xdzip_shell::protocolMarker(nativeMarker));
        write(marker, "2\n");
        QVERIFY(!xdzip_shell::protocolMarker(nativeMarker));
        write(marker, "1\nextra");
        QVERIFY(!xdzip_shell::protocolMarker(nativeMarker));
        auto bad = req.json();
        bad.insert("action", "exec");
        QVERIFY(!ShellActionRequest::parse(bad).valid());
        bad = req.json();
        bad.insert("paths", QJsonArray{"relative.txt"});
        QVERIFY(!ShellActionRequest::parse(bad).valid());
        QStringList tooMany;
        for (int i = 0; i < 129; ++i)
            tooMany << source.filePath(QString::number(i));
        QVERIFY(!request("zip", tooMany).valid());
        auto hinted = request("choose", {path}).json();
        hinted.insert("archive_candidates", true);
        const auto hintedManifest = xdzip_shell::requestFile(
            "choose", {xdzip_shell::fs::u8path(path.toUtf8().toStdString())}, true);
        const auto hintedRead = ShellActionRequest::parse(
            ShellActionRequest::readFile(QString::fromUtf8(hintedManifest.u8string().c_str())));
        QVERIFY(hintedRead.archiveCandidates);
        ShellBatchController hintedBatch;
        hintedBatch.begin(ShellActionRequest::parse(hinted));
        QCOMPARE(hintedBatch.actions().size(), 6);
        hintedBatch.choose("extract-here");
        QTRY_VERIFY_WITH_TIMEOUT(hintedBatch.finished(), 10000);
        QCOMPARE(hintedBatch.results().first().toMap().value("status").toString(),
                 QString("failed"));
        hinted.insert("archive_candidates", "true");
        QVERIFY(!ShellActionRequest::parse(hinted).valid());
        for (const auto &name : {"part.zip.1024", "part.7z.0001", "part.z1023", "part.s24"}) {
            const auto candidate = source.filePath(name);
            ShellBatchController batch;
            batch.begin(request("choose", {candidate}));
            QCOMPARE(batch.actions().size(), 6);
            const auto nativePath = xdzip_shell::fs::u8path(candidate.toUtf8().toStdString());
            for (const auto &language : xdzip_i18n::languages) {
                const auto entries = xdzip_shell::menu({nativePath}, language.id, false);
                QCOMPARE(entries.size(), size_t(6));
                QVERIFY(entries[3].action == "extract-here");
                QVERIFY(entries[3].label == xdzip_shell::text(language.id, "shell.extractHere"));
                QVERIFY(entries[4].action == "extract-smart");
                QVERIFY(entries[5].action == "extract-to");
                QVERIFY(entries[5].label == xdzip_shell::text(language.id, "shell.extractTo"));
            }
        }
        const auto native =
            xdzip_shell::requestFile("zip", {xdzip_shell::fs::u8path(path.toUtf8().toStdString())});
        QVERIFY(!native.empty());
        const auto read =
            ShellActionRequest::readFile(QString::fromUtf8(native.u8string().c_str()));
        QCOMPARE(ShellActionRequest::parse(read).paths, QStringList{path});
        QVERIFY(!QFile::exists(QString::fromUtf8(native.u8string().c_str())));
        const auto forwarded =
            xdzip_shell::requestFile("zip", {xdzip_shell::fs::u8path(path.toUtf8().toStdString())},
                                     false, req.id.toStdString());
        QVERIFY(!forwarded.empty());
        QCOMPARE(ShellActionRequest::parse(
                     ShellActionRequest::readFile(QString::fromUtf8(forwarded.u8string().c_str())))
                     .id,
                 req.id);
        QVERIFY(xdzip_shell::requestFile("zip",
                                         {xdzip_shell::fs::u8path(path.toUtf8().toStdString())},
                                         false, "00000000-0000-0000-0000-000000000000")
                    .empty());
    }
#ifdef Q_OS_UNIX
    void nativeLaunchReapsForwardingClients() {
        QTemporaryDir source;
        const auto pidFile = source.filePath("client.pid");
        test_environment::ScopedVariable pidOutput("XDZIP_SHELL_TEST_PID", pidFile);
        QVERIFY(pidOutput.valid());
        const auto script = source.filePath("client");
        write(script, "#!/bin/sh\nprintf '%s' \"$$\" > \"$XDZIP_SHELL_TEST_PID\"\n"
                      "rm -- \"$2\"\nrmdir -- \"${2%/*}\"\n");
        QVERIFY(QFile::setPermissions(script, QFileDevice::ReadOwner | QFileDevice::WriteOwner |
                                                  QFileDevice::ExeOwner));
        QVERIFY(xdzip_shell::launch(xdzip_shell::fs::u8path(script.toUtf8().toStdString()),
                                    "choose", {xdzip_shell::fs::temp_directory_path()}));
        QTRY_VERIFY(QFile::exists(pidFile));
        QFile output(pidFile);
        QVERIFY(output.open(QIODevice::ReadOnly));
        const auto pid = output.readAll().toLongLong();
        QVERIFY(pid > 0);
        QTRY_VERIFY(kill(pid_t(pid), 0) < 0 && errno == ESRCH);
    }
#endif
    void quickCreationAndPartialBatchFailure() {
        UrlRecorder opened;
        QDesktopServices::setUrlHandler("file", &opened, "opened");
        const auto restore = qScopeGuard([] { QDesktopServices::unsetUrlHandler("file"); });
        QTemporaryDir source;
        const auto one = source.filePath("one.txt"), two = source.filePath("two.txt");
        write(one, "first");
        write(two, "second");
        ShellBatchController batch;
        batch.begin(request("separate-zip", {source.filePath("missing.txt"), one, two}));
        QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 15000);
        QCOMPARE(batch.results().size(), 3);
        QCOMPARE(batch.results()[0].toMap().value("status").toString(), QString("failed"));
        QCOMPARE(batch.results()[1].toMap().value("status").toString(), QString("succeeded"));
        QVERIFY(QFile::exists(one + ".zip"));
        QVERIFY(QFile::exists(two + ".zip"));
        QVERIFY(!batch.reader()->ready()); // shell creation never auto-opens its output.
        ShellBatchController extract;
#ifdef Q_OS_MACOS
        extract.m_directoryOpener = [&opened](const QString &directory) {
            if (!QFileInfo(directory).isDir())
                return false;
            opened.opened(QUrl::fromLocalFile(directory));
            return true;
        };
#endif
        QTemporaryDir target;
        connect(&extract, &ShellBatchController::configureExtract, &extract,
                [&] { extract.configureExtraction(target.path(), 2, 0, false, false); });
        extract.begin(request("extract-to", {one + ".zip", two + ".zip"}));
        QTRY_VERIFY_WITH_TIMEOUT(extract.finished(), 15000);
        QCOMPARE(extract.results()[0].toMap().value("status").toString(), QString("succeeded"));
        QVERIFY(QFile::exists(target.filePath("one.txt/one.txt")));
        QVERIFY(QFile::exists(target.filePath("two.txt/two.txt")));
        QCOMPARE(opened.count, 0);
        extract.openTarget(0);
        QCOMPARE(opened.count, 1);
        QCOMPARE(QFileInfo(opened.last.toLocalFile()).canonicalFilePath(),
                 QFileInfo(target.filePath("one.txt")).canonicalFilePath());
    }
    void configuredCreationCanRetryRejectedSubmission() {
        QTemporaryDir source;
        const auto input = source.filePath("one.txt");
        write(input, "owned input");
        ShellBatchController batch;
        batch.begin(request("create", {input}));
        batch.configuringCreation();
        batch.reader()->startCreation({input}, source.path(), "../bad.zip", 8, 6);
        QTRY_VERIFY(!batch.active());
        QVERIFY(!batch.finished());
        QVERIFY(!batch.reader()->creationError().isEmpty());
        QVERIFY(batch.results().isEmpty());
        batch.configuringCreation();
        batch.reader()->startCreation({input}, source.path(), "one.zip", 8, 6);
        QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 10000);
        QCOMPARE(batch.results().size(), 1);
        QCOMPARE(batch.results().first().toMap().value("status").toString(), QString("succeeded"));
    }
    void forwardsShellRequestsToExistingInstance() {
#ifdef Q_OS_MACOS
        const bool hadSession = qEnvironmentVariableIsSet("SECURITYSESSIONID");
        const auto priorSession = qgetenv("SECURITYSESSIONID");
        const auto restoreSession = qScopeGuard([&] {
            hadSession ? qputenv("SECURITYSESSIONID", priorSession)
                       : qunsetenv("SECURITYSESSIONID");
        });
        qputenv("SECURITYSESSIONID", "owned-parent-environment");
#endif
        const auto space = "shell-test-" + QUuid::createUuid().toString(QUuid::WithoutBraces);
        SingleInstance primary;
        QCOMPARE(primary.start({}, space), SingleInstance::Primary);
        int received = 0;
        primary.attachShell([&](const QJsonObject &value) {
            ++received;
            return ShellActionRequest::parse(value).valid();
        });
        const auto manifest =
            xdzip_shell::requestFile("choose", {xdzip_shell::fs::temp_directory_path()});
        QVERIFY(!manifest.empty());
        QProcess client;
#ifdef Q_OS_MACOS
        auto clientEnvironment = QProcessEnvironment::systemEnvironment();
        clientEnvironment.remove("SECURITYSESSIONID");
        clientEnvironment.insert("DISPLAY", "owned-helper-environment");
        client.setProcessEnvironment(clientEnvironment);
#endif
        client.start(
            QCoreApplication::applicationFilePath(),
            {"--shell-instance-client", space, QString::fromUtf8(manifest.u8string().c_str())});
        QVERIFY(client.waitForStarted());
        QTRY_COMPARE_WITH_TIMEOUT(client.state(), QProcess::NotRunning, 10000);
        QCOMPARE(client.exitCode(), 0);
        QCOMPARE(received, 1);
    }
    void extractHereKeepsRootFilesBesideTheArchive() {
        QTemporaryDir root;
        QVERIFY(root.isValid());
        const auto archive = root.filePath("example.zip");
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/stored.zip"), archive));
        ShellBatchController batch;
        batch.begin(request("extract-here", {archive}));
        QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 15000);
        QCOMPARE(batch.results().size(), 1);
        const auto result = batch.results().first().toMap();
        QCOMPARE(result.value("status").toString(), QStringLiteral("succeeded"));
        QCOMPARE(QFileInfo(result.value("target").toString()).canonicalFilePath(),
                 QFileInfo(root.path()).canonicalFilePath());
        QVERIFY(!QFileInfo::exists(root.filePath("example")));
        QFile output(root.filePath(QStringLiteral("说明.txt")));
        QVERIFY(output.open(QIODevice::ReadOnly));
        QCOMPARE(output.readAll(), QByteArray("xdzip 实际解压\n").repeated(100));
    }
    void sharedWindowsDestinationUsesActualBatchOutputPaths() {
#ifdef Q_OS_WIN
        QTemporaryDir root;
        QVERIFY(root.isValid());
        const auto parent = root.filePath("shared");
        QVERIFY(QDir().mkpath(parent));
        QCOMPARE(QProcess::execute("icacls.exe", {parent, "/grant:r", "*S-1-1-0:(OI)(CI)(M)"}), 0);
        const auto firstUse = parent + "/first-use";
        QVERIFY(QDir().mkdir(firstUse));
        const auto one = firstUse + "/one.zip";
        const auto two = firstUse + "/two.zip";
        const auto fixture = QStringLiteral(XDZIP_SHELL_FIXTURES "/stored.zip");
        QVERIFY(QFile::copy(fixture, one));
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), two));
        write(firstUse + "/one", "occupied");

        ShellBatchController batch;
        batch.begin(request("extract-here", {one, two}));
        QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 15000);
        const auto results = batch.results();
        QCOMPARE(results.size(), 2);
        for (const auto &item : results) {
            const auto result = item.toMap();
            QCOMPARE(result.value("status").toString(), QStringLiteral("succeeded"));
            const auto target = QDir::fromNativeSeparators(result.value("target").toString());
            QCOMPARE(target, firstUse);
        }
        QFile output(firstUse + QStringLiteral("/说明.txt"));
        QVERIFY(output.open(QIODevice::ReadOnly));
        QCOMPARE(output.readAll(), QByteArray("xdzip 实际解压\n").repeated(100));
        QCOMPARE(QFileInfo(firstUse + "/data.bin").size(), 262144);
        QVERIFY(QFile::exists(firstUse + QStringLiteral("/照片/说明.txt")));
        QVERIFY(!QFile::exists(firstUse + "/one (2)"));
        QVERIFY(!QFile::exists(firstUse + "/two"));
        QFile occupied(firstUse + "/one");
        QVERIFY(occupied.open(QIODevice::ReadOnly));
        QCOMPARE(occupied.readAll(), QByteArray("occupied"));
#else
        QSKIP("Requires Windows NTFS ACL support");
#endif
    }
    void cancellationStopsRemainingJobs() {
        QTemporaryDir source;
        QStringList paths;
        for (int i = 0; i < 8; ++i) {
            paths << source.filePath(QString::number(i) + ".txt");
            write(paths.last(), QByteArray(262144, 'x'));
        }
        ShellBatchController batch;
        batch.begin(request("separate-zip", paths));
        batch.cancel();
        QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 15000);
        QCOMPARE(batch.results().size(), 8);
        for (int i = 1; i < 8; ++i)
            QCOMPARE(batch.results()[i].toMap().value("status").toString(), QString("not-run"));
    }
    void realProductColdLaunchHasNoMainWindow() {
        QTemporaryDir source;
        const auto path = source.filePath("payload.txt");
        write(path, "actual product");
        const auto manifest =
            xdzip_shell::requestFile("zip", {xdzip_shell::fs::u8path(path.toUtf8().toStdString())});
        QVERIFY(!manifest.empty());
        const auto output = source.filePath("probe.json");
        auto environment = QProcessEnvironment::systemEnvironment();
        environment.insert("XDZIP_SHELL_PROBE", output);
        environment.insert("XDZIP_SHELL_NAMESPACE",
                           QUuid::createUuid().toString(QUuid::WithoutBraces));
        QProcess product;
        product.setProcessEnvironment(environment);
        product.start(QString::fromUtf8(XDZIP_SHELL_PRODUCT),
                      {"--shell-request", QString::fromUtf8(manifest.u8string().c_str())});
        QVERIFY(product.waitForStarted());
        QVERIFY(product.waitForFinished(40000));
        QCOMPARE(product.exitStatus(), QProcess::NormalExit);
        QVERIFY2(product.exitCode() == 0, product.readAllStandardError().constData());
        QFile record(output);
        QVERIFY(record.open(QIODevice::ReadOnly));
        const auto result = QJsonDocument::fromJson(record.readAll()).object();
        QCOMPARE(result.value("main_windows").toInt(), 0);
        QCOMPARE(result.value("batches").toInt(), 1);
        QCOMPARE(result.value("timed_out").toBool(), false);
        QCOMPARE(result.value("statuses").toArray(), QJsonArray{"succeeded"});
        QVERIFY(QFile::exists(path + ".zip"));
    }
#ifdef Q_OS_WIN
    void executableCapabilityMatchesNativeShellProtocol() {
        const auto product =
            xdzip_shell::fs::path(QStringLiteral(XDZIP_SHELL_PRODUCT).toStdWString());
        const auto command = L"\"" + product.wstring() + L"\" -- \"%1\"";
        QVERIFY(xdzip_shell::commandTargetsExecutable(command, product));
        QVERIFY(!xdzip_shell::commandTargetsExecutable(command + L" --extra", product));
        QVERIFY(xdzip_shell::supportsShellProtocol(
            xdzip_shell::fs::path(QStringLiteral(XDZIP_SHELL_PRODUCT).toStdWString())));
        QTemporaryDir source;
        const auto incompatible = source.filePath("old.exe");
        write(incompatible, "owned unsupported executable fixture");
        QVERIFY(!xdzip_shell::commandTargetsExecutable(
            command, xdzip_shell::fs::path(incompatible.toStdWString())));
        QVERIFY(!xdzip_shell::supportsShellProtocol(
            xdzip_shell::fs::path(incompatible.toStdWString())));
    }
    void portableManifestDoesNotConferInstalledIdentity() {
        UiPreferences settings;
        ShellIntegration integration(&settings);
        const auto directory = QCoreApplication::applicationDirPath();
        QSettings install("HKEY_CURRENT_USER\\Software\\xdzip\\Install", QSettings::NativeFormat);
        if (QFileInfo(install.value("Location").toString())
                .canonicalFilePath()
                .compare(QFileInfo(directory).canonicalFilePath(), Qt::CaseInsensitive) == 0)
            QSKIP("Test directory is already registered as an installation");
        QFile manifest(directory + "/install-manifest.txt");
        if (manifest.exists())
            QSKIP("Preserving an existing deployment manifest");
        QVERIFY(manifest.open(QIODevice::WriteOnly | QIODevice::NewOnly));
        const auto remove = qScopeGuard([&] { manifest.remove(); });
        manifest.close();
        test_environment::ScopedVariable noSettings("XDZIP_SETTINGS_PATH", QString());
        test_environment::ScopedVariable noLanguage("XDZIP_LANGUAGE", QString());
        QVERIFY(noSettings.valid() && noLanguage.valid());
        QVERIFY(!integration.available());
    }
    void registrationMaintenanceDoesNotAdmitNormalLaunchDuringInstall() {
        const auto gate = CreateMutexW(nullptr, FALSE, L"Local\\xdzip.desktop.updating");
        QVERIFY(gate);
        const auto release = qScopeGuard([&] { CloseHandle(gate); });
        QProcess process;
        process.start(QStringLiteral(XDZIP_SHELL_PRODUCT), {"--sync-shell-integration"});
        QVERIFY(process.waitForFinished(15000));
        QCOMPARE(process.exitCode(), 13); // The undeployed build has no integration manifest.
        process.start(QStringLiteral(XDZIP_SHELL_PRODUCT), {"--smoke-test"});
        QVERIFY(process.waitForFinished(15000));
        QCOMPARE(process.exitCode(), 11);
    }
#endif
    void shellSettingsAccessibleActionsUpdateTheRealModel() {
        const bool accessibilityWasActive = QAccessible::isActive();
        QAccessible::setActive(true);
        const auto restoreAccessibility =
            qScopeGuard([&] { QAccessible::setActive(accessibilityWasActive); });
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        ShellIntegration integration(settings);
        integration.m_availableOverride = true;
        bool nativeEnabled = settings->shellEnabled();
        integration.m_applyOverride = [&](bool value) {
            nativeEnabled = value;
            return true;
        };
        engine.rootContext()->setContextProperty("ShellIntegrationService", &integration);
        QQmlComponent component(&engine, QUrl("qrc:/xdzip/ui/SettingsWindow.qml"));
        std::unique_ptr<QObject> object(component.create());
        QVERIFY2(object, qPrintable(component.errorString()));
        QVERIFY(QMetaObject::invokeMethod(object.get(), "configureTab", Q_ARG(QVariant, 1)));
        auto *window = qobject_cast<QQuickWindow *>(object.get());
        QVERIFY(window && QTest::qWaitForWindowExposed(window));
        auto *control = object->findChild<QQuickItem *>("settingsShellIntegration");
        QTRY_VERIFY(control = object->findChild<QQuickItem *>("settingsShellIntegration"));
        QVERIFY(control->isEnabled());
        auto *accessible = QAccessible::queryAccessibleInterface(control);
        QVERIFY(accessible);
        QVERIFY(accessible->actionInterface());
        QVERIFY(!accessible->text(QAccessible::Name).isEmpty());
        QSignalSpy clicks(control, SIGNAL(clicked()));
        QSignalSpy toggles(control, SIGNAL(toggled()));
        QVERIFY(clicks.isValid() && toggles.isValid());
        const auto before = settings->shellEnabled();
        accessible->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        QTRY_COMPARE(settings->shellEnabled(), !before);
        QCOMPARE(nativeEnabled, !before);
        QCOMPARE(control->property("checked").toBool(), !before);
        accessible->actionInterface()->doAction(QAccessibleActionInterface::toggleAction());
        QTRY_COMPARE(settings->shellEnabled(), before);
        QCOMPARE(nativeEnabled, before);
        QCOMPARE(clicks.count(), 2);
        QCOMPARE(toggles.count(), 2);
        integration.m_applyOverride = [](bool) { return false; };
        accessible->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        QTRY_COMPARE(clicks.count(), 3);
        QTRY_COMPARE(settings->shellEnabled(), before);
        QTRY_COMPARE(control->property("checked").toBool(), before);
        QTRY_VERIFY(!integration.error().isEmpty());
    }
    void shellLayoutMatrix_data() {
        QTest::addColumn<QString>("language");
        QTest::addColumn<QString>("theme");
        QTest::addColumn<double>("scale");
        for (const auto &language : {"zh-CN", "en-US"})
            for (const auto &theme : {"light", "dark"})
                for (const auto scale : {1., 1.25, 1.5})
                    QTest::newRow(qPrintable(QString("%1-%2-%3").arg(language, theme).arg(scale)))
                        << QString(language) << QString(theme) << scale;
    }
    void shellLayoutMatrix() {
        QFETCH(QString, language);
        QFETCH(QString, theme);
        QFETCH(double, scale);
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        QVERIFY(settings->applyDetails(theme, scale, language, "standard", true, false, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        QTemporaryDir source;
        QVERIFY(sessions.shellAction(
            request("choose", {source.filePath("one.zip"), source.filePath("two.7z")}).json()));
        auto *panel = sessions.findChild<QQuickWindow *>("shellActionsWindow");
        QVERIFY(panel);
        QTRY_VERIFY(panel->isVisible());
        QTRY_VERIFY(panel->isExposed());
        QCOMPARE(panel->width(), 491);
        QVERIFY(panel->height() <= 600);
        const auto commandItems = [&] {
            QList<QQuickItem *> result;
            std::function<void(QQuickItem *)> visit = [&](QQuickItem *item) {
                if (item->objectName().startsWith("shellAction-") &&
                    !item->objectName().endsWith("Background"))
                    result.append(item);
                for (auto *child : item->childItems())
                    visit(child);
            };
            visit(panel->contentItem());
            return result;
        };
        QTRY_COMPARE(commandItems().size(), 8);
        for (auto *item : commandItems()) {
            QVERIFY(item->property("wrapLabel").toBool());
            QCOMPARE(item->window(), panel);
            QVERIFY(item->width() <= panel->width());
            QVERIFY(item->height() >= 28);
        }
        const auto captures = qEnvironmentVariable("XDZIP_SHELL_CAPTURE_DIR");
        if (!captures.isEmpty()) {
            QVERIFY(QDir().mkpath(captures));
            QTRY_VERIFY(panel->isExposed());
            QTest::qWait(40);
            const auto image = test_fonts::capture(panel);
            QVERIFY(!image.isNull());
            const auto stem = language + '-' + theme + '-' + QString::number(int(scale * 100));
            QVERIFY(image.save(captures + '/' + stem + ".png"));
            write(captures + '/' + stem + ".json",
                  QJsonDocument(QJsonObject{{"platform", QGuiApplication::platformName()},
                                            {"width", panel->width()},
                                            {"height", panel->height()},
                                            {"dpr", panel->devicePixelRatio()},
                                            {"language", language},
                                            {"theme", theme},
                                            {"text_scale", scale}})
                      .toJson());
        }
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void hostHasNoMainWindowAndDeduplicates_data() {
        QTest::addColumn<bool>("direct");
        QTest::newRow("service-panel") << false;
        QTest::newRow("direct-create") << true;
    }
    void hostHasNoMainWindowAndDeduplicates() {
        QFETCH(bool, direct);
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        const auto file = source.filePath("one.txt");
        write(file, "one");
        const auto req = request(direct ? "create" : "choose", {file});
        QVERIFY(sessions.shellAction(req.json()));
        QVERIFY(sessions.shellAction(req.json()));
        QCOMPARE(sessions.sessionCount(), 1);
        QCOMPARE(sessions.windows().size(), 0);
        auto *panel = sessions.findChild<QQuickWindow *>("shellActionsWindow");
        QVERIFY(panel);
        QCOMPARE(panel->isVisible(), !direct);
        QCOMPARE(panel->width(), 491);
        QVERIFY(!panel->transientParent());
        auto *batch = sessions.findChild<ShellBatchController *>();
        QVERIFY(batch);
        QStringList checkedTargets;
        const auto targetConnection =
            connect(batch->reader(), &BrowserController::extractionChanged, this, [&] {
                const auto path = batch->reader()->creationTargetCheck().value("path").toString();
                if (!path.isEmpty())
                    checkedTargets.append(path);
            });
        const auto disconnectTarget = qScopeGuard([&] { disconnect(targetConnection); });
        if (!direct)
            batch->choose("create");
        auto *create = sessions.findChild<QQuickWindow *>("createWindow");
        QVERIFY(create);
        QVERIFY(create->isVisible());
        QCOMPARE(create->width(), 491);
        QCOMPARE(create->property("inputs").toList().size(), 1);
        QTRY_VERIFY2_WITH_TIMEOUT(
            batch->reader()->creationTargetMatches(source.path()),
            qPrintable(QString::fromUtf8(
                QJsonDocument::fromVariant(batch->reader()->creationTargetCheck()).toJson())),
            5000);
        QVERIFY(create->property("targetReady").toBool());
        if (!direct) {
            QVERIFY(!checkedTargets.isEmpty());
            for (const auto &path : checkedTargets)
                QCOMPARE(path, source.path());
        }
        auto changed = req.json();
        changed.insert("action", "zip");
        QVERIFY(!sessions.shellAction(changed));
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void backgroundCompletionClosesOnlyItsOriginalTab() {
        QTemporaryDir dir;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH", dir.filePath("prefs.ini"));
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails("light", 1, "zh-CN", "standard", true, false, "tabs"));
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window);
        ApplicationSessions sessions(&engine, settings);
        sessions.adopt(window);
        auto *reader = window->findChild<BrowserController *>();
        QVERIFY(reader);
        reader->openPath(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"));
        QTRY_VERIFY(reader->ready() && !reader->busy());
        const auto source = reader->sessionId();
        sessions.newSession();
        const auto tabs = window->property("sessionTabs").toList();
        QCOMPARE(tabs.size(), 2);
        const auto active = window->property("activePage").value<QObject *>();
        QVERIFY(active);
        reader->closeExtractedSource("stale");
        QCoreApplication::processEvents();
        QCOMPARE(window->property("sessionTabs").toList().size(), 2);
        reader->prepareExtraction(true);
        reader->checkTarget(dir.path());
        QTRY_VERIFY(!reader->busy() && reader->targetMatches(dir.path()));
        QSignalSpy completed(reader, &BrowserController::closeExtractedSource);
        reader->startExtraction(dir.path(), true, false, 2, false, false, 0,
                                {{"closeTab", true}, {"includeOnly", true}, {"types", "txt"}});
        QTRY_COMPARE_WITH_TIMEOUT(completed.count(), 1, 15000);
        QCOMPARE(completed.first().first().toString(), source);
        QTRY_COMPARE(window->property("sessionTabs").toList().size(), 1);
        QCOMPARE(window->property("activePage").value<QObject *>(), active);
        QVERIFY(QFile::exists(dir.filePath("照片/说明.txt")));
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void createShortcutUsesCurrentPreset_data() {
        QTest::addColumn<QString>("format");
        QTest::newRow("solid") << QString("7z");
        QTest::newRow("smart") << QString("zip");
    }
    void createShortcutUsesCurrentPreset() {
        QFETCH(QString, format);
        QTemporaryDir source;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH",
                                                 source.filePath("prefs.ini"));
        QQmlApplicationEngine engine;
        auto *prefs = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(prefs);
        const auto input = source.filePath("report.txt");
        write(input, "report");
        QVERIFY(prefs->setCreationPreset("Reports", {{"formatId", format},
                                                     {"smart", true},
                                                     {"naming", "source"},
                                                     {"level", 9},
                                                     {"volumeBytes", 0},
                                                     {"encrypt", false},
                                                     {"encryptHeaders", false},
                                                     {"solid", format == "7z"},
                                                     {"exclusions", "*.tmp"}}));
        const auto id = prefs->shellItems().last().toMap().value("action").toString();
        QVERIFY(id.startsWith("cp-") && prefs->setShellItems({id}));
        ApplicationSessions sessions(&engine, prefs);
        QVERIFY(sessions.shellAction(request(id, {input}).json()));
        auto *window = sessions.findChild<QQuickWindow *>("createWindow");
        QTRY_VERIFY(window && window->isVisible());
        QCOMPARE(window->property("formatId").toString(), format);
        QCOMPARE(window->property("creationMethod").toInt() == 65534, format == "zip");
        auto *rules = window->findChild<QQuickItem *>("createExclusions");
        QVERIFY(rules && rules->property("text").toString() == "*.tmp");
        auto *start = window->findChild<QQuickItem *>("startCreate");
        QTRY_VERIFY(start && start->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(start, "click"));
        auto *batch = sessions.findChild<ShellBatchController *>();
        QTRY_VERIFY_WITH_TIMEOUT(batch && batch->finished(), 15000);
        QCOMPARE(batch->results().first().toMap().value("status").toString(), QString("succeeded"));
        QVERIFY(!QDir(source.path()).entryList({"*." + format}, QDir::Files).isEmpty());
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void batchCompletionRunsOnce() {
        for (const bool fail : {false, true}) {
            QTemporaryDir dir;
            const auto a = dir.filePath("a.zip"), b = dir.filePath("b.zip");
            QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), a));
            if (fail)
                write(b, "broken");
            else
                QVERIFY(QFile::copy(a, b));
            ShellBatchController batch;
            QStringList opened;
            batch.reader()->m_directoryOpener = [&](const QString &path) {
                opened.append(path);
                return true;
            };
            connect(&batch, &ShellBatchController::configureExtract, &batch,
                    [&] { batch.configureExtraction(dir.path(), 2, 2, false, true); });
            batch.begin(request("extract-to", {a, b}));
            QTRY_VERIFY_WITH_TIMEOUT(batch.finished(), 15000);
            QCOMPARE(opened.size(), fail ? 0 : 1);
            if (!fail)
                QCOMPARE(opened.front(), dir.path());
        }
    }
    void presetMenuAndExtraction() {
        QTemporaryDir source;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH",
                                                 source.filePath("prefs.ini"));
        QVERIFY(profile.valid());
        const auto first = source.filePath("one.zip"), second = source.filePath("two.zip");
        for (const auto &path : {first, second})
            QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), path));
        const auto name = QStringLiteral("照片 & Text");
        QVariantMap rule{{"types", "BIN"},      {"mode", 0},  {"layout", 2},
                         {"conflict", 2},       {"strip", 0}, {"flat", true},
                         {"includeOnly", true}, {"after", 0}, {"sound", false},
                         {"closeTab", true}};
        QString shortcut, create;
        {
            UiPreferences prefs;
            for (const auto &key : {"password", "target", "highRatio", "largeExtraction"}) {
                auto unsafe = rule;
                unsafe.insert(key, "private");
                QVERIFY(!prefs.setExtractionPreset(name, unsafe));
            }
            QVERIFY(prefs.setExtractionPreset(name, rule));
            QVERIFY(prefs.setCreationPreset(name, {{"formatId", "7z"},
                                                   {"naming", "source"},
                                                   {"level", 9},
                                                   {"volumeBytes", 0},
                                                   {"encrypt", false},
                                                   {"encryptHeaders", false},
                                                   {"solid", true},
                                                   {"exclusions", "*.tmp"}}));
            for (const auto &row : prefs.shellItems()) {
                const auto id = row.toMap().value("action").toString();
                if (id.startsWith("xp-"))
                    shortcut = id;
                if (id.startsWith("cp-"))
                    create = id;
            }
            QVERIFY(!shortcut.isEmpty() && !create.isEmpty());
            QVERIFY(!prefs.setShellItems({shortcut, shortcut}));
            QVERIFY(!prefs.setShellItems({"unknown"}));
            QVERIFY(prefs.setShellItems({shortcut, "extract-separate", create, "zip"}));
            rule["types"] = "TXT";
            QVERIFY(prefs.setExtractionPreset(name, rule));
            QCOMPARE(prefs.extractionPresets().size(), 1);
        }
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        const auto config = settings->shellMenu().toStdString();
        const auto file = xdzip_shell::fs::u8path(first.toStdString());
        const auto single = xdzip_shell::menu({file}, "zh-CN", false, config);
        QCOMPARE(single.size(), size_t(3));
        QVERIFY(single.front().action == shortcut.toStdString());
        QVERIFY(QString::fromStdString(single.front().label).endsWith(name));
        QCOMPARE(xdzip_shell::menu({file, file}, "en-US", false, config).size(), size_t(4));
        const auto mixed = xdzip_shell::menu({file, "plain.txt"}, "en-US", false, config);
        QCOMPARE(mixed.size(), size_t(2));
        QVERIFY(mixed.front().action == create.toStdString());
        QVERIFY(!request("xp-bad", {first}).valid());
        ApplicationSessions sessions(&engine, settings);
        const auto req = request(shortcut, {first, second});
        QVERIFY(req.valid());
        QVERIFY(sessions.shellAction(req.json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *window = sessions.findChild<QQuickWindow *>("extractWindow");
        QVERIFY(batch && window);
        QTRY_VERIFY(window->isVisible() && window->property("targetReady").toBool());
        QCOMPARE(window->property("options").toMap().value("types").toString(), QString("TXT"));
        QCOMPARE(window->property("shellLayout").toInt(), 2);
        auto *start = window->findChild<QQuickItem *>("startExtract");
        QVERIFY(start && start->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(start, "click"));
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 15000);
        QCOMPARE(batch->results().size(), 2);
        for (const auto &item : batch->results()) {
            const auto result = item.toMap();
            QCOMPARE(result.value("status").toString(), QString("succeeded"));
            QDir output(result.value("target").toString());
            QVERIFY(output.exists("说明.txt"));
            QVERIFY(!output.exists("data.bin"));
        }
        QVERIFY(settings->setExtractionPreset(name, {}));
        ShellBatchController stale;
        stale.begin(req, settings->shellMenu(), settings->shellItems());
        QVERIFY(stale.choosing() && !stale.active());
        QCOMPARE(stale.summary(), qtTrId("shortcut.unavailable"));
        QVERIFY(settings->setShellItems({}));
        QVERIFY(UiPreferences().shellMenu().isEmpty());
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }

    void volumeDiagnosis_data() {
        shellLayoutMatrix_data();
    }
    void volumeDiagnosis() {
        QFETCH(QString, language);
        QFETCH(QString, theme);
        QFETCH(double, scale);
        QTemporaryDir dir;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH", dir.filePath("prefs.ini"));
        QVERIFY(initializeUiText(language));
        const auto restore = qScopeGuard([] { initializeUiText("zh-CN"); });
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails(theme, scale, language, "standard", true, false, "tabs"));
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *browser = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        auto *reader = browser->findChild<BrowserController *>();
        auto *diagnostic = browser->findChild<QQuickWindow *>("openDiagnosticWindow");
        QVERIFY(reader && diagnostic);
        QFile fixture(QStringLiteral(XDZIP_SHELL_FIXTURES "/../zip/normal.zip"));
        QVERIFY(fixture.open(QIODevice::ReadOnly));
        const auto bytes = fixture.readAll();
        const auto size = (bytes.size() + 2) / 3;
        const auto piece = [&](int index) {
            QFile file(dir.filePath(QString("sample.zip.00%1").arg(index)));
            QVERIFY(file.open(QIODevice::WriteOnly));
            const auto data = bytes.mid((index - 1) * size, size);
            QCOMPARE(file.write(data), data.size());
        };
        piece(1);
        piece(3);
        reader->openPath(dir.filePath("sample.zip.001"));
        QTRY_VERIFY(!reader->busy() && !reader->openErrorCode().isEmpty());
        auto *offer = browser->findChild<QQuickItem *>("openDiagnosticButton");
        QVERIFY(offer && offer->isVisible());
        QVERIFY(QMetaObject::invokeMethod(offer, "click"));
        QTRY_VERIFY(diagnostic->isVisible() && !reader->busy());
        QTRY_COMPARE(diagnostic->property("rows").toList().size(), 3);
        const auto rows = diagnostic->property("rows").toList();
        QCOMPARE(rows.at(1).toMap().value("state").toString(), "missing");
        auto *copy = diagnostic->findChild<QQuickItem *>("copyDiagnosticButton");
        auto *rescan = diagnostic->findChild<QQuickItem *>("rescanVolumesButton");
        QVERIFY(copy && rescan && rescan->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(copy, "click"));
        const auto report = QGuiApplication::clipboard()->text();
        QVERIFY(report.contains(reader->openErrorCode()) && !report.contains("sample.zip") &&
                !report.contains(dir.path()));
        QTest::qWait(100);
        const auto frame = test_fonts::capture(diagnostic);
        QVERIFY(!frame.isNull());
        const auto folder = qEnvironmentVariable("XDZIP_REVIEW_CAPTURE");
        if (!folder.isEmpty()) {
            QVERIFY(QDir().mkpath(folder));
            QVERIFY(frame.save(QDir(folder).filePath(
                QString("volumes-%1-%2-%3.png").arg(language, theme).arg(scale))));
        }
        piece(2);
        QVERIFY(QMetaObject::invokeMethod(rescan, "click"));
        QTRY_VERIFY(reader->ready() && !reader->busy());
        QVERIFY(reader->openErrorCode().isEmpty());
    }
    void typeReview_data() {
        shellLayoutMatrix_data();
    }
    void typeReview() {
        QFETCH(QString, language);
        QFETCH(QString, theme);
        QFETCH(double, scale);
        QTemporaryDir dir;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH", dir.filePath("prefs.ini"));
        QVERIFY(initializeUiText(language));
        const auto restore = qScopeGuard([] { initializeUiText("zh-CN"); });
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails(theme, scale, language, "standard", true, false, "tabs"));
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *browser = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        auto *reader = browser->findChild<BrowserController *>();
        auto *dialog = browser->findChild<QQuickWindow *>("archiveAnalysisWindow");
        auto *rename = browser->findChild<QQuickWindow *>("correctNameWindow");
        auto *create = browser->findChild<QQuickWindow *>("createWindow");
        QVERIFY(reader && dialog && rename && create);
        const auto capture = [&](QQuickWindow *panel, QString key) {
            const auto folder = qEnvironmentVariable("XDZIP_REVIEW_CAPTURE");
            if (folder.isEmpty())
                return;
            QVERIFY(QDir().mkpath(folder));
            QTest::qWait(120);
            QVERIFY(test_fonts::capture(panel).save(QDir(folder).filePath(
                QString("%1-%2-%3-%4.png").arg(key, language, theme).arg(scale))));
        };
        const auto old = dir.filePath("report.data");
        const auto target = dir.filePath("report.zip");
        QFile fixture(QStringLiteral(XDZIP_SHELL_FIXTURES "/../zip/normal.zip"));
        QVERIFY(fixture.open(QIODevice::ReadOnly));
        // Same byte length in local and central records. Keep duplicate physical IDs.
        auto bytes = fixture.readAll();
        bytes.replace("notes.txt", "a.jpg.exe");
        write(old, bytes);
        reader->openPath(old);
        QTRY_VERIFY(reader->ready() && !reader->busy());
        QCOMPARE(reader->suggestedName(), QString("report.zip"));
        QVERIFY(!reader->correctName("stale", "report.zip"));
        QVERIFY(!reader->correctName(reader->sessionId(), "other.zip"));
        auto *offer = browser->findChild<QQuickItem *>("correctNameOffer");
        QTRY_VERIFY(offer && offer->isVisible());
        QVERIFY(QMetaObject::invokeMethod(offer, "click"));
        QTRY_VERIFY(rename->isVisible());
        auto *footer = rename->findChild<QQuickItem *>("correctNameWindowFooter");
        auto *cancel = rename->findChild<QQuickItem *>("correctNameCancel");
        auto *accept = rename->findChild<QQuickItem *>("correctNameAccept");
        QVERIFY(footer && cancel && accept);
        QTRY_VERIFY(cancel->height() > 0 && qAbs(cancel->height() - accept->height()) <= 1);
        QTRY_VERIFY(qAbs(cancel->mapToItem(footer, QPointF(0, cancel->height() / 2)).y() -
                         footer->height() / 2) <= 1);
        QVERIFY(accept->mapToItem(footer, QPointF(accept->width(), 0)).x() <= footer->width());
        capture(rename, "rename");
        QVERIFY(
            QMetaObject::invokeMethod(rename->findChild<QObject *>("correctNameCancel"), "click"));
        QTRY_VERIFY(!rename->isVisible());
        QVERIFY(QFile::exists(old) && !QFile::exists(target));
        QVERIFY(QMetaObject::invokeMethod(offer, "click"));
        QVERIFY(
            QMetaObject::invokeMethod(rename->findChild<QObject *>("correctNameAccept"), "click"));
        QTRY_VERIFY_WITH_TIMEOUT(QFile::exists(target) && reader->ready() && !reader->busy() &&
                                     reader->suggestedName().isEmpty(),
                                 10000);
        QVERIFY(!QFile::exists(old));
        QVERIFY(settings->recentArchives().contains(target));
        QVERIFY(!settings->recentArchives().contains(old));
        QSignalSpy reports(reader, &BrowserController::analysisLoaded);
        QVERIFY(QMetaObject::invokeMethod(dialog, "inspect", Q_ARG(int, 0)));
        QTRY_COMPARE(reports.count(), 1);
        const auto report = reports.first().first().toMap();
        QCOMPARE(report.value("scanned").toInt(), 4);
        QCOMPARE(report.value("flagged").toInt(), 2);
        QTRY_VERIFY(dialog->isVisible());
        capture(dialog, "review");
        const auto row = report.value("entries").toList().first().toMap();
        QCOMPARE(row.value("name").toString(), QString("a.jpg.exe"));
        QVERIFY(reader->locateAnalysis(reader->sessionId(), row.value("parent").toString(),
                                       row.value("id").toInt()));
        dialog->close();
        QTRY_VERIFY(!reader->busy());
        auto *smart = create->findChild<QQuickItem *>("createSmart");
        auto *level = create->findChild<QQuickItem *>("createLevel");
        QVERIFY(smart && level);
        QVERIFY(QMetaObject::invokeMethod(create, "configure"));
        QTRY_VERIFY(create->isVisible());
        QVERIFY(QMetaObject::invokeMethod(smart, "click"));
        QCOMPARE(create->property("creationMethod").toInt(), 65534);
        QVERIFY(QTest::qWaitForWindowExposed(create));
        // Wait for the field focus queued by configure() before positioning the viewport.
        QTest::qWait(140);
        smart->forceActiveFocus();
        auto *flick = smart->parentItem();
        while (flick && !flick->property("contentY").isValid())
            flick = flick->parentItem();
        QVERIFY(flick);
        QTRY_VERIFY(flick->property("contentHeight").toDouble() > 0);
        const auto top =
            smart->mapToItem(flick, QPointF()).y() + flick->property("contentY").toDouble();
        flick->setProperty("contentY", qBound(0., top - flick->height() / 2,
                                              qMax(0., flick->property("contentHeight").toDouble() -
                                                           flick->height())));
        QTRY_VERIFY(smart->mapToItem(flick, QPointF()).y() >= 0 &&
                    smart->mapToItem(flick, QPointF(0, smart->height())).y() <= flick->height());
        capture(create, "smart");
        QVERIFY(smart->mapToItem(create->contentItem(), QPointF(0, smart->height())).y() <
                create->height());
        QVERIFY(level->setProperty("currentIndex", 0));
        QCOMPARE(create->property("creationMethod").toInt(), 0);
        QVERIFY(level->setProperty("currentIndex", 2));
        auto *name = create->findChild<QQuickItem *>("createPresetName");
        QVERIFY(name && name->setProperty("text", "Smart"));
        QVERIFY(QMetaObject::invokeMethod(create, "storePreset", Q_ARG(bool, false)));
        QVERIFY(QMetaObject::invokeMethod(create, "applyPreset", Q_ARG(int, 0)));
        QVERIFY(!smart->property("checked").toBool());
        QVERIFY(QMetaObject::invokeMethod(create, "applyPreset", Q_ARG(int, 1)));
        QCOMPARE(create->property("creationMethod").toInt(), 65534);
        create->close();
    }
    void shortcutLayout_data() {
        shellLayoutMatrix_data();
    }
    void shortcutLayout() {
        QFETCH(QString, language);
        QFETCH(QString, theme);
        QFETCH(double, scale);
        QTemporaryDir dir;
        test_environment::ScopedVariable profile("XDZIP_SETTINGS_PATH", dir.filePath("prefs.ini"));
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails(theme, scale, language, "standard", true, false, "tabs"));
        ShellIntegration integration(settings);
        integration.m_availableOverride = true;
        integration.m_applyOverride = [](bool) { return true; };
        engine.rootContext()->setContextProperty("ShellIntegrationService", &integration);
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *browser = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(browser && QTest::qWaitForWindowExposed(browser));
        auto *window = browser->findChild<QQuickWindow *>("settingsWindow");
        QVERIFY(window && QMetaObject::invokeMethod(window, "configureTab", Q_ARG(QVariant, 1)));
        QVERIFY(QTest::qWaitForWindowExposed(window));
        auto *menu = window->findChild<QQuickItem *>("settingsShellMenu");
        QTRY_VERIFY(menu = window->findChild<QQuickItem *>("settingsShellMenu"));
        QTRY_VERIFY(menu->isVisible() && menu->width() > 0);
        auto *selector = menu->findChild<QQuickItem *>("settingsShellAction");
        QVERIFY(selector);
        QTRY_COMPARE(selector->property("font").value<QFont>().pixelSize(), qRound(13 * scale));
        QTRY_VERIFY(qAbs(selector->width() - menu->width()) <= 1);
        auto *down = menu->findChild<QQuickItem *>("settingsShellDown");
        auto *toggle = menu->findChild<QQuickItem *>("settingsShellToggle");
        auto *reset = menu->findChild<QQuickItem *>("settingsShellReset");
        QVERIFY(down && toggle && reset && down->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(down, "click"));
        QVERIFY(settings->shellMenu().startsWith("v1.7z.zip."));
        QVERIFY(QMetaObject::invokeMethod(toggle, "click"));
        QVERIFY(!settings->shellMenu().split('.').contains("zip"));
        QVERIFY(QMetaObject::invokeMethod(reset, "click"));
        QVERIFY(settings->shellMenu().isEmpty());
        const auto capture = [&](QQuickWindow *panel, const QString &key) {
            const auto folder = qEnvironmentVariable("XDZIP_PRESET_CAPTURE_DIR");
            if (folder.isEmpty())
                return;
            QVERIFY(QDir().mkpath(folder));
            QTest::qWait(60);
            QVERIFY(test_fonts::capture(panel).save(folder + "/" + key + "-" + language + "-" +
                                                    theme + "-" +
                                                    QString::number(int(scale * 100)) + ".png"));
        };
        down->forceActiveFocus();
        capture(window, "menu");
        for (auto *button : {down, toggle, reset}) {
            const auto bounds = button->mapRectToItem(menu, button->boundingRect());
            QVERIFY(bounds.left() >= -1 && bounds.right() <= menu->width() + 1);
            QCOMPARE(button->height(), down->height());
        }
        window->hide();
        const auto archive = dir.filePath("one.zip");
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), archive));
        auto *reader = browser->findChild<BrowserController *>();
        QVERIFY(reader);
        reader->openPath(archive);
        QTRY_VERIFY(reader->ready() && !reader->busy());
        reader->prepareExtraction(true);
        auto *extract = browser->findChild<QQuickWindow *>("extractWindow");
        QTRY_VERIFY(extract && extract->isExposed() && extract->property("targetReady").toBool());
        auto *manageButton = extract->findChild<QQuickItem *>("extractManagePresets");
        QVERIFY(manageButton && QMetaObject::invokeMethod(manageButton, "click"));
        auto *name = extract->findChild<QQuickItem *>("extractPresetName");
        auto *save = extract->findChild<QQuickItem *>("extractSavePreset");
        auto *preset = extract->findChild<QQuickItem *>("extractPreset");
        auto *manage = extract->findChild<QQuickItem *>("extractManagePresets");
        QVERIFY(name && save && preset && manage);
        name->setProperty("text", "Project");
        QTRY_VERIFY(save->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(save, "click"));
        QCOMPARE(settings->extractionPresets().size(), 1);
        QVERIFY(QMetaObject::invokeMethod(manage, "click"));
        capture(extract, "preset");
        for (auto *field : {preset, name}) {
            auto *button = field == preset ? manage : save;
            QTRY_VERIFY(field->isVisible() && button->isVisible() && field->width() > 0 &&
                        field->height() == button->height() &&
                        field->mapToScene({}).y() == button->mapToScene({}).y() &&
                        field->mapToScene({field->width(), 0}).x() < button->mapToScene({}).x());
        }
        auto *sound = extract->findChild<QQuickItem *>("extractSound");
        QVERIFY(sound);
        sound->forceActiveFocus();
        auto *iface = QAccessible::queryAccessibleInterface(sound);
        QVERIFY(iface && iface->actionInterface() && !iface->text(QAccessible::Name).isEmpty());
        iface->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        QTRY_VERIFY(sound->property("checked").toBool());
        iface->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        QTRY_VERIFY(!sound->property("checked").toBool());
        iface->actionInterface()->doAction(QAccessibleActionInterface::toggleAction());
        QTRY_VERIFY(sound->property("checked").toBool());
        capture(extract, "after");
        QVERIFY(QMetaObject::invokeMethod(save, "click"));
        QCOMPARE(settings->extractionPresets().first().toMap().value("sound").toBool(), true);
        auto *authorization = extract->findChild<QQuickItem *>("extractHighRatio");
        QVERIFY(authorization);
        authorization->setProperty("checked", true);
        QVERIFY(QMetaObject::invokeMethod(preset, "activateOption", Q_ARG(QVariant, 0)));
        QVERIFY(!sound->property("checked").toBool() &&
                !authorization->property("checked").toBool());
        QVERIFY(QMetaObject::invokeMethod(preset, "activateOption", Q_ARG(QVariant, 1)));
        QVERIFY(sound->property("checked").toBool());
        extract->close();
        QTRY_VERIFY(reader->requestClose());
    }
    void configuredExtractionFooterPreservesTargetRecheck() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        const auto archive = source.filePath("one.zip");
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), archive));
        QVERIFY(sessions.shellAction(request("extract-to", {archive}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *window = sessions.findChild<QQuickWindow *>("extractWindow");
        QVERIFY(batch && window);
        QTRY_VERIFY(window->isVisible() && window->property("targetReady").toBool());
        auto *start = window->findChild<QQuickItem *>("startExtract");
        QVERIFY(start && start->isEnabled());
        auto *accessible = QAccessible::queryAccessibleInterface(start);
        QVERIFY(accessible && accessible->actionInterface());
        accessible->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 10000);
        QCOMPARE(batch->results().size(), 1);
        const auto result = batch->results().first().toMap();
        QCOMPARE(result.value("status").toString(), QString("succeeded"));
        QVERIFY(QFileInfo(result.value("target").toString()).isDir());
        QVERIFY(!window->isVisible());
        QCOMPARE(sessions.windows().size(), 0);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void retryOnlyFailedArchives() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source, moved;
        QVERIFY(source.isValid() && moved.isValid());
        const auto good = source.filePath("good.zip");
        const auto broken = source.filePath("broken.zip");
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/tree.zip"), good));
        write(broken, "invalid archive");
        QVERIFY(sessions.shellAction(request("extract-here", {good, broken}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *task = sessions.findChild<QQuickWindow *>("taskWindow");
        QVERIFY(batch && task);
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 15000);
        QCOMPARE(batch->results().size(), 2);
        QCOMPARE(batch->results().first().toMap().value("status").toString(), QString("succeeded"));
        QCOMPARE(batch->retryCount(), 1);
        QTRY_VERIFY(task->isVisible() && task->property("retryBatch").toBool());
        auto *retry = task->findChild<QQuickItem *>("retryExtractionButton");
        QVERIFY(retry);
        QTRY_VERIFY(retry->isVisible() && retry->isEnabled());
        QVERIFY(QFile::remove(broken));
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/deflate.zip"), broken));
        QVERIFY(task->setProperty("retryTarget", moved.path()));
        QTest::mouseClick(
            task, Qt::LeftButton, Qt::NoModifier,
            retry->mapToScene(QPointF(retry->width() / 2, retry->height() / 2)).toPoint());
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished() && batch->results().size() == 1, 15000);
        QCOMPARE(batch->results().first().toMap().value("status").toString(), QString("succeeded"));
        QCOMPARE(batch->retryCount(), 0);
        QVERIFY(QFile::exists(moved.filePath("说明.txt")));
        QVERIFY(!QFile::exists(moved.filePath("data.bin")));
        QVERIFY(QFile::exists(source.filePath("data.bin")));
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void shellResultsReuseTaskWindow() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        const auto input = source.filePath("owned.txt");
        write(input, "owned input");
        QVERIFY(sessions.shellAction(request("zip", {input}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *task = sessions.findChild<QQuickWindow *>("taskWindow");
        auto *panel = sessions.findChild<QQuickWindow *>("shellActionsWindow");
        QVERIFY(batch && task && panel);
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 15000);
        QTRY_VERIFY(task->isVisible());
        QVERIFY(task->screen());
        QTRY_VERIFY(qAbs(task->frameGeometry().center().x() -
                         task->screen()->availableGeometry().center().x()) <= 2);
        QTRY_VERIFY(qAbs(task->frameGeometry().center().y() -
                         task->screen()->availableGeometry().center().y()) <= 2);
        QVERIFY(!panel->isVisible());
        QCOMPARE(task->property("taskStatus").toString(), QString("succeeded"));
        QVERIFY(task->property("creating").toBool());
        QVERIFY(QFile::exists(input + ".zip"));
        QCOMPARE(sessions.windows().size(), 0);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void shellRejectedSubmissionUsesTaskResult() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        QVERIFY(sessions.shellAction(request("zip", {source.filePath("missing.txt")}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *task = sessions.findChild<QQuickWindow *>("taskWindow");
        auto *panel = sessions.findChild<QQuickWindow *>("shellActionsWindow");
        QVERIFY(batch && task && panel);
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 15000);
        QTRY_VERIFY(task->isVisible());
        QVERIFY(!panel->isVisible());
        QCOMPARE(task->property("taskStatus").toString(), QString("failed"));
        QVERIFY(!task->property("errorSummary").toString().isEmpty());
        QCOMPARE(sessions.windows().size(), 0);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void mixedBatchUsesTaskResultCounts() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        const auto input = source.filePath("owned.txt");
        write(input, "owned input");
        QVERIFY(sessions.shellAction(
            request("separate-zip", {source.filePath("missing.txt"), input}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *task = sessions.findChild<QQuickWindow *>("taskWindow");
        QVERIFY(batch && task);
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 15000);
        QTRY_VERIFY(task->isVisible());
        const auto result = task->property("resultTask").toMap();
        QVERIFY(result.value("batchResults").toBool());
        QCOMPARE(result.value("committedFiles").toInt(), 1);
        QCOMPARE(result.value("failedCount").toInt(), 1);
        QCOMPARE(result.value("details").toList().size(), 2);
        QCOMPARE(task->property("taskStatus").toString(), QString("failed"));
        QVERIFY(QFile::exists(input + ".zip"));
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void trayCommandsDoNotOpenMainWindow() {
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        DesktopIntegration desktop(nullptr, nullptr, settings, true, [] { return true; });
        sessions.setDesktop(&desktop);
        desktop.execute("settings");
        auto *popup =
            sessions.findChild<QQuickWindow *>("settingsWindow", Qt::FindDirectChildrenOnly);
        QVERIFY(popup);
        QTRY_VERIFY(popup->isVisible());
        QVERIFY(sessions.windows().isEmpty());
        desktop.execute("about");
        QTRY_COMPARE(popup->property("currentTab").toInt(), 5);
        QVERIFY(sessions.windows().isEmpty());
        popup->close();
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        desktop.execute("quit");
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        QVERIFY(sessions.windows().isEmpty());
    }
    void trayCommandsKeepHiddenMainWindowHidden() {
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(main);
        sessions.adopt(main);
        DesktopIntegration desktop(main, main->findChild<BrowserController *>(), settings, true,
                                   [] { return true; });
        sessions.setDesktop(&desktop);
        desktop.hideToTray();
        QTRY_VERIFY(!main->isVisible());
        desktop.execute("settings");
        auto *popup =
            sessions.findChild<QQuickWindow *>("settingsWindow", Qt::FindDirectChildrenOnly);
        QVERIFY(popup);
        QTRY_VERIFY(popup->isVisible());
        QVERIFY(!main->isVisible());
        desktop.execute("about");
        QTRY_COMPARE(popup->property("currentTab").toInt(), 5);
        QVERIFY(!main->isVisible());
        popup->close();
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        desktop.execute("quit");
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        QVERIFY(!main->isVisible());
    }
    void trayQuitWithActiveShellTaskKeepsMainHidden() {
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(main);
        sessions.adopt(main);
        DesktopIntegration desktop(main, main->findChild<BrowserController *>(), settings, true,
                                   [] { return true; });
        sessions.setDesktop(&desktop);
        desktop.hideToTray();
        QTRY_VERIFY(!main->isVisible());
        QTemporaryDir source;
        const auto input = source.filePath("owned.txt");
        write(input, "owned input");
        write(input + ".zip", "existing target");
        QVERIFY(sessions.shellAction(request("zip", {input}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        QVERIFY(batch);
        auto *conflict = batch->parent()->findChild<QQuickWindow *>("conflictWindow");
        auto *quit = batch->parent()->findChild<QQuickWindow *>("quitWindow");
        QVERIFY(conflict && quit);
        QTRY_VERIFY_WITH_TIMEOUT(conflict->isVisible(), 10000);
        desktop.execute("quit");
        QTRY_VERIFY(quit->isVisible());
        QVERIFY(!main->isVisible());
        QVERIFY(sessions.quitDecisionPending());
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        QVERIFY(!main->isVisible());
    }
    void trayCommandsKeepMinimizedMainMinimized() {
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings);
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(main);
        sessions.adopt(main);
        DesktopIntegration desktop(main, main->findChild<BrowserController *>(), settings, true,
                                   [] { return true; });
        sessions.setDesktop(&desktop);
        main->showMinimized();
        QTRY_COMPARE(main->visibility(), QWindow::Minimized);
        desktop.execute("settings");
        auto *popup =
            sessions.findChild<QQuickWindow *>("settingsWindow", Qt::FindDirectChildrenOnly);
        QVERIFY(popup);
        QTRY_VERIFY(popup->isVisible());
        QCOMPARE(main->visibility(), QWindow::Minimized);
        desktop.execute("about");
        QTRY_COMPARE(popup->property("currentTab").toInt(), 5);
        QCOMPARE(main->visibility(), QWindow::Minimized);
        popup->close();
        auto *quit = main->findChild<QQuickWindow *>("quitWindow");
        QVERIFY(quit);
        QVERIFY(QMetaObject::invokeMethod(main, "presentQuit"));
        QTRY_VERIFY(quit->isVisible());
        QCOMPARE(quit->transientParent(), nullptr);
        QCOMPARE(main->visibility(), QWindow::Minimized);
        quit->close();
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        desktop.execute("quit");
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void independentPasswordRetry() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        ApplicationSessions sessions(&engine, &settings);
        QTemporaryDir source;
        const auto archive = source.filePath("encrypted.zip");
        QVERIFY(QFile::copy(QStringLiteral(XDZIP_SHELL_FIXTURES "/password-retry.zip"), archive));
        QVERIFY(sessions.shellAction(request("extract-here", {archive}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *prompt = sessions.findChild<QQuickWindow *>("passwordWindow");
        auto *progress = sessions.findChild<QQuickWindow *>("taskWindow");
        QVERIFY(batch && prompt && progress);
        QTRY_VERIFY_WITH_TIMEOUT(prompt->isVisible(), 10000);
        QCOMPARE(prompt->transientParent(), progress);
        const auto first = batch->reader()->passwordPrompt();
        const auto task = first.value("taskId").toString();
        const auto token = first.value("promptId").toString();
        QVERIFY(
            batch->reader()->submitPassword(task, token, QStringLiteral("wrong owned fixture")));
        QTRY_VERIFY_WITH_TIMEOUT(batch->reader()->passwordPrompt().value("retry").toBool(), 10000);
        const auto retry = batch->reader()->passwordPrompt();
        QVERIFY(retry.value("promptId").toString() != token);
        QVERIFY(!batch->reader()->submitPassword(task, token, QStringLiteral("ignored")));
        QVERIFY(batch->reader()->submitPassword(task, retry.value("promptId").toString(),
                                                QStringLiteral(" owned AES 密码 ")));
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 10000);
        QCOMPARE(batch->results().first().toMap().value("status").toString(), QString("succeeded"));
        QFile output(source.filePath("owned.txt"));
        QVERIFY(output.open(QIODevice::ReadOnly));
        QCOMPARE(output.readAll(), QByteArray("owned AES payload\n"));
        QCOMPARE(sessions.windows().size(), 0);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void trayLossDoesNotReopenClosedResults_data() {
        QTest::addColumn<int>("mainState");
        QTest::addColumn<QString>("trigger");
        QTest::addColumn<bool>("activeTask");
        for (int state = 0; state < 4; ++state)
            for (const auto &trigger :
                 {QString("mouse"), QString("press"), QString("toggle"), QString("host")})
                for (bool active : {false, true})
                    QTest::newRow(qPrintable(
                        QString("main-%1-%2-active-%3").arg(state).arg(trigger).arg(active)))
                        << state << trigger << active;
    }
    void trayLossDoesNotReopenClosedResults() {
        QFETCH(int, mainState);
        QFETCH(QString, trigger);
        QFETCH(bool, activeTask);
        const bool wasAccessible = QAccessible::isActive();
        QAccessible::setActive(true);
        const auto restore = qScopeGuard([&] { QAccessible::setActive(wasAccessible); });
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, settings);
        QQuickWindow *main = nullptr;
        if (mainState) {
            engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
            QVERIFY(!engine.rootObjects().isEmpty());
            main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
            QVERIFY(main);
            sessions.adopt(main);
        }
        bool available = true;
        DesktopIntegration desktop(main, main ? main->findChild<BrowserController *>() : nullptr,
                                   settings, true, [&] { return available; });
        sessions.setDesktop(&desktop);
        if (mainState == 2)
            main->showMinimized();
        if (mainState == 3)
            desktop.hideToTray();
        const auto originalPage = main ? main->property("activePage") : QVariant{};
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        QTemporaryDir source;
        QVERIFY(source.isValid());
        QList<QQuickWindow *> history;
        std::vector<std::unique_ptr<QSignalSpy>> historyVisibility;
        for (int index = 0; index < 3; ++index) {
            const auto input = source.filePath(QString("finished-%1.txt").arg(index));
            write(input, "owned completed input");
            const auto previous = sessions.findChildren<ShellBatchController *>();
            QVERIFY(sessions.shellAction(request("zip", {input}).json()));
            ShellBatchController *batch = nullptr;
            for (auto *candidate : sessions.findChildren<ShellBatchController *>())
                if (!previous.contains(candidate))
                    batch = candidate;
            QVERIFY(batch);
            QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 10000);
            auto *result = batch->parent()->findChild<QQuickWindow *>("taskWindow");
            QVERIFY(result);
            QTRY_VERIFY(result->isVisible());
            result->close();
            QTRY_VERIFY(!result->isVisible());
            history.append(result);
            historyVisibility.push_back(
                std::make_unique<QSignalSpy>(result, &QWindow::visibleChanged));
        }
        ShellBatchController *batch = nullptr;
        QQuickWindow *progress = nullptr;
        QQuickWindow *conflict = nullptr;
        QString taskIdentity, promptIdentity;
        if (activeTask) {
            const auto input = source.filePath("waiting.txt");
            write(input, "owned waiting input");
            write(input + ".zip", "keep original target");
            const auto previous = sessions.findChildren<ShellBatchController *>();
            QVERIFY(sessions.shellAction(request("zip", {input}).json()));
            for (auto *candidate : sessions.findChildren<ShellBatchController *>())
                if (!previous.contains(candidate))
                    batch = candidate;
            QVERIFY(batch);
            progress = batch->parent()->findChild<QQuickWindow *>("taskWindow");
            conflict = batch->parent()->findChild<QQuickWindow *>("conflictWindow");
            QVERIFY(progress && conflict);
            QTRY_VERIFY_WITH_TIMEOUT(conflict->isVisible(), 10000);
            const auto active = batch->reader()->tasks();
            QCOMPARE(active.size(), 1);
            const auto task = active.constFirst().toMap();
            QCOMPARE(task.value("status").toString(), QString("waiting"));
            const auto session = batch->parent()->property("sessionIdentity").toString();
            const auto id = task.value("id").toString();
            promptIdentity = task.value("promptId").toString();
            QVERIFY(!session.isEmpty() && !id.isEmpty() && !promptIdentity.isEmpty());
            taskIdentity = session + '/' + id;
            conflict->close();
            progress->close();
            QTRY_VERIFY(!progress->isVisible());
        }
        desktop.execute("settings");
        QQuickWindow *popup = nullptr;
        for (auto *window : QGuiApplication::topLevelWindows())
            if (window->objectName() == "settingsWindow" && window->isVisible())
                popup = qobject_cast<QQuickWindow *>(window);
        QVERIFY(popup);
        popup->setProperty("currentTab", 1);
        QQuickItem *control = nullptr;
        QTRY_VERIFY(control = popup->findChild<QQuickItem *>("settingsTray"));
        QTRY_VERIFY(control->width() > 0 && control->height() > 0);
        QSignalSpy settingVisibility(popup, &QWindow::visibleChanged);
        QSignalSpy clicks(control, SIGNAL(clicked()));
        QSignalSpy toggles(control, SIGNAL(toggled()));
        if (trigger == "host") {
            available = false;
            desktop.refresh();
        } else if (trigger == "mouse") {
            if (QGuiApplication::platformName() == "windows")
                QVERIFY(QTest::qWaitForWindowExposed(popup));
            control->forceActiveFocus(Qt::TabFocusReason);
            auto *scroll = popup->findChild<QQuickItem *>("settingsScroll");
            QVERIFY(scroll);
            QTRY_VERIFY(scroll->mapRectToScene(scroll->boundingRect())
                            .contains(control->mapToScene(
                                QPointF(control->width() - 10, control->height() / 2))));
            QTest::mouseClick(
                popup, Qt::LeftButton, Qt::NoModifier,
                control->mapToScene(QPointF(control->width() - 10, control->height() / 2))
                    .toPoint());
        } else {
            auto *accessible = QAccessible::queryAccessibleInterface(control);
            QVERIFY(accessible && accessible->actionInterface());
            QVERIFY(!accessible->text(QAccessible::Name).isEmpty());
            accessible->actionInterface()->doAction(
                trigger == "press" ? QAccessibleActionInterface::pressAction()
                                   : QAccessibleActionInterface::toggleAction());
        }
        QTRY_VERIFY(!desktop.trayAvailable());
        if (trigger != "host") {
            QVERIFY(!settings->trayEnabled());
            QVERIFY(!control->property("checked").toBool());
            QCOMPARE(clicks.count(), 1);
            QCOMPARE(toggles.count(), 1);
        }
        QCoreApplication::processEvents();
        for (int i = 0; i < history.size(); ++i) {
            QVERIFY(!history[i]->isVisible());
            QCOMPARE(historyVisibility[size_t(i)]->count(), 0);
        }
        QVERIFY(popup->isVisible());
        QCOMPARE(settingVisibility.count(), 0);
        QCOMPARE(joined.count(), 0);
        QCOMPARE(sessions.windows().size(), main ? 1 : 0);
        if (main) {
            QCOMPARE(main->property("activePage"), originalPage);
            QCOMPARE(main->isVisible(), mainState != 3);
            if (mainState == 2)
                QCOMPARE(main->visibility(), QWindow::Minimized);
        }
        if (activeTask) {
            QCOMPARE(progress->isVisible(), mainState == 0 || mainState == 3);
            QCOMPARE(batch->reader()->tasks().last().toMap().value("promptId").toString(),
                     promptIdentity);
            sessions.showTask(taskIdentity);
            QTRY_VERIFY(progress->isVisible());
            QTRY_VERIFY(conflict->isVisible());
            conflict->close();
        }
        available = true;
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        desktop.refresh();
        QVERIFY(desktop.trayAvailable());
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, false, "tabs"));
        QCoreApplication::processEvents();
        for (const auto &spy : historyVisibility)
            QCOMPARE(spy->count(), 0);
        popup->close();
        if (!activeTask && (mainState == 0 || mainState == 3))
            QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        else {
            QCOMPARE(joined.count(), 0);
            sessions.confirmQuit(false);
            QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        }
        if (activeTask) {
            QFile original(source.filePath("waiting.txt.zip"));
            QVERIFY(original.open(QIODevice::ReadOnly));
            QCOMPARE(original.readAll(), QByteArray("keep original target"));
        }
    }
    void ordinaryTaskTrayLossKeepsPromptAndHiddenMain() {
        QQmlApplicationEngine engine;
        auto *settings = engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        QVERIFY(settings &&
                settings->applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(main);
        ApplicationSessions sessions(&engine, settings);
        sessions.adopt(main);
        auto *reader = main->findChild<BrowserController *>();
        QVERIFY(reader);
        DesktopIntegration desktop(main, reader, settings, true, [] { return true; });
        sessions.setDesktop(&desktop);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        QTemporaryDir target;
        QVERIFY(target.isValid());
        const auto existing = target.filePath(QStringLiteral("说明.txt"));
        write(existing, "keep original");
        sessions.openPath(QStringLiteral(XDZIP_SHELL_FIXTURES "/stored.zip"));
        QTRY_VERIFY(reader->ready() && !reader->busy());
        reader->prepareExtraction(true);
        QTRY_VERIFY(!reader->busy());
        reader->checkTarget(target.path());
        QTRY_VERIFY(!reader->busy() && reader->targetMatches(target.path()));
        reader->startExtraction(target.path(), true, false, 0, false, false);
        QTRY_VERIFY_WITH_TIMEOUT(!reader->tasks().isEmpty() &&
                                     reader->tasks().first().toMap().value("status") == "waiting",
                                 10000);
        const auto task = reader->tasks().first().toMap();
        auto *progress = main->findChild<QQuickWindow *>("taskWindow");
        auto *conflict = main->findChild<QQuickWindow *>("conflictWindow");
        QVERIFY(progress && conflict);
        QTRY_VERIFY(conflict->isVisible());
        conflict->close();
        progress->close();
        desktop.hideToTray();
        QVERIFY(!main->isVisible());
        QSignalSpy mainVisibility(main, &QWindow::visibleChanged);
        QVERIFY(settings->applyDetails("light", 1., "zh-CN", "standard", false, false, "tabs"));
        QTRY_VERIFY(progress->isVisible());
        QTRY_VERIFY(conflict->isVisible());
        QCOMPARE(reader->tasks().first().toMap().value("id"), task.value("id"));
        QCOMPARE(reader->tasks().first().toMap().value("promptId"), task.value("promptId"));
        QCOMPARE(mainVisibility.count(), 0);
        conflict->close();
        reader->cancelTask(task.value("id").toString());
        QTRY_COMPARE_WITH_TIMEOUT(reader->activeTaskCount(), 0, 10000);
        progress->close();
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        QFile original(existing);
        QVERIFY(original.open(QIODevice::ReadOnly));
        QCOMPARE(original.readAll(), QByteArray("keep original"));
    }
    void trayLossRestoresOnlyActiveTaskWithoutOtherEntry() {
        QQmlApplicationEngine engine;
        UiPreferences settings;
        QVERIFY(settings.applyDetails("light", 1., "zh-CN", "standard", false, true, "tabs"));
        ApplicationSessions sessions(&engine, &settings);
        bool available = true;
        DesktopIntegration desktop(nullptr, nullptr, &settings, true, [&] { return available; });
        sessions.setDesktop(&desktop);
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        QTemporaryDir source;
        const auto input = source.filePath("owned.txt");
        write(input, "owned input");
        write(input + ".zip", "keep original target");
        QVERIFY(sessions.shellAction(request("zip", {input}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        auto *progress = sessions.findChild<QQuickWindow *>("taskWindow");
        auto *conflict = sessions.findChild<QQuickWindow *>("conflictWindow");
        auto *panel = sessions.findChild<QQuickWindow *>("shellActionsWindow");
        QVERIFY(batch && progress && conflict && panel);
        QTRY_VERIFY_WITH_TIMEOUT(conflict->isVisible(), 10000);
        conflict->close();
        progress->close();
        QTRY_VERIFY(!progress->isVisible());
        QVERIFY(!panel->isVisible());
        available = false;
        desktop.refresh();
        QTRY_VERIFY(progress->isVisible());
        QVERIFY(!panel->isVisible());
        QCOMPARE(sessions.windows().size(), 0);
        QCOMPARE(joined.count(), 0);
        batch->cancel();
        QTRY_VERIFY_WITH_TIMEOUT(batch->finished(), 10000);
        progress->close();
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
    }
    void independentTaskLifecycle_data() {
        QTest::addColumn<bool>("hasMain");
        QTest::addColumn<bool>("hidden");
        QTest::addColumn<bool>("tray");
        QTest::newRow("cold-no-tray") << false << false << false;
        QTest::newRow("existing-main") << true << false << false;
        QTest::newRow("hidden-main-tray") << true << true << true;
        QTest::newRow("standalone-tray") << false << false << true;
    }
    void independentTaskLifecycle() {
        QFETCH(bool, hasMain);
        QFETCH(bool, hidden);
        QFETCH(bool, tray);
        QQmlApplicationEngine engine;
        UiPreferences settings;
        QVERIFY(settings.applyDetails("light", 1., "zh-CN", "standard", false, tray, "tabs"));
        ApplicationSessions sessions(&engine, &settings);
        QQuickWindow *main = nullptr;
        if (hasMain) {
            engine.load(QUrl("qrc:/xdzip/ui/Browser.qml"));
            QVERIFY(!engine.rootObjects().isEmpty());
            main = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
            sessions.adopt(main);
            main->show();
        }
        DesktopIntegration desktop(main, main ? main->findChild<BrowserController *>() : nullptr,
                                   &settings, true, [tray] { return tray; });
        sessions.setDesktop(&desktop);
        if (hidden)
            desktop.hideToTray();
        const bool visible = main && main->isVisible();
        const auto page = main ? main->property("activePage") : QVariant{};
        QTemporaryDir source;
        const auto input = source.filePath("owned.txt");
        write(input, "new input");
        write(input + ".zip", "keep original target");
        QVERIFY(sessions.shellAction(request("zip", {input}).json()));
        auto *batch = sessions.findChild<ShellBatchController *>();
        QVERIFY(batch);
        auto *host = batch->parent();
        auto *progress = host->findChild<QQuickWindow *>("taskWindow");
        auto *conflict = host->findChild<QQuickWindow *>("conflictWindow");
        auto *quit = host->findChild<QQuickWindow *>("quitWindow");
        QVERIFY(progress && conflict && quit);
        QTRY_VERIFY_WITH_TIMEOUT(conflict->isVisible(), 10000);
        QCOMPARE(conflict->transientParent(), progress);
        conflict->close();
        progress->close();
        if (tray || (main && main->isVisible())) {
            QTRY_VERIFY(!progress->isVisible());
            QVERIFY(!quit->isVisible());
            const auto identity = sessions.tasks().last().toMap().value("id").toString();
            sessions.showTask(identity);
            QTRY_VERIFY(progress->isVisible());
            QTRY_VERIFY(conflict->isVisible());
            conflict->close();
        } else {
            QTRY_VERIFY(quit->isVisible());
            QVERIFY(progress->isVisible());
            QVERIFY(QMetaObject::invokeMethod(quit, "waitRequested"));
            QTRY_VERIFY(!quit->isVisible());
        }
        QCOMPARE(sessions.windows().size(), hasMain ? 1 : 0);
        if (main) {
            QCOMPARE(main->isVisible(), visible);
            QCOMPARE(main->property("activePage"), page);
        }
        QSignalSpy joined(&sessions, &ApplicationSessions::readyToQuit);
        sessions.confirmQuit(false);
        QTRY_COMPARE_WITH_TIMEOUT(joined.count(), 1, 10000);
        QFile original(input + ".zip");
        QVERIFY(original.open(QIODevice::ReadOnly));
        QCOMPARE(original.readAll(), QByteArray("keep original target"));
    }
};
int main(int argc, char **argv) {
    test_environment::Runtime fixtures(QString::fromUtf8(XDZIP_TEST_TEMP_ROOT));
    if (!fixtures.valid()) {
        qWarning().noquote() << fixtures.error();
        return 2;
    }
    QApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);
    if (app.arguments().value(1) == "--shell-instance-client") {
        SingleInstance instance;
        const auto req = ShellActionRequest::readFile(app.arguments().value(3));
        return instance.start({}, app.arguments().value(2), 15000, {}, req) ==
                       SingleInstance::Forwarded
                   ? 0
                   : 1;
    }
    installPasswordAccessibility();
    ShellTest test;
    const auto result = QTest::qExec(&test, argc, argv);
    fixtures.close();
    return result;
}
#include "shell_actions_test.moc"
