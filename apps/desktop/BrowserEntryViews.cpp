#include "ArchiveCredentials.h"
#include "BrowserController.h"
#include "EditorLatency.h"
#include "NativeDialogPolicy.h"
#include "PrivateCache.h"
#include "TaskBook.h"
#include "UiBackground.h"
#include "ViewerProcesses.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QFileDialog>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QStandardPaths>
#include <QUuid>

bool BrowserController::separateViewers() const {
    return ViewerProcesses::instance() != nullptr;
}
void BrowserController::prepareViewers() {
    if (auto *viewers = ViewerProcesses::instance())
        viewers->prepare();
}
void BrowserController::presentEntry(EntryViewDocument *document) {
    if (auto *viewers = ViewerProcesses::instance())
        viewers->open(document);
    else
        emit entryViewOpening(document);
}

bool BrowserController::submitEntryOpen(const QString &session, const QString &entry,
                                        std::optional<EntryViewDocument::Source> view,
                                        const QString &identity, std::optional<NestedFile> nested,
                                        EntryViewDocument *page, EntryViewDocument *previous) {
    if (!m_ready || m_closing || m_browsingDetached || m_busy || taskStarting() ||
        archiveMutationPending() || session != m_session || !entry.toULongLong())
        return false;
    QPointer<EntryViewDocument> document = page;
    // Start short reads before constructing the window. Results are delivered
    // through the event loop, after the viewer has attached its document.
    const bool overlap = view && view->smallText;
    if (overlap)
        xdzip::traceEditorStage(u"open.prepare.begin");
    if (view) {
        document = new EntryViewDocument(this, std::move(*view));
        document->m_listQuery = m_pageQuery;
        for (const auto row : m_model.cachedRows()) {
            if (m_model.rowAt(row)->id == entry) {
                document->m_listRow = row;
                break;
            }
        }
        if (previous)
            connect(
                document, &EntryViewDocument::ready, previous,
                [this, next = document.data(), previous](bool internal) {
                    if (internal && next->contentReady() && next->m_listQuery == m_pageQuery &&
                        next->m_source.session == m_session && !m_closing && !m_browsingDetached)
                        previous->closeIfClean();
                },
                Qt::SingleShotConnection);
        if (!overlap)
            presentEntry(document);
        if (!document || !document->m_current->load())
            return true;
    }
    auto cache =
        m_temporaryCacheOverride.isEmpty()
            ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + "/opened-files"
            : m_temporaryCacheOverride;
    const auto reportCacheFailure = [this, document, &nested, overlap] {
        if (overlap && document)
            presentEntry(document);
        m_message = explain("output_io");
        if (nested)
            m_toolbarError = m_message;
        if (document)
            document->failLoading(m_message);
        emit changed();
        return false;
    };
    if (!preparePrivateCache(cache))
        return reportCacheFailure();
    if (document) {
        auto workspace = std::make_shared<QTemporaryDir>(cache + QStringLiteral("/viewer-XXXXXX"));
        if (!workspace->isValid() || !preparePrivateCache(workspace->path()))
            return reportCacheFailure();
        cache = workspace->path();
        document->m_source.workspace = std::move(workspace);
    }
    // Only a nested archive consumed by this runtime has a known last reader.
    // Separate windows and associated programs can outlive this controller.
    if (nested && !nested->separate && ArchiveCredentials::privateMode()) {
        if (!m_privateNested) {
            auto workspace =
                std::make_unique<QTemporaryDir>(cache + QStringLiteral("/viewer-XXXXXX"));
            if (!workspace->isValid() || !preparePrivateCache(workspace->path()))
                return reportCacheFailure();
            m_privateNested = std::move(workspace);
        }
        cache = m_privateNested->path();
    }
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::OpenEntry;
    const bool markdown =
        document && (document->documentKind() == "md" || document->documentKind() == "markdown");
    if (document && (document->imageView() || markdown) && !page) {
        command.kind = xdzip::reader::CommandKind::OpenImage;
        command.all = markdown || m_title.endsWith(".cbz", Qt::CaseInsensitive);
    }
    command.session = session.toULongLong();
    command.offset = entry.toULongLong();
    command.path = cache.toStdString();
    command.target_identity = identity.toStdString();
    m_extractionIntent = {{"archive", m_title}};
    Result request;
    request.kind = requestKind(command.kind);
    request.taskSession = command.session;
    if (document)
        request.entryView = EntryOpen{document, document->m_source.workspace, {}};
    else if (nested)
        request.entryView = EntryOpen{{}, {}, std::move(nested)};
    else {
        request.externalEntry = entry;
        QStringList trail;
        for (const auto &parent : m_parents)
            trail.append(parent.title);
        trail.append(m_title);
        for (int i : m_model.cachedRows())
            if (m_model.rowAt(i)->id == entry) {
                trail.append(m_model.rowAt(i)->path);
                break;
            }
        request.externalLabel = trail.join(" / ");
    }
    submitPrepared(std::move(command), std::move(request));
    if (overlap && document) {
        xdzip::traceEditorStage(u"open.prepare.end");
        presentEntry(document);
    }
    return true;
}
bool BrowserController::openEntryWithSystem(const QString &session, const QString &entry,
                                            const QString &identity) {
    return submitEntryOpen(session, entry, std::nullopt, identity);
}
bool BrowserController::canWriteEntry(const QString &session) const {
    return canEditEntries() && session == m_session;
}
QList<EntryViewDocument *> BrowserController::entryDocuments() const {
    return findChildren<EntryViewDocument *>(Qt::FindDirectChildrenOnly);
}
EntryViewDocument *BrowserController::createEditorPlaceholder(QObject *owner) {
    // This window has no source or task and must stay outside the live document list.
    if (!owner || owner == this)
        return nullptr;
    EntryViewDocument::Source source;
    source.text = true;
    auto *document = new EntryViewDocument(this, std::move(source));
    document->setParent(owner);
    disconnect(this, &BrowserController::changed, document, &EntryViewDocument::updateSource);
    document->m_loading = false;
    return document;
}
bool BrowserController::writeEntryDocument(EntryViewDocument *document, const QString &target,
                                           bool overwrite) {
    const bool save = target.isEmpty();
    const auto &source = document->m_source;
    const auto draft = document->m_draft ? document->m_draft->fileName() : document->m_remoteDraft;
    if ((save && draft.isEmpty()) || m_busy || m_closing || archiveMutationPending() ||
        (save && (!canWriteEntry(source.session) || source.archive != m_sourcePath))) {
        document->taskFinished(save, false, qtTrId("entryView.sourceChanged"));
        return false;
    }
    xdzip::reader::Command command{};
    command.session = save ? m_session.toULongLong() : source.session.toULongLong();
    Result request;
    request.taskSession = command.session;
    request.entryDocument = document;
    request.entrySave = save;
    if (save) {
        command.kind = xdzip::reader::CommandKind::ReplaceEntryText;
        command.offset = source.entry.toULongLong();
        command.path = draft.toStdString();
        command.target_identity = document->m_expectedIdentity.toStdString();
        request.kind = RequestKind::ArchiveEdit;
        m_updateLocation = m_location;
        m_updateSort = m_sort;
    } else {
        command.kind = xdzip::reader::CommandKind::ExportEntryContent;
        command.path = target.toStdString();
        command.inputs.push_back((draft.isEmpty() ? document->m_file : draft).toStdString());
        command.inputs.push_back(document->m_originalFile.toStdString());
        for (const auto &path : document->m_archivePaths)
            command.inputs.push_back(path.toStdString());
        for (const auto &identity : document->m_archiveIdentities)
            command.selectors.push_back(identity.toStdString());
        command.conflict = overwrite ? 3 : 0;
        request.kind = RequestKind::EntryExport;
    }
    m_extractionIntent = {{"archive", m_title}, {"target", target}};
    document->m_busy = true;
    document->m_message.clear();
    emit document->changed();
    submitPrepared(std::move(command), std::move(request));
    return true;
}
void BrowserController::trackEntryTask(quint64 task) {
    if (m_tasks.value(task).value("terminal").toBool())
        return;
    if (!m_result.externalEntry.isEmpty() && !m_externalReads.contains(task)) {
        ExternalCopy copy;
        copy.session = QString::number(m_result.taskSession);
        copy.entry = m_result.externalEntry;
        copy.label = m_result.externalLabel;
        m_externalReads.insert(task, copy);
    }
    if (!m_result.externalWrite.isEmpty())
        m_externalWrites.insert(task, m_result.externalWrite);
    if (m_result.entryView && !m_entryReadTasks.contains(task)) {
        m_entryReadTasks.insert(task, *m_result.entryView);
        if (!m_result.entryView->document && !m_result.entryView->nested)
            cancelTask(QString::number(task));
    }
    if (m_result.entryDocument)
        m_entryWriteTasks.insert(task, {m_result.entryDocument, m_result.entrySave});
}
void BrowserController::cancelEntryOpen(EntryViewDocument *document) {
    if (m_result.entryView && m_result.entryView->document == document) {
        m_result.entryView->document.clear();
        if (m_waiting) {
            m_result.entryView.reset();
            cancel();
            return;
        }
    }
    for (auto it = m_entryReadTasks.begin(); it != m_entryReadTasks.end(); ++it) {
        if (it->document != document)
            continue;
        it->document.clear();
        cancelTask(QString::number(it.key()));
        return;
    }
}
bool BrowserController::finishEntryOpen(quint64 task, const QString &path, QStringList paths,
                                        QStringList identities) {
    const auto it = m_entryReadTasks.find(task);
    if (it == m_entryReadTasks.end())
        return false;
    const auto open = *it;
    m_entryReadTasks.erase(it);
    if (open.nested) {
        // An archive entry is never handed to the OS, including on a stale or failed open.
        auto &state = m_tasks[task];
        state.remove("openPath");
        state.insert("openAccepted", true);
        m_hiddenFinishedTasks.insert(task);
        const auto file = *open.nested;
        QTimer::singleShot(0, this, [this, file, path] {
            if (m_closing || m_browsingDetached || !m_ready || m_session != file.parentSession ||
                m_pageQuery != file.query || m_nestedFile)
                return;
            if (file.separate) {
                const QFileInfo output(path);
                if (output.isFile() && !output.isSymLink())
                    requestOpen(path);
                else {
                    m_toolbarError = qtTrId("error.temporaryFileExpired");
                    emit changed();
                }
                return;
            }
            m_nestedFile = file;
            m_nestedFile->path = path;
            // Task completion can precede its registration acknowledgement.
            if (!taskStarting())
                openNestedFile();
        });
        return true;
    }
    auto *document = open.document.data();
    if (!document) {
        m_tasks[task].remove("openPath");
        return true;
    }
    const auto session = document->m_source.session;
    if (m_closing || m_browsingDetached || m_session != session) {
        document->failLoading(qtTrId("entryView.sourceChanged"));
        return true;
    }
    if (document->m_source.smallText)
        xdzip::traceEditorStage(u"archive.delivered");
    document->m_file = document->m_originalFile = path;
    document->m_archivePaths = std::move(paths);
    document->m_archiveIdentities = std::move(identities);
    document->identifyReadingSource();
    if (document->m_auxiliary) {
        m_tasks[task].remove("openPath");
        m_tasks[task].insert("openAccepted", true);
        m_hiddenFinishedTasks.insert(task);
        document->load();
        return true;
    }
    connect(
        document, &EntryViewDocument::ready, this, [this, document, task, session](bool internal) {
            const bool sourceActive = !m_closing && !m_browsingDetached && m_session == session;
            if (!sourceActive || !internal) {
                if (sourceActive) {
                    if (auto it = m_tasks.find(task); it != m_tasks.end())
                        it->insert("openAccepted", true);
                    QTimer::singleShot(0, this, [this, session, entry = document->m_source.entry] {
                        openEntryWithSystem(session, entry);
                    });
                    emit tasksChanged();
                }
                if (document->presented())
                    document->finalizeClose();
                else
                    document->editorClosed();
                return;
            }
            if (auto it = m_tasks.find(task); it != m_tasks.end()) {
                it->insert("openAccepted", true);
                emit tasksChanged();
            }
            emit entryViewReady(document);
        });
    document->load();
    return true;
}
void BrowserController::finishEntryTask(quint64 task, bool succeeded, const QString &error,
                                        quint64 replacement, const QString &identity) {
    m_externalReads.remove(task);
    if (m_externalWrites.contains(task))
        externalFinished(m_externalWrites.take(task), succeeded, replacement, identity);
    const auto open = m_entryReadTasks.take(task);
    if (open.nested && m_session == open.nested->parentSession && !succeeded) {
        abortVisit();
        m_tasks[task].remove("openPath");
        m_toolbarError = error.isEmpty() ? qtTrId("entryView.readFailed") : error;
        emit changed();
    }
    if (open.document && open.document->m_auxiliary)
        m_hiddenFinishedTasks.insert(task);
    if (open.document)
        open.document->failLoading(error.isEmpty() ? qtTrId("entryView.readFailed") : error);
    const auto [document, save] = m_entryWriteTasks.take(task);
    if (document)
        document->taskFinished(save, succeeded, error, m_parents.isEmpty() ? replacement : 0,
                               identity);
}

static QString externalFingerprint(const QString &path) {
    const auto encoded = path.toUtf8();
    const auto digest =
        xdzip::reader::external_digest(rust::Str(encoded.constData(), encoded.size()));
    return QString::fromLatin1(digest.data(), qsizetype(digest.size()));
}
static QStringList externalStamps(const QStringList &paths) {
    QStringList result;
    for (const auto &path : paths)
        result.append(TaskBook::stamp(path));
    return result;
}
void BrowserController::watchExternal(quint64 task, ExternalCopy copy) {
    const auto path = copy.path;
    m_preparingExternal.insert(task);
    copy.stamps = externalStamps(copy.paths);
    if (copy.session == m_session && copy.paths.size() == 1 && !m_openStamp.isEmpty())
        copy.stamps[0] = m_openStamp;
    // Establish the baseline before the associated application can change the copy.
    xdzip::runForUi(
        this, [path] { return externalFingerprint(path); },
        [this, task, path, copy = std::move(copy)](const QString &hash) mutable {
            m_preparingExternal.remove(task);
            if (m_closing || m_browsingDetached ||
                m_tasks.value(task).value("openPath").toString() != path)
                return;
            if (!hash.isEmpty() && !copy.paths.isEmpty() &&
                copy.paths.size() == copy.identities.size()) {
                copy.saved = copy.current = hash;
                auto *timer = new QTimer(this);
                copy.debounce = timer;
                timer->setSingleShot(true);
                timer->setInterval(550);
                auto *watcher = new QFileSystemWatcher(timer);
                // Editors may replace the directory entry and invalidate the file watch.
                watcher->addPath(QFileInfo(path).absolutePath());
                watcher->addPath(path);
                watcher->addPaths(copy.paths);
                timer->start();
                auto schedule = [timer] { timer->start(); };
                connect(watcher, &QFileSystemWatcher::fileChanged, timer, schedule);
                connect(watcher, &QFileSystemWatcher::directoryChanged, timer, schedule);
                connect(timer, &QTimer::timeout, this,
                        [this, path, watcher] { checkExternal(path, watcher); });
                m_externalCopies.insert(path, std::move(copy));
            }
            openTemporaryOutput(task);
        });
}
void BrowserController::checkExternal(const QString &path, QFileSystemWatcher *watcher) {
    auto it = m_externalCopies.find(path);
    if (it == m_externalCopies.end() || it->writing || m_closing)
        return;
    if (it->checking) {
        it->rescan = true;
        return;
    }
    it->checking = true;
    xdzip::runForUi(
        watcher, [path] { return externalFingerprint(path); },
        [this, path, watcher](const QString &hash) {
            auto it = m_externalCopies.find(path);
            if (it == m_externalCopies.end() || m_closing)
                return;
            it->checking = false;
            if (it->writing)
                return;
            if (std::exchange(it->rescan, false) || it->debounce->isActive()) {
                it->debounce->start();
                return;
            }
            if (!hash.isEmpty() && !watcher->files().contains(path))
                watcher->addPath(path);
            const auto stamps = externalStamps(it->paths);
            bool changedSource = stamps != it->stamps;
            for (int i = 0; i < stamps.size(); ++i) {
                if (!stamps[i].startsWith(it->identities[i] + ":"))
                    changedSource = true;
                if (!stamps[i].isEmpty() && !watcher->files().contains(it->paths[i]))
                    watcher->addPath(it->paths[i]);
            }
            if (hash == it->current && it->sourceChanged == changedSource)
                return;
            it->sourceChanged = changedSource;
            it->current = hash;
            it->token =
                hash.isEmpty() || ((!changedSource || it->acknowledged) && hash == it->saved)
                    ? QString{}
                    : QUuid::createUuid().toString(QUuid::WithoutBraces);
            emit externalChangeChanged();
        });
}
QVariantMap BrowserController::externalChange() const {
    for (const auto &copy : m_externalCopies) {
        if (!copy.token.isEmpty() && !copy.writing)
            return {{"token", copy.token},
                    {"external", true},
                    {"sourceChanged", copy.sourceChanged},
                    {"copyChanged", copy.current != copy.saved},
                    {"name", copy.label},
                    {"session", copy.session},
                    {"path", copy.path}};
    }
    return {};
}
bool BrowserController::resolveExternal(const QString &token, int action, QWindow *owner) {
    if (token.isEmpty() || action < 0 || action > 2)
        return false;
    auto it = std::find_if(m_externalCopies.begin(), m_externalCopies.end(),
                           [&](const ExternalCopy &copy) { return copy.token == token; });
    if (it == m_externalCopies.end() || it->writing)
        return false;
    const auto copy = it.value();
    if (action == 0) {
        // Ignoring a revision also dismisses source-only notifications for that
        // revision. A later editor save still compares against the original version.
        it->acknowledged = true;
        it->saved = copy.current;
        it->token.clear();
        emit externalChangeChanged();
        return true;
    }
    if (m_busy || m_closing || archiveMutationPending())
        return false;
    xdzip::reader::Command command{};
    command.session = copy.session.toULongLong();
    Result request;
    request.taskSession = command.session;
    request.externalWrite = copy.path;
    if (action == 1) {
        if (copy.sourceChanged || copy.current == copy.saved || !canWriteEntry(copy.session) ||
            externalStamps(copy.paths) != copy.stamps) {
            it->debounce->start();
            return false;
        }
        command.kind = xdzip::reader::CommandKind::ReplaceEntryText;
        command.offset = copy.entry.toULongLong();
        command.path = copy.path.toStdString();
        command.target_identity = copy.identities.first().toStdString();
        command.all = true;
        command.text = copy.current.toStdString();
        request.kind = RequestKind::ArchiveEdit;
        request.entrySave = true;
    } else {
        QFileDialog dialog;
        dialog.setAcceptMode(QFileDialog::AcceptSave);
        dialog.setFileMode(QFileDialog::AnyFile);
        dialog.setWindowTitle(qtTrId("entryView.export"));
        dialog.selectFile(QFileInfo(copy.path).fileName());
        if (!execOwnedFileDialog(dialog, owner) || dialog.selectedFiles().isEmpty() || m_busy ||
            m_closing)
            return false;
        command.kind = xdzip::reader::CommandKind::ExportEntryContent;
        command.path = dialog.selectedFiles().first().toStdString();
        command.inputs.push_back(copy.path.toStdString());
        command.inputs.push_back(copy.path.toStdString());
        for (const auto &path : copy.paths)
            command.inputs.push_back(path.toStdString());
        for (const auto &id : copy.identities)
            command.selectors.push_back(id.toStdString());
        command.conflict = 3;
        request.kind = RequestKind::EntryExport;
    }
    it = m_externalCopies.find(copy.path);
    if (it == m_externalCopies.end() || it->token != token || it->writing)
        return false;
    it->writing = true;
    it->submitted = copy.current;
    it->token.clear();
    // Check the approved bytes again after the dialog, including for export. The runtime
    // independently verifies replacement bytes and archive identity during commit.
    xdzip::runForUi(
        this, [path = copy.path] { return externalFingerprint(path); },
        [this, copy, action, command = std::move(command),
         request = std::move(request)](const QString &hash) mutable {
            if (m_closing)
                return;
            if (hash != copy.current || m_busy || archiveMutationPending() ||
                (action == 1 &&
                 (!canWriteEntry(copy.session) || externalStamps(copy.paths) != copy.stamps))) {
                externalFinished(copy.path, false, 0, {});
                return;
            }
            if (action == 1) {
                m_updateLocation = m_location;
                m_updateSort = m_sort;
            }
            m_extractionIntent = {{"archive", m_title}};
            submitPrepared(std::move(command), std::move(request));
        });
    emit externalChangeChanged();
    return true;
}
void BrowserController::externalFinished(const QString &path, bool success, quint64 replacement,
                                         const QString &identity) {
    auto it = m_externalCopies.find(path);
    if (it == m_externalCopies.end())
        return;
    it->writing = false;
    if (success) {
        it->acknowledged = true;
        it->saved = it->submitted;
        if (replacement && !identity.isEmpty() && m_parents.isEmpty()) {
            it->entry = QString::number(replacement);
            it->identities[0] = identity;
            it->stamps = externalStamps(it->paths);
            it->sourceChanged = false;
            it->session.clear();
        }
    } else {
        it->token = QUuid::createUuid().toString(QUuid::WithoutBraces);
    }
    if (it->debounce)
        it->debounce->start();
    emit externalChangeChanged();
}
