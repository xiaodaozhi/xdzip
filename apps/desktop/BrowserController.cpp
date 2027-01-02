#include "BrowserController.h"
#include "ArchiveCredentials.h"
#include "ArchiveFormats.h"
#include "ImagePreviewProtocol.h"
#include "NativeDialogPolicy.h"
#include "PreviewImages.h"
#include "PrivateCache.h"
#include "UiBackground.h"
#include "UiText.h"
#include "rust/cxx.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QApplication>
#include <QClipboard>
#include <QDate>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QMimeDatabase>
#include <QPointer>
#include <QProcess>
#include <QPromise>
#include <QRegularExpression>
#include <QSaveFile>
#include <QScopeGuard>
#include <QStandardPaths>
#include <QStorageInfo>
#include <QThreadPool>
#include <QTime>
#include <QUrl>
#include <algorithm>
#include <filesystem>
#include <limits>
#include <utility>
#include <vector>

#ifdef Q_OS_WIN
#include <qt_windows.h>
#include <shlobj.h>
#elif defined(Q_OS_MACOS)
#include "MacArchiveLocation.h"
#elif defined(Q_OS_LINUX)
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#endif

int ArchiveTableModel::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : paged() ? m_pagedCount : static_cast<int>(m_rows.size());
}
int ArchiveTableModel::columnCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : 5;
}
QVariant ArchiveTableModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= rowCount() || index.column() < 0 ||
        index.column() >= 5)
        return {};
    const auto *loaded = rowAt(index.row());
    if (!loaded) {
        if (paged()) {
            int offset = index.row() / 128 * 128;
            while (m_cache.contains(offset))
                ++offset;
            emit pageNeeded(offset);
        }
        if (role == Qt::UserRole + 2)
            return rangeSelected(index.row());
        if (role == Qt::UserRole + 6)
            return false;
        return {};
    }
    const auto &row = *loaded;
    if (role == Qt::UserRole + 7)
        return row.cells;
    if (role == Qt::DisplayRole)
        return row.cells.at(index.column());
    if (role == Qt::UserRole)
        return row.id;
    if (role == Qt::UserRole + 1)
        return row.directory;
    if (role == Qt::UserRole + 2)
        return paged() ? rangeSelected(index.row()) : m_selected.contains(row.id);
    if (role == Qt::UserRole + 3)
        return row.navigable;
    if (role == Qt::UserRole + 4)
        return row.status;
    if (role == Qt::UserRole + 6)
        return true;
    if (role == Qt::UserRole + 5)
        return row.attention;
    return {};
}
QHash<int, QByteArray> ArchiveTableModel::roleNames() const {
    return {{Qt::DisplayRole, "display"},      {Qt::UserRole, "entryId"},
            {Qt::UserRole + 1, "isDirectory"}, {Qt::UserRole + 2, "chosen"},
            {Qt::UserRole + 3, "canNavigate"}, {Qt::UserRole + 4, "entryStatus"},
            {Qt::UserRole + 5, "attention"},   {Qt::UserRole + 6, "canSelect"},
            {Qt::UserRole + 7, "cellValues"}};
}
void ArchiveTableModel::replace(QList<BrowserRow> rows) {
    beginResetModel();
    m_pagedCount = -1;
    m_cache.clear();
    m_cacheOrder.clear();
    m_ranges.clear();
    m_queryIdentity.clear();
    m_rows = std::move(rows);
    ++m_selectionRevision;
    m_selected.clear();
    endResetModel();
}

const BrowserRow *ArchiveTableModel::rowAt(int row) const {
    if (paged()) {
        auto found = m_cache.constFind(row);
        return found == m_cache.cend() ? nullptr : &found.value();
    }
    return row >= 0 && row < m_rows.size() ? &m_rows[row] : nullptr;
}
bool ArchiveTableModel::select(int row) {
    const auto *item = rowAt(row);
    if (!item)
        return false;
    if (paged())
        return setRange(row, row, !rangeSelected(row));
    ++m_selectionRevision;
    if (m_selected.contains(item->id))
        m_selected.remove(item->id);
    else
        m_selected.insert(item->id);
    emit dataChanged(index(row, 0), index(row, 4), {Qt::UserRole + 2});
    return true;
}

bool ArchiveTableModel::isSelected(int row) const {
    const auto *item = rowAt(row);
    return paged() ? rangeSelected(row) : item && m_selected.contains(item->id);
}
void ArchiveTableModel::selectOnly(int row) {
    const auto *item = rowAt(row);
    // A worker-resolved physical ID can be outside the resident page.
    if (!item && (!paged() || row < 0 || row >= rowCount()))
        return;
    if (paged()) {
        m_ranges.clear();
        setRange(row, row, true);
        return;
    }
    ++m_selectionRevision;
    m_selected = {item->id};
    emit dataChanged(index(0, 0), index(rowCount() - 1, 4), {Qt::UserRole + 2});
}
bool ArchiveTableModel::applyRanges(const QList<int> &pairs) {
    if (pairs.size() % 2 || pairs.size() > MaxSelectionRanges * 2)
        return false;
    QList<QPair<int, int>> ranges;
    QSet<QString> selected;
    int last = -1;
    for (int i = 0; i < pairs.size(); i += 2) {
        const int first = pairs[i], end = pairs[i + 1];
        if (first <= last || end < first || end >= rowCount())
            return false;
        if (paged())
            ranges.append({first, end});
        else
            for (int j = first; j <= end; ++j)
                selected.insert(m_rows[j].id);
        last = end;
    }
    m_ranges = std::move(ranges);
    m_selected = std::move(selected);
    ++m_selectionRevision;
    if (rowCount())
        emit dataChanged(index(0, 0), index(rowCount() - 1, 4), {Qt::UserRole + 2});
    return true;
}

bool ArchiveTableModel::invert() {
    QList<int> pairs;
    if (paged()) {
        int first = 0;
        for (const auto &range : m_ranges) {
            if (first < range.first)
                pairs << first << range.first - 1;
            first = range.second + 1;
        }
        if (first < rowCount())
            pairs << first << rowCount() - 1;
    } else {
        for (int i = 0; i < rowCount(); ++i)
            if (!isSelected(i))
                pairs << i << i;
    }
    return applyRanges(pairs);
}

void ArchiveTableModel::selectAll(bool selected) {
    if (paged()) {
        m_ranges.clear();
        setRange(0, m_pagedCount - 1, selected);
        return;
    }
    ++m_selectionRevision;
    m_selected.clear();
    if (selected)
        for (const auto &item : m_rows)
            m_selected.insert(item.id);
    if (!m_rows.empty())
        emit dataChanged(index(0, 0), index(rowCount() - 1, 4), {Qt::UserRole + 2});
}
void ArchiveTableModel::selectRange(int first, int last) {
    if (first < 0 || last < 0 || first >= rowCount() || last >= rowCount() ||
        (!paged() && (!rowAt(first) || !rowAt(last))))
        return;
    if (paged()) {
        m_ranges.clear();
        setRange(std::min(first, last), std::max(first, last), true);
        return;
    }
    ++m_selectionRevision;
    m_selected.clear();
    for (int row = std::min(first, last); row <= std::max(first, last); ++row)
        m_selected.insert(m_rows.at(row).id);
    emit dataChanged(index(0, 0), index(rowCount() - 1, 4), {Qt::UserRole + 2});
}

void ArchiveTableModel::replacePaged(int total, QList<BrowserRow> rows, const QString &identity) {
    replace({});
    beginResetModel();
    m_pagedCount = total;
    m_queryIdentity = identity;
    for (int i = 0; i < rows.size(); ++i) {
        m_cache.insert(i, std::move(rows[i]));
        m_cacheOrder.enqueue(i);
    }
    endResetModel();
}
void ArchiveTableModel::installPage(int offset, QList<BrowserRow> rows) {
    if (!paged() || offset < 0 || offset + rows.size() > m_pagedCount)
        return;
    for (int i = 0; i < rows.size(); ++i) {
        const int row = offset + i;
        if (!m_cache.contains(row))
            m_cacheOrder.enqueue(row);
        m_cache.insert(row, std::move(rows[i]));
    }
    QList<int> evicted;
    while (m_cache.size() > 1024) {
        const int row = m_cacheOrder.dequeue();
        m_cache.remove(row);
        evicted.append(row);
    }
    std::sort(evicted.begin(), evicted.end());
    for (int i = 0; i < evicted.size();) {
        const int first = evicted[i++];
        int last = first;
        while (i < evicted.size() && evicted[i] == last + 1)
            last = evicted[i++];
        emit dataChanged(index(first, 0), index(last, 4));
    }
    if (!rows.empty())
        emit dataChanged(index(offset, 0), index(offset + rows.size() - 1, 4));
}
QList<int> ArchiveTableModel::cachedRows() const {
    if (paged())
        return m_cache.keys();
    QList<int> result;
    result.reserve(m_rows.size());
    for (int row = 0; row < m_rows.size(); ++row)
        result.append(row);
    return result;
}
bool ArchiveTableModel::rangeSelected(int row) const {
    for (const auto &range : m_ranges) {
        if (range.first > row)
            return false;
        if (range.second >= row)
            return true;
    }
    return false;
}
bool ArchiveTableModel::setRange(int first, int last, bool selected) {
    if (first < 0 || last < first || last >= m_pagedCount)
        return false;
    QList<QPair<int, int>> ranges;
    for (const auto &range : m_ranges) {
        if (range.second < first || range.first > last)
            ranges.append(range);
        else {
            if (range.first < first)
                ranges.append({range.first, first - 1});
            if (range.second > last)
                ranges.append({last + 1, range.second});
        }
    }
    if (selected)
        ranges.append({first, last});
    std::sort(ranges.begin(), ranges.end());
    QList<QPair<int, int>> merged;
    for (const auto &range : ranges) {
        if (!merged.isEmpty() && range.first <= merged.last().second + 1)
            merged.last().second = std::max(merged.last().second, range.second);
        else
            merged.append(range);
    }
    if (merged.size() > MaxSelectionRanges)
        return false;
    m_ranges = std::move(merged);
    ++m_selectionRevision;
    emit dataChanged(index(0, 0), index(rowCount() - 1, 4), {Qt::UserRole + 2});
    return true;
}
int ArchiveTableModel::selectedCount() const {
    if (!paged())
        return m_selected.size();
    int count = 0;
    for (const auto &range : m_ranges)
        count += range.second - range.first + 1;
    return count;
}
QStringList ArchiveTableModel::selectedIds() const {
    if (!paged())
        return m_selected.values();
    QStringList result;
    for (const auto &range : m_ranges)
        result.append(
            QStringLiteral("q%1:%2:%3").arg(m_queryIdentity).arg(range.first).arg(range.second));
    return result;
}
int ArchiveTableModel::singleSelectedRow() const {
    if (selectedCount() != 1)
        return -1;
    if (paged())
        return m_ranges.first().first;
    const auto &id = *m_selected.cbegin();
    const auto item = std::find_if(m_rows.cbegin(), m_rows.cend(),
                                   [&id](const BrowserRow &row) { return row.id == id; });
    return item == m_rows.cend() ? -1 : static_cast<int>(item - m_rows.cbegin());
}
QStringList ArchiveTableModel::physicalSelectedIds() const {
    if (!paged())
        return selectedIds();
    QStringList ids;
    for (int row : cachedRows())
        if (rangeSelected(row)) {
            const auto *item = rowAt(row);
            if (!item->physical)
                return {};
            ids.append(item->id);
        }
    return ids.size() == selectedCount() ? ids : QStringList{};
}

int TaskListModel::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : static_cast<int>(m_rows.size());
}
QVariant TaskListModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= m_rows.size() ||
        index.column() != 0 || role != TaskDataRole)
        return {};
    return m_rows.at(index.row());
}
QHash<int, QByteArray> TaskListModel::roleNames() const {
    return {{TaskDataRole, "taskData"}};
}
void TaskListModel::sync(const QVariantList &snapshots) {
    QSet<QString> retained;
    for (const auto &value : snapshots)
        retained.insert(value.toMap().value("id").toString());
    for (int row = rowCount() - 1; row >= 0; --row) {
        if (retained.contains(m_rows.at(row).value("id").toString()))
            continue;
        beginRemoveRows({}, row, row);
        m_rows.removeAt(row);
        endRemoveRows();
    }
    for (int row = 0; row < snapshots.size(); ++row) {
        const auto snapshot = snapshots.at(row).toMap();
        const auto id = snapshot.value("id").toString();
        int previous = row;
        while (previous < rowCount() && m_rows.at(previous).value("id").toString() != id)
            ++previous;
        if (previous == rowCount()) {
            beginInsertRows({}, row, row);
            m_rows.insert(row, snapshot);
            endInsertRows();
        } else {
            if (previous != row) {
                beginMoveRows({}, previous, previous, {}, row);
                m_rows.move(previous, row);
                endMoveRows();
            }
            if (m_rows.at(row) != snapshot) {
                m_rows[row] = snapshot;
                emit dataChanged(index(row), index(row), {TaskDataRole});
            }
        }
    }
}

// GUI-thread only. Commands stay with their controllers, including private input
// selections. The line contains no paths, credentials or backend task handles.
namespace {
QHash<BrowserController *, TaskClaim> taskOwners;
QList<QPointer<BrowserController>> taskLine;
} // namespace

BrowserController::BrowserController(QObject *parent)
    : QObject(parent), m_model(this), m_taskModel(this), m_directories(this),
      m_connection(std::make_unique<RuntimeConnection>(this)) {
    m_sourceDelay.setSingleShot(true);
    m_sourceDelay.setInterval(350);
    const auto schedule = [this] { m_sourceDelay.start(); };
    connect(&m_sourceWatcher, &QFileSystemWatcher::fileChanged, this, schedule);
    connect(&m_sourceWatcher, &QFileSystemWatcher::directoryChanged, this, schedule);
    connect(&m_sourceDelay, &QTimer::timeout, this, &BrowserController::checkSourceChange);
    connect(&ArchiveCredentials::instance(), &ArchiveCredentials::changed, this, [this] {
        if (ArchiveCredentials::privateMode())
            m_secrets.clear();
        emit tasksChanged();
    });
    connect(&m_model, &ArchiveTableModel::pageNeeded, this, [this](int offset) {
        if (m_desiredPage < 0)
            m_desiredPage = offset;
        QTimer::singleShot(0, this, &BrowserController::drainPage);
    });
    m_progressRefresh.setSingleShot(true);
    connect(&m_progressRefresh, &QTimer::timeout, this, &BrowserController::tasksChanged);
    connect(this, &BrowserController::tasksChanged, this, [this] {
        m_progressRefresh.stop();
        m_taskModel.sync(tasks());
    });
    m_directories.setItemRoleNames({{Qt::DisplayRole, "nodeName"},
                                    {Qt::UserRole, "nodeId"},
                                    {Qt::UserRole + 1, "entryCount"},
                                    {Qt::UserRole + 2, "fullPath"},
                                    {Qt::UserRole + 3, "continuationFlags"},
                                    {Qt::UserRole + 4, "lastSibling"},
                                    {Qt::UserRole + 5, "nodeDepth"}});
    m_admissionRetry.setSingleShot(true);
    connect(&m_admissionRetry, &QTimer::timeout, this, &BrowserController::attemptSubmission);
    m_previewAdmissionRetry.setSingleShot(true);
    connect(&m_previewAdmissionRetry, &QTimer::timeout, this,
            &BrowserController::submitContentPreview);
    m_connection->setConsumer([this](const xdzip::reader::Event &event) { receive(event); });
    connect(m_connection.get(), &RuntimeConnection::disconnected, this, [this](bool graceful) {
        m_busy = false;
        m_pending = 0;
        m_openCancellation = OpenCancellation::None;
        m_cancelledOpenSession = 0;
        m_deferredQuery.reset();
        clearWaiting();
        m_admissionRetry.stop();
        if (!graceful) {
            m_faulted = true;
            for (auto *document : entryDocuments())
                document->failLoading(explain("runtime_unavailable"));
            m_entryReadTasks.clear();
            // A disconnected runtime cannot deliver the terminal event. Release
            // any save/export decision while preserving the unsaved editor draft.
            const auto writes = std::exchange(m_entryWriteTasks, {});
            for (const auto &[document, save] : writes)
                if (document)
                    document->taskFinished(save, false, explain("task_abandoned"));
            if (m_result.entryDocument && m_result.entryDocument->busy())
                m_result.entryDocument->taskFinished(m_result.entrySave, false,
                                                     explain("task_abandoned"));
            m_result = {};
            m_total = 0;
            m_session.clear();
            m_message = explain("runtime_unavailable");
            m_ready = false;
            clearListing();
            m_preflightReport.clear();
            for (auto &task : m_tasks) {
                if (task.value("terminal").toBool())
                    continue;
                task.insert("terminal", true);
                task.insert("status", "failed");
                task.insert("error", explain("task_abandoned"));
                task.insert("outcomeUncertain", true);
                task.insert("cleanupWarning", true);
                task.insert("promptId", QString{});
                task.insert("passwordPromptId", QString{});
            }
            m_openAfterTasks.clear();
            m_createdArchivesToOpen.clear();
            emit tasksChanged();
        }
        QPointer<BrowserController> alive(this);
        emit changed();
        if (alive && m_closing)
            finishCloseWhenTransfersDrain();
    });
}
BrowserController::~BrowserController() {
    cancelGhostImport();
    cancelCreationPreview();
    taskOwners.remove(this);
    taskLine.removeAll(this);
    releaseFont();
    PreviewImages::remove(m_contentPreview.value("image").toString());
    if (m_export) {
        m_export->cancelled = true;
        m_export->changed.notify_all();
        m_export->finish({}, "runtime_closed");
    }
    if (m_exportCopy)
        m_exportCopy->finish("runtime_closed");
}

static QString archiveEditOperation(xdzip::reader::CommandKind kind) {
    using xdzip::reader::CommandKind;
    switch (kind) {
    case CommandKind::Maintain:
        return QStringLiteral("maintenance");
    case CommandKind::CreateEntry:
    case CommandKind::Update:
        return QStringLiteral("add");
    case CommandKind::CopyEntries:
        return QStringLiteral("copy-entries");
    case CommandKind::Move:
        return QStringLiteral("move");
    case CommandKind::ChangePassword:
        return QStringLiteral("protection");
    case CommandKind::RenameEntry:
        return QStringLiteral("rename");
    case CommandKind::DeleteEntries:
        return QStringLiteral("delete");
    case CommandKind::SaveArchiveComment:
        return QStringLiteral("comment");
    case CommandKind::ReplaceEntryText:
        return QStringLiteral("replace-text");
    default:
        return {};
    }
}

static bool isEntryEdit(const QString &kind) {
    return kind == "rename" || kind == "delete";
}

static bool isArchiveEditTask(const QString &kind) {
    return kind == "protection" || kind == "update" || kind == "copy-entries" || kind == "move" ||
           kind == "comment" || kind == "replace-text" || isEntryEdit(kind);
}

QString BrowserController::explain(const QString &code) {
    if (code == "space_low" || code == "space_unavailable")
        return {};
    if (code.isEmpty())
        return {};
    const QHash<QString, QString> taskErrors = {
        {"file_busy", qtTrId("diagnostic.busy")},
        {"source_access_denied", qtTrId("diagnostic.access")},
        {"invalid_manifest", qtTrId("hash.invalid")},
        {"retry_expired", qtTrId("retry.expired")},
        {"invalid_regex", qtTrId("editor.regexError")},
        {"invalid_search", qtTrId("search.invalid")},
        {"no_matching_files", qtTrId("search.noFiles")},
        {"comment_invalid", qtTrId("archive.comment.invalid")},
        {"comment_unchanged", qtTrId("archive.comment.unchanged")},
        {"copy_source_changed", qtTrId("copyEntries.expired")},
        {"input_changed", qtTrId("addition.changed")},
        {"move_same_directory", qtTrId("move.same")},
        {"entry_name_invalid", qtTrId("entry.edit.invalidName")},
        {"entry_name_unrepresentable", qtTrId("archive.create.nameUnrepresentable")},
        {"entry_name_unchanged", qtTrId("entry.edit.unchangedName")},
        {"entry_name_exists", qtTrId("entry.edit.nameExists")},
        {"name_collision", qtTrId("entry.edit.nameExists")},
        {"empty_tar_suffix", qtTrId("entry.edit.emptyTarSuffix")},
        {"move_selected_directory", qtTrId("move.selected")},
        {"task_abandoned", qtTrId("ui.cc72ffea1705")},
        {"integrity_error", qtTrId("ui.6adbf73c75b1")},
        {"output_io", qtTrId("ui.7735b66ae246")},
        {"disk_full", qtTrId("ui.8e2070ff3086")},
        {"space_unknown", qtTrId("capacity.unknown")},
        {"unsafe_target", qtTrId("ui.123399c0fb8b")},
        {"destination_access_denied", qtTrId("desktop.destinationAccessDenied")},
        {"destination_missing", qtTrId("desktop.destinationMissing")},
        {"destination_type", qtTrId("desktop.destinationType")},
        {"sfx_stub_missing", qtTrId("create.sfxUnavailable")},
        {"sfx_stub_invalid", qtTrId("create.sfxUnavailable")},
        {"target_changed", qtTrId("ui.8c5b6e8cc7b3")},
        {"output_conflict", qtTrId("ui.370322f1d979")},
        {"unsupported_filesystem", qtTrId("ui.74b624993d20")},
        {"unsupported_link", qtTrId("error.unsupportedLink")},
        {"unsupported_encryption", qtTrId("error.unsupportedEncryption")},
        {"unsupported_method", qtTrId("error.unsupportedMethod")},
        {"unresolved_filename_encoding", qtTrId("error.unresolvedFilenameEncoding")},
        {"invalid_filename_encoding", qtTrId("error.invalidFilenameEncoding")},
        {"unsupported_object", qtTrId("error.unsupportedObject")},
        {"unsupported_entry", qtTrId("ui.491bda01a7fa")},
        {"empty_input", qtTrId("error.emptyArchiveInput")},
        {"unsafe_input", qtTrId("ui.2c68fedd118c")},
        {"input_collision", qtTrId("ui.96d580ed8b8a")},
        {"unsafe_name", qtTrId("ui.c9aa9ad002f7")},
        {"invalid_password", qtTrId("ui.a35179e5025f")},
        {"wrong_password", qtTrId("password.attemptLimit")},
        {"password_or_integrity", qtTrId("password.ambiguous")},
        {"password_required", qtTrId("password.waiting")},
        {"invalid_creation_options", qtTrId("ui.674e51a0a214")},
        {"split_overwrite_not_supported", qtTrId("ui.930e2ed5950e")},
        {"ambiguous_name", qtTrId("ui.1f3e5278a2e1")},
        {"high_ratio", qtTrId("ui.083aa56b5fb0")},
        {"file_quota", qtTrId("ui.026f5e2a7952")},
        {"task_quota", qtTrId("ui.08a85911314e")},
        {"protected_source", qtTrId("ui.f740b2508391")},
        {"task_busy", qtTrId("ui.159a5a9a826f")},
        {"cleanup_error", qtTrId("ui.3ca05aed62cc")},
        {"invalid_selection", qtTrId("ui.0541a7a33cf3")},
        {"unsafe_folder_name", qtTrId("ui.a811dae528ce")},
        {"rename_limit", qtTrId("ui.432c56670e32")}};
    if (taskErrors.contains(code))
        return taskErrors.value(code);
    if (code == "runtime_unavailable")
        return qtTrId("ui.4284b709fb50");
    if (code == "invalid_request")
        return qtTrId("ui.14387362d973");
    if (code == "identifier_exhausted")
        return qtTrId("ui.2b79855e1be0");
    if (code == "busy")
        return qtTrId("ui.9a27a22a22ff");
    if (code == "stale_session")
        return qtTrId("ui.a27358be0e89");
    if (code == "cancelled")
        return qtTrId("ui.a3562bc1ea59");
    if (code == "resource_limit")
        return qtTrId("ui.faf573ec7fbf");
    if (code == "unsupported_feature")
        return qtTrId("ui.48a1b719a41d");
    if (code == "stale_query")
        return qtTrId("ui.f4e564347a6a");
    if (code == "source_changed")
        return qtTrId("ui.b0783c10a988");
    if (code == "source_io")
        return qtTrId("ui.14df9062a079");
    if (code == "missing_volume")
        return qtTrId("error.missingVolume");
    if (code == "invalid_path")
        return qtTrId("ui.bcd73815bcd5");
    return qtTrId("ui.cd2a579ed2df");
}

void BrowserController::chooseArchive(QWindow *owner) {
    if (m_busy || !runtimeAvailable())
        return;
    QFileDialog dialog(nullptr, systemDialogText("ui.1b59353f1874"), {},
                       systemDialogText("ui.8f69a61727d2"));
    dialog.setFileMode(QFileDialog::ExistingFiles);
    if (execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty())
        for (const auto &path : dialog.selectedFiles())
            requestOpen(path);
}
static bool hasArchiveOpenName(const QString &name) {
    static const QRegularExpression splitSuffix(
        QStringLiteral("(?:\\.(?:zip|7z)\\.[0-9]{3,4}|\\.z[0-9]{2,4}|\\.r[0-9]{2,4})$"),
        QRegularExpression::CaseInsensitiveOption);
    return xdzip_formats::hasSuffix(name.toStdString(), xdzip_formats::DropSuffixes) ||
           splitSuffix.match(name).hasMatch();
}

bool BrowserController::canOpenDroppedUrls(const QList<QUrl> &urls) const {
    if (m_busy || !runtimeAvailable() || urls.isEmpty() || urls.size() > 128 ||
        (!openIntent && urls.size() != 1))
        return false;
    for (const auto &url : urls) {
        if (!url.isLocalFile())
            return false;
        const QFileInfo file(url.toLocalFile());
        if (!file.isFile() || !hasArchiveOpenName(file.fileName()))
            return false;
    }
    return true;
}
bool BrowserController::openDroppedUrls(const QList<QUrl> &urls) {
    if (m_busy || !runtimeAvailable())
        return false;
    if (!canOpenDroppedUrls(urls)) {
        m_message = qtTrId("ui.e827041f3805");
        emit changed();
        return false;
    }
    // This is an input hint only. The existing runtime probes content and applies
    // admission limits; a matching extension never asserts that an archive is valid.
    for (const auto &url : urls)
        requestOpen(url.toLocalFile());
    return true;
}
BrowserController::PaneFileOpenResult BrowserController::openPaneFile(const QString &path) {
    const QFileInfo file(path);
    if (!file.isAbsolute() || !file.isFile())
        return PaneFileMissing;
    if (hasArchiveOpenName(file.fileName()))
        return PaneFileArchive;
    return openAssociatedFile(QUrl::fromLocalFile(file.absoluteFilePath())) ? PaneFileOpened
                                                                            : PaneFileOpenFailed;
}

void BrowserController::openPath(const QString &path) {
    openPathWithEncoding(path, {});
}
void BrowserController::refreshVolumeAvailable() {
    // Query the outer source volume away from the GUI thread. Nested views use the same
    // destination by default, never the private directory holding the temporary copy.
    const auto request = ++m_volumeRequest;
    m_volumeAvailable.clear();
    auto *watcher = new QFutureWatcher<qint64>(this);
    connect(watcher, &QFutureWatcher<qint64>::finished, this, [this, watcher, request] {
        watcher->deleteLater();
        if (request != m_volumeRequest || !m_ready)
            return;
        const auto bytes = watcher->result();
        if (bytes >= 0) {
            m_volumeAvailable = QString::number(bytes);
            emit changed();
        }
    });
    QPromise<qint64> result;
    result.start();
    watcher->setFuture(result.future());
    QThreadPool::globalInstance()->start(
        [path = QFileInfo(m_sourcePath).absolutePath(), result = std::move(result)]() mutable {
            const QStorageInfo storage(path);
            result.addResult(storage.isValid() && storage.isReady() ? storage.bytesAvailable()
                                                                    : qint64(-1));
            result.finish();
        });
}

void BrowserController::restoreRecentFolder(const QString &folder) {
    if (folder.isEmpty() || !m_ready || m_busy || !m_parents.isEmpty() || !m_directory.isEmpty())
        return;
    // Resolve the exact safe navigation prefix against this snapshot. Never reuse a previous
    // session's directory ID or interpret the saved name as a host path.
    const auto id = m_directoryPaths.value(folder);
    if (!id.isEmpty())
        navigateDirectory(id);
    else if (!m_navigationLimited)
        emit recentFolderVisited(m_sourcePath, QString{});
}

void BrowserController::requestOpenRecent(const QString &path) {
    if (path.isEmpty() || path.contains(QChar::Null)) {
        requestOpen(path);
        return;
    }
    const auto request = ++m_recentRequest;
    xdzip::runForUi(
        this,
        [path] {
            std::error_code error;
            const auto status =
                std::filesystem::status(QFileInfo(path).filesystemFilePath(), error);
            return status.type() == std::filesystem::file_type::not_found ||
                   error == std::errc::no_such_file_or_directory ||
                   error == std::errc::not_a_directory;
        },
        [this, request, path](bool missing) {
            if (request != m_recentRequest || m_closing || m_browsingDetached)
                return;
            if (!missing) {
                requestOpen(path);
                return;
            }
            (m_ready ? m_toolbarError : m_message) = qtTrId("welcome.recentMissing");
            emit changed();
        });
}
void BrowserController::changeFilenameEncoding(const QString &encoding) {
    if (filenameEncodingSupported() && encoding != m_filenameEncoding)
        openPathWithEncoding(m_sourcePath, encoding);
}
void BrowserController::openPathWithEncoding(const QString &path, const QString &encoding) {
    if (m_busy || m_closing || path.isEmpty())
        return;
    if (QString::fromUtf8(path.toUtf8()) != path || path.contains(QChar::Null)) {
        m_message = explain("invalid_path");
        emit changed();
        return;
    }
    // An explicit open can satisfy a queued creation result before its idle callback.
    // Do not reopen it later and invalidate a newly prepared extraction intent.
    const auto openKey = [](const QString &value) {
        const QFileInfo file(value);
        const auto canonical = file.canonicalFilePath();
        auto key = QDir::cleanPath(
            QDir::fromNativeSeparators(canonical.isEmpty() ? file.absoluteFilePath() : canonical));
#ifdef Q_OS_WIN
        key = key.toCaseFolded();
#endif
        return key;
    };
    // This comparison only deduplicates UI intents; it grants no output authority.
    ++m_recentRequest;
    if (!m_createdArchivesToOpen.isEmpty()) {
        const auto key = openKey(path);
        m_createdArchivesToOpen.removeIf(
            [&](const QString &queued) { return openKey(queued) == key; });
    }
    clearNestedState();
    m_toolbarError.clear();
    invalidateTarget();
    m_restoreAfterUpdate = false;
    m_committedQuery = {};
    m_directory.clear();
    m_location.clear();
    m_search.clear();
    m_sort = 0;
    m_navigationLimited = false;
    clearContentPreview();
    m_detail.clear();
    m_title = QFileInfo(path).fileName();
    m_openErrorCode.clear();
    m_sourcePath = path;
    m_announceEdit = false;
    m_back.clear();
    m_forward.clear();
    m_present.clear();
    m_destination.clear();
    m_scroll = 0;
    m_direction = 0;
    m_filenameEncoding = encoding;
    m_ready = false;
    m_openPasswordPrompt.clear();
    emit tasksChanged();
    m_total = 0;
    m_session.clear();
    m_model.replace({});
    replaceDirectories({});
    start(path);
}
void BrowserController::watchSource(const QString &path) {
    m_sourceDelay.stop();
    const auto old = m_sourceWatcher.files() + m_sourceWatcher.directories();
    if (!old.isEmpty())
        m_sourceWatcher.removePaths(old);
    if (std::exchange(m_sourceChange, 0) != 0)
        emit sourceStatusUpdated();
    m_quickUndo.clear();
    m_openStamp = path.isEmpty() ? QString{} : TaskBook::stamp(path);
    m_observedStamp = m_openStamp;
    if (!m_openStamp.isEmpty() && !m_sourceWatcher.addPath(path))
        m_sourceDelay.start();
}

void BrowserController::checkSourceChange() {
    if (m_closing || m_browsingDetached || m_openStamp.isEmpty())
        return;
    if (m_busy || archiveMutationPending() || !m_peerArchiveRefreshPath.isEmpty()) {
        m_sourceDelay.start();
        return;
    }
    if (!m_ready)
        return;
    const auto stamp = TaskBook::stamp(m_sourcePath);
    const int state = stamp == m_openStamp ? 0 : stamp.isEmpty() ? 2 : 1;
    if (stamp.isEmpty() && !m_sourceWatcher.files().isEmpty())
        m_sourceWatcher.removePaths(m_sourceWatcher.files());
    // Replacing a file detaches its watch. Watch the parent only while the file is missing.
    const bool watchingFile = !stamp.isEmpty() && (m_sourceWatcher.files().contains(m_sourcePath) ||
                                                   m_sourceWatcher.addPath(m_sourcePath));
    if (!watchingFile) {
        if (m_sourceWatcher.directories().isEmpty())
            m_sourceWatcher.addPath(QFileInfo(m_sourcePath).absolutePath());
    } else if (!m_sourceWatcher.directories().isEmpty()) {
        m_sourceWatcher.removePaths(m_sourceWatcher.directories());
    }
    if (state != m_sourceChange || stamp != m_observedStamp) {
        m_observedStamp = stamp;
        m_sourceChange = state;
        m_quickUndo.clear();
        emit sourceStatusUpdated();
        emit changed();
    }
}

bool BrowserController::refreshModifiedSource() {
    if (!m_sourceChange || !m_ready || m_busy || m_closing || archiveMutationPending() ||
        m_browsingDetached || TaskBook::stamp(m_sourcePath).isEmpty())
        return false;
    for (auto *doc : entryDocuments())
        if (doc->dirty() || doc->busy())
            return false;
    if (!externalChange().isEmpty())
        return false;
    m_announceEdit = false;
    m_updateLocation = m_committedQuery.location;
    m_updateSort = m_committedQuery.sort;
    refreshAfterUpdate(m_session, m_sourcePath);
    return true;
}

bool BrowserController::undoRecentEdit(const QString &session, const QString &proof) {
    if (session != m_session || proof.isEmpty() || proof != undoProof() || m_openStamp.isEmpty() ||
        TaskBook::stamp(m_sourcePath) != m_openStamp)
        return false;
    return requestMaintenance(1, {}, proof, {});
}

void BrowserController::discardBrowsing() {
    if (m_browsingDetached)
        return;
    m_browsingDetached = true;
    watchSource({});
    clearNestedState();
    m_deferredQuery.reset();
    invalidateTarget();
    invalidateCreationTarget();
    discardAddition();
    m_creationPreviewPending = false;
    m_creationPreviewPaths.clear();
    m_creationInputs.clear();
    const bool browseRequest = m_busy && !archiveMutationPending() && !m_result.survivesDetach();
    if (browseRequest)
        cancel();
    m_committedQuery = {};
    restoreQuery();
    m_updateLocation.clear();
    m_updateSort = 0;
    m_restoreAfterUpdate = false;
    m_ready = false;
    m_total = m_archiveTotal = 0;
    m_navigationLimited = false;
    m_selectionAnchor.clear();
    m_selectionAnchorRow = -1;
    clearListing();
    m_preflightReport.clear();
    m_result.rows.clear();
    m_result.directories.clear();
    emit creationInputsChanged();
    emit changed();
}
void BrowserController::selectRow(int row) {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready)
        return;
    const auto *item = m_model.rowAt(row);
    if (!item)
        return;
    const QString id = item->id;
    stopSeeking();
    if (!m_model.select(row)) {
        m_message = qtTrId("browser.selectionRangeLimit")
                        .arg(ArchiveTableModel::MaxSelectionRanges)
                        .arg(m_model.selectedCount());
        emit changed();
        return;
    }
    m_selectionAnchor = id;
    m_selectionAnchorRow = row;
    showRowDetail(row);
    m_preflightReport.clear();
    emit changed();
}
enum class BuiltInEntryKind { Unsupported, Text, Image, Pdf };
static BuiltInEntryKind builtInEntryKind(const BrowserRow &item);
static bool nestedArchiveCandidate(const BrowserRow &item);

void BrowserController::showRowDetail(int row) {
    m_deferredDetailRow = -1;
    const int count = m_model.selectedCount();
    if (count == 1 && !m_model.isSelected(row))
        row = m_model.singleSelectedRow();
    const auto *item = m_model.rowAt(row);
    if (!item || count != 1 || item->id != m_detail.value("id").toString())
        clearContentPreview();
    if (!item || count == 0) {
        m_detail.clear();
        if (count > 0 && row >= 0 && m_model.paged()) {
            m_deferredDetailRow = row;
            m_desiredPage = row;
            QTimer::singleShot(0, this, &BrowserController::drainPage);
        }
        return;
    }
    const auto name = item->path.toUtf8();
    const auto kind = item->physical && !item->directory
                          ? xdzip::reader::inspector_kind(
                                rust::Str(name.constData(), static_cast<size_t>(name.size())))
                          : 0;
    const bool textPreviewFallback = kind == 0 && !nestedArchiveCandidate(*item) &&
                                     builtInEntryKind(*item) == BuiltInEntryKind::Text;
    m_detail = {{"name", item->cells[0]},
                {"size", item->cells[1]},
                {"packed", item->cells[2]},
                {"type", item->cells[3]},
                {"modified", item->modifiedDateTime},
                {"method", item->method},
                {"encryptionMethod", item->encryptionMethod},
                {"crc", item->crc},
                {"attributes", item->attributes},
                {"comment", item->comment},
                {"status", item->status},
                {"attention", item->attention},
                {"directory", item->directory},
                {"previewSupported", kind != 0 || textPreviewFallback},
                {"canView", !nestedArchiveCandidate(*item) &&
                                builtInEntryKind(*item) != BuiltInEntryKind::Unsupported},
                {"textPreviewFallback", textPreviewFallback},
                {"media", kind == ImagePreview::MediaKind},
                {"id", item->id}};
}
QVariantList BrowserController::previewSelectionEntries() const {
    auto rows = m_model.cachedRows();
    if (m_model.paged())
        std::sort(rows.begin(), rows.end());
    QVariantList entries;
    for (const int index : rows) {
        if (!m_model.isSelected(index))
            continue;
        const auto *row = m_model.rowAt(index);
        entries.append(QVariantMap{{"name", row->cells[0]}, {"directory", row->directory}});
        if (entries.size() == 2)
            break;
    }
    return entries;
}
void BrowserController::updateSelectionSummary() const {
    if (m_summaryRevision == m_model.selectionRevision())
        return;
    m_summaryRevision = m_model.selectionRevision();
    m_summaryPhysical = true;
    bool summaryKnown =
        !m_model.paged() || m_model.physicalSelectedIds().size() == m_model.selectedCount();
    if (!summaryKnown) {
        m_summaryPhysical = false;
        m_summaryBytes.clear();
        return;
    }
    std::vector<std::uint64_t> sizes;
    sizes.reserve(static_cast<std::size_t>(m_model.selectedCount()));
    for (int row : m_model.cachedRows()) {
        if (!m_model.isSelected(row))
            continue;
        const auto *item = m_model.rowAt(row);
        if (!item->physical) {
            m_summaryPhysical = false;
            m_summaryBytes.clear();
            return;
        }
        if (!item->sizeKnown) {
            summaryKnown = false;
            continue;
        }
        sizes.push_back(item->cells[1].toULongLong());
    }
    if (!summaryKnown) {
        m_summaryBytes.clear();
        return;
    }
    const auto sum = xdzip::reader::sum_declared_sizes(
        rust::Slice<const std::uint64_t>(sizes.data(), sizes.size()));
    m_summaryBytes = QString::fromUtf8(sum.data(), static_cast<qsizetype>(sum.size()));
}
bool BrowserController::canPreflight() const {
    return m_ready && !m_closing && m_model.selectedCount() <= 100000;
}
QString BrowserController::selectedBytes() const {
    updateSelectionSummary();
    return m_summaryBytes;
}
void BrowserController::closeArchive() {
    if (m_busy || !m_ready || !runtimeAvailable())
        return;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::CloseSession;
    command.session = m_session.toULongLong();
    submit(std::move(command));
}
void BrowserController::selectOnlyRow(int row) {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready || !m_model.rowAt(row))
        return;
    m_selectionAnchor = m_model.rowAt(row)->id;
    m_selectionAnchorRow = row;
    stopSeeking();
    m_model.selectOnly(row);
    showRowDetail(row);
    m_preflightReport.clear();
    emit changed();
}
void BrowserController::selectRangeTo(int row) {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready || !m_model.rowAt(row))
        return;
    int anchor = m_model.paged() && m_selectionAnchorRow >= 0 ? m_selectionAnchorRow : row;
    bool foundAnchor = m_model.paged() && m_selectionAnchorRow >= 0;
    for (int index : m_model.cachedRows())
        if (!foundAnchor && m_model.rowAt(index)->id == m_selectionAnchor) {
            anchor = index;
            foundAnchor = true;
            break;
        }
    if (!foundAnchor)
        m_selectionAnchor = m_model.rowAt(row)->id;
    stopSeeking();
    m_model.selectRange(anchor, row);
    showRowDetail(row);
    m_preflightReport.clear();
    emit changed();
}
void BrowserController::selectForContext(int row) {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready || !m_model.rowAt(row))
        return;
    if (!m_model.isSelected(row)) {
        selectOnlyRow(row);
        return;
    }
    // Context menus preserve an existing batch selection; the clicked item owns
    // the detail focus, while the batch commands retain the complete ID set.
    showRowDetail(row);
    emit changed();
}
void BrowserController::selectAll(bool selected) {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready)
        return;
    stopSeeking();
    m_model.selectAll(selected);
    m_selectionAnchor.clear();
    m_selectionAnchorRow = -1;
    m_deferredDetailRow = -1;
    showRowDetail(selected ? m_model.rowCount() - 1 : -1);
    m_preflightReport.clear();
    emit changed();
}
void BrowserController::copySelection(bool includeArchivePath) {
    const auto text = selectionText(includeArchivePath);
    if (!text.isEmpty())
        QGuiApplication::clipboard()->setText(text);
    else if (m_model.paged() && m_model.selectedCount() && !m_busy) {
        m_message = explain("resource_limit");
        emit changed();
    }
}
QString BrowserController::selectionText(bool includeArchivePath) const {
    if ((m_busy && m_result.kind != RequestKind::ViewportPage) || m_deferredQuery || !m_ready)
        return {};
    QStringList names;
    for (int row : m_model.cachedRows()) {
        if (!m_model.isSelected(row))
            continue;
        const auto *item = m_model.rowAt(row);
        const auto display = item->path.isEmpty() ? item->cells[0] : item->path;
        QString name = display;
        while (name.endsWith('/'))
            name.chop(1);
        names.append(includeArchivePath ? display : name.section('/', -1));
    }
    if (m_model.paged() && names.size() != m_model.selectedCount())
        return {};
    return names.join('\n');
}
static BuiltInEntryKind builtInEntryKind(const BrowserRow &item) {
    if (!item.physical || item.directory || item.navigable)
        return BuiltInEntryKind::Unsupported;
    const auto name = item.cells.value(0);
    const auto filename = name.toStdString();
    if (xdzip::reader::viewer_image_kind(filename))
        return BuiltInEntryKind::Image;
    if (name.endsWith(".pdf", Qt::CaseInsensitive))
        return BuiltInEntryKind::Pdf;
    if (xdzip::reader::inspector_kind(filename) >= ImagePreview::FontKind)
        return BuiltInEntryKind::Unsupported;
    if (xdzip::reader::supports_preview_name(filename))
        return BuiltInEntryKind::Text;
    // Classify named non-text formats without reading archive bytes. Unknown names
    // still qualify for the editor's content check, including dotfiles and custom extensions.
    const auto types = QMimeDatabase().mimeTypesForFileName(name);
    static const QSet<QString> knownNonTextSuffixes = {
        QStringLiteral("avif"), QStringLiteral("bin"),  QStringLiteral("com"),
        QStringLiteral("dll"),  QStringLiteral("doc"),  QStringLiteral("docx"),
        QStringLiteral("exe"),  QStringLiteral("flac"), QStringLiteral("mp3"),
        QStringLiteral("mp4"),  QStringLiteral("ppt"),  QStringLiteral("pptx"),
        QStringLiteral("wav"),  QStringLiteral("xls"),  QStringLiteral("xlsx")};
    const auto suffix = QFileInfo(name).suffix().toLower();
    if (knownNonTextSuffixes.contains(suffix))
        return BuiltInEntryKind::Unsupported;
    if (types.isEmpty() || std::any_of(types.cbegin(), types.cend(), [](const QMimeType &type) {
            return type.inherits(QStringLiteral("text/plain"));
        }))
        return BuiltInEntryKind::Text;
    return BuiltInEntryKind::Unsupported;
}

static bool nestedArchiveCandidate(const BrowserRow &item) {
    return item.physical && !item.directory &&
           xdzip_formats::hasSuffix(item.path.toStdString(), xdzip_formats::DropSuffixes);
}

QVariantMap BrowserController::entryMenuContext(int row) const {
    // A delegate can still hold the previous directory's roles until the next
    // layout pass. Resolve the whole menu against one current model row.
    const auto *item = m_model.rowAt(row);
    if (!item)
        return {};
    return {{"session", m_session},
            {"row", row},
            {"id", item->navigationId.isEmpty() ? item->id : item->navigationId},
            {"directory", item->directory},
            {"navigable", item->navigable},
            {"archive", nestedArchiveCandidate(*item)},
            {"locatable", canLocateResult(row)},
            {"canOpenBuiltIn", canOpenEntryBuiltIn(row)}};
}

bool BrowserController::canOpenEntryBuiltIn(int row) const {
    const auto *item = m_model.rowAt(row);
    return item && (nestedArchiveCandidate(*item) ||
                    builtInEntryKind(*item) != BuiltInEntryKind::Unsupported);
}

void BrowserController::openContextEntry(const QString &session, const QString &entry,
                                         EntryOpenMode mode) {
    if (session != m_session || (m_busy && m_result.kind != RequestKind::ViewportPage) || !m_ready)
        return;
    for (int row : m_model.cachedRows()) {
        const auto *item = m_model.rowAt(row);
        const auto identity = item->navigationId.isEmpty() ? item->id : item->navigationId;
        if (identity == entry) {
            activateRow(row, mode);
            return;
        }
    }
}
void BrowserController::enterDirectory(int row) {
    activateRow(row, UsePreference);
}
void BrowserController::activateRow(int row, EntryOpenMode mode) {
    if (archiveMutationPending() || !m_ready || m_closing || m_browsingDetached ||
        m_deferredQuery || (m_busy && m_result.kind != RequestKind::ViewportPage))
        return;
    const auto *item = m_model.rowAt(row);
    if (!item)
        return;
    if (m_busy) {
        // The page owns the intent. Replacing or cancelling this request also drops the intent.
        m_result.activation = *item;
        m_result.activationMode = mode;
        return;
    }
    activateEntry(*item, mode);
}
void BrowserController::stepViewer(EntryViewDocument *doc, int direction, int row, bool locating) {
    if (!doc || doc->m_retired || doc->dirty() || doc->busy() || !doc->contentReady() ||
        !doc->m_current->load() || m_closing || m_browsingDetached ||
        (direction != -1 && direction != 1))
        return;
    if (m_busy || !m_ready || taskStarting() || archiveMutationPending() ||
        doc->m_source.session != m_session)
        return doc->stepUnavailable();
    if (row < 0) {
        stopSeeking();
        locating = doc->m_listRow < 0 || doc->m_listQuery != m_pageQuery;
        row = locating ? 0 : doc->m_listRow;
        if (!locating) {
            const auto *origin = m_model.rowAt(row);
            if (origin && origin->id != doc->m_source.entry) {
                locating = true;
                row = 0;
            } else
                row += direction;
        }
    }
    BrowserRow origin;
    origin.cells.append(doc->filename());
    const auto kind = builtInEntryKind(origin);
    while (row >= 0 && row < m_model.rowCount()) {
        const auto *item = m_model.rowAt(row);
        if (!item) {
            if (!m_model.paged())
                break;
            fetchPage(locating || direction > 0 ? row : qMax(0, row - 127));
            m_result.stepping = doc;
            m_result.stepRow = row;
            m_result.stepDirection = direction;
            m_result.locating = locating;
            return;
        }
        if (locating) {
            if (item->id != doc->m_source.entry) {
                ++row;
                continue;
            }
            locating = false;
            doc->m_listRow = row;
            doc->m_listQuery = m_pageQuery;
        } else if (item->id != doc->m_source.entry && !nestedArchiveCandidate(*item) &&
                   kind != BuiltInEntryKind::Unsupported && builtInEntryKind(*item) == kind) {
            activateEntry(*item, UseBuiltIn, doc);
            return;
        }
        row += direction;
    }
    doc->stepUnavailable();
}
void BrowserController::activateEntry(const BrowserRow &item, EntryOpenMode mode,
                                      EntryViewDocument *previous) {
    if (!item.navigable) {
        if (!item.physical || item.directory || taskStarting() || m_closing || !runtimeAvailable())
            return;
        const bool archive = nestedArchiveCandidate(item);
        if (archive && mode == UsePreference)
            mode = m_archiveOpenMode == "system"  ? UseAssociation
                   : m_archiveOpenMode == "xdzip" ? UseApplication
                                                  : UseBuiltIn;
        if ((mode == UseApplication && !archive) || (mode == UseHex && archive))
            return;
        if (archive && mode != UseAssociation) {
            if (m_nestedFile ||
                std::any_of(m_entryReadTasks.cbegin(), m_entryReadTasks.cend(),
                            [](const EntryOpen &open) { return open.nested.has_value(); }))
                return;
            bool known = false;
            const auto size = item.cells.value(1).toULongLong(&known);
            const bool separate = mode == UseApplication;
            if (separate) {
                submitEntryOpen(
                    m_session, item.id, std::nullopt, {},
                    NestedFile{m_session, item.path.section('/', -1), {}, m_pageQuery, size, true});
                return;
            }
            quint64 remaining = 8ULL << 30;
            for (const auto &parent : m_parents)
                remaining -= parent.bytes;
            if (!known || m_parents.size() >= 8 || size > remaining) {
                m_toolbarError = explain("resource_limit");
                emit changed();
                return;
            }
            m_toolbarError.clear();
            submitEntryOpen(m_session, item.id, std::nullopt, {},
                            NestedFile{m_session,
                                       item.path.section('/', -1),
                                       {},
                                       m_pageQuery,
                                       size,
                                       false,
                                       item.id.toULongLong()});
            return;
        }
        auto view = std::optional<EntryViewDocument::Source>{};
        const auto name = item.cells.value(0);
        const auto kind =
            mode == UseAssociation ? BuiltInEntryKind::Unsupported : builtInEntryKind(item);
        const bool builtInOnly = mode == UseBuiltIn;
        if (builtInOnly && kind == BuiltInEntryKind::Unsupported)
            return;
        const bool preferBuiltIn = (kind == BuiltInEntryKind::Pdf && m_openPdfInternally) ||
                                   (kind == BuiltInEntryKind::Text && m_openTextInternally) ||
                                   (kind == BuiltInEntryKind::Image && m_openImagesInternally);
        if (builtInOnly || preferBuiltIn || mode == UseHex) {
            for (auto *document : entryDocuments()) {
                if (!document->m_retired && document->m_current->load() &&
                    document->m_source.session == m_session &&
                    document->m_source.entry == item.id &&
                    document->hexOnly() == (mode == UseHex)) {
                    document->raise();
                    if (previous && document->contentReady())
                        previous->closeIfClean();
                    return;
                }
            }
            view = EntryViewDocument::Source{
                m_session,
                m_sourcePath,
                item.id,
                name,
                item.path,
                m_updateAllowed,
                builtInOnly ||
                    (kind == BuiltInEntryKind::Pdf ? m_openPdfInternally : m_openTextInternally),
                builtInOnly || m_openImagesInternally,
                builtInOnly || mode == UseHex,
                {},
                0,
                mode == UseHex};
            bool known = false;
            const auto bytes = item.cells.value(1).toULongLong(&known);
            view->smallText =
                known && bytes <= 64 * 1024 && kind == BuiltInEntryKind::Text && mode != UseHex;
        }
        submitEntryOpen(m_session, item.id, std::move(view), {}, {}, nullptr, previous);
        return;
    }
    if (mode != UsePreference)
        return;
    m_directory = item.navigationId.isEmpty() ? m_directoryPaths.value(item.path, item.id)
                                              : item.navigationId;
    m_location = item.path;
    start({});
}
void BrowserController::clearNestedState() {
    m_destination.clear();
    m_direction = 0;
    m_returnSearch.reset();
    m_parents.clear();
    m_layers.clear();
    m_nestedFile.reset();
}

void BrowserController::openNestedFile(const QString &password) {
    if (!m_nestedFile)
        return;
    if (m_closing || m_browsingDetached || m_busy || !m_ready ||
        m_nestedFile->parentSession != m_session || m_nestedFile->query != m_pageQuery) {
        m_nestedFile.reset();
        return;
    }
    xdzip::reader::Command command{};
    command.kind = password.isNull() ? xdzip::reader::CommandKind::OpenNested
                                     : xdzip::reader::CommandKind::OpenNestedWithPassword;
    command.session = m_session.toULongLong();
    command.offset = m_nestedFile->entry;
    command.path = m_nestedFile->path.toStdString();
    if (!password.isNull()) {
        auto bytes = password.toUtf8();
        command.password = rust::String(bytes.constData(), static_cast<std::size_t>(bytes.size()));
        bytes.fill('\0');
    }
    command.generation = 1;
    submitQuery(std::move(command), {});
}

QVariantList BrowserController::parentBreadcrumbs() const {
    QVariantList entries;
    for (const auto &parent : m_parents) {
        const auto prefix = QStringLiteral("archive:") + parent.session + ":";
        entries.append(QVariantMap{{"id", prefix}, {"label", parent.title}, {"current", false}});
        for (const auto &crumb : parent.trail) {
            auto item = crumb.toMap();
            item["id"] = prefix + item.value("id").toString();
            item["current"] = false;
            entries.append(item);
        }
    }
    return entries;
}

void BrowserController::navigateUp() {
    if (!m_ready || m_busy || m_closing || archiveMutationPending())
        return;
    if (!m_directory.isEmpty()) {
        const auto *node = m_directoryItems.value(m_directory);
        if (node && node->parent())
            navigateDirectory(node->parent()->data(Qt::UserRole).toString());
        else
            showRoot();
    } else if (!m_parents.isEmpty()) {
        const auto &parent = m_parents.constLast();
        returnToArchive(QStringLiteral("archive:") + parent.session + ":" + parent.query.directory);
    }
}

void BrowserController::returnToArchive(const QString &id) {
    if (!m_ready || m_busy || m_closing || m_browsingDetached || archiveMutationPending() ||
        m_nestedFile || m_generation == std::numeric_limits<quint64>::max())
        return;
    const auto session = id.section(':', 1, 1);
    const auto directory = id.section(':', 2);
    for (int i = 0; i < m_parents.size(); ++i) {
        const auto &parent = m_parents.at(i);
        if (parent.session != session)
            continue;
        QueryState criteria = parent.query;
        criteria.search.clear();
        criteria.directory = directory;
        criteria.location.clear();
        for (const auto &crumb : parent.trail)
            if (crumb.toMap().value("id").toString() == directory)
                criteria.location = crumb.toMap().value("path").toString();
        if (!directory.isEmpty() && criteria.location.isEmpty())
            return;
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::ReturnNested;
        command.session = m_session.toULongLong();
        command.offset = session.toULongLong();
        command.directory = directory.toStdString();
        command.sort = static_cast<std::uint8_t>(criteria.sort);
        command.generation = ++m_generation;
        Result result;
        result.kind = RequestKind::Nested;
        result.parentIndex = i;
        result.criteria = std::move(criteria);
        result.generation = command.generation;
        submitPrepared(std::move(command), std::move(result));
        return;
    }
}

QVariantList BrowserController::breadcrumbs() const {
    QVariantList result;
    auto *item = m_directoryItems.value(m_directory, nullptr);
    // The complete index is bounded to 64 levels. These are presentation names,
    // not host filesystem paths or additional archive queries.
    while (item) {
        result.prepend(
            QVariantMap{{"id", item->data(Qt::UserRole)},
                        {"label", item->text()},
                        {"path", item->data(Qt::UserRole + 2)},
                        {"current", item->data(Qt::UserRole).toString() == m_directory}});
        item = item->parent();
    }
    return result;
}
void BrowserController::replaceDirectories(const QList<DirectoryRow> &rows) {
    m_directoryItems.clear();
    m_directoryPaths.clear();
    m_directories.clear();
    m_directories.setColumnCount(1);
    m_navigationWidth = 160;
    QHash<QString, int> depths;
    // Rust emits parents before children, at most 32,768 nodes and 64 levels.
    for (const auto &row : rows) {
        auto *parent = row.parent.isEmpty() ? m_directories.invisibleRootItem()
                                            : m_directoryItems.value(row.parent, nullptr);
        if (!parent)
            continue;
        auto *item = new QStandardItem(row.name);
        item->setEditable(false);
        item->setData(row.id, Qt::UserRole);
        item->setData(row.count, Qt::UserRole + 1);
        item->setData(row.path, Qt::UserRole + 2);
        const int depth = depths.value(row.parent, -1) + 1;
        // Bind indentation to stable model identity, not TreeView's recycled row state.
        item->setData(depth, Qt::UserRole + 5);
        parent->appendRow(item);
        m_directoryItems.insert(row.id, item);
        m_directoryPaths.insert(row.path, row.id);
        depths.insert(row.id, depth);
        m_navigationWidth = qMax(m_navigationWidth, 160 + depth * 16);
    }
    // Presentation flags are derived only after the complete bounded tree exists.
    // They encode guide continuity, not format or output-path logic.
    for (auto *item : m_directoryItems) {
        const auto *parent = item->parent() ? item->parent() : m_directories.invisibleRootItem();
        item->setData(item->row() == parent->rowCount() - 1, Qt::UserRole + 4);
        QVariantList continuations;
        auto *ancestor = item->parent();
        while (ancestor && ancestor->parent()) {
            continuations.prepend(ancestor->row() < ancestor->parent()->rowCount() - 1);
            ancestor = ancestor->parent();
        }
        item->setData(continuations, Qt::UserRole + 3);
    }
}
QStringList BrowserController::directoryAncestors(const QString &id) const {
    QStringList ancestors;
    const auto *item = m_directoryItems.value(id, nullptr);
    while (item && item->parent()) {
        item = item->parent();
        ancestors.append(item->data(Qt::UserRole).toString());
    }
    return ancestors;
}
void BrowserController::navigateDirectory(const QString &id) {
    if (id.startsWith("archive:")) {
        returnToArchive(id);
        return;
    }
    if (archiveMutationPending())
        return;
    if (!m_ready || m_closing || m_result.kind == RequestKind::Preflight || taskStarting() ||
        m_result.kind == RequestKind::CheckTarget)
        return;
    const auto *item = m_directoryItems.value(id, nullptr);
    if (!item)
        return;
    m_directory = id;
    m_location = item->data(Qt::UserRole + 2).toString();
    start({});
}
void BrowserController::sortByColumn(int column) {
    if (archiveMutationPending())
        return;
    if (!m_ready || m_closing || m_result.kind == RequestKind::Preflight || taskStarting() ||
        m_result.kind == RequestKind::CheckTarget || column < -1 || column > 4)
        return;
    const int ascending = column < 3 ? column * 2 + 1 : column == 3 ? 9 : 11;
    m_sort = column == -1 ? 0 : (m_sort == ascending ? ascending + 1 : ascending);
    start({});
}
void BrowserController::showRoot() {
    if (archiveMutationPending())
        return;
    if (!m_ready || m_closing || m_result.kind == RequestKind::Preflight || taskStarting() ||
        m_result.kind == RequestKind::CheckTarget)
        return;
    m_directory.clear();
    m_location.clear();
    start({});
}
bool BrowserController::canLocateResult(int row) const {
    const auto *item = m_model.rowAt(row);
    if (!searchActive() || !item || !item->physical || item->directory)
        return false;
    const auto end = item->path.lastIndexOf('/');
    return end < 0 || m_directoryPaths.contains(item->path.left(end + 1));
}

void BrowserController::locateResult(int row, const QString &id) {
    if (!canLocateResult(row) || m_model.rowAt(row)->id != id)
        return;
    const auto &path = m_model.rowAt(row)->path;
    const auto parent = path.left(path.lastIndexOf('/') + 1);
    positionSearch({m_directoryPaths.value(parent), parent, {}, m_sort}, id.toULongLong(), true);
}

void BrowserController::returnToResults() {
    if (canReturnToResults())
        positionSearch(m_returnSearch->query, m_returnSearch->entry);
}

QString BrowserController::chooseRecoveryFile(QWindow *owner) {
    QFileDialog dialog(nullptr, qtTrId("recovery.choose"), {},
                       "ZIP, 7z, RAR, TAR (*.zip *.ZIP *.7z *.7Z *.rar *.RAR *.tar *.TAR);;*");
    dialog.setFileMode(QFileDialog::ExistingFile);
    dialog.setOption(QFileDialog::DontResolveSymlinks);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}
QString BrowserController::recoveryDropPath(const QList<QUrl> &urls) const {
    if (urls.size() != 1 || !urls.first().isLocalFile() || urls.first().hasQuery() ||
        urls.first().hasFragment())
        return {};
    const QFileInfo file(urls.first().toLocalFile());
    return file.isAbsolute() && !file.isSymLink() && file.isFile() ? file.filePath() : QString{};
}
bool BrowserController::openRecoveryDirectory() {
    const QFileInfo folder(m_recoveryDirectory);
    return !m_recoveryDirectory.isEmpty() && folder.isAbsolute() && folder.isDir() &&
           !folder.isSymLink() && openDirectory(m_recoveryDirectory);
}
bool BrowserController::requestRecovery(const QString &path, const QString &directory,
                                        const QString &expected) {
    if (!runtimeAvailable() || m_busy || m_closing || archiveMutationPending() || path.isEmpty() ||
        (!directory.isEmpty() && expected.isEmpty()))
        return false;
    m_recoveryDirectory.clear();
    const auto suffix = QFileInfo(path).suffix().toLower();
    if (suffix != "zip" && suffix != "7z" && suffix != "rar" && suffix != "tar") {
        emit recoveryLoaded({{"error", qtTrId("recovery.formats")}});
        return true;
    }
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Recovery;
    command.path = path.toStdString();
    command.directory = directory.toStdString();
    command.text = expected.toStdString();
    submit(std::move(command));
    return true;
}
void BrowserController::cancelRecovery() {
    if (m_result.kind == RequestKind::Recovery && m_busy)
        cancel();
}
QStringList BrowserController::chooseHashFiles(QWindow *owner) {
    QFileDialog dialog(nullptr, qtTrId("hash.files"));
    dialog.setFileMode(QFileDialog::ExistingFiles);
    dialog.setOption(QFileDialog::DontResolveSymlinks);
    return execOwnedFileDialog(dialog, owner) ? dialog.selectedFiles() : QStringList{};
}
QString BrowserController::chooseManifest(bool save, const QString &extension,
                                          const QString &folder, QWindow *owner) {
    const QFileInfo source(QFileInfo(folder).isAbsolute() ? folder : m_sourcePath);
    QFileDialog dialog(nullptr, qtTrId(save ? "hash.save" : "hash.verify"),
                       source.isAbsolute() ? source.absolutePath() : defaultTargetDirectory());
    dialog.setOption(QFileDialog::DontResolveSymlinks);
    if (save) {
        dialog.setAcceptMode(QFileDialog::AcceptSave);
        dialog.setDefaultSuffix(extension);
        dialog.selectFile("checksums." + extension);
        // Publication is exclusive. Do not offer to replace an existing file.
        dialog.setOption(QFileDialog::DontConfirmOverwrite);
    } else {
        dialog.setFileMode(QFileDialog::ExistingFile);
    }
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}
bool BrowserController::discover(QVariantMap options, const QString &output) {
    if (!runtimeAvailable() || !m_ready || m_busy || m_closing || m_browsingDetached ||
        archiveMutationPending() || !m_destination.isEmpty())
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Discover;
    command.session = m_session.toULongLong();
    if (options.value("scope") == "selection") {
        const auto ids = m_model.selectedIds();
        if (ids.isEmpty())
            return false;
        for (const auto &id : ids)
            command.selectors.emplace_back(id.toStdString());
    }
    QStringList suffixes;
    for (const auto &suffix : xdzip_formats::DropSuffixes)
        suffixes.append(QString::fromLatin1(suffix.data(), qsizetype(suffix.size())));
    options.insert("stream", output.isEmpty());
    options.insert("suffixes", suffixes);
    auto location = place(false);
    location.remove("search");
    location.remove("folder");
    location.remove("scroll");
    options.insert("place", location);
    options.insert("prefix", m_committedQuery.location);
    command.text = QJsonDocument::fromVariant(options).toJson(QJsonDocument::Compact).toStdString();
    command.path = output.toStdString();
    submit(std::move(command));
    return true;
}
void BrowserController::cancelDiscovery() {
    if (m_busy && m_result.kind == RequestKind::Discover)
        cancel();
}
QString BrowserController::chooseInventory(const QString &format, QWindow *owner) {
    if (!QStringList{"csv", "json", "txt", "html"}.contains(format))
        return {};
    QFileDialog dialog;
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setFileMode(QFileDialog::AnyFile);
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
    dialog.setWindowTitle(qtTrId("discover.export"));
    dialog.setNameFilter(format.toUpper() + " (*." + format + ")");
    dialog.setDefaultSuffix(format);
    dialog.selectFile("files." + format);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}

bool BrowserController::requestHash(const QString &session, bool selection,
                                    const QStringList &inputs, const QString &algorithm,
                                    const QString &check, const QString &output, bool discover) {
    if (!runtimeAvailable() || m_busy || m_closing || archiveMutationPending() ||
        (!session.isEmpty() && (!m_ready || m_browsingDetached || session != m_session)) ||
        (session.isEmpty() && selection))
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Hash;
    command.session = session.toULongLong();
    command.text = algorithm.toStdString();
    command.all = discover;
    command.path = check.toStdString();
    command.directory = output.toStdString();
    for (const auto &input : inputs)
        command.inputs.emplace_back(input.toStdString());
    if (selection) {
        const auto ids = m_model.selectedIds();
        if (ids.isEmpty())
            return false;
        for (const auto &id : ids)
            command.selectors.emplace_back(id.toStdString());
    }
    submit(std::move(command));
    return true;
}
void BrowserController::cancelHash() {
    if (m_result.kind == RequestKind::Hash && m_busy)
        cancel();
}
void BrowserController::copyDigest(const QString &text) {
    if (!text.isEmpty())
        QGuiApplication::clipboard()->setText(text);
}

QString BrowserController::chooseComparisonBase(bool folder, QWindow *owner) {
    QFileDialog dialog(nullptr, qtTrId(folder ? "compare.folder" : "compare.archive"),
                       QFileInfo(m_sourcePath).absolutePath());
    dialog.setFileMode(folder ? QFileDialog::Directory : QFileDialog::ExistingFile);
    dialog.setOption(QFileDialog::ShowDirsOnly, folder);
    dialog.setOption(QFileDialog::DontResolveSymlinks);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}

void BrowserController::invertSelection() {
    if (!m_ready || m_busy || m_closing || archiveMutationPending())
        return;
    if (!m_model.invert())
        m_toolbarError = explain("resource_limit");
    else {
        m_selectionAnchor.clear();
        m_selectionAnchorRow = -1;
        m_preflightReport.clear();
        showRowDetail(-1);
    }
    emit changed();
}

bool BrowserController::requestMaintenance(int mode, const QString &path, const QString &proof,
                                           const QStringList &removed) {
    if (mode < 0 || mode > 8 || !runtimeAvailable() || !m_ready || m_busy || m_closing ||
        archiveMutationPending() || m_browsingDetached)
        return false;
    const bool applying = mode == 1 || mode == 2 || (mode >= 4 && mode <= 6 && !proof.isEmpty());
    if (applying && !canEditEntries())
        return false;
    if ((mode == 1 || mode == 2 || mode == 3) && proof.isEmpty())
        return false;
    if (!proof.isEmpty() && (m_planSession != m_session || m_planProof != proof ||
                             m_planMode != (mode <= 3 ? 0 : mode) || path != m_planDirectory))
        return false;
    if ((mode == 5 || mode == 6) && !QFileInfo(path).isAbsolute())
        return false;
    if (mode == 4 && applying && removed.isEmpty())
        return false;
    if (mode == 7 && path.trimmed().isEmpty())
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Maintain;
    command.conflict = static_cast<quint8>(mode);
    command.session = m_session.toULongLong();
    command.path =
        (mode == 8 ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation) : path)
            .toStdString();
    command.text = proof.toStdString();
    for (const auto &id : removed)
        command.selectors.emplace_back(id.toStdString());
    m_planProof.clear();
    m_quickUndo.clear();
    if (applying)
        submitArchiveEdit(std::move(command));
    else {
        m_planSession = m_session;
        m_planMode = mode == 3 ? 0 : mode;
        m_planDirectory = path;
        Result result;
        result.kind = RequestKind::Comparison;
        result.maintenance = mode;
        result.taskSession = command.session;
        submitPrepared(std::move(command), std::move(result));
    }
    return true;
}

bool BrowserController::requestComparison(const QString &path, bool exact) {
    if (!runtimeAvailable() || !m_ready || m_busy || m_closing || archiveMutationPending() ||
        m_browsingDetached || !QFileInfo(path).isAbsolute())
        return false;
    m_compareSelectors.clear();
    m_comparePeer.clear();
    m_peerSnapshot.clear();
    m_comparisonLocal.clear();
    m_comparisonDirectory.reset();
    m_peerDirectory.clear();
    m_compareSession = m_session;
    m_comparisonPath = path;
    const QFileInfo baseline(path);
    m_baselineFolder = baseline.isDir();
    m_baselineStamp = stamp(path);
    m_currentStamp = stamp(m_sourcePath);
    m_comparisonRows.clear();
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Compare;
    command.session = m_session.toULongLong();
    command.path = path.toStdString();
    command.exact = exact;
    submit(std::move(command));
    return true;
}

void BrowserController::dismissComparison(const QString &session) {
    if (m_compareSession != session)
        return;
    m_compareSelectors.clear();
    m_compareSession.clear();
    m_comparisonRows.clear();
    m_comparisonPath.clear();
    m_comparePeer.clear();
    m_peerSnapshot.clear();
    m_comparisonLocal.clear();
    m_comparisonDirectory.reset();
    m_peerDirectory.clear();
    if (m_result.kind == RequestKind::Comparison && m_busy)
        cancel();
}

bool BrowserController::extractComparison(const QString &session) {
    return extractDifferences(session, m_compareSelectors, {});
}

void BrowserController::retryWithParent(const QString &parent) {
    if (parent.isEmpty() || m_busy || m_closing)
        return;
    m_selectedParent = parent;
    openPath(m_sourcePath);
    m_selectedParent.clear();
}

QString BrowserController::chooseImageFile(const QString &kind, QWindow *owner) {
    const bool save = kind == "output";
    const auto pattern = save              ? "*.vhd"
                         : kind == "boot"  ? "*.img *.ima"
                         : kind == "ghost" ? "*.exe *.EXE"
                                           : "*.vhd *.vhdx *.VHD *.VHDX";
    QFileDialog dialog(nullptr, systemDialogText("diagnostic.title"), {}, pattern);
    dialog.setFileMode(save ? QFileDialog::AnyFile : QFileDialog::ExistingFile);
    if (save) {
        dialog.setAcceptMode(QFileDialog::AcceptSave);
        dialog.setDefaultSuffix("vhd");
    }
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}

void BrowserController::cancelGhostImport() {
    if (m_ghost)
        m_ghost->closeWriteChannel();
}

bool BrowserController::importGhost(const QVariantMap &options) {
    if (m_ghost || m_busy || m_closing || m_sourcePath != options.value("image").toString() ||
        !m_sourcePath.endsWith(".gho", Qt::CaseInsensitive))
        return false;
    QFile script(":/xdzip/tools/import-ghost.py");
    if (!script.open(QIODevice::ReadOnly))
        return false;
    const auto body = script.readAll();
    const auto output = options.value("output").toString();
    if (body.isEmpty() || output.isEmpty() || QFileInfo::exists(output))
        return false;
    QStringList args;
#if defined(Q_OS_WIN)
    const auto program = QDir(qEnvironmentVariable("SystemRoot")).filePath("System32/wsl.exe");
    args << "--exec" << "/usr/bin/python3";
#elif defined(Q_OS_LINUX)
    const auto program = QStringLiteral("/usr/bin/python3");
#else
    const auto program = QString{};
#endif
    if (!QFileInfo(program).isExecutable())
        return false;
    // The guest password and paths never appear in process arguments. Only
    // the embedded, length-delimited script is compiled, followed by JSON.
    args << "-I" << "-c"
         << "import sys;exec(compile(sys.stdin.buffer.read(int(sys.stdin.buffer.readline())), "
            "'import-ghost.py', 'exec'))"
         << "--desktop";
    auto *process = new QProcess;
    m_ghost = process;
    process->setStandardErrorFile(QProcess::nullDevice());
    connect(process, &QProcess::readyReadStandardOutput, this, [this, process] {
        while (process->canReadLine()) {
            const auto stage = process->readLine().trimmed();
            if (stage == "missing")
                process->setProperty("missing", true);
            else if (stage == "copy" || stage == "restore" || stage == "publish")
                emit ghostStatus(QString::fromLatin1(stage));
        }
    });
    connect(process, &QProcess::errorOccurred, process, [process](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            process->deleteLater();
    });
    connect(process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) {
            m_ghost = nullptr;
            emit ghostStatus("missing");
        }
    });
    connect(process, &QProcess::finished, this,
            [this, process, output, source = m_sourcePath](int code, QProcess::ExitStatus status) {
                m_ghost = nullptr;
                if (status == QProcess::NormalExit && code == 0 && QFileInfo(output).isFile()) {
                    emit ghostStatus("done");
                    if (source == m_sourcePath && !m_closing)
                        openPath(output);
                } else {
                    emit ghostStatus(process->property("missing").toBool() ? "missing" : "failed");
                }
            });
    // Closing the owning session ends stdin. Let the importer reap QEMU and
    // discard its temporary media before disposing the process object.
    connect(process, &QProcess::finished, process, &QObject::deleteLater);
    process->start(program, args);
    auto data = QJsonDocument::fromVariant(options).toJson(QJsonDocument::Compact);
    process->write(QByteArray::number(body.size()) + '\n');
    process->write(body);
    process->write(data);
    process->write("\n");
    data.fill('\0');
    return true;
}

bool BrowserController::diagnoseVolumes() {
    if (!runtimeAvailable() || m_ready || m_busy || m_closing || m_openErrorCode.isEmpty() ||
        m_sourcePath.isEmpty())
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::DiagnoseVolumes;
    command.path = m_sourcePath.toStdString();
    submit(std::move(command));
    return true;
}

bool BrowserController::openSourceFolder() {
    return !m_sourcePath.isEmpty() && openDirectory(QFileInfo(m_sourcePath).absolutePath());
}

bool BrowserController::correctName(const QString &session, const QString &leaf) {
    if (!runtimeAvailable() || !m_ready || m_busy || m_closing || archiveMutationPending() ||
        m_browsingDetached || session != m_session || leaf.isEmpty() || leaf != m_suggestedName ||
        m_nestedFile)
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::CorrectName;
    command.session = m_session.toULongLong();
    submit(std::move(command));
    return true;
}

bool BrowserController::requestAnalysis(bool inspect, int entry) {
    if (!runtimeAvailable() || !m_ready || m_busy || m_closing || archiveMutationPending() ||
        m_browsingDetached)
        return false;
    m_analysis.clear();
    m_analysisSession = m_session;
    xdzip::reader::Command command{};
    command.kind =
        inspect ? xdzip::reader::CommandKind::Inspect : xdzip::reader::CommandKind::Analyze;
    command.focus_entry = static_cast<quint64>(qMax(0, entry));
    command.session = m_session.toULongLong();
    submit(std::move(command));
    return true;
}

void BrowserController::dismissAnalysis(const QString &session) {
    if (m_analysisSession != session)
        return;
    m_analysis.clear();
    m_analysisSession.clear();
    if (m_result.kind == RequestKind::Analysis && m_busy)
        cancel();
}

bool BrowserController::locateAnalysis(const QString &session, const QString &parent, int id) {
    if (session != m_session || session != m_analysisSession || m_analysis.isEmpty() || !m_ready ||
        m_busy || m_closing || m_browsingDetached || archiveMutationPending() || id < 1 ||
        id > m_archiveTotal)
        return false;
    const auto path = m_directoryPaths.contains(parent) ? parent : QString{};
    positionSearch({m_directoryPaths.value(path), path, {}, m_sort}, quint64(id));
    return true;
}

bool BrowserController::writeAnalysisReport(const QString &session, const QString &path) const {
    const QFileInfo target(path);
    if (session != m_session || session != m_analysisSession || m_analysis.isEmpty() || !m_ready ||
        m_closing || !target.isAbsolute() || target.isSymLink() ||
        target.suffix().compare("json", Qt::CaseInsensitive) != 0 ||
        target == QFileInfo(m_sourcePath))
        return false;
    // Keep the previous file intact if writing or committing the adjacent temporary fails.
    QSaveFile file(path);
    file.setDirectWriteFallback(false);
    return file.open(QIODevice::WriteOnly) && file.write(m_analysis) == m_analysis.size() &&
           file.commit();
}

bool BrowserController::exportAnalysis(const QString &session, QWindow *owner) {
    if (session != m_session || m_analysisSession != session || m_analysis.isEmpty())
        return false;
    QFileDialog dialog;
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setFileMode(QFileDialog::AnyFile);
    dialog.setWindowTitle(qtTrId("analysis.export"));
    dialog.setNameFilter("JSON (*.json)");
    dialog.setDefaultSuffix("json");
    dialog.selectFile("analysis.json");
    QPointer<BrowserController> guard(this);
    if (!execOwnedFileDialog(dialog, owner) || dialog.selectedFiles().isEmpty())
        return true;
    return guard && guard->writeAnalysisReport(session, dialog.selectedFiles().constFirst());
}

void BrowserController::positionSearch(const QueryState &criteria, quint64 entry,
                                       bool fromSearchResult, const QVariantMap &hit) {
    if (!entry || !m_ready || m_busy || m_closing || m_browsingDetached ||
        archiveMutationPending() || m_generation == std::numeric_limits<quint64>::max())
        return;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Browse;
    command.session = m_session.toULongLong();
    command.directory = criteria.directory.toStdString();
    command.text = criteria.search.toStdString();
    command.sort = static_cast<std::uint8_t>(criteria.sort);
    command.generation = ++m_generation;
    command.focus_entry = entry;
    Result result;
    result.kind = RequestKind::Query;
    result.criteria = criteria;
    result.discoveryHit = hit;
    result.focusEntry = entry;
    result.fromSearchResult = fromSearchResult;
    result.generation = command.generation;
    clearContentPreview();
    submitPrepared(std::move(command), std::move(result));
}

void BrowserController::extractMatches() {
    prepareExtractionIntent(false, {}, std::nullopt, true);
}

void BrowserController::search(const QString &text) {
    if (archiveMutationPending())
        return;
    if (!m_ready || m_closing || m_result.kind == RequestKind::Preflight || taskStarting() ||
        m_result.kind == RequestKind::CheckTarget || text.toUtf8().size() > 1024)
        return;
    m_toolbarError.clear();
    m_search = text;
    start({});
}
QVariantList BrowserController::tasks() const {
    QVariantList result;
    if (!m_queuedTask.isEmpty())
        result.append(m_queuedTask);
    else if (taskStarting() && !m_result.ticket.isEmpty() && !m_result.observedTask &&
             m_result.taskId.isEmpty())
        result.append(m_result.preparingTask);
    for (auto it = m_tasks.cend(); it != m_tasks.cbegin();) {
        --it;
        if (m_hiddenFinishedTasks.contains(it.key()) && it.value().value("terminal").toBool())
            continue;
        auto task = it.value();
        task.insert("cancelRequested",
                    !task.value("terminal").toBool() && m_cancellingTasks.contains(it.key()));
        result.append(task);
    }
    return result;
}
bool BrowserController::hasFinishedTasks() const {
    for (auto it = m_tasks.cbegin(); it != m_tasks.cend(); ++it)
        if (it.value().value("terminal").toBool() && !m_hiddenFinishedTasks.contains(it.key()))
            return true;
    return false;
}
void BrowserController::clearFinishedTasks() {
    bool changed = false;
    for (auto it = m_tasks.cbegin(); it != m_tasks.cend(); ++it)
        if (it.value().value("terminal").toBool() && !m_hiddenFinishedTasks.contains(it.key())) {
            m_hiddenFinishedTasks.insert(it.key());
            changed = true;
        }
    // Hide the history projection only. Backend state, pending acknowledgements,
    // passwords, cancellation and file lifetimes retain their original owner.
    if (changed)
        emit tasksChanged();
}
int BrowserController::activeTaskCount() const {
    const auto pendingTask =
        m_result.taskId.isEmpty() ? m_result.observedTask : m_result.taskId.toULongLong();
    const bool preparing =
        m_busy && (m_result.startsTask()) && (!pendingTask || !m_tasks.contains(pendingTask));
    const auto count = static_cast<int>(std::count_if(
                           m_tasks.cbegin(), m_tasks.cend(),
                           [](const auto &v) { return !v.value("terminal").toBool(); })) +
                       (preparing ? 1 : 0);
    return count == 0 && m_export && m_export->inOperation.load() ? 1 : count;
}
bool BrowserController::validCreationSecret(const QString &value) const {
    return !value.isEmpty() && value.size() <= 128 && value.isValidUtf16() &&
           value.toUtf8().size() <= 128 && std::none_of(value.cbegin(), value.cend(), [](QChar c) {
               return c.category() == QChar::Other_Control;
           });
}
bool BrowserController::changePassword(const QString &session, const QString &password,
                                       bool headers, bool remove, bool confirmed) {
    if (!protectionMode() || session != m_session ||
        (remove && (m_protectionMode != 2 || !password.isEmpty() || headers)) ||
        (!remove && !validCreationSecret(password)) || (headers && m_format != "7z") ||
        ((remove || (m_format == "7z" && !headers)) && !confirmed))
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::ChangePassword;
    command.session = session.toULongLong();
    command.encrypt = !remove;
    command.encrypt_headers = headers;
    command.all = confirmed;
    auto bytes = password.toUtf8();
    command.password = rust::String(bytes.constData(), static_cast<size_t>(bytes.size()));
    bytes.fill(char(0));
    submitArchiveEdit(std::move(command));
    return taskStarting();
}
QString BrowserController::credentialKey(const QString &task) const {
    if (m_sourceCredential.isEmpty() || m_nestedFile || !m_parents.isEmpty() ||
        !m_volumeName.isEmpty() || !ArchiveCredentials::available())
        return {};
    if (task != "open" && task != "preview") {
        const auto state = m_tasks.value(task.toULongLong());
        const auto kind = state.value("kind").toString();
        if (state.value("session") != m_session ||
            (kind != "extract" && kind != "check" && kind != "update" && kind != "rename" &&
             kind != "delete"))
            return {};
    }
    return m_sourceCredential;
}
bool BrowserController::answerPassword(const QString &id, const QString &prompt,
                                       const QString &value, bool remember, bool saved) {
    if (!remember && !saved)
        return submitPassword(id, prompt, value);
    const auto current = passwordPrompt();
    if (current.value("taskId") != id || current.value("promptId") != prompt ||
        (remember && !current.value("canRemember").toBool()) ||
        (saved && !current.value("saved").toBool()))
        return false;
    auto key = credentialKey(id);
    if (key.isEmpty() ||
        key != ArchiveCredentials::key(m_sourcePath, TaskBook::stamp(m_sourcePath)))
        return false;
    auto bytes = saved ? ArchiveCredentials::load(key) : value.toUtf8();
    const auto clear = qScopeGuard([&] { bytes.fill(char(0)); });
    if (bytes.isEmpty() || bytes.size() > 1024)
        return false;
    auto secret = QString::fromUtf8(bytes);
    const auto wipe = qScopeGuard([&] { secret.fill(QChar::Null); });
    if (secret.toUtf8() != bytes || !submitPassword(id, prompt, secret))
        return false;
    if (remember && !saved && (id != "open" || m_pending) &&
        (id != "preview" || m_previewRequest)) {
        const auto request = id == "open" ? QStringLiteral("open:") + QString::number(m_pending)
                             : id == "preview"
                                 ? QStringLiteral("preview:") + QString::number(m_previewRequest)
                                 : id;
        auto &pending = m_secrets[request];
        pending.prompt = prompt;
        pending.key = key;
        pending.value = std::move(bytes);
    }
    return true;
}
void BrowserController::finishCredential(const QString &request, bool success) {
    auto it = m_secrets.find(request);
    if (it == m_secrets.end())
        return;
    auto node = m_secrets.extract(it);
    const auto &item = node.mapped();
    if (success && !ArchiveCredentials::privateMode() && item.key == m_sourceCredential &&
        item.key == ArchiveCredentials::key(m_sourcePath, TaskBook::stamp(m_sourcePath)) &&
        !ArchiveCredentials::save(item.key, m_sourcePath, item.value)) {
        m_toolbarError = qtTrId("vault.unavailable");
        emit changed();
    }
}
QVariantMap BrowserController::passwordPrompt() const {
    if (!runtimeAvailable())
        return {};
    if (!m_openPasswordPrompt.isEmpty()) {
        auto result = m_openPasswordPrompt;
        const auto key = credentialKey(result.value("taskId").toString());
        result.insert("canRemember", !key.isEmpty());
        result.insert("saved", ArchiveCredentials::contains(key));
        return result;
    }
    for (auto it = m_tasks.cbegin(); it != m_tasks.cend(); ++it) {
        const auto &task = it.value();
        if (!m_cancellingTasks.contains(it.key()) && task.value("status") == "waiting_password" &&
            !task.value("passwordPromptId").toString().isEmpty())
            return {
                {"taskId", QString::number(it.key())},
                {"canRemember", !isArchiveEditTask(task.value("kind").toString()) &&
                                    !credentialKey(QString::number(it.key())).isEmpty()},
                {"saved", ArchiveCredentials::contains(credentialKey(QString::number(it.key())))},
                {"promptId", task.value("passwordPromptId")},
                {"name", task.value("passwordPromptName")},
                {"kind", task.value("kind")},
                {"protection", task.value("protection")},
                {"editing", isArchiveEditTask(task.value("kind").toString())},
                {"retry", task.value("passwordRetry")}};
    }
    return {};
}
void BrowserController::prepareExtraction(bool all, const QStringList &selectors) {
    prepareExtractionIntent(all, selectors, std::nullopt);
}
void BrowserController::quickExtract(const QString &destination) {
    if (!m_ready || m_busy || m_browsingDetached || !runtimeAvailable())
        return;

    const bool createFolder = destination == "sameName";
    auto target = QFileInfo(m_sourcePath).absolutePath();
    if (!createFolder && destination != "here") {
        static const QHash<QString, QStandardPaths::StandardLocation> locations{
            {"desktop", QStandardPaths::DesktopLocation},
            {"documents", QStandardPaths::DocumentsLocation},
            {"downloads", QStandardPaths::DownloadLocation}};
        const auto location = locations.constFind(destination);
        if (location == locations.cend())
            return;
        target = QStandardPaths::writableLocation(*location);
    }
    const bool unselected = selectedCount() == 0;
    prepareExtractionIntent(unselected && !searchActive(), {},
                            QuickExtraction{target, createFolder}, unselected && searchActive());
}
bool BrowserController::openDirectory(const QString &directory) {
    return m_directoryOpener ? m_directoryOpener(directory) : openOutputDirectory(directory);
}

void BrowserController::revealArchiveLocation() {
    if (!m_ready || m_sourcePath.isEmpty())
        return;

    if (!m_toolbarError.isEmpty()) {
        m_toolbarError.clear();
        emit changed();
    }
    revealPath(m_sourcePath);
}
bool BrowserController::revealExtracted(const QString &taskId, const QString &name) {
    const auto task = m_tasks.value(taskId.toULongLong());
    if (task.value("kind") != "extract" || !task.value("terminal").toBool() || name.isEmpty() ||
        name.contains(QChar::Null) || name.contains('\\') || name.contains(':') ||
        name.startsWith('/') || name.toUtf8().size() >= 1021)
        return false;
    const auto details = task.value("details").toList();
    if (!std::any_of(details.begin(), details.end(), [&](const QVariant &item) {
            const auto entry = item.toMap();
            return entry.value("status") == "completed" && entry.value("name") == name;
        }))
        return false;
    QDir folder(task.value("target").toString());
    if (!folder.isAbsolute() || !folder.exists() || task.value("target").toString().isEmpty())
        return false;
    const auto components = name.split('/');
    for (const auto &part : components) {
        if (part.isEmpty() || part == "." || part == "..")
            return false;
        const QFileInfo item(folder.filePath(part));
        if (!item.exists() || item.isSymLink() || item.isJunction())
            return false;
        folder.setPath(item.absoluteFilePath());
    }
    revealPath(folder.absolutePath());
    return true;
}

void BrowserController::revealPath(const QString &pathToSelect) {
    const QFileInfo source(pathToSelect);
    const auto folder = source.absolutePath();
    const auto openFolder = [this, folder, session = m_session] {
        if (m_session == session && !openDirectory(folder)) {
            m_toolbarError = qtTrId("desktop.cannotRevealArchive");
            emit changed();
        }
    };
    if (source.isFile()) {
#ifdef Q_OS_WIN
        if (SUCCEEDED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED))) {
            const auto uninitialize = qScopeGuard([] { CoUninitialize(); });
            PIDLIST_ABSOLUTE item = nullptr;
            const auto path = QDir::toNativeSeparators(source.absoluteFilePath()).toStdWString();
            // With zero child items, the absolute PIDL names the file to select.
            const bool selected =
                SUCCEEDED(SHParseDisplayName(path.c_str(), nullptr, &item, 0, nullptr)) &&
                SUCCEEDED(SHOpenFolderAndSelectItems(item, 0, nullptr, 0));
            CoTaskMemFree(item);
            if (selected)
                return;
        }
#elif defined(Q_OS_MACOS)
        if (revealArchiveInFinder(source.absoluteFilePath(), source.absolutePath()))
            return;
#elif defined(Q_OS_LINUX)
        const auto bus = QDBusConnection::sessionBus();
        if (bus.isConnected()) {
            auto message = QDBusMessage::createMethodCall(
                QStringLiteral("org.freedesktop.FileManager1"),
                QStringLiteral("/org/freedesktop/FileManager1"),
                QStringLiteral("org.freedesktop.FileManager1"), QStringLiteral("ShowItems"));
            const auto uri =
                QUrl::fromLocalFile(source.absoluteFilePath()).toString(QUrl::FullyEncoded);
            message << QStringList{uri} << QString{};
            auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(message, 5000), this);
            connect(watcher, &QDBusPendingCallWatcher::finished, this,
                    [openFolder](QDBusPendingCallWatcher *reply) {
                        if (reply->isError())
                            openFolder();
                        reply->deleteLater();
                    });
            return;
        }
#endif
    }
    openFolder();
}
void BrowserController::prepareExtractionIntent(bool all, const QStringList &selectors,
                                                std::optional<QuickExtraction> quick, bool matches,
                                                const QString &preferredFolder,
                                                const QString &selectorDirectory,
                                                bool openFolderAfter) {
    if (!m_ready || m_busy || m_closing || !runtimeAvailable())
        return;
    m_toolbarError.clear();
    if (matches) {
        if (!searchActive() || m_total <= 0)
            return;
        m_extractionSelectors = {QStringLiteral("q%1.%2.%3:0:%4")
                                     .arg(m_pageQuery)
                                     .arg(m_pageGeneration)
                                     .arg(m_pageRevision)
                                     .arg(m_total - 1)};
    } else {
        m_extractionSelectors = selectors.isEmpty() ? m_model.selectedIds() : selectors;
    }
    if (!all && m_extractionSelectors.isEmpty())
        return;
    m_extractionDirectory = selectors.isEmpty() ? m_directory : selectorDirectory;
    if (!all && std::any_of(m_extractionSelectors.cbegin(), m_extractionSelectors.cend(),
                            [](const QString &id) { return id.startsWith('q'); })) {
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::FreezeSelection;
        command.all =
            matches; // Exclude directory hits from the frozen set to avoid recursive expansion.
        command.session = m_session.toULongLong();
        for (const auto &id : m_extractionSelectors)
            command.selectors.push_back(rust::String(id.toStdString()));
        Result result;
        result.kind = RequestKind::FreezeSelection;
        result.quickExtraction = std::move(quick);
        result.preferredFolder = preferredFolder;
        result.openFolderAfter = openFolderAfter;
        submitPrepared(std::move(command), std::move(result));
        return;
    }
    presentExtractionIntent(all, quick, preferredFolder, openFolderAfter);
}
void BrowserController::presentExtractionIntent(bool all,
                                                const std::optional<QuickExtraction> &quick,
                                                const QString &preferredFolder,
                                                bool openFolderAfter) {
    QVariantList samples;
    for (int i : m_model.cachedRows()) {
        if (samples.size() >= 3)
            break;
        const auto *row = m_model.rowAt(i);
        if (all || m_extractionSelectors.contains(row->id))
            samples.append(QVariantMap{{"name", row->cells[0]},
                                       {"size", row->directory ? QString{} : row->cells[1]},
                                       {"directory", row->directory}});
    }
    m_extractionIntent = {{"session", m_session},
                          {"revision", QString::number(++m_extractionRevision)},
                          {"archive", m_title},
                          {"folder", m_archiveFolder},
                          {"all", all},
                          {"selectedCount", m_extractionSelectors.size()},
                          {"archiveCount", m_archiveTotal},
                          {"samples", samples},
                          {"target", preferredFolder.isEmpty()
                                         ? QFileInfo(m_sourcePath).absolutePath()
                                         : preferredFolder},
                          {"directFolder", !preferredFolder.isEmpty()},
                          {"openFolderAfter", openFolderAfter},
                          {"error", QString{}}};
    invalidateTarget();
    emit extractionChanged();
    if (!quick) {
        emit extractionReady();
    } else if (!m_browsingDetached) {
        queueTargetCheck(quick->target, false, {}, quick->createFolder);
    }
}
QString BrowserController::chooseWallpaper(QWindow *owner) {
    QFileDialog dialog(nullptr, systemDialogText("wallpaper.choose"), {},
                       systemDialogText("wallpaper.images") + " (*.png *.jpg *.jpeg *.webp *.bmp)");
    dialog.setFileMode(QFileDialog::ExistingFile);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().constFirst()
               : QString{};
}

QString BrowserController::chooseTarget(const QString &initial, QWindow *owner) {
    QFileDialog dialog(nullptr, systemDialogText("ui.3fb3d26f0ffd"), initial);
    dialog.setFileMode(QFileDialog::Directory);
    dialog.setOptions(QFileDialog::ShowDirsOnly | QFileDialog::DontResolveSymlinks);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}
QStringList BrowserController::chooseCreationInputs(bool directories, QWindow *owner) {
    QFileDialog dialog(nullptr, directories ? systemDialogText("ui.45da2d9c85d1")
                                            : systemDialogText("ui.ad9daebe00dc"));
    dialog.setFileMode(directories ? QFileDialog::Directory : QFileDialog::ExistingFiles);
    dialog.setOptions(QFileDialog::DontResolveSymlinks |
                      (directories ? QFileDialog::ShowDirsOnly : QFileDialog::Options{}));
    return execOwnedFileDialog(dialog, owner) ? dialog.selectedFiles() : QStringList{};
}
QString BrowserController::defaultTargetDirectory() const {
    const auto path = QStandardPaths::writableLocation(QStandardPaths::DownloadLocation);
    return !path.isEmpty() && QDir(path).exists() ? path : QDir::homePath();
}
void BrowserController::inspectCreationInputs(const QStringList &paths) {
    const auto bounded = paths.mid(0, 256);
    if (bounded == m_creationPreviewPaths || m_closing || !runtimeAvailable())
        return;
    m_creationPreviewPaths = bounded;
    m_creationInputs.clear();
    m_creationPreviewPending =
        !bounded.isEmpty() &&
        std::all_of(bounded.cbegin(), bounded.cend(), [](const QString &path) {
            return !path.contains(QChar::Null) && QString::fromUtf8(path.toUtf8()) == path;
        });
    emit creationInputsChanged();
    QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
}
void BrowserController::drainCreationUiWhenIdle() {
    if (m_busy || m_pending || m_closing || !runtimeAvailable())
        return;
    if (!m_createdArchivesToOpen.isEmpty()) {
        requestOpen(m_createdArchivesToOpen.takeFirst());
    } else if (m_pendingCreationTarget || m_pendingTarget) {
        const bool creation =
            !m_pendingTarget || (m_pendingCreationTarget &&
                                 m_pendingCreationTarget->sequence < m_pendingTarget->sequence);
        auto &pending = creation ? m_pendingCreationTarget : m_pendingTarget;
        m_activeTarget = std::exchange(pending, std::nullopt);
        if (!creation && (!m_ready || m_activeTarget->session != m_session ||
                          m_extractionIntent.value("session").toString() != m_session)) {
            finishTargetCheck(QStringLiteral("stale_session"));
            QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
            return;
        }
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::CheckTarget;
        command.session = creation ? 0 : m_activeTarget->session.toULongLong();
        command.path = rust::String(m_activeTarget->path.toStdString());
        command.target_identity = rust::String(m_activeTarget->identity.toStdString());
        submit(std::move(command));
    } else if (std::exchange(m_addition.pending, false)) {
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::InspectInputs;
        command.session = m_addition.session.toULongLong();
        command.directory = m_addition.directory.toStdString();
        for (const auto &path : m_addition.paths)
            command.inputs.emplace_back(path.toStdString());
        Result result;
        result.kind = RequestKind::InspectInputs;
        result.additionRevision = m_additionRevision;
        result.previewPaths = m_addition.paths;
        submitPrepared(std::move(command), std::move(result));
    } else if (std::exchange(m_creationPreviewPending, false)) {
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::InspectInputs;
        for (const auto &path : m_creationPreviewPaths)
            command.inputs.push_back(rust::String(path.toStdString()));
        submit(std::move(command));
        m_result.previewPaths = m_creationPreviewPaths;
    }
}
void BrowserController::checkCreationTarget(const QString &path) {
    queueTargetCheck(path, true);
}
void BrowserController::cancelCreationPreview() {
    ++m_planRevision;
    if (m_stopPlan)
        std::exchange(m_stopPlan, {})();
}
void BrowserController::previewCreation(const QVariantMap &options) {
    cancelCreationPreview();
    const auto revision = m_planRevision;
    auto scan = std::make_shared<rust::Box<xdzip::reader::PlanScan>>(xdzip::reader::plan_scan());
    m_stopPlan = [scan] { (*scan)->stop_plan(); };
    auto *watcher = new QFutureWatcher<QVariantMap>(this);
    connect(watcher, &QFutureWatcher<QVariantMap>::finished, this, [this, watcher, revision] {
        watcher->deleteLater();
        if (revision != m_planRevision)
            return;
        m_stopPlan = {};
        auto report = watcher->result();
        if (report.isEmpty())
            report.insert("error", "resource_limit");
        const auto code = report.value("error").toString();
        if (!code.isEmpty())
            report["error"] = code == "invalid_rules" ? qtTrId("plan.badRules") : explain(code);
        emit creationReviewed(report);
    });
    QPromise<QVariantMap> result;
    result.start();
    watcher->setFuture(result.future());
    // The worker owns the request and cancellation handle. Destroying the
    // controller disconnects the watcher without leaving a borrowed Qt pointer.
    QThreadPool::globalInstance()->start([scan, options, result = std::move(result)]() mutable {
        const auto request = QJsonDocument::fromVariant(options).toJson(QJsonDocument::Compact);
        const auto response = (*scan)->review_plan(rust::Str(request.constData(), request.size()));
        result.addResult(
            QJsonDocument::fromJson(QByteArray::fromRawData(response.data(), response.size()))
                .object()
                .toVariantMap());
        result.finish();
    });
}

QStringList BrowserController::creationNames(const QVariantList &inputs, const QString &pattern,
                                             const QString &suffix, bool separate,
                                             const QDateTime &when) const {
    if (inputs.isEmpty() || (separate && inputs.size() > 1024) || pattern.size() > 160 ||
        !when.isValid())
        return {};
    static const QRegularExpression tokens(
        QStringLiteral(R"(\{(name|dir|date|time|n)(?::(0?[1-9]))?\})"));
    static const QRegularExpression invalid(QStringLiteral(R"([\\/:*?"<>|\x00-\x1f])"));
    QStringList names;
    QSet<QString> used;
    for (int i = 0; i < (separate ? inputs.size() : 1); ++i) {
        const auto item = inputs.at(i).toMap();
        const QFileInfo info(item.value("path").toString());
        const auto source =
            item.value("directory").toBool() ? info.fileName() : info.completeBaseName();
        QString name;
        qsizetype previous = 0;
        auto matches = tokens.globalMatch(pattern);
        while (matches.hasNext()) {
            const auto match = matches.next();
            const auto key = match.captured(1);
            if (match.capturedLength(2) > 0 && key != "n")
                return {};
            const auto literal = pattern.mid(previous, match.capturedStart() - previous);
            if (literal.contains('{') || literal.contains('}'))
                return {};
            name += literal;
            if (key == "name")
                name += source.isEmpty() ? info.fileName() : source;
            else if (key == "dir")
                name += info.dir().dirName();
            else if (key == "date")
                name += when.toString("yyyy-MM-dd");
            else if (key == "time")
                name += when.toString("HH-mm-ss");
            else
                name += QStringLiteral("%1").arg(i + 1, match.captured(2).toInt(), 10, QChar('0'));
            previous = match.capturedEnd();
        }
        const auto rest = pattern.mid(previous);
        if (rest.contains('{') || rest.contains('}'))
            return {};
        name += rest;
        if (name.isEmpty() || name.endsWith('.') || name.trimmed() != name ||
            name.contains(invalid))
            return {};
        if (!name.endsWith(suffix, Qt::CaseInsensitive))
            name += suffix;
        auto key = name.normalized(QString::NormalizationForm_C).toCaseFolded();
        if (name.toUtf8().size() > 255 || used.contains(key))
            return {};
        used.insert(key);
        names.append(name);
    }
    return names;
}

bool BrowserController::validOutputTypes(const QString &text, bool includeOnly) const {
    const auto utf8 = text.toUtf8();
    return xdzip::reader::valid_output_types({utf8.constData(), size_t(utf8.size())}, includeOnly);
}
bool BrowserController::discoverySourceValid(const QVariantMap &place) const {
    const auto current = stamp(place.value("source").toString());
    return !current.isEmpty() && current == place.value("stamp").toString();
}
QVariantMap BrowserController::searchConditions(const QString &text) const {
    const auto utf8 = text.toUtf8();
    const auto data = xdzip::reader::search_conditions(rust::Str(utf8.constData(), utf8.size()));
    return QJsonDocument::fromJson(QByteArray::fromRawData(data.data(), qsizetype(data.size())))
        .object()
        .toVariantMap();
}
bool BrowserController::validCreationExclusions(const QString &text) const {
    const auto utf8 = text.toUtf8();
    return QString::fromUtf8(utf8) == text &&
           xdzip::reader::valid_creation_exclusions(rust::Str(utf8.constData(), utf8.size()));
}
void BrowserController::reportConversionUnavailable() {
    m_toolbarError = qtTrId("convert.unavailable");
    emit changed();
}
QVariantMap BrowserController::conversionSource(bool all) const {
    if (!m_ready || m_busy || m_closing || !runtimeAvailable() || m_session.isEmpty() ||
        (!all && !m_model.selectedCount()))
        return {};
    const auto selectors = all ? QStringList{} : m_model.selectedIds();
    if (!all && selectors.isEmpty())
        return {};
    const auto single = all ? (m_archiveTotal == 1 ? 0 : -1) : m_model.singleSelectedRow();
    const auto *row = single >= 0 ? m_model.rowAt(single) : nullptr;
    return {{"session", m_session},
            {"singleFile", row && !row->directory && row->physical},
            {"title", m_volumeName.isEmpty() ? m_title : m_volumeName},
            {"sourceGroup", m_sourceGroup},
            {"folder", QFileInfo(m_sourcePath).absolutePath()},
            {"all", all},
            {"count", all ? m_archiveTotal : m_model.selectedCount()},
            {"directory", all ? QString{} : m_directory},
            {"selectors", selectors}};
}

void BrowserController::startCreation(const QStringList &inputs, const QString &target,
                                      const QString &name, int method, int level,
                                      qulonglong volumeBytes, const QString &password, bool solid,
                                      bool encryptHeaders, const QString &exclusions,
                                      const QVariantMap &conversion, bool sha256Manifest,
                                      const QVariantMap &plan) {
    if (m_busy || !runtimeAvailable() || m_closing)
        return;
    const auto validText = [](const QString &value) {
        return !value.contains(QChar::Null) && QString::fromUtf8(value.toUtf8()) == value;
    };
    // Only validate transport ranges here. The Rust registry and creation
    // admission own format, method, level and option compatibility.
    if (method < 0 || method > 65535 || level < 0 || level > 255 || !validText(target) ||
        !validText(name) || std::any_of(inputs.cbegin(), inputs.cend(), [&](const QString &path) {
            return !validText(path);
        })) {
        m_creationError = explain("invalid_path");
        emit extractionChanged();
        return;
    }
    if (!validCreationExclusions(exclusions)) {
        m_creationError = qtTrId("create.invalidRules");
        emit extractionChanged();
        return;
    }
    if (volumeBytes > 24ULL * 1024 * 1024 * 1024 || !validText(password) ||
        password.toUtf8().size() > 128 ||
        std::any_of(password.cbegin(), password.cend(),
                    [](QChar c) { return c.category() == QChar::Other_Control; })) {
        m_creationError = explain("invalid_creation_options");
        emit extractionChanged();
        return;
    }
    xdzip::reader::Command command{};
    const bool converting = !conversion.isEmpty();
    if (converting) {
        const auto selectors = conversion.value("selectors").toStringList();
        command.all = conversion.value("all").toBool();
        const bool volumes = conversion.value("volumes").toBool();
        const int edit = conversion.value("volumeEdit").toInt();
        const bool adding = edit == 1 || edit == 2;
        if (!m_ready || conversion.value("session").toString() != m_session ||
            command.all != selectors.isEmpty() || adding != !inputs.isEmpty() ||
            !exclusions.isEmpty()) {
            m_creationError = explain("stale_session");
            emit extractionChanged();
            return;
        }
        if (edit < 0 || edit > 3 ||
            (edit && (!volumes || volumeBytes ||
                      !m_archiveStatistics.value("volumeEditBytes").toULongLong())) ||
            (volumes && (command.all != (edit != 3) || m_volumeName.isEmpty() ||
                         !password.isEmpty() || encryptHeaders || solid))) {
            m_creationError = explain("invalid_creation_options");
            emit extractionChanged();
            return;
        }
        command.volume_edit = static_cast<std::uint8_t>(edit);
        command.kind =
            volumes ? xdzip::reader::CommandKind::Volumes : xdzip::reader::CommandKind::Convert;
        command.session = m_session.toULongLong();
        command.directory = rust::String(conversion.value("directory").toString().toStdString());
        for (const auto &selector : selectors)
            command.selectors.push_back(rust::String(selector.toStdString()));
        command.target_identity =
            rust::String(conversion.value("identity").toString().toStdString());
    } else {
        command.kind = xdzip::reader::CommandKind::Create;
    }
    command.path = rust::String(QDir::cleanPath(target).toStdString());
    if (!converting && creationTargetMatches(target))
        command.target_identity =
            rust::String(m_creationTargetCheck.value("identity").toString().toStdString());
    command.text = rust::String(name.toStdString());
    for (const auto &path : inputs)
        command.inputs.push_back(rust::String(QDir::cleanPath(path).toStdString()));
    command.method = static_cast<std::uint16_t>(method);
    command.level = static_cast<std::uint8_t>(level);
    command.volume_bytes = volumeBytes;
    command.sha256_manifest = !converting && sha256Manifest;
    command.encrypt = !password.isEmpty();
    command.solid = solid;
    command.encrypt_headers = encryptHeaders;
    command.exclusions = rust::String(exclusions.toStdString());
    command.password = rust::String(password.toUtf8().toStdString());
    // A batch must not replace another tab's source, including aliases and volume sets.
    command.conflict = conversion.value("batch").toBool() || plan.value("batch").toBool() ? 2 : 0;
    if (!converting && !plan.isEmpty())
        command.creation_plan =
            QJsonDocument::fromVariant(plan).toJson(QJsonDocument::Compact).toStdString();
    m_creationError.clear();
    submit(std::move(command));
}
bool BrowserController::targetMatches(const QString &path) const {
    return m_targetCheck.value("valid").toBool() &&
           m_targetCheck.value("session").toString() == m_session &&
           m_extractionIntent.value("session").toString() == m_session &&
           QDir::cleanPath(path) == m_targetCheck.value("path");
}
bool BrowserController::creationTargetMatches(const QString &path) const {
    return m_creationTargetCheck.value("valid").toBool() &&
           QDir::cleanPath(path) == m_creationTargetCheck.value("path");
}
void BrowserController::invalidateTarget() {
    dismissLargeExtraction();
    ++m_targetRevision;
    m_pendingTarget.reset();
    m_targetCheck.clear();
    emit extractionChanged();
}
void BrowserController::invalidateCreationTarget() {
    ++m_creationTargetRevision;
    m_pendingCreationTarget.reset();
    m_creationTargetCheck.clear();
    emit extractionChanged();
}
void BrowserController::checkTarget(const QString &path, const QString &identity) {
    queueTargetCheck(path, false, identity);
}
void BrowserController::queueTargetCheck(const QString &path, bool creation,
                                         const QString &identity,
                                         std::optional<bool> quickCreateFolder) {
    if (!runtimeAvailable() ||
        (!creation && (!m_ready || m_extractionIntent.value("session").toString() != m_session)))
        return;
    auto &revision = creation ? m_creationTargetRevision : m_targetRevision;
    auto &pending = creation ? m_pendingCreationTarget : m_pendingTarget;
    auto &state = creation ? m_creationTargetCheck : m_targetCheck;
    ++revision;
    pending.reset();
    if (path.isEmpty() || QString::fromUtf8(path.toUtf8()) != path || path.contains(QChar::Null)) {
        state = {
            {"valid", false}, {"errorCode", "invalid_path"}, {"error", explain("invalid_path")}};
        if (quickCreateFolder.has_value()) {
            m_toolbarError = state.value("error").toString();
            emit changed();
        }
    } else {
        TargetRequest request{QDir::cleanPath(path),
                              creation ? QString{} : m_session,
                              revision,
                              ++m_targetSequence,
                              creation,
                              identity,
                              quickCreateFolder};
        pending = request;
        state = {{"path", request.path}, {"valid", false}, {"checking", true}};
    }
    emit extractionChanged();
    drainCreationUiWhenIdle();
}
std::optional<bool> BrowserController::finishTargetCheck(const QString &error, quint64 leftovers,
                                                         const QString &identity) {
    const auto request = std::exchange(m_activeTarget, std::nullopt);
    if (!request)
        return std::nullopt;
    const auto currentRevision = request->creation ? m_creationTargetRevision : m_targetRevision;
    if (request->revision != currentRevision)
        return std::nullopt;
    auto &state = request->creation ? m_creationTargetCheck : m_targetCheck;
    if (!request->creation && (request->session != m_session ||
                               m_extractionIntent.value("session").toString() != m_session)) {
        state = {
            {"valid", false}, {"errorCode", "stale_session"}, {"error", explain("stale_session")}};
        return std::nullopt;
    }
    const auto checkedError =
        error.isEmpty() && identity.isEmpty() ? QStringLiteral("target_changed") : error;
    state = {{"path", request->path},
             {"session", request->session},
             {"valid", checkedError.isEmpty()},
             {"identity", checkedError.isEmpty() ? identity : QString{}},
             {"errorCode", checkedError},
             {"error", checkedError.isEmpty() ? QString{} : explain(checkedError)},
             {"leftovers", QString::number(leftovers)}};
    if (!checkedError.isEmpty() && request->quickCreateFolder.has_value())
        m_toolbarError = state.value("error").toString();
    return checkedError.isEmpty() ? request->quickCreateFolder : std::nullopt;
}
void BrowserController::deferActiveTarget() {
    const auto request = std::exchange(m_activeTarget, std::nullopt);
    if (!request)
        return;
    const auto revision = request->creation ? m_creationTargetRevision : m_targetRevision;
    auto &pending = request->creation ? m_pendingCreationTarget : m_pendingTarget;
    if (request->revision == revision && !pending)
        pending = *request;
}
int BrowserController::completionActions(bool open, const QVariantMap &rules) {
    return (rules.value("locate").toBool() ? LocateOutput
            : open                         ? OpenFolder
                                           : 0) |
           (rules.value("sound").toBool() ? CompletionSound : 0) |
           (rules.value("closeTab").toBool() ? CloseSource : 0);
}
bool BrowserController::completedOutput(const QVariantMap &task) {
    return task.value("status") == "succeeded" && !task.value("creating").toBool() &&
           !task.value("outcomeUncertain").toBool() && !task.value("skippedFiles").toULongLong() &&
           (task.value("committedFiles").toULongLong() ||
            task.value("createdDirectories").toULongLong());
}
void BrowserController::finishExtraction(const QVariantMap &task, int actions) {
    if (!actions || !completedOutput(task))
        return;
    const auto target = task.value("target").toString();
    if (actions & CompletionSound)
        QApplication::beep();
    if (actions & CloseSource)
        emit closeExtractedSource(task.value("session").toString());
    if (target.isEmpty() || !(actions & (OpenFolder | LocateOutput)))
        return;
    if ((actions & LocateOutput) && task.value("committedFiles").toULongLong() == 1) {
        // The completed detail carries the final output name, including conflict renames.
        const auto details = task.value("details").toList();
        for (const auto &item : details) {
            const auto detail = item.toMap();
            if (detail.value("status") != "completed")
                continue;
            const auto path = QDir(target).filePath(detail.value("name").toString());
            if (QFileInfo(path).isFile()) {
                revealPath(path);
                return;
            }
        }
    }
    openDirectory(target);
}

void BrowserController::startExtraction(const QString &target, bool all, bool createFolder,
                                        int conflict, bool allowHighRatio, bool openAfter,
                                        int shellLayout, const QVariantMap &rules) {
    if (m_busy || !m_ready || !runtimeAvailable() ||
        m_extractionIntent.value("session") != m_session || !targetMatches(target) ||
        conflict < 0 || conflict > 5 || shellLayout < 0 || shellLayout > 2)
        return;
    xdzip::reader::Command command{};
    command.kind = rules.value("preview").toBool() ? xdzip::reader::CommandKind::PreviewOutput
                                                   : xdzip::reader::CommandKind::Extract;
    command.exclusions = rules.value("types").toString().toStdString();
    command.include_only = rules.value("includeOnly").toBool();
    command.output_mode = rules.value("mode").toUInt();
    command.strip = rules.value("strip").toUInt();
    command.flat = rules.value("flat").toBool();
    command.session = m_session.toULongLong();
    command.path = rust::String(m_targetCheck.value("path").toString().toStdString());
    command.target_identity =
        rust::String(m_targetCheck.value("identity").toString().toStdString());
    command.directory = rust::String(m_extractionDirectory.toStdString());
    if (!all)
        for (const auto &id : m_extractionSelectors)
            command.selectors.push_back(rust::String(id.toStdString()));
    command.all = all;
    command.create_folder = createFolder;
    command.shell_layout = static_cast<std::uint8_t>(shellLayout);
    const auto omit = rules.value("omitted").toList();
    if (omit.size() > 100000 ||
        (!omit.isEmpty() && rules.value("revision") != m_extractionIntent.value("revision")))
        return;
    for (const auto &value : omit) {
        const auto id = value.toString().toULongLong();
        if (!id)
            return;
        command.omitted_ids.push_back(id);
    }
    command.conflict = conflict >= 4 ? 0 : static_cast<std::uint8_t>(conflict);
    if (!command.output_mode) {
        const auto directories = rules.value("directories").toUInt();
        const auto restricted = rules.value("restricted").toUInt();
        if (directories > 2 || restricted > 2)
            return;
        command.conditional = conflict >= 4 ? conflict - 3 : 0;
        command.directory_policy = directories;
        command.restricted_policy = restricted;
    }
    dismissLargeExtraction();
    command.allow_high_ratio = allowHighRatio;
    m_pendingOpenAfter = completionActions(openAfter, rules);
    // Only the interactive extraction form may offer a larger budget.
    // Preserve exactly the reviewed selectors, destination identity and rules.
    Result result;
    result.kind = requestKind(command.kind);
    result.taskSession = command.session;
    if (!shellLayout && rules.contains("preview")) {
        result.review.emplace(ExtractionReview{command, m_targetRevision, m_pendingOpenAfter});
        result.review->command.kind = xdzip::reader::CommandKind::Extract;
    }
    submitPrepared(std::move(command), std::move(result));
}
void BrowserController::dismissLargeExtraction() {
    m_largeReview.reset();
}
bool BrowserController::confirmLargeExtraction(const QString &token) {
    if (!m_largeReview || token.isEmpty() || token != m_preflightReport.value("capacityToken") ||
        m_busy || m_closing || m_browsingDetached || !m_ready || !runtimeAvailable() ||
        m_largeReview->targetRevision != m_targetRevision ||
        m_largeReview->command.session != m_session.toULongLong() ||
        !targetMatches(QString::fromStdString(std::string(m_largeReview->command.path))))
        return false;
    auto review = std::move(*m_largeReview);
    dismissLargeExtraction();
    review.command.batches = m_preflightReport.value("batches").toULongLong() > 0;
    review.command.large_extraction = m_preflightReport.value("capacity") == "confirm";
    m_pendingOpenAfter = review.openAfter;
    submit(std::move(review.command));
    return true;
}
bool BrowserController::retryExtraction(const QString &id, const QString &target) {
    const auto task = m_tasks.value(id.toULongLong());
    if (task.value("session") != m_session || task.value("retryCount").toInt() <= 0 ||
        m_hiddenFinishedTasks.contains(id.toULongLong()))
        return false;
    return submitExtractionRetry(id.toULongLong(), target, {});
}
bool BrowserController::submitExtractionRetry(quint64 task, const QString &target,
                                              const QString &identity) {
    if (!task || m_busy || !m_ready || m_closing || !runtimeAvailable())
        return false;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::RetryExtraction;
    command.retry_task = task;
    command.session = m_session.toULongLong();
    command.path = target.toStdString();
    command.target_identity = identity.toStdString();
    submit(std::move(command));
    return true;
}
void BrowserController::replayAfterOpen(const QVariantMap &row, bool resume) {
    const auto params = row.value("params").toMap();
    if (!m_ready || m_busy || m_closing || !m_parents.isEmpty() ||
        m_sourcePath != params.value("source").toString() ||
        m_filenameEncoding != row.value("encoding").toString() ||
        TaskBook::stamp(m_sourcePath) != params.value("version").toString()) {
        m_toolbarError = explain("source_changed");
        emit changed();
        return;
    }
    if (row.value("kind") == "check") {
        startArchiveTest();
        return;
    }
    if (row.value("kind") != "extract")
        return;
    m_extractionIntent = {
        {"session", m_session}, {"archive", m_title}, {"all", params.value("all")}};
    m_replay = params;
    m_replay.insert("resume", resume);
    if (row.value("status") == "interrupted")
        m_replay.insert("replaces", row.value("id"));
    checkTarget(params.value("target").toString());
}
void BrowserController::replayAfterTarget() {
    const auto params = std::exchange(m_replay, {});
    const auto target = params.value("target").toString();
    if (m_browsingDetached || m_closing || !targetMatches(target) ||
        params.value("source") != m_sourcePath ||
        m_targetCheck.value("identity") != params.value("destination") ||
        TaskBook::stamp(m_sourcePath) != params.value("version").toString()) {
        m_toolbarError = explain("target_changed");
        emit changed();
        return;
    }
    xdzip::reader::Command c{};
    c.kind = xdzip::reader::CommandKind::Extract;
    c.session = m_session.toULongLong();
    c.path = target.toStdString();
    c.target_identity = m_targetCheck.value("identity").toString().toStdString();
    c.directory = params.value("directory").toString().toStdString();
    c.all = params.value("all").toBool();
    for (const auto &id : params.value("selected").toStringList())
        c.selectors.push_back(id.toStdString());
    c.create_folder = params.value("folder").toBool();
    c.exclusions = params.value("types").toString().toStdString();
    c.include_only = params.value("only").toBool();
    c.output_mode = quint8(params.value("mode").toUInt());
    c.strip = quint8(params.value("strip").toUInt());
    c.flat = params.value("flat").toBool();
    c.batches = params.value("batches").toBool();
    c.reconcile = params.value("resume").toBool();
    c.conflict = 0;
    m_pendingOpenAfter = 0;
    Result replay;
    replay.kind = RequestKind::Extraction;
    replay.taskSession = c.session;
    replay.replaces = params.value("replaces").toString();
    submitPrepared(std::move(c), std::move(replay));
}
void BrowserController::startArchiveTest() {
    if (m_busy || !m_ready || !runtimeAvailable())
        return;
    m_pendingOpenAfter = 0;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Check;
    command.session = m_session.toULongLong();
    submit(std::move(command));
}
void BrowserController::setTaskPaused(const QString &id, bool paused) {
    const auto task = id.toULongLong();
    if (task && runtimeAvailable() && !m_cancellingTasks.contains(task))
        m_connection->setTaskPaused(task, paused);
}
void BrowserController::cancelTask(const QString &id) {
    if (!id.isEmpty() && taskStarting() && id == m_result.ticket) {
        cancel();
        return;
    }
    if (id == QStringLiteral("preview")) {
        cancelContentPreview();
        return;
    }
    if (id == QStringLiteral("open")) {
        m_openPasswordPrompt.clear();
        m_nestedFile.reset();
        abortVisit();
        emit tasksChanged();
        return;
    }
    bool valid = false;
    const auto task = id.toULongLong(&valid);
    if (!valid || !task || m_cancellingTasks.contains(task) ||
        m_tasks.value(task).value("terminal").toBool())
        return;
    if (m_connection->cancelTask(task)) {
        m_cancellingTasks.insert(task);
        const auto state = m_tasks.value(task);
        if ((state.value("session").toString() == m_session &&
             isArchiveEditTask(state.value("kind").toString())) ||
            (m_result.kind == RequestKind::ArchiveEdit &&
             (m_result.taskId == id || m_result.observedTask == task)))
            m_archiveCancellationRequested = true;
        emit tasksChanged();
        emit changed();
    }
}
bool BrowserController::decideTask(const QString &id, const QString &prompt, int policy, bool all) {
    const auto task = m_tasks.constFind(id.toULongLong());
    if (!runtimeAvailable() || task == m_tasks.cend() || m_cancellingTasks.contains(task.key()) ||
        task->value("status") != "waiting" || prompt.isEmpty() ||
        task->value("promptId").toString() != prompt || policy < 1 || policy > 3)
        return false;
    if (policy == 1 && task->value("kind") == "create") {
        cancelTask(id);
        return m_cancellingTasks.contains(id.toULongLong());
    }
    return m_connection->decideTask(id.toULongLong(), prompt.toULongLong(),
                                    static_cast<quint8>(policy), all);
}
bool BrowserController::submitPassword(const QString &id, const QString &prompt,
                                       const QString &password) {
    if (!runtimeAvailable() || password.size() > 1024)
        return false;
    if (id == QStringLiteral("preview")) {
        if (m_busy || !m_previewEntry || m_openPasswordPrompt.value("taskId") != "preview" ||
            prompt.isEmpty() || m_openPasswordPrompt.value("promptId") != prompt)
            return false;
        const quint64 entry = m_previewEntry;
        auto bytes = password.toUtf8();
        const auto clear = qScopeGuard([&] { bytes.fill('\0'); });
        if (bytes.size() > 1024 || QString::fromUtf8(bytes) != password)
            return false;
        m_openPasswordPrompt.clear();
        emit tasksChanged();
        startContentPreview(entry, password, true, m_previewExtended);
        return true;
    }
    if (id == QStringLiteral("open")) {
        if (m_busy || prompt.isEmpty() || m_openPasswordPrompt.value("promptId") != prompt)
            return false;
        auto bytes = password.toUtf8();
        const auto clear = qScopeGuard([&] { bytes.fill('\0'); });
        if (bytes.size() > 1024 || QString::fromUtf8(bytes) != password)
            return false;
        m_openPasswordPrompt.clear();
        emit tasksChanged();
        if (m_nestedFile)
            openNestedFile(password);
        else
            start(m_sourcePath, password, true);
        return true;
    }
    const auto task = m_tasks.constFind(id.toULongLong());
    if (task == m_tasks.cend() || m_cancellingTasks.contains(task.key()) ||
        task->value("status") != "waiting_password" || prompt.isEmpty() ||
        task->value("passwordPromptId").toString() != prompt)
        return false;
    auto bytes = password.toUtf8();
    const auto clear = qScopeGuard([&] { bytes.fill('\0'); });
    if (bytes.size() > 1024 || QString::fromUtf8(bytes) != password)
        return false;
    return m_connection->submitPassword(id.toULongLong(), prompt.toULongLong(), std::move(bytes));
}
void BrowserController::openOutput(const QString &id) {
    const auto task = m_tasks.value(id.toULongLong());
    if (!task.value("openPath").toString().isEmpty()) {
        openTemporaryOutput(id.toULongLong());
        return;
    }
    if (!task.isEmpty())
        openDirectory(task.value("creating").toBool()
                          ? QFileInfo(task.value("target").toString()).absolutePath()
                          : task.value("target").toString());
}
bool BrowserController::openAssociatedFile(const QUrl &url) {
    return m_fileOpener ? m_fileOpener(url) : QDesktopServices::openUrl(url);
}

bool BrowserController::openTemporaryOutput(quint64 id) {
    if (m_preparingExternal.contains(id))
        return false;
    auto it = m_tasks.find(id);
    if (it == m_tasks.end() || it->value("status") != "succeeded" ||
        it->value("committedFiles").toString() != "1" || it->value("openPath").toString().isEmpty())
        return false;
    const auto url = QUrl::fromLocalFile(it->value("openPath").toString());
    const QFileInfo file(url.toLocalFile());
    const bool available = file.isFile() && !file.isSymLink();
    const bool accepted = available && openAssociatedFile(url);
    it->insert("openAccepted", accepted);
    const auto openError = accepted    ? QString{}
                           : available ? qtTrId("error.openExtractedFile")
                                       : qtTrId("error.temporaryFileExpired");
    it->insert("openError", openError);
    it->insert("error", openError);
    emit tasksChanged();
    return accepted;
}
void BrowserController::inspectSelection() {
    if (!canPreflight() || m_busy)
        return;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::PreviewOutput;
    command.session = m_session.toULongLong();
    command.path = QFileInfo(m_sourcePath).absolutePath().toStdString();
    command.all = m_model.selectedCount() == 0;
    command.create_folder = true;
    command.conflict = 2;
    command.directory = m_directory.toStdString();
    if (!command.all)
        for (const auto &id : m_model.selectedIds())
            command.selectors.push_back(id.toStdString());
    submit(std::move(command));
}
void BrowserController::restoreQuery() {
    m_directory = m_committedQuery.directory;
    m_location = m_committedQuery.location;
    m_search = m_committedQuery.search;
    m_sort = m_committedQuery.sort;
}
void BrowserController::clearListing() {
    m_model.replace({});
    replaceDirectories({});
    clearContentPreview();
    m_detail.clear();
}

void BrowserController::invalidateSnapshot() {
    clearNestedState();
    m_archiveOperation.clear();
    m_ready = false;
    m_committedQuery = {};
    restoreQuery();
    m_total = m_archiveTotal = 0;
    m_session.clear();
    m_navigationLimited = false;
    m_selectionAnchor.clear();
    m_selectionAnchorRow = -1;
    clearListing();
}
void BrowserController::cancel() {
    abortVisit();
    m_result.activation.reset();
    // Cleanup is part of the original cancellation and must not itself be cancelled.
    if (m_openCancellation != OpenCancellation::None)
        return;
    m_deferredQuery.reset();
    if (m_result.kind == RequestKind::ArchiveEdit) {
        const auto task =
            m_result.taskId.isEmpty() ? m_result.observedTask : m_result.taskId.toULongLong();
        if (task) {
            cancelTask(QString::number(task));
            return;
        }
    }
    // An accepted edit outlives its registration request, including hidden conflict waits.
    if (m_updateActive && m_queuedTask.isEmpty())
        for (auto task = m_tasks.cbegin(); task != m_tasks.cend(); ++task)
            if (!task->value("terminal").toBool() &&
                task->value("session").toString() == m_session &&
                isArchiveEditTask(task->value("kind").toString())) {
                cancelTask(QString::number(task.key()));
                return;
            }
    if (m_waiting) {
        const bool queued = !m_queuedTask.isEmpty();
        m_admissionRetry.stop();
        clearWaiting();
        if (queued) {
            m_pendingOpenAfter = 0;
            if (m_result.entryDocument)
                m_result.entryDocument->taskFinished(m_result.entrySave, false,
                                                     explain("cancelled"));
            if (m_result.kind == RequestKind::Export && m_export)
                m_export->finish({}, "cancelled");
            if (m_exportCopy) {
                m_exportCopy->finish("cancelled");
                m_exportCopy.reset();
            }
        }
        if (m_result.entryView && m_result.entryView->nested)
            abortVisit();
        if (m_result.entryView && m_result.entryView->document)
            m_result.entryView->document->failLoading(explain("cancelled"));
        m_result.entryView.reset();
        if (m_result.kind == RequestKind::Nested) {
            m_nestedFile.reset();
            m_result = {};
        }
        if (m_result.kind == RequestKind::Open) {
            beginCancelledOpenCleanup();
            return;
        }
        const bool cancellingComment = m_archiveOperation == "comment";
        m_busy = false;
        m_archiveOperation.clear();
        restoreQuery();
        m_message = explain("cancelled");
        if (cancellingComment) {
            m_result = {};
            emit archiveCommentSaveChanged({{"status", "cancelled"}, {"error", m_message}});
        }
        if (queued) {
            m_result = {};
            emit tasksChanged();
            QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
        }
        emit changed();
        return;
    }
    if (m_pending) {
        if (m_result.kind == RequestKind::Open)
            m_openCancellation = OpenCancellation::AwaitingOpen;
        m_connection->cancel(m_pending);
    }
}
void BrowserController::beginCancelledOpenCleanup() {
    // Open can have installed a runtime session even when its payload was discarded.
    // Snapshot the connection after the opening request finishes, then close that session.
    m_openCancellation = OpenCancellation::Snapshot;
    m_cancelledOpenSession = 0;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Snapshot;
    submit(std::move(command));
}
void BrowserController::finishCancelledOpenCleanup(const QString &error) {
    m_openCancellation = OpenCancellation::None;
    m_cancelledOpenSession = 0;
    m_result = {};
    m_hasPayload = false;
    m_busy = false;
    invalidateSnapshot();
    m_message = explain(error.isEmpty() ? QStringLiteral("cancelled") : error);
    QPointer<BrowserController> alive(this);
    emit changed();
    if (alive)
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
}
bool BrowserController::requestClose() {
    setNativeDragActive(false);
    if (m_connection->stopped())
        return true;
    if (m_closing)
        return false;
    m_closing = true;
    clearContentPreview();
    if (m_export) {
        m_export->cancelled = true;
        m_export->changed.notify_all();
    }
    if (m_exportCopy)
        m_exportCopy->finish("runtime_closed");
    m_deferredQuery.reset();
    m_pendingCreationTarget.reset();
    m_pendingTarget.reset();
    m_openCancellation = OpenCancellation::None;
    m_cancelledOpenSession = 0;
    m_admissionRetry.stop();
    clearWaiting();
    m_preflightReport.clear();
    m_message = qtTrId("ui.0ae60dd37b14");
    m_connection->shutdown();
    emit tasksChanged(); // Hide password input immediately when shutdown starts.
    emit changed();
    return false;
}
void BrowserController::releaseFont() {
    if (m_fontRequest)
        m_fontRequest->store(false);
    m_fontRequest.reset();
    PreviewImages::remove(std::exchange(m_fontToken, {}));
}
void BrowserController::requestFontSample(const QString &id, const QString &sample, int pixels,
                                          bool dark) {
    if (m_fontToken.isEmpty() || m_contentPreview.value("state") != "font" ||
        id != m_detail.value("id").toString() || sample.size() > 48 || pixels < 12 || pixels > 48)
        return;
    if (m_fontRequest)
        m_fontRequest->store(false);
    const auto current = m_fontRequest = std::make_shared<std::atomic_bool>(true);
    m_contentPreview["pending"] = true;
    m_contentPreview.remove("message");
    xdzip::runForUi(
        this,
        [token = m_fontToken, current,
         text = sample.trimmed().isEmpty() ? QStringLiteral("Aa Bb 123") : sample, pixels, dark] {
            ImagePreview::FontSample request{text, pixels, dark, {}};
            const auto image =
                PreviewImages::sample(token, request, [current] { return current->load(); });
            return std::make_pair(image, request.details);
        },
        [this, current](const auto &result) {
            if (m_fontRequest != current || !current->load())
                return;
            m_fontRequest.reset();
            PreviewImages::remove(m_contentPreview.take("image").toString());
            const auto url = PreviewImages::storeSample(result.first);
            if (url.isEmpty()) {
                const auto message =
                    result.first.isNull() ? qtTrId("preview.failed") : qtTrId("preview.imageBusy");
                if (!m_contentPreview.contains("family")) {
                    releaseFont();
                    m_contentPreview = {
                        {"state", "error"}, {"message", message}, {"action", "retry"}};
                } else {
                    m_contentPreview["pending"] = false;
                    m_contentPreview["message"] = message;
                }
            } else {
                m_contentPreview = result.second;
                m_contentPreview.insert("state", "font");
                m_contentPreview.insert("image", url);
            }
            emit changed();
        });
    emit changed();
}
void BrowserController::clearContentPreview() {
    releaseFont();
    PreviewImages::remove(m_contentPreview.value("image").toString());
    m_previewAdmissionRetry.stop();
    m_waitingPreview.reset();
    if (const auto request = std::exchange(m_previewRequest, 0)) {
        finishCredential(QStringLiteral("preview:") + QString::number(request), false);
        m_connection->cancel(request);
    }
    m_previewEntry = 0;
    m_previewAttempts = 0;
    m_previewExtended = false;
    m_previewKind = 0;
    m_previewBytes.clear();
    m_contentPreview.clear();
    if (m_openPasswordPrompt.value("taskId") == "preview") {
        m_openPasswordPrompt.clear();
        emit tasksChanged();
    }
}
void BrowserController::hideContentPreview() {
    if (m_contentPreview.isEmpty())
        return;
    clearContentPreview();
    emit changed();
}
void BrowserController::cancelContentPreview() {
    clearContentPreview();
    if (m_model.selectedCount() == 1 && m_detail.value("previewSupported").toBool())
        m_contentPreview = {{"state", "cancelled"}};
    emit changed();
}
void BrowserController::requestPreview(const QString &id) {
    if (!canPreview() || id != m_detail.value("id").toString())
        return;
    clearContentPreview();
    startContentPreview(id.toULongLong());
}
void BrowserController::continueContentPreview(const QString &id) {
    if (!canPreview() || id != m_detail.value("id").toString() ||
        m_contentPreview.value("action") != "continue")
        return;
    clearContentPreview();
    startContentPreview(id.toULongLong(), {}, false, true);
}
void BrowserController::startContentPreview(quint64 entry, const QString &password, bool supplied,
                                            bool extended) {
    if (!entry || m_busy || !m_ready || !runtimeAvailable())
        return;
    if (!supplied)
        m_previewAttempts = 0;
    m_previewEntry = entry;
    m_previewExtended = extended;
    m_contentPreview = {{"state", "loading"}};
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Preview;
    command.extended_preview = extended;
    command.text_preview_fallback = m_detail.value("textPreviewFallback").toBool();
    command.session = m_session.toULongLong();
    command.offset = entry;
    command.all = supplied;
    auto secret = password.toUtf8();
    command.password = rust::String(secret.constData(), static_cast<std::size_t>(secret.size()));
    secret.fill('\0');
    m_waitingPreview.emplace(std::move(command));
    m_previewAdmissionAttempts = 0;
    submitContentPreview();
}
void BrowserController::submitContentPreview() {
    if (!m_waitingPreview)
        return;
    const auto result = m_connection->submit(*m_waitingPreview);
    if (result.status == xdzip::reader::Admission::Busy && ++m_previewAdmissionAttempts < 32) {
        m_previewAdmissionRetry.start(1);
    } else {
        m_waitingPreview.reset();
        m_previewRequest = result.request_id;
        if (!m_previewRequest)
            m_contentPreview = {{"state", "error"}, {"message", qtTrId("preview.failed")}};
    }
    emit changed();
}
void BrowserController::receiveContentPreview(const xdzip::reader::Event &event) {
    using xdzip::reader::EventKind;
    if (event.kind == EventKind::Preview) {
        const bool isText = event.content_kind == 1;
        const bool font = event.content_kind == ImagePreview::FontKind;
        const bool media = event.content_kind == ImagePreview::MediaKind;
        const auto limit = isText || media ? qsizetype(256 * 1024) : ImagePreview::EncodedLimit;
        if (event.session == m_session.toULongLong() && event.content_entry == m_previewEntry &&
            event.content.size() <= size_t(limit) &&
            (isText || media || font || !ImagePreview::format(event.content_kind).isEmpty())) {
            m_previewKind = event.content_kind;
            m_previewBytes = QByteArray(reinterpret_cast<const char *>(event.content.data()),
                                        static_cast<qsizetype>(event.content.size()));
        }
        return;
    }
    if (event.kind != EventKind::Finished)
        return;

    finishCredential(QStringLiteral("preview:") + QString::number(m_previewRequest),
                     event.error.empty() && m_previewKind != 0);
    m_previewRequest = 0;
    auto code = QString::fromUtf8(event.error.data(), static_cast<qsizetype>(event.error.size()));
    const auto kind = std::exchange(m_previewKind, 0);
    auto bytes = std::exchange(m_previewBytes, {});
    if (code == "password_required" || code == "wrong_password" ||
        code == "password_or_integrity") {
        if (m_openPasswordGeneration != std::numeric_limits<quint64>::max() &&
            ++m_previewAttempts <= 10) {
            m_openPasswordPrompt = {{"taskId", "preview"},
                                    {"promptId", QString::number(++m_openPasswordGeneration)},
                                    {"name", m_detail.value("name")},
                                    {"kind", "preview"},
                                    {"retry", code != "password_required"}};
            m_contentPreview = {{"state", "password"}};
            emit changed();
            emit tasksChanged();
            return;
        }
        code = "preview_password_limit";
    }
    if (code.isEmpty() && kind == 1) {
        m_contentPreview = {{"state", "text"}, {"text", QString::fromUtf8(bytes)}};
    } else if (code.isEmpty() && kind == ImagePreview::MediaKind) {
        const auto info = QJsonDocument::fromJson(bytes).object();
        m_contentPreview =
            info.isEmpty() ? QVariantMap{{"state", "error"}, {"message", qtTrId("preview.failed")}}
                           : QVariantMap{{"state", "media"}, {"info", info.toVariantMap()}};
    } else if (code.isEmpty() && kind == ImagePreview::FontKind) {
        m_fontToken = PreviewImages::store(std::move(bytes), kind);
        m_contentPreview = m_fontToken.isEmpty()
                               ? QVariantMap{{"state", "error"},
                                             {"message", qtTrId("preview.imageBusy")},
                                             {"action", "retry"}}
                               : QVariantMap{{"state", "font"}, {"pending", true}};
    } else if (code.isEmpty() && kind && !bytes.isEmpty()) {
        const auto url = PreviewImages::store(std::move(bytes), kind);
        m_contentPreview = url.isEmpty() ? QVariantMap{{"state", "error"},
                                                       {"message", qtTrId("preview.imageBusy")},
                                                       {"action", "retry"}}
                                         : QVariantMap{{"state", "image"}, {"image", url}};
    } else {
        QString message;
        QString action;
        if (code == "preview_continue") {
            message = qtTrId("preview.sequential");
            action = QStringLiteral("continue");
        } else if (code == "preview_work_limit" || code == "preview_read_limit") {
            message = code == "preview_work_limit" ? qtTrId("preview.workLimit")
                                                   : qtTrId("preview.readLimit");
            action = QStringLiteral("extract");
        } else if (code == "preview_metadata_limit" || code == "preview_backend_limit" ||
                   code == "resource_limit") {
            message = code == "preview_metadata_limit" ? qtTrId("preview.metadataLimit")
                                                       : qtTrId("preview.backendLimit");
            action = QStringLiteral("extract");
        } else if (code == "preview_limit") {
            message = qtTrId("preview.entryLimit");
            action = QStringLiteral("extract");
        } else if (code == "preview_image_limit") {
            message = qtTrId("preview.imageLimit");
            action = QStringLiteral("extract");
        } else if (code == "preview_password_limit") {
            message = qtTrId("preview.passwordLimit");
            action = QStringLiteral("retry");
        } else if (code == "preview_encoding") {
            message = qtTrId("preview.encoding");
        } else if (code == "preview_unsupported") {
            message = qtTrId("preview.unsupported");
        } else {
            message = code.isEmpty() ? qtTrId("preview.failed") : explain(code);
            if (code == "integrity_error" || code == "invalid_archive")
                message = qtTrId("preview.damaged");
            else if (code != "source_changed" && code != "stale_session")
                action = QStringLiteral("retry");
        }
        m_contentPreview = {{"state", "error"}, {"message", message}, {"action", action}};
    }
    emit changed();
}
void BrowserController::seekName(const QString &prefix, int start) {
    stopSeeking();
    if (prefix.isEmpty() || prefix.size() > 512 || !m_ready || !m_model.rowCount() ||
        (m_busy && m_result.kind != RequestKind::ViewportPage))
        return;
    m_seekPrefix = prefix;
    m_seekRemaining = m_model.rowCount();
    m_seekRow = qMax(start, 0) % m_seekRemaining;
    advanceSeek();
}

void BrowserController::advanceSeek() {
    if (m_busy || !m_ready || m_closing || m_browsingDetached || archiveMutationPending())
        return;
    while (m_seekRemaining > 0) {
        const auto *item = m_model.rowAt(m_seekRow);
        if (!item) {
            // Probe one bounded batch per event-loop turn. Unmatched pages never
            // displace the visible rows from the viewport cache.
            fetchPage(m_seekRow);
            if (m_result.kind == RequestKind::ViewportPage)
                m_result.seeking = true;
            else
                stopSeeking();
            return;
        }
        if (item->cells.first().startsWith(m_seekPrefix, Qt::CaseInsensitive)) {
            stopSeeking();
            selectOnlyRow(m_seekRow);
            emit nameLocated(m_seekRow);
            return;
        }
        --m_seekRemaining;
        m_seekRow = (m_seekRow + 1) % m_model.rowCount();
    }
}
void BrowserController::drainPage() {
    if (m_desiredPage < 0 || m_busy || !m_ready || !runtimeAvailable() || !m_model.paged())
        return;
    const int offset = std::exchange(m_desiredPage, -1);
    if (m_model.rowAt(offset))
        return;
    fetchPage(offset);
}
void BrowserController::fetchPage(int offset) {
    if (offset < 0 || offset >= m_model.rowCount())
        return;
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Browse;
    command.session = m_session.toULongLong();
    command.directory = rust::String(m_committedQuery.directory.toStdString());
    command.text = rust::String(m_committedQuery.search.toStdString());
    command.sort = static_cast<std::uint8_t>(m_committedQuery.sort);
    command.offset = static_cast<std::uint64_t>(offset);
    command.query = m_pageQuery;
    command.generation = m_pageGeneration;
    command.revision = m_pageRevision;
    Result result;
    result.kind = RequestKind::ViewportPage;
    result.viewportOffset = offset;
    result.generation = m_pageGeneration;
    result.criteria = m_committedQuery;
    result.query = m_pageQuery;
    result.revision = m_pageRevision;
    result.session = m_session;
    submitPrepared(std::move(command), std::move(result));
}
void BrowserController::start(const QString &path, const QString &password, bool withPassword) {
    if (archiveMutationPending() || m_result.kind == RequestKind::Nested)
        return;
    xdzip::reader::Command command{};
    command.kind = path.isEmpty() ? xdzip::reader::CommandKind::Browse
                   : withPassword ? xdzip::reader::CommandKind::OpenWithPassword
                   : !m_filenameEncoding.isEmpty()
                       ? xdzip::reader::CommandKind::OpenWithFilenameEncoding
                       : xdzip::reader::CommandKind::Open;
    if (!path.isEmpty() && !withPassword) {
        watchSource(path);
        m_sourceCredential = ArchiveCredentials::key(path, m_openStamp);
    }
    if (withPassword) {
        auto secret = password.toUtf8();
        command.password =
            rust::String(secret.constData(), static_cast<std::size_t>(secret.size()));
        secret.fill('\0');
    }
    command.session = m_session.toULongLong();
    const auto bytes = path.toUtf8();
    command.path = rust::String(bytes.constData(), static_cast<std::size_t>(bytes.size()));
    command.directory = rust::String(m_directory.toStdString());
    const auto text = path.isEmpty()                ? m_search
                      : !m_selectedParent.isEmpty() ? m_selectedParent
                                                    : m_filenameEncoding;
    command.text = rust::String(text.toStdString());
    command.sort = static_cast<std::uint8_t>(m_sort);
    if (!path.isEmpty())
        m_generation = 0;
    if (m_generation == std::numeric_limits<quint64>::max()) {
        m_message = explain("resource_limit");
        emit changed();
        return;
    }
    command.generation = ++m_generation;
    const QueryState criteria{m_directory, m_location, m_search, m_sort};
    if (m_busy) {
        if (m_result.kind == RequestKind::CheckTarget)
            deferActiveTarget();
        m_deferredQuery.emplace(DeferredQuery{std::move(command), criteria});
        if (m_waiting) {
            m_admissionRetry.stop();
            clearWaiting();
            if (m_result.entryView && m_result.entryView->document)
                m_result.entryView->document->failLoading(explain("cancelled"));
            auto latest = std::move(*m_deferredQuery);
            m_deferredQuery.reset();
            submitQuery(std::move(latest.command), std::move(latest.criteria));
        } else if (m_pending)
            m_connection->cancel(m_pending);
        emit changed();
        return;
    }
    clearContentPreview();
    m_detail.clear();
    submitQuery(std::move(command), criteria);
}
void BrowserController::submitQuery(xdzip::reader::Command command, QueryState criteria) {
    Result result;
    result.kind = requestKind(command.kind);
    if (command.kind == xdzip::reader::CommandKind::Browse && !command.query)
        for (const auto &id : m_model.selectedIds())
            command.selectors.emplace_back(id.toStdString());
    result.criteria = std::move(criteria);
    result.generation = command.generation;
    submitPrepared(std::move(command), std::move(result));
}
BrowserController::RequestKind BrowserController::requestKind(xdzip::reader::CommandKind command) {
    using xdzip::reader::CommandKind;
    switch (command) {
    case CommandKind::Open:
    case CommandKind::OpenWithPassword:
    case CommandKind::OpenWithFilenameEncoding:
        return RequestKind::Open;
    case CommandKind::OpenNested:
    case CommandKind::OpenNestedWithPassword:
    case CommandKind::ReturnNested:
        return RequestKind::Nested;
    case CommandKind::Browse:
        return RequestKind::Query;
    case CommandKind::Snapshot:
        return RequestKind::Snapshot;
    case CommandKind::CloseSession:
        return RequestKind::CloseSession;
    case CommandKind::FreezeSelection:
        return RequestKind::FreezeSelection;
    case CommandKind::PreviewOutput:
    case CommandKind::Preflight:
        return RequestKind::Preflight;
    case CommandKind::CheckTarget:
        return RequestKind::CheckTarget;
    case CommandKind::InspectInputs:
        return RequestKind::InspectInputs;
    case CommandKind::RetryExtraction:
    case CommandKind::Extract:
    case CommandKind::OpenEntry:
    case CommandKind::OpenImage:
        return RequestKind::Extraction;
    case CommandKind::Volumes:
    case CommandKind::Convert:
    case CommandKind::Create:
        return RequestKind::Creation;
    case CommandKind::Maintain:
    case CommandKind::CreateEntry:
    case CommandKind::Update:
    case CommandKind::CopyEntries:
    case CommandKind::Move:
    case CommandKind::ChangePassword:
    case CommandKind::RenameEntry:
    case CommandKind::DeleteEntries:
    case CommandKind::SaveArchiveComment:
    case CommandKind::ReplaceEntryText:
        return RequestKind::ArchiveEdit;
    case CommandKind::ExportEntryContent:
        return RequestKind::EntryExport;
    case CommandKind::ArchiveComment:
        return RequestKind::ArchiveComment;
    case CommandKind::Recovery:
        return RequestKind::Recovery;
    case CommandKind::Discover:
        return RequestKind::Discover;
    case CommandKind::Hash:
        return RequestKind::Hash;
    case CommandKind::Compare:
        return RequestKind::Comparison;
    case CommandKind::DiagnoseVolumes:
        return RequestKind::VolumeReport;
    case CommandKind::CorrectName:
        return RequestKind::CorrectName;
    case CommandKind::Inspect:
    case CommandKind::Analyze:
        return RequestKind::Analysis;
    case CommandKind::Check:
        return RequestKind::ArchiveCheck;
    case CommandKind::ExportManifest:
        return RequestKind::ExportManifest;
    case CommandKind::Export:
    case CommandKind::PublishExport:
        return RequestKind::Export;
    case CommandKind::Preview:
        break; // Content preview has its own admission and response state.
    }
    Q_UNREACHABLE_RETURN(RequestKind::None);
}

void BrowserController::submit(xdzip::reader::Command command) {
    Result result;
    result.kind = requestKind(command.kind);
    result.taskSession = command.session;
    result.retryTask = command.retry_task;
    submitPrepared(std::move(command), std::move(result));
}
void BrowserController::submitPrepared(xdzip::reader::Command command, Result result) {
    dismissLargeExtraction();
    // Only an explicit Extract request owns the optional folder-opening intent.
    // Native exports and temporary file opens must not inherit an earlier choice.
    if (command.kind != xdzip::reader::CommandKind::Extract)
        m_pendingOpenAfter = 0;
    if (command.kind != xdzip::reader::CommandKind::CheckTarget &&
        command.kind != xdzip::reader::CommandKind::InspectInputs)
        m_preflightReport.clear();
    m_entryEditError.clear();
    if (result.kind == RequestKind::ArchiveEdit) {
        m_announceEdit = false;
        m_quickUndo.clear();
        m_archiveOperation = archiveEditOperation(command.kind);
        if (command.kind == xdzip::reader::CommandKind::Maintain)
            result.maintenance = command.conflict;
        m_archiveCancellationRequested = false;
    }
    if (result.startsTask()) {
        const bool local = m_parents.isEmpty() && m_volumeName.isEmpty() && !m_sourcePath.isEmpty();
        m_waitingClaim = TaskClaim::capture(command, m_sourcePath, local);
        if (m_book && !result.entryView) {
            result.historyPlan = TaskBook::describe(command, m_sourcePath, local);
            if (!result.historyPlan.isEmpty())
                result.historyPlan.insert("encoding", m_filenameEncoding);
        }
    }
    m_result = std::move(result);
    m_hasPayload = false;
    m_busy = true;
    // Both lanes share the reader worker. Foreground commands supersede preview reads
    // before they enter its queue, without discarding a preview already displayed.
    if (m_waitingPreview || m_previewRequest || m_openPasswordPrompt.value("taskId") == "preview")
        clearContentPreview();
    // Standalone tools present progress in their own windows. Keep the
    // welcome page's previous message intact when the tool closes.
    if (m_result.kind != RequestKind::CheckTarget && m_result.kind != RequestKind::InspectInputs &&
        m_result.kind != RequestKind::Recovery && m_result.kind != RequestKind::Hash &&
        m_result.kind != RequestKind::Discover && m_result.kind != RequestKind::VolumeReport)
        m_message = m_result.isCreationTask()                    ? qtTrId("ui.33495b6653c6")
                    : m_result.kind == RequestKind::ArchiveCheck ? qtTrId("integrity.starting")
                    : m_result.isExtractionTask()                ? qtTrId("ui.8cf09709f8f6")
                    : m_result.kind == RequestKind::Preflight    ? qtTrId("ui.d37d23d13df0")
                                                                 : qtTrId("ui.5126629edae6");
    // Keep the original queue position while capturing unreviewed roots. Only paths cross
    // to the worker. Reviewed additions keep their identities and credentials stay here.
    const bool capture =
        command.kind == xdzip::reader::CommandKind::Create ||
        (command.kind == xdzip::reader::CommandKind::Update && command.input_selection.empty());
    m_waiting.emplace(std::move(command));
    m_admissionAttempts = 0;
    if (capture) {
        const auto revision = ++m_inputRevision;
        m_capturingInputs = true;
        xdzip::runForUi(
            this,
            [inputs = std::move(m_waiting->inputs)]() mutable {
                xdzip::reader::Command selection{};
                selection.inputs = std::move(inputs);
                xdzip::reader::freeze_input_selection(selection);
                return selection;
            },
            [this, revision](auto result) {
                if (revision != m_inputRevision || !m_waiting || m_closing)
                    return;
                m_capturingInputs = false;
                m_waiting->inputs = std::move(result.inputs);
                m_waiting->input_selection = std::move(result.input_selection);
                m_waiting->input_selection_error = result.input_selection_error;
                // Later arrivals may already be in taskLine. The holder keeps its slot.
                if (taskOwners.contains(this) && m_queuedTask.isEmpty())
                    submitAdmitted();
                else
                    attemptSubmission();
            });
        if (acquireTaskSlot())
            emit changed();
        return;
    }
    attemptSubmission();
}
static QString eventText(const rust::String &value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

void BrowserController::refreshQueue() {
    QString phase;
    QList<TaskClaim> active;
    for (auto it = taskOwners.cbegin(); it != taskOwners.cend(); ++it) {
        active.append(it.value());
        for (const auto &task : std::as_const(it.key()->m_tasks)) {
            if (!task.value("terminal").toBool()) {
                phase = task.value("status").toString();
                break;
            }
        }
    }
    QList<QPointer<BrowserController>> changed;
    for (int i = 0; i < taskLine.size(); ++i) {
        auto *waiting = taskLine[i].data();
        auto &entry = waiting->m_queuedTask;
        const int limit = waiting->m_book ? waiting->m_book->limit() : 1;
        const auto reason = waiting->m_waitingClaim.blocked(active, limit);
        const auto blocker = limit == 1         ? phase
                             : reason.isEmpty() ? QStringLiteral("limit")
                                                : reason;
        if (entry.value("position").toInt() == i + 1 &&
            entry.value("queueSize").toInt() == taskLine.size() &&
            entry.value("blocker").toString() == blocker)
            continue;
        entry.insert("position", i + 1);
        entry.insert("queueSize", int(taskLine.size()));
        entry.insert("blocker", blocker);
        changed.append(taskLine[i]);
    }
    for (const auto &controller : std::as_const(changed))
        if (controller)
            emit controller->tasksChanged();
}

void BrowserController::moveQueuedTask(const QString &id, int step) {
    if (!runtimeAvailable() || id.isEmpty() || id != m_queuedTask.value("id").toString() ||
        (step != 1 && step != -1))
        return;
    const auto index = taskLine.indexOf(this);
    if (index < 0 || index + step < 0 || index + step >= taskLine.size())
        return;
    taskLine.move(index, index + step);
    refreshQueue();
}

void BrowserController::clearWaiting() {
    ++m_inputRevision;
    m_capturingInputs = false;
    m_waiting.reset();
    if (taskLine.removeAll(this)) {
        m_queuedTask.clear();
        refreshQueue();
    }
}

bool BrowserController::acquireTaskSlot() {
    // A native try_lock retry and input capture retain their original reservation.
    if (m_admissionAttempts && taskOwners.contains(this) && m_queuedTask.isEmpty())
        return true;
    QList<TaskClaim> active;
    for (auto it = taskOwners.begin(); it != taskOwners.end();) {
        auto *owner = it.key();
        const bool waiting = owner->taskStarting() && owner->m_waiting &&
                             (owner == this || !owner->m_queuedTask.isEmpty());
        if (owner->activeTaskCount() > (waiting ? 1 : 0) || (owner->taskStarting() && !waiting)) {
            active.append(it.value());
            ++it;
        } else
            it = taskOwners.erase(it);
    }
    const int limit = m_book ? m_book->limit() : 1;
    bool turn = true;
    for (const auto &prior : std::as_const(taskLine)) {
        if (prior == this)
            break;
        if (limit == 1 || prior->m_waitingClaim.conflicts(m_waitingClaim)) {
            turn = false;
            break;
        }
    }
    if (turn && !taskOwners.contains(this) && m_waitingClaim.blocked(active, limit).isEmpty()) {
        taskOwners.insert(this, m_waitingClaim);
        return true;
    }
    m_admissionRetry.start(100);
    if (!m_queuedTask.isEmpty()) {
        if (taskLine.front() == this)
            refreshQueue();
        return false;
    }
    using xdzip::reader::CommandKind;
    const auto &command = *m_waiting;
    const auto kind =
        m_result.kind == RequestKind::ArchiveEdit
            ? (m_archiveOperation == "add" ? QStringLiteral("update") : m_archiveOperation)
        : command.kind == CommandKind::Volumes ? QStringLiteral("volumes")
        : command.kind == CommandKind::Convert ? QStringLiteral("convert")
        : command.kind == CommandKind::Create  ? QStringLiteral("create")
        : command.kind == CommandKind::Check   ? QStringLiteral("check")
        : m_result.kind == RequestKind::Export || m_result.kind == RequestKind::EntryExport
            ? QStringLiteral("export")
            : QStringLiteral("extract");
    static quint64 sequence = 0;
    const auto ticket = QStringLiteral("q%1").arg(++sequence);
    m_result.ticket = ticket;
    const auto creating = m_result.kind == RequestKind::Creation;
    const auto name = creating ? eventText(command.text) : m_title;
    m_queuedTask = {{"id", ticket},           {"archive", name},
                    {"kind", kind},           {"creating", creating},
                    {"source", m_sourcePath}, {"target", eventText(command.path)},
                    {"status", "queued"},     {"terminal", false}};
    if (kind == "maintenance")
        m_queuedTask.insert("maintenance", m_result.maintenance);
    taskLine.append(this);
    refreshQueue();
    emit changed();
    if (creating || kind == "check" || (kind == "extract" && !m_result.entryView))
        emit taskQueued(ticket);
    return false;
}

void BrowserController::attemptSubmission() {
    if (!m_waiting || m_capturingInputs || (m_result.startsTask() && !acquireTaskSlot()))
        return;
    submitAdmitted();
}
void BrowserController::submitAdmitted() {
    // A short try_lock collision is not a failed user operation. Keep only this bounded DTO
    // and retry on a later event-loop turn; persistent saturation still reports Busy.
    auto *copy = m_copySource.data();
    if (copy && (!copy->ready() || !copy->runtimeAvailable() || copy->archiveMutationPending() ||
                 copy->sessionId().toULongLong() != m_waiting->offset))
        copy = nullptr;
    const auto result = m_connection->submit(*m_waiting, copy ? copy->m_connection.get() : nullptr);
    if (result.status == xdzip::reader::Admission::Busy && ++m_admissionAttempts < 32) {
        m_admissionRetry.start(1);
        emit changed();
        return;
    }
    const bool wasQueued = !m_queuedTask.isEmpty();
    if (wasQueued && result.status == xdzip::reader::Admission::Accepted) {
        m_result.preparingTask = m_queuedTask;
        m_result.preparingTask.remove("position");
        m_result.preparingTask.remove("queueSize");
        m_result.preparingTask.remove("blocker");
        m_result.preparingTask.insert("status", "preparing");
    }
    clearWaiting();
    if (result.status != xdzip::reader::Admission::Accepted) {
        setNativeDragActive(false);
        m_busy = false;
        if (wasQueued)
            emit tasksChanged();
        const auto code = result.status == xdzip::reader::Admission::Closed ? "runtime_unavailable"
                          : result.status == xdzip::reader::Admission::Invalid ? "invalid_request"
                          : result.status == xdzip::reader::Admission::Exhausted
                              ? "identifier_exhausted"
                              : "busy";
        if (m_result.kind == RequestKind::CheckTarget) {
            finishTargetCheck(QString::fromLatin1(code));
            m_result = {};
            emit extractionChanged();
            emit changed();
            QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
            return;
        }
        if (m_result.kind == RequestKind::InspectInputs) {
            if (m_result.additionRevision)
                finishAdditionReview(QString::fromLatin1(code));
            m_result = {};
            emit creationInputsChanged();
            emit changed();
            QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
            return;
        }
        if (m_openCancellation == OpenCancellation::Snapshot ||
            m_openCancellation == OpenCancellation::Closing) {
            finishCancelledOpenCleanup(QString::fromLatin1(code));
            return;
        }
        restoreQuery();
        if (m_result.kind == RequestKind::VolumeReport) {
            m_result = {};
            emit changed();
            emit volumeReport({{"failed", true}});
            return;
        }
        if (m_result.kind == RequestKind::Discover) {
            m_result = {};
            emit changed();
            emit discoveryLoaded({{"error", explain(code)}});
            return;
        }
        if (m_result.kind == RequestKind::Recovery || m_result.kind == RequestKind::Hash) {
            const bool recovery = m_result.kind == RequestKind::Recovery;
            m_result = {};
            emit changed();
            if (recovery)
                emit recoveryLoaded({{"error", explain(code)}});
            else
                emit hashLoaded({{"error", explain(code)}});
            return;
        }
        m_message = explain(code);
        if (m_result.entryView && m_result.entryView->nested) {
            abortVisit();
            m_toolbarError = m_message;
        }
        if (m_result.entryView && m_result.entryView->document)
            m_result.entryView->document->failLoading(m_message);
        m_result.entryView.reset();
        if (m_result.entryDocument)
            m_result.entryDocument->taskFinished(m_result.entrySave, false, m_message);
        if (m_result.kind == RequestKind::Comparison) {
            const int mode = m_result.maintenance;
            m_result = {};
            if (mode >= 0)
                emit maintenanceLoaded(mode, {{"error", m_message}});
            else
                emit comparisonLoaded({{"error", m_message}});
        }
        if (m_result.kind == RequestKind::Analysis) {
            m_result = {};
            emit analysisLoaded({{"error", m_message}});
        }
        if (m_result.kind == RequestKind::ArchiveComment) {
            m_result = {};
            emit archiveCommentLoaded({{"error", m_message}});
        }
        if (m_result.kind == RequestKind::Nested) {
            m_nestedFile.reset();
            m_result = {};
            m_toolbarError = m_message;
        }
        if (m_result.quickExtraction)
            m_toolbarError = m_message;
        if (m_result.isCreationTask())
            m_creationError = m_message;
        if (m_result.kind == RequestKind::ArchiveEdit) {
            if (m_archiveOperation == "maintenance")
                m_toolbarError = m_message;
            if (isEntryEdit(m_archiveOperation))
                m_entryEditError = m_message;
            if (m_archiveOperation == "comment")
                emit archiveCommentSaveChanged({{"status", "failed"}, {"error", m_message}});
            m_archiveOperation.clear();
        }
        if (m_result.kind == RequestKind::Export && m_export)
            m_export->finish({}, "runtime_unavailable");
        if (m_exportCopy) {
            m_exportCopy->finish("runtime_unavailable");
            m_exportCopy.reset();
        }
        emit changed();
        return;
    }
    m_pending = result.request_id;
    if (m_book && !m_result.historyPlan.isEmpty()) {
        const auto id = m_book->begin(std::exchange(m_result.historyPlan, {}));
        m_recordIds.insert(m_pending, id);
        if (!m_result.replaces.isEmpty() && !m_book->failed())
            m_book->remove(std::exchange(m_result.replaces, {}));
    }
    if (wasQueued)
        emit tasksChanged();
    emit changed();
}
QVariantMap BrowserController::projectTaskSnapshot(const xdzip::reader::TaskSnapshot &t,
                                                   const QString &status, bool terminal) const {
    const auto previous = m_tasks.value(t.id);
    QVariantList details;
    for (const auto &entry : t.details)
        details.append(QVariantMap{{"name", eventText(entry.name)},
                                   {"originalName", eventText(entry.original_name)},
                                   {"size", QString::number(entry.size)},
                                   {"status", eventText(entry.status)},
                                   {"errorCode", eventText(entry.error)},
                                   {"error", explain(eventText(entry.error))}});
    QVariantMap value{
        {"openPath", eventText(t.open_path)},
        {"openAccepted", previous.value("openAccepted", false)},
        {"openError", previous.value("openError")},
        {"details", details},
        {"retryCount", int(t.retry_count)},
        {"omittedDetails", QString::number(t.omitted_details)},
        {"externalReader", t.external_reader},
        {"outputParts", QString::number(t.output_parts)},
        {"creating", t.creating},
        {"protection", previous.value("protection", m_archiveOperation == "protection" &&
                                                        eventText(t.kind) == "update")},
        {"kind", eventText(t.kind)},
        {"format", eventText(t.format)},
        {"source", eventText(t.source)},
        {"totalKnown", t.total_known},
        {"archive",
         t.creating
             ? QVariant(QFileInfo(eventText(t.target)).fileName())
             : previous.value("archive", !t.source.empty()
                                             ? QVariant(QFileInfo(eventText(t.source)).fileName())
                                             : m_extractionIntent.value("archive", m_title))},
        {"id", QString::number(t.id)},
        {"session", QString::number(t.session)},
        {"status", status},
        {"terminal", terminal},
        {"target", eventText(t.target)},
        {"current", eventText(t.current)},
        {"files", QString::number(t.files)},
        {"declaredBytes", QString::number(t.declared_bytes)},
        {"decodedBytes", QString::number(t.decoded_bytes)},
        {"readBytes", QString::number(t.read_bytes)},
        {"batchIndex", QString::number(t.batch_index)},
        {"batchProcessed", QString::number(t.batch_processed)},
        {"batchCount", QString::number(t.batch_count)},
        {"physicalRecords", QString::number(t.physical_records)},
        {"verifiedRecords", QString::number(t.verified_records)},
        {"verifiedFiles", QString::number(t.verified_files)},
        {"verifiedBytes", QString::number(t.verified_bytes)},
        {"writtenBytes", QString::number(t.written_bytes)},
        {"committedBytes", QString::number(t.committed_bytes)},
        {"committedFiles", QString::number(t.committed_files)},
        {"skippedFiles", QString::number(t.skipped_files)},
        {"createdDirectories", QString::number(t.created_directories)},
        {"elapsedMs", QString::number(t.elapsed_ms)},
        {"canPause", t.can_pause},
        {"ticket", previous.value("ticket")},
        {"errorCode", eventText(t.error)},
        {"error", t.error.empty()                     ? previous.value("openError").toString()
                  : eventText(t.error) == "cancelled" ? qtTrId("ui.d7df27ca8d31")
                                                      : explain(eventText(t.error))},
        {"cleanupWarning", t.cleanup_warning},
        {"outcomeUncertain", t.outcome_uncertain},
        {"leftovers", QString::number(t.leftovers)},
        {"promptId", t.prompt_id ? QString::number(t.prompt_id) : QString{}},
        {"promptName", eventText(t.prompt_name)},
        {"passwordPromptId",
         t.password_prompt_id ? QString::number(t.password_prompt_id) : QString{}},
        {"passwordPromptName", eventText(t.password_prompt_name)},
        {"passwordRetry", t.password_retry},
        {"existingBytes", QString::number(t.existing_bytes)},
        {"incomingBytes", QString::number(t.incoming_bytes)},
        {"renamePath", QDir::toNativeSeparators(eventText(t.rename_path))},
        {"overwriteAllowed", t.overwrite_allowed}};
    if (status == "failed" && isArchiveEditTask(eventText(t.kind)) && !m_parents.isEmpty() &&
        QString::number(t.session) == m_session) {
        value["error"] = eventText(t.current) + "  " + value.value("error").toString() + " " +
                         qtTrId("editing.alternative");
    }
    const auto incoming = t.incoming_modified_dos;
    const QDate date(1980 + (incoming >> 25), (incoming >> 21) & 15, (incoming >> 16) & 31);
    const QTime time((incoming >> 11) & 31, (incoming >> 5) & 63, (incoming & 31) * 2);
    value.insert("incomingModified", date.isValid() && time.isValid()
                                         ? QLocale().toString(date, qtTrId("format.date")) + " " +
                                               QLocale().toString(time, qtTrId("format.time"))
                                         : QString{});
    bool validTime = false;
    const auto existingTime = eventText(t.existing_modified).toLongLong(&validTime);
    value.insert("existingModified",
                 validTime ? QLocale().toString(QDateTime::fromSecsSinceEpoch(existingTime),
                                                qtTrId("format.dateTime"))
                           : QString{});
    return value;
}

void BrowserController::receiveTaskUpdate(const xdzip::reader::Event &event) {
    const auto &t = event.task;
    // The independent task lane can publish before TaskAccepted. Bind only
    // this pending request/session; the real acknowledgement still gates UI intent.
    if (taskStarting() && m_pending && event.request_id == m_pending && t.id &&
        t.session == m_result.taskSession && !m_result.observedTask) {
        m_result.observedTask = t.id;
        trackEntryTask(t.id);
    }
    handleTransferTask(t);
    const auto status = eventText(t.status);
    const bool terminal = status == "succeeded" || status == "failed" || status == "cancelled";
    if (m_tasks.value(t.id).value("terminal").toBool() && !terminal)
        return;
    if (terminal)
        finishCredential(QString::number(t.id),
                         status == "succeeded" && QString::number(t.session) == m_session);
    if (status == "waiting_password") {
        auto it = m_secrets.find(QString::number(t.id));
        if (it != m_secrets.end() && it->second.prompt != QString::number(t.password_prompt_id))
            m_secrets.erase(it);
    }
    if (terminal)
        m_cancellingTasks.remove(t.id);
    const bool firstSuccess =
        status == "succeeded" && !m_tasks.value(t.id).value("terminal").toBool();
    auto snapshot = projectTaskSnapshot(t, status, terminal);
    // Runtime update tasks share their kind with additions. Keep the requested action
    // across both event orderings and subsequent refreshes after the request ends.
    const auto maintenance = m_tasks.value(t.id).value("maintenance").toInt();
    if (maintenance > 0)
        snapshot.insert("maintenance", maintenance);
    else if (m_result.kind == RequestKind::ArchiveEdit && m_result.maintenance > 0 &&
             (m_result.observedTask == t.id || m_result.taskId == QString::number(t.id)))
        snapshot.insert("maintenance", m_result.maintenance);
    if (m_pending && event.request_id == m_pending && t.session == m_result.taskSession &&
        t.id == m_result.observedTask && !m_result.ticket.isEmpty())
        snapshot.insert("ticket", m_result.ticket);
    // Restart the rate sample after an interactive wait. Elapsed time itself
    // remains the runtime's wall clock and includes all waits.
    const auto old = m_tasks.value(t.id);
    const auto phase = old.value("status").toString();
    const bool reset = phase == "paused" || phase == "pausing" || phase == "waiting" ||
                       phase == "waiting_password" || old.value("awaitingSample").toBool();
    // Resume acknowledgements reuse the last parked counters. The next real
    // checkpoint carries the wait in its elapsed time and starts the new sample.
    if (reset && old.value("elapsedMs") == snapshot.value("elapsedMs"))
        snapshot.insert("awaitingSample", true);
    for (const auto *field :
         {"elapsedMs", "readBytes", "verifiedBytes", "writtenBytes", "decodedBytes"}) {
        const auto key = QStringLiteral("base_") + field;
        snapshot.insert(key, reset ? snapshot.value(field) : old.value(key, 0));
    }
    m_tasks.insert(t.id, snapshot);
    if (m_book && m_recordIds.contains(event.request_id)) {
        const auto record = m_recordIds.value(event.request_id);
        if (terminal)
            m_recordIds.remove(event.request_id);
        m_book->update(record, snapshot);
    }
    if (eventText(t.kind) == "comment" && QString::number(t.session) == m_session)
        emit archiveCommentSaveChanged(m_tasks.value(t.id));
    if (firstSuccess && !t.open_path.empty()) {
        QStringList paths, identities;
        for (const auto &path : t.open_sources)
            paths.append(eventText(path));
        for (const auto &identity : t.open_identities)
            identities.append(eventText(identity));
        if (m_externalReads.contains(t.id)) {
            auto copy = m_externalReads.take(t.id);
            copy.path = eventText(t.open_path);
            copy.paths = std::move(paths);
            copy.identities = std::move(identities);
            watchExternal(t.id, std::move(copy));
        } else if (!finishEntryOpen(t.id, eventText(t.open_path), std::move(paths),
                                    std::move(identities)))
            openTemporaryOutput(t.id);
    }
    if (terminal)
        finishEntryTask(t.id, status == "succeeded", m_tasks.value(t.id).value("error").toString(),
                        t.replacement_entry, eventText(t.replacement_identity));
    const auto kind = eventText(t.kind);
    if (kind == "replace-text" && terminal && !firstSuccess &&
        QString::number(t.session) == m_session) {
        m_updateActive = false;
        m_archiveOperation.clear();
        emit changed();
    }
    // An unsuccessful rename or deletion leaves the original view and its selection valid
    // only if the source still has the same identity, length and modification time.
    if (isEntryEdit(kind) && status == "failed" && terminal &&
        QString::number(t.session) == m_session && !m_openStamp.isEmpty() &&
        m_openStamp == TaskBook::stamp(m_sourcePath) && eventText(t.error) != "source_changed") {
        m_updateActive = false;
        m_archiveOperation.clear();
        if (!old.value("terminal").toBool())
            emit editCorrectionAvailable();
        emit changed();
    } else if (isArchiveEditTask(kind) && terminal && status != "succeeded" &&
               !m_parents.isEmpty() && m_session == QString::number(t.session)) {
        // No outer commit took place. Keep the current selection available for export.
        m_updateActive = false;
        m_archiveOperation.clear();
        emit changed();
    } else if (isArchiveEditTask(kind) && terminal &&
               (kind != "replace-text" || status == "succeeded") &&
               !m_tasks.value(t.id).value("updateRefreshed").toBool()) {
        m_tasks[t.id].insert("updateRefreshed", true);
        const auto session = QString::number(t.session), source = eventText(t.source);
        if (session == m_session) {
            m_updateActive = true;
            m_announceEdit = firstSuccess;
            m_offerUndo = !m_tasks.value(t.id).value("protection").toBool() &&
                          m_tasks.value(t.id).value("maintenance").toInt() != 1;
        }
        if (firstSuccess && m_tasks.value(t.id).value("protection").toBool() &&
            session == m_session && !m_sourceCredential.isEmpty() && m_parents.isEmpty() &&
            !ArchiveCredentials::forget(m_sourceCredential))
            m_toolbarError = qtTrId("vault.unavailable");
        if (firstSuccess && !source.isEmpty())
            emit archiveContentsCommitted(source);
        QTimer::singleShot(0, this,
                           [this, session, source] { refreshAfterUpdate(session, source); });
    }
    if (eventText(t.kind) == "create" && firstSuccess && t.output_parts > 0 && !shellOperation) {
        m_createdArchivesToOpen.append(eventText(t.target));
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
    }
    while (m_tasks.size() > 64) {
        auto oldest = std::find_if(m_tasks.begin(), m_tasks.end(),
                                   [](const auto &v) { return v.value("terminal").toBool(); });
        if (oldest == m_tasks.end())
            break;
        m_hiddenFinishedTasks.remove(oldest.key());
        m_tasks.erase(oldest);
    }
    if (eventText(t.error) == "source_changed" && QString::number(t.session) == m_session) {
        m_result.error = "source_changed";
        m_deferredQuery.reset();
        if (m_pending)
            m_connection->cancel(m_pending);
        invalidateSnapshot();
        m_message = explain("source_changed");
        emit changed();
    }
    if (terminal)
        finishExtraction(snapshot, m_openAfterTasks.take(t.id));
    // A single drain can contain many progress samples. Keep the latest counters but
    // refresh all tab and task models at most once per frame for steady progress.
    const auto reading = m_entryReadTasks.constFind(t.id);
    const bool smallRead = reading != m_entryReadTasks.cend() && reading->document &&
                           reading->document->m_source.smallText &&
                           (status == "running" || status == "preparing" || status == "queued" ||
                            status == "verifying" || status == "committing");
    if (((status == "running" && phase == status) || smallRead) && t.error.empty()) {
        if (!m_progressRefresh.isActive())
            m_progressRefresh.start(16);
    } else {
        emit tasksChanged();
    }
}

void BrowserController::receivePage(const xdzip::reader::Event &event) {
    if (m_deferredQuery)
        return; // superseded generation never adds rows or commits
    const bool viewportPage = m_result.kind == RequestKind::ViewportPage;
    if (!viewportPage && !m_result.isQuery()) {
        m_result.error = "stale_query";
        return;
    }
    const auto limits = xdzip::reader::metadata_limits();
    if (event.query == 0 || event.revision == 0 || event.generation != m_result.generation ||
        (m_result.query && (event.query != m_result.query || event.revision != m_result.revision ||
                            QString::number(event.session) != m_result.session))) {
        m_result.error = "stale_query";
        return;
    }
    if (event.archive_total > limits.entries || event.total > limits.entries ||
        event.offset > event.total || event.rows.size() > limits.rows_per_batch ||
        event.directories.size() > limits.directories ||
        event.offset + event.rows.size() > event.total ||
        (event.rows.empty() && event.offset < event.total) ||
        event.offset !=
            static_cast<quint64>(viewportPage ? m_result.viewportOffset : m_result.rows.size())) {
        m_result.error = "resource_limit";
        return;
    }
    if (!m_result.query) {
        if (m_result.focusEntry) {
            if (!event.focus_row || event.focus_row > event.total) {
                m_result.error = "stale_query";
                return;
            }
            m_result.focusRow = static_cast<int>(event.focus_row - 1);
        }
        for (auto n : event.selection)
            m_result.restored.append(static_cast<int>(n));
        m_result.query = event.query;
        m_result.revision = event.revision;
        m_result.rows.reserve(static_cast<qsizetype>(std::min<std::uint64_t>(event.total, 1024)));
    }
    m_result.replaceDirectories = m_result.replaceDirectories || event.replace_directories;
    m_result.navigationLimited = event.navigation_limited;
    for (const auto &node : event.directories) {
        if (node.count > limits.entries) {
            m_result.error = "resource_limit";
            return;
        }
        m_result.directories.append({eventText(node.id), eventText(node.parent),
                                     eventText(node.name), eventText(node.path),
                                     static_cast<int>(node.count)});
    }
    m_result.total = static_cast<int>(event.total);
    m_result.archiveTotal = static_cast<int>(event.archive_total);
    if (event.replace_directories) {
        m_result.statistics = {{"streamBytes", QString::number(event.stream_bytes)},
                               {"volumeEditBytes", QString::number(event.volume_edit_bytes)},
                               {"size", eventText(event.archive_size)},
                               {"packed", eventText(event.archive_packed)},
                               {"ratio", event.archive_ratio}};
    }
    m_result.format = eventText(event.format);
    const auto &format = m_result.format;
    m_result.protectionMode = event.protection_mode;
    m_result.updateAllowed = event.update_allowed;
    m_result.editRestriction = event.edit_restriction;
    m_result.archiveFolder = eventText(event.folder_name);
    m_result.sourceGroup = eventText(event.source_group);
    m_result.volumeName = eventText(event.volume_name);
    m_result.suggestedName = eventText(event.suggested_name);
    m_result.session = QString::number(event.session);
    const bool nativeFormat =
        QStringList{QStringLiteral("7z"), QStringLiteral("RAR"), QStringLiteral("CAB"),
                    QStringLiteral("ISO"), QStringLiteral("UDF")}
            .contains(format, Qt::CaseInsensitive);
    const auto formatLabel = format.toStdString();
    const bool unknownPacked =
        std::find(xdzip_formats::UnknownPackedLabels.begin(),
                  xdzip_formats::UnknownPackedLabels.end(),
                  std::string_view(formatLabel)) != xdzip_formats::UnknownPackedLabels.end();
    for (const auto &row : event.rows) {
        const bool lz4 = format == QStringLiteral("LZ4") || format == QStringLiteral("TAR.LZ4");
        const bool zstd = format == QStringLiteral("ZSTD") || format == QStringLiteral("TAR.ZST") ||
                          format == QStringLiteral("ZIP") || format == QStringLiteral("DEB");
        const bool egg = format == QStringLiteral("EGG");
        const bool alz = format == QStringLiteral("ALZ");
        const bool textEnvelope = format == QStringLiteral("UU") || format == QStringLiteral("XXE");
        const bool unixCompress =
            format == QStringLiteral("Z") || format == QStringLiteral("TAR.Z");
        const bool brotli =
            format == QStringLiteral("Brotli") || format == QStringLiteral("TAR.BR");
        const bool lha = format == QStringLiteral("LZH");
        const auto lhaMethod = row.method >= 1 && row.method <= 7
                                   ? QStringLiteral("LH%1").arg(row.method)
                               : row.method == 8                     ? QStringLiteral("LZS")
                               : row.method == 9                     ? QStringLiteral("LZ5")
                               : row.method == 0 || row.method == 10 ? QStringLiteral("Store")
                                                                     : QString::number(row.method);
        const auto arjMethod = row.method == 0   ? QStringLiteral("Store")
                               : row.method <= 4 ? QStringLiteral("ARJ%1").arg(row.method)
                                                 : QString::number(row.method);
        const auto arcMethod = row.method == 1 || row.method == 2 ? QStringLiteral("Store")
                               : row.method >= 3 && row.method <= 9
                                   ? QStringLiteral("ARC%1").arg(row.method)
                                   : QString::number(row.method);
        const auto method =
            format == QStringLiteral("ARC")                      ? arcMethod
            : format == QStringLiteral("ARJ")                    ? arjMethod
            : format == QStringLiteral("PMA") && row.method == 0 ? QStringLiteral("Store")
            : format == QStringLiteral("PMA") && row.method <= 2
                ? QStringLiteral("PM%1").arg(row.method)
            : lha                               ? lhaMethod
            : textEnvelope && row.method == 0   ? QStringLiteral("UU")
            : textEnvelope && row.method == 1   ? QStringLiteral("XXE")
            : textEnvelope && row.method == 2   ? QStringLiteral("Base64")
            : unixCompress && row.method == 257 ? QStringLiteral("LZW")
            : brotli && row.method == 258       ? QStringLiteral("Brotli")
            : egg && row.method == 1            ? QStringLiteral("Deflate")
            : egg && row.method == 2            ? QStringLiteral("BZip2")
            : egg && row.method == 3            ? QStringLiteral("AZO")
            : egg && row.method == 4            ? QStringLiteral("LZMA")
            : egg && row.method == 256          ? qtTrId("archive.method.mixed")
            : alz && row.method == 1            ? QStringLiteral("BZip2")
            : alz && row.method == 2            ? QStringLiteral("Deflate")
            : format == QStringLiteral("PEA") && row.method <= 3
                ? QStringLiteral("PCOMPRESS%1").arg(row.method)
            : row.method == 1 && format == QStringLiteral("ZIP") ? QStringLiteral("Shrink")
            : row.method >= 2 && row.method <= 5 && format == QStringLiteral("ZIP")
                ? QStringLiteral("Reduce %1").arg(row.method - 1)
            : row.method == 6 && format == QStringLiteral("ZIP")  ? QStringLiteral("Implode")
            : row.method == 10 && format == QStringLiteral("ZIP") ? QStringLiteral("DCL Implode")
            : row.method == 94 && format == QStringLiteral("ZIP") ? QStringLiteral("MP3")
            : row.method == 96 && format == QStringLiteral("ZIP") ? QStringLiteral("JPEG")
            : row.method == 97 && format == QStringLiteral("ZIP") ? QStringLiteral("WavPack")
            : row.method == 98 && format == QStringLiteral("ZIP") ? QStringLiteral("PPMd")
            : zstd && (row.method == 20 || row.method == 93)      ? QStringLiteral("Zstandard")
            : lz4 && row.method == 256                            ? QStringLiteral("LZ4")
            : nativeFormat                                        ? format
            : format == QStringLiteral("TAR")                     ? qtTrId("ui.695e3ecda20b")
            : row.method == 0                                     ? QStringLiteral("Store")
            : row.method == 8                                     ? QStringLiteral("Deflate")
            : row.method == 9                                     ? QStringLiteral("Deflate64")
            : row.method == 12                                    ? QStringLiteral("BZip2")
            : row.method == 14                                    ? QStringLiteral("LZMA")
            : row.method == 95                                    ? QStringLiteral("XZ")
                                                                  : QString::number(row.method);
        QStringList status;
        if (row.directory)
            status << qtTrId("ui.52daa71ebc31");
        if (row.encrypted)
            status << qtTrId("ui.320c254572c4");
        if (row.warning)
            status << qtTrId("ui.ffcf372a457f");
        if (row.physical && !row.size_known)
            status << qtTrId("archive.unknownSize");
        const auto path = eventText(row.name);
        auto name = path;
        if (m_result.criteria.search.isEmpty()) {
            while (name.endsWith('/'))
                name.chop(1);
            name = name.section('/', -1);
        }
        auto type = row.directory ? qtTrId("ui.7c7802d8adae") : QFileInfo(name).suffix().toUpper();
        if (type == QStringLiteral("JPG"))
            type = QStringLiteral("JPEG");
        if (type.isEmpty())
            type = qtTrId("ui.39932f24fe11");
        // DOS values describe archive-local wall time, with no timezone information.
        const auto packed = row.modified_dos;
        const QDate date(1980 + (packed >> 25), (packed >> 21) & 15, (packed >> 16) & 31);
        const QTime time((packed >> 11) & 31, (packed >> 5) & 63, (packed & 31) * 2);
        const auto modified = date.isValid() && time.isValid()
                                  ? QLocale().toString(date, qtTrId("format.date"))
                                  : QString{};
        m_result.rows.append(
            {eventText(row.id),
             {name, row.physical && row.size_known ? QString::number(row.size) : QString{},
              row.physical && !unknownPacked &&
                      !(format == QStringLiteral("DEB") && row.method != 0)
                  ? QString::number(row.packed_size)
                  : QString{},
              type, modified},
             row.directory,
             row.directory && !row.warning,
             row.physical ? method : QString{},
             status.isEmpty() ? qtTrId("ui.aeae1c799c94") : status.join(qtTrId("common.separator")),
             row.warning || row.encrypted,
             path,
             eventText(row.navigation_id),
             row.physical,
             row.size_known,
             modified.isEmpty() ? QString{}
                                : modified + " " + time.toString(QStringLiteral("HH:mm:ss")),
             eventText(row.encryption_method),
             eventText(row.crc),
             eventText(row.attributes),
             eventText(row.comment)});
    }
    m_hasPayload = true;
}

void BrowserController::finishRequest(const xdzip::reader::Event &event) {
    if (m_result.kind == RequestKind::Open)
        finishCredential(QStringLiteral("open:") + QString::number(event.request_id),
                         event.error.empty() && m_hasPayload && m_result.error.isEmpty() &&
                             !m_closing);
    if (m_book && m_result.startsTask() && m_result.taskId.isEmpty() && !m_result.observedTask)
        m_book->abandon(m_recordIds.take(event.request_id));
    m_busy = false;
    m_pending = 0;
    if (m_openCancellation == OpenCancellation::AwaitingOpen) {
        beginCancelledOpenCleanup();
        return;
    }
    if (m_openCancellation == OpenCancellation::Snapshot ||
        m_openCancellation == OpenCancellation::Closing) {
        auto error = eventText(event.error);
        if (error.isEmpty() && !m_hasPayload)
            error = QStringLiteral("runtime_unavailable");
        if (error.isEmpty() && m_openCancellation == OpenCancellation::Snapshot &&
            m_cancelledOpenSession) {
            xdzip::reader::Command command{};
            command.kind = xdzip::reader::CommandKind::CloseSession;
            command.session = m_cancelledOpenSession;
            m_openCancellation = OpenCancellation::Closing;
            submit(std::move(command));
            return;
        }
        finishCancelledOpenCleanup(error);
        return;
    }
    // Even a failed query must release a queued successful creation output.
    if (!m_createdArchivesToOpen.isEmpty())
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
    if (m_deferredQuery && eventText(event.error) != "source_changed") {
        if (m_result.entryView && m_result.entryView->document && m_result.taskId.isEmpty() &&
            !m_result.observedTask)
            m_result.entryView->document->failLoading(explain("cancelled"));
        if (m_result.additionRevision) {
            if (m_result.additionRevision == m_additionRevision)
                m_addition.pending = true;
        } else {
            m_creationPreviewPending |= m_result.kind == RequestKind::InspectInputs;
        }
        auto latest = std::move(*m_deferredQuery);
        m_deferredQuery.reset();
        submitQuery(std::move(latest.command), std::move(latest.criteria));
        return;
    }
    m_deferredQuery.reset();
    if (!event.error.empty())
        m_result.error = eventText(event.error);
    if ((m_result.kind == RequestKind::Open ||
         (m_result.kind == RequestKind::Nested && m_nestedFile)) &&
        (m_result.error == "password_required" || m_result.error == "wrong_password" ||
         m_result.error == "password_or_integrity")) {
        if (m_openPasswordGeneration == std::numeric_limits<quint64>::max()) {
            m_result.error = "resource_limit";
        } else {
            m_openPasswordPrompt = {{"taskId", "open"},
                                    {"promptId", QString::number(++m_openPasswordGeneration)},
                                    {"name", m_nestedFile ? m_nestedFile->name : m_title},
                                    {"kind", "open"},
                                    {"retry", m_result.error != "password_required"}};
            m_result = {};
            m_message.clear();
            emit changed();
            emit tasksChanged();
            return;
        }
    }
    if (!m_hasPayload && m_result.error.isEmpty())
        m_result.error = "runtime_unavailable";
    if (m_result.kind == RequestKind::Recovery) {
        auto report = std::move(m_result.report);
        if (m_result.error == "invalid_archive")
            report = {{"error", qtTrId("recovery.invalid")}};
        else if (m_result.error == "source_changed")
            report = {{"error", qtTrId("recovery.changed")}};
        else if (!m_result.error.isEmpty())
            report = {{"error", explain(m_result.error)}};
        // Only open the directory returned by the completed recovery, never a path from QML.
        m_recoveryDirectory = report.value("directory").toString();
        m_result = {};
        emit changed();
        emit recoveryLoaded(report);
        return;
    }
    if (m_result.kind == RequestKind::Hash || m_result.kind == RequestKind::Discover) {
        const bool discovery = m_result.kind == RequestKind::Discover;
        auto error = m_result.error;
        if (m_result.taskSession != 0) {
            if (m_result.taskSession != m_session.toULongLong())
                error = "stale_session";
            else if (error == "source_changed" || error == "stale_session")
                invalidateSnapshot();
        }
        auto report = std::move(m_result.report);
        if (error == "output_conflict")
            report = {{"error", qtTrId("ui.5673940d4393")}};
        else if (!error.isEmpty())
            report = {{"error", explain(error)}};
        m_result = {};
        emit changed();
        if (discovery)
            emit discoveryLoaded(report);
        else
            emit hashLoaded(report);
        return;
    }
    if (m_result.kind == RequestKind::Comparison) {
        const auto error = m_result.error;
        if (error == "source_changed" || error == "stale_session")
            invalidateSnapshot();
        QVariantMap report;
        const auto mode = m_result.maintenance;
        if ((mode >= 0 ? m_planSession : m_compareSession) == m_session &&
            m_result.taskSession == m_session.toULongLong() && error.isEmpty()) {
            report = std::move(m_result.report);
            if (mode < 0)
                m_comparisonRows = report.value("entries").toList();
            for (const auto &id : report.take("extract_ids").toList())
                m_compareSelectors.append(id.toString());
        }
        m_message = explain(error);
        if (report.isEmpty())
            report.insert("error", error.isEmpty() ? explain("stale_session") : m_message);
        m_result = {};
        emit changed();
        if (mode >= 0) {
            m_planProof = report.value("proof").toString();
            if (mode == 0 && report.value("current").toBool() &&
                !report.value("undo").toList().isEmpty() && !m_sourceChange) {
                m_quickUndo = m_planProof;
                emit changed();
            }
            if (mode == 7 && !report.contains("error")) {
                QList<int> pairs;
                for (const auto &value : report.value("ranges").toList())
                    pairs.append(value.toInt());
                if (!m_model.applyRanges(pairs))
                    report["error"] = explain("resource_limit");
                else {
                    m_selectionAnchor.clear();
                    m_selectionAnchorRow = -1;
                    m_preflightReport.clear();
                    showRowDetail(-1);
                }
                emit changed();
            }
            emit maintenanceLoaded(mode, report);
        } else
            emit comparisonLoaded(report);
        return;
    }
    if (m_result.kind == RequestKind::VolumeReport) {
        auto report = QJsonDocument::fromJson(m_result.analysis).object().toVariantMap();
        if (!m_result.error.isEmpty())
            report.insert("failed", true);
        m_result = {};
        emit changed();
        emit volumeReport(report);
        return;
    }
    if (m_result.kind == RequestKind::CorrectName) {
        const auto error = m_result.error;
        const auto leaf =
            QJsonDocument::fromJson(m_result.analysis).object().value("renamed").toString();
        m_result = {};
        if (!error.isEmpty() || leaf.isEmpty() || leaf != m_suggestedName) {
            m_toolbarError = explain(error.isEmpty() ? "stale_session" : error);
            if (error == "source_changed" || error == "stale_session")
                invalidateSnapshot();
            emit changed();
            return;
        }
        const auto oldPath = m_sourcePath;
        const auto path = QFileInfo(oldPath).dir().filePath(leaf);
        m_suggestedName.clear();
        emit archiveRenamed(oldPath, path);
        openPathWithEncoding(path, m_filenameEncoding);
        return;
    }
    if (m_result.kind == RequestKind::Analysis) {
        const auto error = m_result.error;
        QVariantMap report;
        if (error == "source_changed" || error == "stale_session")
            invalidateSnapshot();
        if (m_analysisSession == m_session && m_result.taskSession == m_session.toULongLong() &&
            error.isEmpty()) {
            m_analysis = std::move(m_result.analysis);
            report = QJsonDocument::fromJson(m_analysis).object().toVariantMap();
        }
        m_message = explain(error);
        if (report.isEmpty())
            report.insert("error", error.isEmpty() ? explain("stale_session") : m_message);
        m_result = {};
        emit changed();
        emit analysisLoaded(report);
        return;
    }
    if (m_result.kind == RequestKind::ArchiveComment) {
        auto comment = std::move(m_result.report);
        const auto error = m_result.error;
        if (!error.isEmpty())
            comment = {{"error", explain(error)}};
        if (error == "source_changed" || error == "stale_session")
            invalidateSnapshot();
        if (comment.value("editable").toBool())
            m_editableCommentSession = m_session;
        m_message = explain(error);
        m_result = {};
        emit changed();
        emit archiveCommentLoaded(comment);
        return;
    }
    if (m_result.kind == RequestKind::FreezeSelection) {
        if (m_result.error.isEmpty()) {
            m_extractionSelectors = std::move(m_result.frozenSelectors);
            auto quick = std::move(m_result.quickExtraction);
            const auto preferredFolder = std::move(m_result.preferredFolder);
            const auto openFolderAfter = m_result.openFolderAfter;
            m_result = {};
            presentExtractionIntent(false, quick, preferredFolder, openFolderAfter);
        } else {
            m_message = explain(m_result.error);
            m_toolbarError = m_message;
            m_result = {};
            emit changed();
        }
        return;
    }
    if (m_result.kind == RequestKind::InspectInputs) {
        if (m_result.additionRevision)
            finishAdditionReview(m_result.error);
        else if (m_result.previewPaths == m_creationPreviewPaths && m_result.error.isEmpty()) {
            m_creationInputs = m_result.inputInfo;
            emit creationInputsChanged();
        }
        m_result = {};
        emit changed();
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
        return;
    }
    if (m_result.kind == RequestKind::ViewportPage) {
        auto activation = std::move(m_result.activation);
        const auto mode = m_result.activationMode;
        const auto stepping = m_result.stepping;
        const auto stepRow = m_result.stepRow;
        const auto stepDirection = m_result.stepDirection;
        const auto locating = m_result.locating;
        const bool current = m_result.error.isEmpty() && m_result.session == m_session &&
                             m_result.query == m_pageQuery &&
                             m_result.generation == m_pageGeneration &&
                             m_result.revision == m_pageRevision && m_ready && !m_closing &&
                             !m_browsingDetached && !archiveMutationPending();
        const bool probe = m_result.seeking;
        bool install = !probe;
        if (current && probe && m_result.viewportOffset == m_seekRow) {
            for (const auto &row : std::as_const(m_result.rows)) {
                if (!m_seekRemaining)
                    break;
                if (row.cells.first().startsWith(m_seekPrefix, Qt::CaseInsensitive)) {
                    install = true;
                    break;
                }
                --m_seekRemaining;
                m_seekRow = (m_seekRow + 1) % m_model.rowCount();
            }
        } else if (!current)
            stopSeeking();
        if (current && install) {
            m_model.installPage(m_result.viewportOffset, std::move(m_result.rows));
            m_summaryRevision = std::numeric_limits<quint64>::max();
            if (m_deferredDetailRow >= 0 && m_model.rowAt(m_deferredDetailRow))
                showRowDetail(m_deferredDetailRow);
        } else if (m_result.error == "source_changed" || m_result.error == "stale_session")
            invalidateSnapshot();
        m_result = {};
        if (current && activation)
            activateEntry(*activation, mode);
        else if (stepping) {
            if (current && m_model.rowAt(stepRow))
                stepViewer(stepping, stepDirection, stepRow, locating);
            else
                stepping->stepUnavailable();
        }
        if (current && m_seekRemaining)
            QTimer::singleShot(0, this, &BrowserController::advanceSeek);
        emit changed();
        QTimer::singleShot(0, this, &BrowserController::drainPage);
        return;
    }
    // Fetch bounded transport batches until the current query is complete. The model
    // commits once, preserving row identity and avoiding visible paging or partial sorts.
    if (m_result.error.isEmpty() && m_result.isQuery() && m_result.total <= 1024 &&
        m_result.rows.size() < m_result.total) {
        xdzip::reader::Command command{};
        command.kind = xdzip::reader::CommandKind::Browse;
        command.session = m_result.session.toULongLong();
        command.directory = rust::String(m_result.criteria.directory.toStdString());
        command.text = rust::String(m_result.criteria.search.toStdString());
        command.query = m_result.query;
        command.generation = m_result.generation;
        command.revision = m_result.revision;
        command.offset = static_cast<std::uint64_t>(m_result.rows.size());
        command.sort = static_cast<std::uint8_t>(m_result.criteria.sort);
        submitPrepared(std::move(command), std::move(m_result));
        return;
    }
    if (m_result.kind == RequestKind::CheckTarget) {
        const auto error = m_result.error;
        const bool currentSource = m_activeTarget && !m_activeTarget->creation &&
                                   m_activeTarget->revision == m_targetRevision &&
                                   m_activeTarget->session == m_session &&
                                   m_extractionIntent.value("session").toString() == m_session;
        const auto quickCreateFolder =
            finishTargetCheck(error, m_result.leftovers, m_result.targetIdentity);
        if (currentSource && (error == "source_changed" || error == "stale_session")) {
            invalidateSnapshot();
            m_message = explain(error);
        }
        m_result = {};
        if (!m_replay.isEmpty()) {
            replayAfterTarget();
            emit extractionChanged();
            return;
        }
        if (quickCreateFolder.has_value() && !m_browsingDetached && !m_closing) {
            // Match the extraction form defaults: keep both files and retain safety limits.
            startExtraction(m_targetCheck.value("path").toString(),
                            m_extractionIntent.value("all").toBool(), *quickCreateFolder, 2, false,
                            false);
            emit extractionChanged();
            return;
        }
        emit changed();
        emit extractionChanged();
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
        return;
    }
    // A quota refusal during planning has no task or write authority. Reuse
    // the read-only preview, including when the user chose Start directly.
    if (m_result.kind == RequestKind::Extraction && m_result.review &&
        (m_result.error == "file_quota" || m_result.error == "task_quota" ||
         (m_result.error == "resource_limit" && m_archiveTotal > 100000)) &&
        m_result.taskId.isEmpty() && !m_result.observedTask && !m_closing && !m_browsingDetached &&
        m_result.review->targetRevision == m_targetRevision) {
        Result review;
        review.kind = RequestKind::Preflight;
        review.taskSession = m_result.taskSession;
        review.review = std::move(m_result.review);
        auto preview = review.review->command;
        preview.kind = xdzip::reader::CommandKind::PreviewOutput;
        submitPrepared(std::move(preview), std::move(review));
        emit tasksChanged();
        return;
    }
    m_message = explain(m_result.error);
    if (m_result.startsTask()) {
        const bool extraction = m_result.kind == RequestKind::Extraction;
        const bool openingEntry = m_result.entryView.has_value();
        const bool nested = openingEntry && m_result.entryView->nested.has_value();
        if (nested && !m_result.error.isEmpty()) {
            abortVisit();
            m_toolbarError = m_message;
        }
        const bool creating = m_result.isCreationTask();
        const bool updating = m_result.kind == RequestKind::ArchiveEdit;
        const bool savingComment = updating && m_archiveOperation == "comment";
        const bool savingEntry = updating && m_result.entrySave;
        const bool checking = m_result.kind == RequestKind::ArchiveCheck;
        if (creating)
            m_creationError = m_result.error.isEmpty() ? QString{} : m_message;
        const QString taskId = m_result.taskId;
        if (m_result.retryTask && m_tasks.contains(m_result.retryTask)) {
            auto &previous = m_tasks[m_result.retryTask];
            if (!taskId.isEmpty() || m_result.observedTask || m_result.error == "retry_expired" ||
                m_result.error == "source_changed")
                previous.insert("retryCount", 0);
            previous.insert("retryError", m_message);
        }
        if (m_result.entryView && m_result.entryView->document && taskId.isEmpty() &&
            !m_result.observedTask)
            m_result.entryView->document->failLoading(m_message);
        if (updating && !m_result.error.isEmpty() && !m_parents.isEmpty()) {
            QStringList trail;
            for (const auto &level : m_parents)
                trail.append(level.title);
            trail.append(m_title);
            m_message = trail.join(" / ") + "  " + m_message + " " + qtTrId("editing.alternative");
            m_toolbarError = m_message;
        }
        if (!m_result.externalWrite.isEmpty() && taskId.isEmpty() && !m_result.observedTask)
            externalFinished(m_result.externalWrite, false, 0, {});
        if (m_result.entryDocument && taskId.isEmpty())
            m_result.entryDocument->taskFinished(m_result.entrySave, false, m_message);
        if (updating && taskId.isEmpty()) {
            if (m_archiveOperation == "maintenance")
                m_toolbarError = m_message;
            if (isEntryEdit(m_archiveOperation)) {
                m_entryEditError = m_message;
                if (m_result.error != "source_changed" && m_result.error != "stale_session")
                    emit editCorrectionAvailable();
            }
            if (savingComment)
                emit archiveCommentSaveChanged(
                    {{"status", "failed"}, {"error", m_message}, {"errorCode", m_result.error}});
            m_archiveOperation.clear();
        }
        m_extractionIntent.insert("error", m_message);
        if (m_result.error == "source_changed" || m_result.error == "stale_session")
            invalidateSnapshot();
        m_result = {};
        emit changed();
        emit extractionChanged();
        emit tasksChanged();
        if (nested && m_nestedFile)
            openNestedFile();
        if (nested && !taskId.isEmpty()) {
            // Quick entries behave like folders. Keep progress and cancellation
            // reachable for longer reads, without flashing a window on each click.
            QTimer::singleShot(400, this, [this, taskId] {
                const auto it = m_entryReadTasks.constFind(taskId.toULongLong());
                if (!m_closing && !m_browsingDetached && it != m_entryReadTasks.cend() &&
                    it->nested && it->nested->parentSession == m_session &&
                    it->nested->query == m_pageQuery)
                    emit extractionStarted(taskId);
            });
        }
        if (extraction && !openingEntry && !taskId.isEmpty())
            emit extractionStarted(taskId);
        if (savingComment || savingEntry)
            return;
        if (updating && !taskId.isEmpty())
            emit updateStarted(taskId);
        else if (creating && !taskId.isEmpty())
            emit creationStarted(taskId);
        if (checking && !taskId.isEmpty())
            emit archiveTestStarted(taskId);
        QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
        return;
    }
    if (m_result.kind == RequestKind::CloseSession && m_result.error.isEmpty()) {
        clearNestedState();
        m_ready = false;
        m_title.clear();
        m_session.clear();
        m_committedQuery = {};
        restoreQuery();
        m_total = m_archiveTotal = 0;
        m_selectionAnchor.clear();
        m_selectionAnchorRow = -1;
        clearListing();
        m_preflightReport.clear();
        m_result = {};
        emit changed();
    } else if (m_result.kind == RequestKind::Preflight) {
        m_preflightReport =
            m_result.error.isEmpty() ? m_result.report : QVariantMap{{"error", m_message}};
        if (m_result.review && m_result.review->targetRevision == m_targetRevision &&
            m_result.taskSession == m_session.toULongLong())
            m_preflightReport.insert("revision", m_extractionIntent.value("revision"));
        if ((m_preflightReport.value("capacity") == "confirm" ||
             m_preflightReport.value("capacity") == "batch") &&
            m_result.review && m_result.review->targetRevision == m_targetRevision && m_ready &&
            !m_closing && m_result.taskSession == m_session.toULongLong()) {
            m_largeReview = std::move(m_result.review);
            m_preflightReport.insert("capacityToken", QString::number(++m_reviewSequence));
        }
        if (m_result.error == "source_changed" || m_result.error == "stale_session" ||
            m_result.error == "runtime_unavailable")
            invalidateSnapshot();
        m_result = {};
        QPointer<BrowserController> alive(this);
        emit changed();
        if (alive)
            emit preflightReady();
    } else {
        if (m_result.isQuery() && !m_result.error.isEmpty())
            abortVisit();
        if (m_result.kind == RequestKind::Nested && !m_result.error.isEmpty()) {
            m_nestedFile.reset();
            m_toolbarError = m_message;
            if (m_result.error == "source_changed" || m_result.error == "stale_session" ||
                m_result.error == "runtime_unavailable")
                invalidateSnapshot();
            m_result = {};
            emit changed();
            return;
        }
        if (!m_result.error.isEmpty() && m_ready && !m_result.replaceDirectories &&
            m_result.error != "source_changed" && m_result.error != "stale_session" &&
            m_result.error != "runtime_unavailable") {
            if (m_result.error == "invalid_search" || m_result.focusEntry)
                m_toolbarError = m_message;
            restoreQuery();
            m_result = {};
            emit changed();
            return;
        }
        if (!m_result.error.isEmpty()) {
            if (m_result.kind == RequestKind::Open && m_result.error != "cancelled")
                m_openErrorCode = m_result.error;
            const bool suggestRecovery = m_result.kind == RequestKind::Open &&
                                         m_result.error == "damaged_zip" && !m_restoreAfterUpdate;
            const auto path = m_sourcePath;
            invalidateSnapshot();
            m_result = {};
            QPointer<BrowserController> alive(this);
            emit changed();
            if (alive && suggestRecovery && !m_busy && !m_ready && !m_closing &&
                !m_browsingDetached && m_sourcePath == path)
                emit recoverySuggested(path);
            return;
        }
        if (m_result.kind == RequestKind::Nested) {
            invalidateTarget();
            m_toolbarError.clear();
            if (m_result.parentIndex >= 0) {
                const auto &parent = m_parents.at(m_result.parentIndex);
                m_title = parent.title;
                m_filenameEncoding = parent.encoding;
                m_parents.resize(m_result.parentIndex);
                m_layers.resize(m_result.parentIndex);
            } else {
                if (!m_nestedFile || m_browsingDetached)
                    return;
                m_parents.append(ArchiveParent{m_session, m_title, m_filenameEncoding,
                                               m_committedQuery, breadcrumbs(),
                                               m_nestedFile->bytes});
                m_layers.append(QVariantMap{{"entry", QString::number(m_nestedFile->entry)},
                                            {"name", m_nestedFile->name},
                                            {"bytes", QString::number(m_nestedFile->bytes)}});
                m_title = m_nestedFile->name;
                m_filenameEncoding.clear();
                m_nestedFile.reset();
            }
        }
        m_ready = true;
        m_format = m_result.format;
        m_protectionMode = m_result.protectionMode;
        m_updateAllowed = m_result.updateAllowed;
        m_editRestriction = m_result.editRestriction;
        m_archiveFolder = m_result.archiveFolder;
        m_sourceGroup = m_result.sourceGroup;
        m_volumeName = m_result.volumeName;
        if (m_result.replaceDirectories)
            m_suggestedName = m_result.suggestedName;
        const bool opened = m_result.replaceDirectories && m_result.kind == RequestKind::Open;
        const bool recordOpen = opened && !m_restoreAfterUpdate;
        const bool visited = m_result.kind == RequestKind::Query && m_parents.isEmpty() &&
                             m_committedQuery.location != m_result.criteria.location;
        if (m_result.replaceDirectories)
            m_archiveStatistics = m_result.statistics;
        if (opened)
            refreshVolumeAvailable();
        const int focusRow = m_result.focusRow;
        if (focusRow >= 0 && m_result.fromSearchResult)
            m_returnSearch = SavedResult{m_committedQuery, m_result.focusEntry};
        else if (focusRow >= 0 || !m_result.criteria.search.isEmpty() ||
                 m_result.replaceDirectories)
            m_returnSearch.reset();
        if (!m_present.isEmpty() && !m_present.contains("selection")) {
            emit captureRequested();
            m_present.insert("selection", m_model.ranges());
            m_present.insert("anchor", m_selectionAnchor);
            m_present.insert("anchorRow", m_selectionAnchorRow);
            m_present.insert("revision", m_pageRevision);
            m_present.insert("session", m_session);
            m_present.insert("count", m_model.rowCount());
            m_present.insert("scroll", m_scroll);
        }
        stopSeeking();
        m_committedQuery = m_result.criteria;
        restoreQuery();
        if (m_result.replaceDirectories)
            m_archiveTotal = m_ready ? m_result.archiveTotal : 0;
        if (!m_ready || m_result.replaceDirectories)
            replaceDirectories(m_ready ? m_result.directories : QList<DirectoryRow>{});
        m_navigationLimited = m_ready && m_result.navigationLimited;
        m_selectionAnchor.clear();
        m_selectionAnchorRow = -1;
        m_desiredPage = -1;
        m_deferredDetailRow = -1;
        m_selectionAnchorRow = -1;
        m_pageQuery = m_result.query;
        m_pageGeneration = m_result.generation;
        m_pageRevision = m_result.revision;
        if (m_result.total > 1024)
            m_model.replacePaged(m_result.total, std::move(m_result.rows),
                                 QStringLiteral("%1.%2.%3")
                                     .arg(m_pageQuery)
                                     .arg(m_pageGeneration)
                                     .arg(m_pageRevision));
        else
            m_model.replace(m_ready ? std::move(m_result.rows) : QList<BrowserRow>{});
        clearContentPreview();
        m_detail.clear();
        m_total = m_ready ? m_result.total : 0;
        m_session = m_ready ? m_result.session : QString{};
        if (m_ready && !m_result.restored.isEmpty() && !m_model.applyRanges(m_result.restored))
            m_toolbarError = explain("resource_limit");
        const auto discoveryHit = m_result.discoveryHit;
        const auto focusEntry = m_result.focusEntry;
        m_result = {};
        if (focusRow >= 0) {
            m_toolbarError.clear();
            m_selectionAnchor = QString::number(focusEntry);
            m_selectionAnchorRow = focusRow;
            m_model.selectOnly(focusRow);
            showRowDetail(focusRow);
            emit searchPositioned(focusRow, m_search);
        }
        if (focusRow >= 0 && !discoveryHit.isEmpty()) {
            const auto *row = m_model.rowAt(focusRow);
            if (row && !row->directory && row->id == QString::number(focusEntry) &&
                row->path == discoveryHit.value("path").toString() &&
                stamp(m_sourcePath) == discoveryHit.value("stamp").toString()) {
                auto view = EntryViewDocument::Source{m_session,   m_sourcePath,
                                                      row->id,     row->cells.value(0),
                                                      row->path,   m_updateAllowed,
                                                      true,        false,
                                                      true,        {},
                                                      0,           false,
                                                      discoveryHit};
                submitEntryOpen(m_session, row->id, std::move(view));
            } else
                m_toolbarError = qtTrId("nav.missing");
        }
        if (restoreUpdatedLocation())
            return;
        m_archiveOperation.clear();
        if (recordOpen)
            emit archiveOpened(m_sourcePath);
        else if (visited)
            emit recentFolderVisited(m_sourcePath, m_committedQuery.location);
        if (!m_busy)
            arrived();
        const bool announce =
            m_ready && !m_restoreAfterUpdate && std::exchange(m_announceEdit, false);
        emit changed();
        if (announce)
            emit editCommitted(m_offerUndo);
    }
    QTimer::singleShot(0, this, &BrowserController::drainCreationUiWhenIdle);
}

void BrowserController::receive(const xdzip::reader::Event &event) {
    using xdzip::reader::EventKind;
    if (event.kind == EventKind::RuntimeFault) {
        setNativeDragActive(false);
        m_admissionRetry.stop();
        clearWaiting();
        m_faulted = true;
        m_openCancellation = OpenCancellation::None;
        m_cancelledOpenSession = 0;
        m_result = {};
        m_activeTarget.reset();
        invalidateTarget();
        invalidateCreationTarget();
        m_total = 0;
        m_session.clear();
        m_pending = 0;
        m_busy = false;
        m_ready = false;
        clearListing();
        m_preflightReport.clear();
        m_openPasswordPrompt.clear();
        m_secrets.clear();
        m_message = explain("runtime_unavailable");
        emit tasksChanged(); // Invalidate the password binding at the fault boundary.
        emit changed();
        return;
    }
    if (handleTransferEvent(event))
        return;
    if (event.kind == EventKind::TaskUpdate) {
        receiveTaskUpdate(event);
        return;
    }
    if (m_previewRequest && event.request_id == m_previewRequest && !m_closing) {
        receiveContentPreview(event);
        return;
    }
    // Cancel acknowledgements, stale events and shutdown control never mutate an active page.
    if (!m_pending || event.request_id != m_pending || m_closing)
        return;
    const bool discardedBrowse =
        m_browsingDetached && m_openCancellation == OpenCancellation::None &&
        !m_result.survivesDetach() && m_result.kind != RequestKind::CloseSession;
    if (discardedBrowse) {
        if (event.kind == EventKind::Finished) {
            m_pending = 0;
            m_busy = false;
            m_result = {};
            emit changed();
        }
        return;
    }
    if (m_openCancellation == OpenCancellation::AwaitingOpen && event.kind != EventKind::Finished)
        return;
    if (event.kind == EventKind::TaskAccepted) {
        m_result.taskId = QString::number(event.task.id);
        if (!m_result.preparingTask.isEmpty() && !m_tasks.contains(event.task.id)) {
            auto pending = m_result.preparingTask;
            pending.insert("id", m_result.taskId);
            pending.insert("ticket", m_result.ticket);
            m_tasks.insert(event.task.id, pending);
        }
        if (!event.image_pages.empty() && m_result.entryView && m_result.entryView->document) {
            auto *doc = m_result.entryView->document.data();
            for (const auto &page : event.image_pages) {
                const auto id = QString::number(page.id);
                if (id == doc->m_source.entry)
                    doc->m_imageIndex = doc->m_displayedImage = int(doc->m_sequence.size());
                doc->m_sequence.append({id, eventText(page.path), page.encrypted});
            }
            if (doc->imageView() && doc->m_imageIndex < 0)
                doc->m_sequence.clear();
            emit doc->sequenceChanged();
            emit doc->changed();
        }
        trackEntryTask(event.task.id);
        if (m_result.kind == RequestKind::ArchiveEdit) {
            if (m_result.entrySave) {
                const auto state = m_tasks.value(event.task.id);
                m_updateActive = !state.value("terminal").toBool() ||
                                 state.value("status").toString() == "succeeded";
            } else {
                m_updateActive = true;
                m_ready = false;
            }
        }
        m_hasPayload = true;
        if (m_pendingOpenAfter && m_result.kind == RequestKind::Extraction) {
            const auto actions = std::exchange(m_pendingOpenAfter, 0);
            const auto existing = m_tasks.value(event.task.id);
            if (existing.value("terminal").toBool())
                finishExtraction(existing, actions);
            else
                m_openAfterTasks.insert(event.task.id, actions);
        }
    } else if ((event.kind == EventKind::Recovery && m_result.kind == RequestKind::Recovery) ||
               (event.kind == EventKind::Discover && m_result.kind == RequestKind::Discover) ||
               (event.kind == EventKind::Hash && m_result.kind == RequestKind::Hash) ||
               (event.kind == EventKind::Comparison && m_result.kind == RequestKind::Comparison)) {
        const auto bytes =
            QByteArray::fromRawData(reinterpret_cast<const char *>(event.content.data()),
                                    static_cast<qsizetype>(event.content.size()));
        auto report = QJsonDocument::fromJson(bytes).object().toVariantMap();
        if (event.kind == EventKind::Discover && report.value("partial").toBool()) {
            emit discoveryProgress(report);
            return;
        }
        m_result.report = std::move(report);
        m_hasPayload = !m_result.report.isEmpty();
    } else if (event.kind == EventKind::Analysis && (m_result.kind == RequestKind::VolumeReport ||
                                                     m_result.kind == RequestKind::Analysis ||
                                                     m_result.kind == RequestKind::CorrectName)) {
        m_result.analysis = QByteArray(reinterpret_cast<const char *>(event.content.data()),
                                       static_cast<qsizetype>(event.content.size()));
        m_hasPayload = true;
    } else if (event.kind == EventKind::ArchiveComment &&
               m_result.kind == RequestKind::ArchiveComment) {
        m_result.report = {
            {"session", QString::number(m_result.taskSession)},
            {"editable", event.content_kind == 1},
            {"unavailable", event.content_kind == 2},
            {"text", QString::fromUtf8(reinterpret_cast<const char *>(event.content.data()),
                                       static_cast<qsizetype>(event.content.size()))}};
        m_hasPayload = true;
    } else if (event.kind == EventKind::Inputs) {
        if (event.inputs.size() != static_cast<std::size_t>(m_result.previewPaths.size()))
            m_result.error = "resource_limit";
        else {
            for (std::size_t i = 0; i < event.inputs.size(); ++i) {
                const auto &row = event.inputs[i];
                const auto index = static_cast<qsizetype>(i);
                const auto &path = m_result.previewPaths.at(index);
                if (m_result.additionRevision) {
                    m_result.inputReceipts.append(eventText(row.selection));
                    if (row.existing || row.duplicate || row.unavailable) {
                        m_result.inputConflicts.append(
                            QVariantMap{{"index", index},
                                        {"path", QDir::toNativeSeparators(path)},
                                        {"directory", row.directory},
                                        {"existing", row.existing},
                                        {"duplicate", row.duplicate},
                                        {"directoryConflict", row.directory_conflict},
                                        {"unavailable", row.unavailable}});
                    }
                }
                if (i >= 256)
                    continue;
                m_result.inputInfo.append(QVariantMap{{"path", path},
                                                      {"known", row.known},
                                                      {"directory", row.directory},
                                                      {"sizeBytes", QString::number(row.bytes)}});
            }
        }
        m_hasPayload = true;
    } else if (event.kind == EventKind::TargetChecked) {
        m_result.leftovers = event.total;
        m_result.targetIdentity = QString::fromStdString(std::string(event.target_identity));
        m_hasPayload = true;
    } else if (event.kind == EventKind::Selected) {
        if (m_result.kind != RequestKind::FreezeSelection || event.selectors.size() > 100000) {
            m_result.error = "invalid_selection";
            return;
        }
        for (const auto &id : event.selectors)
            m_result.frozenSelectors.append(eventText(id));
        m_hasPayload = true;
    } else if (event.kind == EventKind::Page) {
        receivePage(event);
    } else if (event.kind == EventKind::Snapshot && m_result.kind == RequestKind::Snapshot &&
               m_openCancellation == OpenCancellation::Snapshot) {
        m_cancelledOpenSession = event.session;
        m_hasPayload = true;
    } else if (event.kind == EventKind::Snapshot && m_result.kind == RequestKind::CloseSession) {
        m_hasPayload = event.session == 0;
    } else if (event.kind == EventKind::Preflight) {
        const auto &report = event.report;
        const QHash<QString, QString> reasons = {
            {"path", qtTrId("ui.10fee48a2a5d")},
            {"collision", qtTrId("ui.179c1af47cd2")},
            {"metadata", qtTrId("ui.5f62429e8f2b")},
            {"encrypted", qtTrId("ui.bd832c169421")},
            {"password_required", qtTrId("password.preflight")},
            {"method", qtTrId("ui.b3ac882336b4")},
            {"unknown_size", qtTrId("archive.unknownSize")},
            {"file_limit", qtTrId("ui.db4ca98ebb0e")},
            {"total_limit", qtTrId("ui.eca46ec574de")},
            {"high_ratio", qtTrId("ui.998c9646d2cd")}};
        QStringList findings;
        for (const auto &finding : report.findings) {
            const auto value = eventText(finding);
            const auto split = value.indexOf(':');
            findings << qtTrId("ui.a1881d3f7bb1")
                            .arg(value.left(split),
                                 reasons.value(value.mid(split + 1), qtTrId("ui.85ab227ee09d")));
        }
        m_result.report = {{"entries", QString::number(report.entries)},
                           {"bytes", eventText(report.declared_bytes)},
                           {"findingCount", QString::number(report.finding_count)},
                           {"findings", findings},
                           {"unicodeReview", report.unicode_review}};
        if (!report.target.empty()) {
            const QHash<QString, QString> labels{
                {"create", qtTrId("plan.create")},     {"merge", qtTrId("plan.merge")},
                {"ask", qtTrId("plan.ask")},           {"overwrite", qtTrId("plan.overwrite")},
                {"rename", qtTrId("plan.rename")},     {"skip", qtTrId("plan.skip")},
                {"compare", qtTrId("review.compare")}, {"excluded", qtTrId("plan.excluded")},
                {"blocked", qtTrId("plan.blocked")}};
            // Group children with their projected directory without changing
            // the execution order or collapsing duplicate physical records.
            struct PreviewLine {
                QString key;
                QVariantMap fields;
            };
            std::vector<PreviewLine> lines;
            lines.reserve(report.items.size());
            for (const auto &item : report.items) {
                const auto reason = eventText(item.reason);
                const auto path = eventText(item.path);
                auto source = eventText(item.source);
                if (source.endsWith('/'))
                    source.chop(1);
                const auto action = eventText(item.action);
                const bool projected = !path.isEmpty() && reason.isEmpty();
                const auto leaf = projected ? path.section('/', -1) : source;
                const auto oldLeaf = source.section('/', -1);
                QString key;
                if (projected) {
                    const auto parts = path.split('/');
                    for (qsizetype i = 0; i < parts.size(); ++i) {
                        key += QChar(i + 1 < parts.size() || item.directory ? 1 : 2);
                        key += parts[i];
                        key += QChar(0);
                    }
                } else {
                    key = QChar(3) + source;
                }
                lines.push_back(
                    {key,
                     {{"source", source},
                      {"entryId", QString::number(item.id)},
                      {"operation", action},
                      {"path", path.isEmpty() ? source : path},
                      {"leaf", leaf},
                      {"depth", projected ? path.count('/') : 0},
                      {"originalName", action == "rename" && oldLeaf != leaf ? oldLeaf : QString{}},
                      {"directory", item.directory},
                      {"conflict", item.conflict},
                      {"action", labels.value(action)},
                      {"reason", reason.isEmpty() ? QString{} : explain(reason)}}});
            }
            std::stable_sort(lines.begin(), lines.end(),
                             [](const auto &a, const auto &b) { return a.key < b.key; });
            QVariantList items;
            items.reserve(static_cast<qsizetype>(lines.size()));
            for (auto &line : lines)
                items.append(std::move(line.fields));
            m_result.report.insert("items", items);
            m_result.report.insert("archive", m_title);
            m_result.report.insert("target", QDir::toNativeSeparators(eventText(report.target)));
            m_result.report.insert("available", eventText(report.available));
            m_result.report.insert("conflicts", QString::number(report.conflicts));
            m_result.report.insert("blocked", QString::number(report.blocked));
            m_result.report.insert("insufficient", report.insufficient);
            m_result.report.insert("batches", QString::number(report.batches));
            m_result.report.insert("capacity", eventText(report.capacity));
            m_result.report.insert("largest", QString::number(report.largest));
            m_result.report.insert("demand", QString::number(report.demand));
            m_result.report.insert("defaultFile", QString::number(report.default_file));
            m_result.report.insert("defaultTask", QString::number(report.default_task));
            m_result.report.insert("largeFile", QString::number(report.large_file));
            m_result.report.insert("largeTask", QString::number(report.large_task));
        }
        m_hasPayload = true;
    } else if (event.kind == EventKind::Finished) {
        finishRequest(event);
    }
}
