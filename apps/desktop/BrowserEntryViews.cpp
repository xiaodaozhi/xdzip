#include "BrowserController.h"
#include "PrivateCache.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QFileInfo>
#include <QStandardPaths>

bool BrowserController::submitEntryOpen(const QString &session, const QString &entry,
                                        std::optional<EntryViewDocument::Source> view,
                                        const QString &identity, std::optional<NestedFile> nested,
                                        EntryViewDocument *page) {
    if (!m_ready || m_closing || m_browsingDetached || m_busy || taskStarting() ||
        archiveMutationPending() || session != m_session || !entry.toULongLong())
        return false;
    QPointer<EntryViewDocument> document = page;
    if (view) {
        document = new EntryViewDocument(this, std::move(*view));
        emit entryViewOpening(document);
        if (!document || !document->m_current->load())
            return true;
    }
    auto cache =
        m_temporaryCacheOverride.isEmpty()
            ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + "/opened-files"
            : m_temporaryCacheOverride;
    const auto reportCacheFailure = [this, document, &nested] {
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
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::OpenEntry;
    if (document && document->imageView() && !page) {
        command.kind = xdzip::reader::CommandKind::OpenImage;
        command.all = m_title.endsWith(".cbz", Qt::CaseInsensitive);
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
    submitPrepared(std::move(command), std::move(request));
    return true;
}
bool BrowserController::openEntryWithSystem(const QString &session, const QString &entry,
                                            const QString &identity) {
    return submitEntryOpen(session, entry, std::nullopt, identity);
}
bool BrowserController::canWriteEntry(const QString &session) const {
    return m_ready && m_updateAllowed && !m_browsingDetached && !m_busy && !m_closing &&
           !archiveMutationPending() && session == m_session;
}
QList<EntryViewDocument *> BrowserController::entryDocuments() const {
    return findChildren<EntryViewDocument *>(Qt::FindDirectChildrenOnly);
}
bool BrowserController::writeEntryDocument(EntryViewDocument *document, const QString &target,
                                           bool overwrite) {
    const bool save = target.isEmpty();
    const auto &source = document->m_source;
    if (m_busy || m_closing || archiveMutationPending() ||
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
        command.path = document->m_draft->fileName().toStdString();
        command.target_identity = document->m_expectedIdentity.toStdString();
        request.kind = RequestKind::ArchiveEdit;
        m_updateLocation = m_location;
        m_updateSort = m_sort;
    } else {
        command.kind = xdzip::reader::CommandKind::ExportEntryContent;
        command.path = target.toStdString();
        command.inputs.push_back(
            (document->m_draft ? document->m_draft->fileName() : document->m_file).toStdString());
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
    document->m_file = document->m_originalFile = path;
    document->m_archivePaths = std::move(paths);
    document->m_archiveIdentities = std::move(identities);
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
    const auto open = m_entryReadTasks.take(task);
    if (open.nested && m_session == open.nested->parentSession && !succeeded) {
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
        document->taskFinished(save, succeeded, error, replacement, identity);
}
