#include "BrowserController.h"
#include "PrivateCache.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QFileInfo>
#include <QStandardPaths>

bool BrowserController::submitEntryOpen(const QString &session, const QString &entry,
                                        std::optional<EntryViewDocument::Source> view,
                                        const QString &identity) {
    if (!m_ready || m_closing || m_browsingDetached || m_busy || taskStarting() ||
        archiveMutationPending() || session != m_session || !entry.toULongLong())
        return false;
    auto cache =
        m_temporaryCacheOverride.isEmpty()
            ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + "/opened-files"
            : m_temporaryCacheOverride;
    if (!preparePrivateCache(cache)) {
        m_message = explain("output_io");
        emit changed();
        return false;
    }
    if (view) {
        view->workspace = std::make_shared<QTemporaryDir>(cache + QStringLiteral("/viewer-XXXXXX"));
        if (!view->workspace->isValid() || !preparePrivateCache(view->workspace->path())) {
            m_message = explain("output_io");
            emit changed();
            return false;
        }
        cache = view->workspace->path();
    }
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::OpenEntry;
    command.session = session.toULongLong();
    command.offset = entry.toULongLong();
    command.path = cache.toStdString();
    command.target_identity = identity.toStdString();
    m_extractionIntent = {{"archive", m_title}};
    Result request;
    request.kind = RequestKind::Extraction;
    request.taskSession = command.session;
    request.entryView = std::move(view);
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
    if (m_result.entryView)
        m_entryReadTasks.insert(task, *m_result.entryView);
    if (m_result.entryDocument)
        m_entryWriteTasks.insert(task, {m_result.entryDocument, m_result.entrySave});
}
bool BrowserController::finishEntryOpen(quint64 task, const QString &path, QStringList paths,
                                        QStringList identities) {
    const auto it = m_entryReadTasks.find(task);
    if (it == m_entryReadTasks.end())
        return false;
    const auto source = *it;
    m_entryReadTasks.erase(it);
    if (m_closing || m_browsingDetached || m_session != source.session)
        return true;
    auto *document = new EntryViewDocument(this, source, path);
    document->m_archivePaths = std::move(paths);
    document->m_archiveIdentities = std::move(identities);
    connect(
        document, &EntryViewDocument::ready, this, [this, document, task, source](bool internal) {
            if (m_closing || m_browsingDetached || m_session != source.session || !internal) {
                if (!m_closing && !m_browsingDetached && m_session == source.session && !internal) {
                    if (auto it = m_tasks.find(task); it != m_tasks.end())
                        it->insert("openAccepted", true);
                    QTimer::singleShot(0, this,
                                       [this, session = source.session, entry = source.entry] {
                                           openEntryWithSystem(session, entry);
                                       });
                    emit tasksChanged();
                }
                document->deleteLater();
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
    m_entryReadTasks.remove(task);
    const auto [document, save] = m_entryWriteTasks.take(task);
    if (document)
        document->taskFinished(save, succeeded, error, replacement, identity);
}
