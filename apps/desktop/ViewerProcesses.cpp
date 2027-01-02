#include "ViewerProcesses.h"

#include "BrowserController.h"
#include "EditorLatency.h"
#include "PopupPresentation.h"
#include "UiPreferences.h"
#include "UiText.h"
#include <QApplication>
#include <QDir>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QProcess>
#include <QProcessEnvironment>
#include <QQmlApplicationEngine>
#include <QTimer>
#include <QUuid>
#ifdef Q_OS_WIN
#include <qt_windows.h>
#endif

namespace {
ViewerProcesses *activeViewers = nullptr;
constexpr auto TextRole = "--internal-text-editor";
constexpr auto ImageRole = "--internal-image-viewer";
constexpr auto Endpoint = "XDZIP_VIEWER_ENDPOINT";
constexpr auto Token = "XDZIP_VIEWER_TOKEN";
// The image index is limited to 4096 names and 1 MiB of UTF-8 by the reader.
// Leave room for JSON escaping. Neither file contents nor pixels are serialized.
constexpr qint64 MaxFrame = 8 * 1024 * 1024;
constexpr int StartupMs = 30000;

QByteArray frame(const QVariantMap &message) {
    return QJsonDocument(QJsonObject::fromVariantMap(message)).toJson(QJsonDocument::Compact) +
           '\n';
}

bool transmit(QLocalSocket *socket, const QByteArray &bytes) {
    return bytes.size() <= MaxFrame && socket->bytesToWrite() <= 2 * MaxFrame &&
           socket->write(bytes) == bytes.size();
}

template <class Accept> void readMessages(QLocalSocket *socket, Accept accept) {
    while (socket->canReadLine()) {
        const auto line = socket->readLine(MaxFrame + 1);
        const auto packet = QJsonDocument::fromJson(line);
        if (!line.endsWith('\n') || !packet.isObject() || !accept(packet.object().toVariantMap())) {
            socket->abort();
            return;
        }
    }
    if (socket->bytesAvailable() >= MaxFrame)
        socket->abort();
}

QString uniqueName() {
    return QUuid::createUuid().toString(QUuid::Id128);
}

void allowActivation(QProcess *process) {
#ifdef Q_OS_WIN
    if (process && process->processId())
        AllowSetForegroundWindow(DWORD(process->processId()));
#else
    Q_UNUSED(process)
#endif
}
} // namespace

struct ViewerLink::State {
    ViewerProcesses *manager;
    bool image;
    QLocalServer server;
    QPointer<QLocalSocket> socket;
    QProcess *process = nullptr;
    QTimer idle, startup;
    QByteArray pending;
    QString token;
    QHash<QString, QPointer<EntryViewDocument>> documents;
    QHash<QString, QVariantMap> access;
    bool warm = false;
    bool ready = false;
};

ViewerProcesses::ViewerProcesses(UiPreferences *settings, const QString &program, int idleMs)
    : m_settings(settings),
      m_program(program.isEmpty() ? QCoreApplication::applicationFilePath() : program),
      m_idleMs(idleMs), m_text(new ViewerLink(this, false)), m_image(new ViewerLink(this, true)) {
    Q_ASSERT(!activeViewers);
    activeViewers = this;
}
ViewerProcesses::~ViewerProcesses() {
    activeViewers = nullptr;
    delete m_text;
    delete m_image;
}
ViewerProcesses *ViewerProcesses::instance() {
    return activeViewers;
}
void ViewerProcesses::prepare() {
    m_text->start(true);
    if (!m_image->d->process)
        QTimer::singleShot(300, m_image, [this] { m_image->start(true); });
}
void ViewerProcesses::open(EntryViewDocument *document) {
    (document->imageView() ? m_image : m_text)->open(document);
}
qint64 ViewerProcesses::processId(bool image) const {
    auto *process = (image ? m_image : m_text)->d->process;
    return process ? process->processId() : 0;
}
bool ViewerProcesses::prepared(bool image) const {
    return (image ? m_image : m_text)->d->ready;
}
bool ViewerProcesses::childLaunch(const QStringList &args) {
    return args.size() == 2 && (args.at(1) == TextRole || args.at(1) == ImageRole);
}
int ViewerProcesses::runChild(QQmlApplicationEngine &engine, const WindowObserver &observer) {
    QApplication::setQuitOnLastWindowClosed(false);
    ViewerClient client(engine, observer);
    return client.run();
}

ViewerLink::ViewerLink(ViewerProcesses *manager, bool image)
    : QObject(manager), d(std::make_unique<State>()) {
    d->manager = manager;
    d->image = image;
    d->idle.setSingleShot(true);
    d->startup.setSingleShot(true);
    connect(&d->startup, &QTimer::timeout, this, &ViewerLink::lost);
    connect(&d->idle, &QTimer::timeout, this, [this] {
        if (d->documents.isEmpty())
            lost();
    });
    connect(manager->m_settings, &UiPreferences::appearanceChanged, this, &ViewerLink::appearance);
    connect(manager->m_settings, &UiPreferences::accentPresetChanged, this,
            &ViewerLink::appearance);
    connect(manager->m_settings, &UiPreferences::savedChanged, this, &ViewerLink::appearance);
    d->server.setSocketOptions(QLocalServer::UserAccessOption);
    connect(&d->server, &QLocalServer::newConnection, this, [this] {
        while (d->server.hasPendingConnections()) {
            auto *socket = d->server.nextPendingConnection();
            socket->setParent(this);
            socket->setReadBufferSize(MaxFrame + 1);
            connect(socket, &QLocalSocket::disconnected, socket, &QObject::deleteLater);
            connect(socket, &QLocalSocket::disconnected, this, [this, socket] {
                if (d->socket == socket)
                    lost();
            });
            const auto read = [this, socket] {
                readMessages(socket, [this, socket](const QVariantMap &msg) {
                    if (socket != d->socket) {
                        if (d->socket || !d->process || msg.value("op") != "hello" ||
                            msg.value("token").toString() != d->token || d->token.isEmpty() ||
                            msg.value("pid").toLongLong() != d->process->processId())
                            return false;
                        xdzip::traceEditorStage(d->image ? u"image.process.connected"
                                                         : u"text.process.connected");
                        d->socket = socket;
                        d->server.close();
                        d->token.clear();
                        appearance();
                        if (d->warm && d->documents.isEmpty())
                            send({{"op", "warm"}});
                        else
                            send({{"op", "start"}});
                    } else {
                        receive(msg);
                    }
                    return true;
                });
            };
            connect(socket, &QLocalSocket::readyRead, this, read);
            QTimer::singleShot(StartupMs, socket, [this, socket] {
                if (d->socket != socket)
                    socket->abort();
            });
            read();
        }
    });
}

ViewerLink::~ViewerLink() {
    for (auto doc : std::as_const(d->documents))
        if (doc)
            doc->m_remote = nullptr;
    d->documents.clear();
    lost();
    // Only the process manager's final teardown can wait. Idle expiry, tab
    // close and viewer failure all use the asynchronous shutdown above.
    for (auto *process : findChildren<QProcess *>(Qt::FindDirectChildrenOnly)) {
        if (process->state() != QProcess::NotRunning && !process->waitForFinished(750)) {
            process->kill();
            process->waitForFinished(500);
        }
    }
}

void ViewerLink::start(bool warm) {
    if (d->process)
        return;
    xdzip::traceEditorStage(d->image ? u"image.process.begin" : u"text.process.begin");
    d->warm = warm;
    d->ready = false;
    d->token = uniqueName();
    d->process = new QProcess(this);
    auto *process = d->process;
    if (!d->server.listen("xdzip-view-" + uniqueName())) {
        QTimer::singleShot(0, this, &ViewerLink::lost);
        return;
    }
    auto environment = QProcessEnvironment::systemEnvironment();
    environment.insert(Endpoint, d->server.fullServerName());
    environment.insert(Token, d->token);
    process->setProcessEnvironment(environment);
    process->setProcessChannelMode(QProcess::ForwardedChannels);
    connect(process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            lost();
    });
    connect(process, &QProcess::finished, this, [this] { lost(); });
    connect(process, &QProcess::started, this, [this, process] {
        if (!d->documents.isEmpty())
            allowActivation(process);
    });
    d->startup.start(StartupMs);
    process->start(d->manager->m_program, {d->image ? ImageRole : TextRole});
}

void ViewerLink::lost() {
    d->startup.stop();
    d->idle.stop();
    d->server.close();
    d->ready = false;
    d->pending.clear();
    d->token.clear();
    if (auto socket = std::exchange(d->socket, {})) {
        disconnect(socket, nullptr, this, nullptr);
        socket->disconnectFromServer();
        socket->deleteLater();
    }
    if (auto *process = std::exchange(d->process, nullptr)) {
        disconnect(process, nullptr, this, nullptr);
        if (process->state() == QProcess::NotRunning)
            process->deleteLater();
        else {
            // The peer quits on channel EOF. A wedged graphics driver must not
            // hold up the browser or keep an abandoned viewer alive forever.
            connect(process, &QProcess::finished, process, &QObject::deleteLater);
            QTimer::singleShot(2500, process, &QProcess::kill);
        }
    }
    d->access.clear();
    const auto documents = std::exchange(d->documents, {});
    for (auto doc : documents) {
        if (!doc)
            continue;
        auto *reader = doc->m_reader;
        if (!doc->m_retired) {
            reader->m_message = qtTrId("entryView.readFailed");
            reader->m_toolbarError = reader->m_message;
            emit reader->changed();
        }
        doc->m_retired = true;
        if (doc->m_deciding)
            emit doc->closeDecided(false);
        if (!doc->m_writing)
            doc->editorClosed();
    }
}

void ViewerLink::send(const QVariantMap &msg) {
    const auto bytes = frame(msg);
    const auto op = msg.value("op").toString();
    if (!d->socket || (!d->ready && op != "warm" && op != "start" && op != "appearance")) {
        if (d->pending.size() + bytes.size() <= MaxFrame)
            d->pending += bytes;
        else
            QTimer::singleShot(0, this, &ViewerLink::lost);
    } else if (!transmit(d->socket, bytes)) {
        QTimer::singleShot(0, this, &ViewerLink::lost);
    }
}

void ViewerLink::appearance() {
    if (!d->socket)
        return;
    const auto *settings = d->manager->m_settings;
    send({{"op", "appearance"},
          {"dark", settings->dark()},
          {"scale", settings->textScale()},
          {"language", settings->activeLanguage()},
          {"accent", settings->accentPreset()}});
}

void ViewerLink::open(EntryViewDocument *doc) {
    d->idle.stop();
    const auto id = uniqueName();
    d->documents.insert(id, doc);
    doc->m_viewKey = id;
    doc->m_remote = this;
    // A failed process start can report its error synchronously on Windows.
    // Register first so the launch failure also retires this document.
    start(false);
    if (doc->m_retired)
        return;
    allowActivation(d->process);
    connect(doc, &QObject::destroyed, this, [this, id] {
        if (d->documents.contains(id)) {
            send({{"op", "finish"}, {"id", id}});
            remove(id);
        }
    });
    connect(doc, &EntryViewDocument::changed, this, [this, doc] { access(doc); });
    const auto &s = doc->m_source;
    send({{"op", "open"},
          {"id", id},
          {"name", s.name},
          {"path", s.path},
          {"archive", QFileInfo(s.archive).fileName()},
          {"text", s.text},
          {"images", s.images},
          {"builtin", s.builtInOnly},
          {"small", s.smallText},
          {"hex", s.hexOnly},
          {"hit", s.hit},
          {"writable", s.writable}});
    access(doc);
}

void ViewerLink::remove(const QString &key) {
    d->documents.remove(key);
    d->access.remove(key);
    if (d->documents.isEmpty() && d->process)
        d->idle.start(d->manager->m_idleMs);
}

void ViewerLink::access(EntryViewDocument *doc) {
    if (doc->m_retired)
        return;
    auto *r = doc->m_reader;
    // The viewer only receives the archive basename. Check the actual source in the host.
    const bool save = r->canWriteEntry(doc->m_source.session);
    const auto previous = d->access.value(doc->m_viewKey);
    if (save && !previous.value("save").toBool())
        doc->m_undoNotice = r->undoNotice();
    const QVariantMap state{{"id", doc->m_viewKey},
                            {"op", "access"},
                            {"save", save},
                            {"undoNotice", doc->m_undoNotice},
                            {"navigate", r->ready() && !r->m_closing && !r->m_browsingDetached &&
                                             r->sessionId() == doc->m_source.session},
                            {"busy", r->busy() || r->archiveMutationPending()}};
    if (previous != state) {
        d->access[doc->m_viewKey] = state;
        send(state);
    }
}

void ViewerLink::command(EntryViewDocument *doc, const QString &op) {
    if (!d->documents.contains(doc->m_viewKey))
        return;
    if (op == "raise" || op == "decide")
        allowActivation(d->process);
    send({{"op", op}, {"id", doc->m_viewKey}});
}

void ViewerLink::deliver(EntryViewDocument *doc, const QString &error) {
    if (doc->m_retired || !d->documents.contains(doc->m_viewKey))
        return;
    QVariantMap msg{{"op", doc->m_auxiliary ? "pageData" : "data"},
                    {"id", doc->m_viewKey},
                    {"file", doc->m_file},
                    {"error", error}};
    if (doc->m_auxiliary) {
        doc->m_loading = false;
        msg.insert("serial", doc->m_remotePage);
    } else {
        if (doc->m_source.workspace)
            msg.insert("workspace", doc->m_source.workspace->path());
        msg.insert("textKey", doc->m_textKey);
        if (!doc->m_sequence.isEmpty()) {
            QVariantList pages;
            for (const auto &entry : std::as_const(doc->m_sequence))
                pages.append(QVariantMap{{"path", entry.path}, {"encrypted", entry.encrypted}});
            msg.insert("comic", doc->m_comicKey);
            msg.insert("pages", pages);
            msg.insert("index", doc->m_imageIndex);
        }
    }
    send(msg);
}

void ViewerLink::requestPage(EntryViewDocument *doc, const QVariantMap &msg) {
    const int index = msg.value("index", -1).toInt();
    const int side = msg.value("side").toInt();
    doc->cancelImage();
    doc->m_remotePage = msg.value("serial").toInt();
    if ((!doc->imageView() && side != 1280) || !doc->canNavigateImages() || index < 0 ||
        index >= doc->imageCount() ||
        (side && (doc->m_sequence.at(index).encrypted || (side != 160 && side != 1280)))) {
        send({{"op", "pageData"},
              {"id", doc->m_viewKey},
              {"serial", doc->m_remotePage},
              {"error", qtTrId("entryView.sourceChanged")}});
        return;
    }
    doc->requestImage(index, side);
}

void ViewerLink::written(EntryViewDocument *doc, bool save, bool success, const QString &error) {
    if (doc->m_retired) {
        doc->editorClosed();
        return;
    }
    send({{"op", "written"},
          {"id", doc->m_viewKey},
          {"save", save},
          {"success", success},
          {"error", error}});
    doc->updateSource();
    if (save)
        emit doc->saveFinished(success);
}

void ViewerLink::receive(const QVariantMap &msg) {
    const auto id = msg.value("id").toString();
    const auto op = msg.value("op").toString();
    if (op == "ready" && !d->ready) {
        xdzip::traceEditorStage(d->image ? u"image.host.qml" : u"text.host.qml",
                                msg.value("qmlUs").toLongLong());
        if (msg.contains("rendered"))
            xdzip::traceEditorStage(
                d->image ? u"image.host.render" : u"text.host.render",
                msg.value("rendered").toBool() ? msg.value("renderUs").toLongLong() : -1);
        d->ready = true;
        d->startup.stop();
        if (d->documents.isEmpty())
            d->idle.start(d->manager->m_idleMs);
        if (!d->pending.isEmpty() && !transmit(d->socket, std::exchange(d->pending, {})))
            lost();
        return;
    }
    auto *doc = d->documents.value(id).data();
    if (!doc)
        return;
    if (op == "closed") {
        doc->m_retired = true;
        remove(id);
        if (doc->m_deciding)
            emit doc->closeDecided(true);
        if (!doc->m_writing)
            doc->editorClosed();
        return;
    }
    if (doc->m_retired)
        return;
    if (op == "state") {
        doc->m_editable = msg.value("editable").toBool();
        doc->m_dirty = msg.value("dirty").toBool();
        doc->m_busy = doc->m_writing || msg.value("busy").toBool();
        doc->m_loading = msg.value("loading").toBool();
        doc->m_contentReady = msg.value("content").toBool();
        emit doc->changed();
    } else if (op == "loaded") {
        xdzip::traceEditorStage(u"viewer.attach", msg.value("attachUs").toLongLong());
        xdzip::traceEditorStage(u"viewer.waitAndLoad", msg.value("loadUs").toLongLong());
        emit doc->ready(msg.value("internal").toBool());
    } else if (op == "presented") {
        xdzip::traceEditorStage(u"viewer.frame.received");
        emit d->manager->framePresented(doc, d->process->processId(),
                                        msg.value("retained").toBool());
    } else if (op == "decision" && doc->m_deciding) {
        doc->m_deciding = false;
        emit doc->closeDecided(msg.value("accepted").toBool());
    } else if (op == "step") {
        doc->stepFile(msg.value("direction").toInt());
    } else if (op == "associated") {
        if (!doc->m_reader->openEntryWithSystem(doc->m_source.session, doc->m_source.entry,
                                                doc->m_expectedIdentity))
            send({{"op", "unavailable"}, {"id", id}});
    } else if (op == "write" && !doc->m_writing) {
        const auto target = msg.value("target").toString();
        const auto draft = msg.value("draft").toString();
        const bool save = target.isEmpty();
        auto &workspace = doc->m_source.workspace;
        // Only the basename of a closed draft inside this document's workspace
        // may replace the archive entry. Identity and session checks stay in the reader.
        const QFileInfo file(workspace ? workspace->filePath(draft) : QString{});
        if (!doc->fileAvailable() || (save && (draft.isEmpty() || !doc->m_source.writable)) ||
            (!draft.isEmpty() &&
             (!doc->writable() || !workspace || !draft.startsWith("xdzip-text-") ||
              draft != file.fileName() || draft.contains(':') || !file.isFile() ||
              file.isSymLink() ||
              file.canonicalPath() != QDir(workspace->path()).canonicalPath()))) {
            doc->taskFinished(save, false, qtTrId("entryView.sourceChanged"));
            return;
        }
        doc->m_remoteDraft = draft.isEmpty() ? QString{} : file.absoluteFilePath();
        doc->m_writing = true;
        doc->m_reader->writeEntryDocument(doc, target, !save);
    } else if (op == "page") {
        requestPage(doc, msg);
    } else if (op == "displayed" || op == "cancelPage") {
        auto *page = doc->m_pendingPage.data();
        if (!page || page->m_remotePage != msg.value("serial").toInt())
            return;
        if (op == "displayed" && !page->m_loading && !page->m_source.previewSide) {
            doc->m_source = std::move(page->m_source);
            doc->m_file = doc->m_originalFile = page->m_originalFile;
            doc->m_archivePaths = std::move(page->m_archivePaths);
            doc->m_archiveIdentities = std::move(page->m_archiveIdentities);
            doc->m_imageIndex = doc->m_displayedImage = page->m_imageIndex;
            emit doc->pageChanged();
            emit doc->sequenceChanged();
        }
        doc->cancelImage();
    }
}

struct ViewerClient::State {
    QQmlApplicationEngine &engine;
    ViewerProcesses::WindowObserver observer;
    QLocalSocket socket;
    QPointer<QObject> host;
    QHash<QString, QPointer<EntryViewDocument>> documents;
    QHash<QString, QVariantMap> state;
    explicit State(QQmlApplicationEngine &e, ViewerProcesses::WindowObserver callback)
        : engine(e), observer(std::move(callback)) {}
};

ViewerClient::ViewerClient(QQmlApplicationEngine &engine, ViewerProcesses::WindowObserver observer)
    : d(std::make_unique<State>(engine, std::move(observer))) {}

ViewerClient::~ViewerClient() {
    disconnect(&d->socket, nullptr, this, nullptr);
    d->socket.abort();
    delete d->host.data();
}

int ViewerClient::run() {
    const auto endpoint = qEnvironmentVariable(Endpoint);
    const auto token = qEnvironmentVariable(Token);
    qunsetenv(Endpoint);
    qunsetenv(Token);
    if (endpoint.isEmpty() || token.isEmpty())
        return 2;
    auto *socket = &d->socket;
    socket->setReadBufferSize(MaxFrame + 1);
    connect(socket, &QLocalSocket::disconnected, this, [] { QCoreApplication::quit(); });
    connect(socket, &QLocalSocket::errorOccurred, this, [] { QCoreApplication::quit(); });
    connect(socket, &QLocalSocket::connected, this, [this, token] {
        send({{"op", "hello"}, {"token", token}, {"pid", QCoreApplication::applicationPid()}});
    });
    connect(socket, &QLocalSocket::readyRead, this, [this, socket] {
        readMessages(socket, [this](const QVariantMap &msg) {
            receive(msg);
            return true;
        });
    });
    QTimer::singleShot(StartupMs, this, [this] {
        if (!d->host)
            QCoreApplication::quit();
    });
    QTimer::singleShot(0, this, [socket, endpoint] { socket->connectToServer(endpoint); });
    return QCoreApplication::exec();
}

void ViewerClient::send(const QVariantMap &msg) {
    if (!transmit(&d->socket, frame(msg)))
        QCoreApplication::quit();
}

void ViewerClient::write(EntryViewDocument *doc, const QString &target) {
    doc->m_busy = true;
    doc->m_message.clear();
    emit doc->changed();
    send({{"op", "write"},
          {"id", doc->m_viewKey},
          {"target", target},
          {"draft", doc->m_draft ? QFileInfo(doc->m_draft->fileName()).fileName() : QString{}}});
}

void ViewerClient::associated(EntryViewDocument *doc) {
    send({{"op", "associated"}, {"id", doc->m_viewKey}});
}

void ViewerClient::requestPage(EntryViewDocument *doc, EntryViewDocument *page, int index) {
    page->m_client = this;
    page->m_viewKey = doc->m_viewKey;
    page->m_remotePage = ++doc->m_remotePage;
    send({{"op", "page"},
          {"id", doc->m_viewKey},
          {"serial", page->m_remotePage},
          {"index", index},
          {"side", page->m_source.previewSide}});
}

void ViewerClient::pageDisplayed(EntryViewDocument *doc) {
    send({{"op", "displayed"}, {"id", doc->m_viewKey}, {"serial", doc->m_remotePage}});
}

void ViewerClient::close(EntryViewDocument *doc) {
    if (doc->m_auxiliary) {
        send({{"op", "cancelPage"}, {"id", doc->m_viewKey}, {"serial", doc->m_remotePage}});
        return;
    }
    d->documents.remove(doc->m_viewKey);
    // QTemporaryFile can retain a native handle after close(). Release both
    // handles before the browser removes the document's private workspace.
    doc->m_draft.reset();
    doc->m_savedCopy.reset();
    d->state.remove(doc->m_viewKey);
    send({{"op", "closed"}, {"id", doc->m_viewKey}});
}

void ViewerClient::open(const QVariantMap &msg) {
    const auto id = msg.value("id").toString();
    EntryViewDocument::Source source;
    source.name = msg.value("name").toString();
    source.path = msg.value("path").toString();
    source.archive = msg.value("archive").toString();
    source.text = msg.value("text").toBool();
    source.images = msg.value("images").toBool();
    source.builtInOnly = msg.value("builtin").toBool();
    source.smallText = msg.value("small").toBool();
    source.hexOnly = msg.value("hex").toBool();
    source.hit = msg.value("hit").toMap();
    source.writable = msg.value("writable").toBool();
    auto *doc = new EntryViewDocument(nullptr, std::move(source));
    doc->setParent(this);
    doc->m_client = this;
    doc->m_viewKey = id;
    d->documents.insert(id, doc);
    connect(doc, &EntryViewDocument::changed, this, [this, doc, id] {
        const QVariantMap state{{"op", "state"},
                                {"id", id},
                                {"dirty", doc->dirty()},
                                {"editable", doc->m_editable},
                                {"loading", doc->loading()},
                                {"content", doc->contentReady()},
                                {"busy", doc->busy()}};
        if (d->state.value(id) != state) {
            d->state[id] = state;
            send(state);
        }
    });
    connect(doc, &EntryViewDocument::closeDecided, this, [this, doc, id](bool accepted) {
        if (!doc->m_deciding)
            return;
        doc->m_deciding = false;
        if (accepted && doc->m_window)
            doc->m_window->contentItem()->setEnabled(false);
        send({{"op", "decision"}, {"id", id}, {"accepted", accepted}});
    });
    const auto attachStarted = xdzip::editorTimeUs();
    auto *reserved = qvariant_cast<QQuickWindow *>(d->host->property("reserved"));
    const bool prepared = reserved && reserved->isSceneGraphInitialized();
    if (!QMetaObject::invokeMethod(d->host, "attach", Q_ARG(EntryViewDocument *, doc)) ||
        !doc->m_window) {
        QCoreApplication::exit(3);
        return;
    }
    const auto attached = xdzip::editorTimeUs();
    auto *window = doc->m_window.data();
    const bool retained = prepared && window == reserved;
    connect(
        doc, &EntryViewDocument::ready, this,
        [this, doc, window, id, retained, attachStarted, attached](bool internal) {
            send({{"op", "loaded"},
                  {"id", id},
                  {"internal", internal},
                  {"attachUs", attached - attachStarted},
                  {"loadUs", xdzip::editorTimeUs() - attached}});
            if (!internal)
                return;
            // Count only a swap synchronized after the body was installed, never
            // an in-flight placeholder or an empty, pre-rendered frame.
            connect(
                window, &QQuickWindow::afterSynchronizing, doc,
                [this, doc, window, id, retained] {
                    connect(
                        window, &QQuickWindow::frameSwapped, doc,
                        [this, id, retained] {
                            send({{"op", "presented"}, {"id", id}, {"retained", retained}});
                        },
                        static_cast<Qt::ConnectionType>(Qt::QueuedConnection |
                                                        Qt::SingleShotConnection));
                },
                static_cast<Qt::ConnectionType>(Qt::DirectConnection | Qt::SingleShotConnection));
            window->update();
        },
        Qt::SingleShotConnection);
    if (d->observer)
        d->observer(doc, window);
}

void ViewerClient::receive(const QVariantMap &msg) {
    const auto op = msg.value("op").toString();
    if (op == "appearance") {
        auto *settings =
            d->engine.singletonInstance<UiPreferences *>("Xdzip.Settings", "AppSettings");
        const auto language = msg.value("language").toString();
        if (settings->activeLanguage() != language && initializeUiText(language)) {
            emit settings->savedChanged();
            d->engine.retranslate();
        }
        settings->preview(msg.value("dark").toBool() ? "dark" : "light",
                          msg.value("scale").toDouble());
        settings->syncViewerAccent(msg.value("accent").toString());
        return;
    }
    if ((op == "warm" || op == "start") && !d->host) {
        const auto started = xdzip::editorTimeUs();
        EntryViewDocument::Source source;
        source.images = QCoreApplication::arguments().at(1) == ImageRole;
        source.text = !source.images;
        source.name = source.images ? "standby.png" : "standby.txt";
        auto *placeholder = new EntryViewDocument(nullptr, std::move(source));
        placeholder->setParent(this);
        placeholder->m_loading = false;
        d->engine.setInitialProperties({{"placeholder", QVariant::fromValue(placeholder)}});
        d->engine.load(QUrl("qrc:/xdzip/ui/ViewerHost.qml"));
        d->host = d->engine.rootObjects().value(0);
        if (!d->host) {
            QCoreApplication::exit(3);
            return;
        }
        if (op == "warm") {
            QMetaObject::invokeMethod(d->host, "prepare");
            auto *window = qvariant_cast<QQuickWindow *>(d->host->property("reserved"));
            const auto render = xdzip::editorTimeUs();
            PopupPresentation::prepareViewerGraphics(
                window, [this, started, render](bool rendered) {
                    send({{"op", "ready"},
                          {"rendered", rendered},
                          {"qmlUs", render - started},
                          {"renderUs", xdzip::editorTimeUs() - render}});
                });
        } else {
            send({{"op", "ready"}, {"qmlUs", xdzip::editorTimeUs() - started}});
        }
        return;
    }
    if (op == "open" && d->host) {
        open(msg);
        return;
    }
    auto *doc = d->documents.value(msg.value("id").toString()).data();
    if (!doc)
        return;
    if (op == "access") {
        doc->m_writeAllowed = msg.value("save").toBool();
        doc->m_undoNotice = msg.value("undoNotice").toString();
        doc->m_navigationAllowed = msg.value("navigate").toBool();
        doc->m_readerBusy = msg.value("busy").toBool();
        if (!doc->m_navigationAllowed && !doc->m_sequence.isEmpty()) {
            doc->cancelImage();
            doc->clearPreviews();
            doc->m_sequence.clear();
            doc->m_imagePending = false;
            doc->m_displayedImage = doc->m_imageIndex = -1;
            emit doc->sequenceChanged();
        } else if (!doc->m_readerBusy) {
            doc->scheduleImage();
        }
        emit doc->changed();
    } else if (op == "data" || op == "pageData") {
        if (op == "pageData") {
            doc = doc->m_pendingPage.data();
            if (!doc || doc->m_remotePage != msg.value("serial").toInt())
                return;
        } else {
            doc->m_workspacePath = msg.value("workspace").toString();
            doc->m_comicKey = msg.value("comic").toString();
            doc->m_textKey = msg.value("textKey").toString();
            const auto pages = msg.value("pages").toList();
            for (const auto &item : pages) {
                const auto page = item.toMap();
                doc->m_sequence.append({QString::number(doc->imageCount() + 1),
                                        page.value("path").toString(),
                                        page.value("encrypted").toBool()});
            }
            doc->m_imageIndex = doc->m_displayedImage = msg.value("index", -1).toInt();
            emit doc->sequenceChanged();
        }
        doc->m_file = doc->m_originalFile = msg.value("file").toString();
        if (doc->m_file.isEmpty())
            doc->failLoading(msg.value("error").toString());
        else
            doc->load();
    } else if (op == "written") {
        doc->taskFinished(msg.value("save").toBool(), msg.value("success").toBool(),
                          msg.value("error").toString());
    } else if (op == "closeIfClean") {
        doc->closeIfClean();
    } else if (op == "stepUnavailable") {
        doc->stepUnavailable();
    } else if (op == "unavailable") {
        doc->m_message = qtTrId("entryView.sourceChanged");
        emit doc->changed();
    } else if (op == "raise") {
        doc->raise();
    } else if (op == "decide") {
        doc->m_deciding = true;
        if (doc->dirty())
            doc->raise();
        doc->requestCloseDecision();
    } else if (op == "finish" || op == "resume") {
        if (doc->m_window)
            doc->m_window->contentItem()->setEnabled(true);
        if (op == "finish")
            doc->finalizeClose();
    }
}
