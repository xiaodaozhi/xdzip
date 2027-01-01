#include "BrowserController.h"
#include "NativeDialogPolicy.h"
#include <QDateTime>
#include <QDir>
#include <QFileDialog>
#include <QInputMethodEvent>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QSaveFile>
#include <algorithm>
#include <cmath>

void EntryNameInput::attach(QQuickItem *item) {
    if (!item)
        return;
    item->setFlag(QQuickItem::ItemAcceptsInputMethod);
    item->installEventFilter(this);
}
bool EntryNameInput::eventFilter(QObject *target, QEvent *event) {
    if (event->type() != QEvent::InputMethod && event->type() != QEvent::InputMethodQuery &&
        event->type() != QEvent::KeyPress && event->type() != QEvent::FocusOut)
        return false;
    auto *item = static_cast<QQuickItem *>(target);
    if (event->type() == QEvent::FocusOut && !m_preedit.isEmpty()) {
        m_preedit.clear();
        emit preeditChanged();
    }
    if (!item->hasActiveFocus())
        return false;
    if (event->type() == QEvent::InputMethodQuery) {
        auto *query = static_cast<QInputMethodQueryEvent *>(event);
        query->setValue(Qt::ImEnabled, true);
        query->setValue(Qt::ImCursorRectangle, QRectF(0, 0, 1, qMin(item->height(), 32.)));
        return true;
    }
    QString text;
    if (event->type() == QEvent::InputMethod) {
        const auto *input = static_cast<QInputMethodEvent *>(event);
        if (m_preedit != input->preeditString()) {
            m_preedit = input->preeditString();
            emit preeditChanged();
        }
        text = input->commitString();
    } else if (event->type() == QEvent::KeyPress) {
        const auto *key = static_cast<QKeyEvent *>(event);
        if (key->modifiers() & (Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier) ||
            key->text().isEmpty() || key->text().front().isSpace() ||
            !key->text().front().isPrint() || !m_preedit.isEmpty())
            return false;
        text = key->text();
    } else {
        return false;
    }
    event->accept();
    if (!text.isEmpty())
        emit committed(text);
    return true;
}

LocalFiles::LocalFiles() {
    setReadOnly(true);
    setOption(QFileSystemModel::DontUseCustomDirectoryIcons, true);
    setFilter(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden);
    sort(0);
}
bool LocalFiles::browse(const QString &path) {
    const QFileInfo info(path);
    if (!info.isAbsolute() || !info.isDir() || !info.isReadable())
        return false;
    if (!setRootPath(info.absoluteFilePath()).isValid())
        return false;
    emit folderChanged();
    return true;
}
QString LocalFiles::completeFolder(const QString &text) const {
    const auto input = QDir::fromNativeSeparators(text);
    const int split = input.lastIndexOf('/') + 1;
    const QString parent = input.left(split);
    const auto base = index(QDir(rootPath()).absoluteFilePath(parent));
    if (!base.isValid())
        return text;
    // Limit completion to the filesystem model; never enumerate a drive synchronously.
    for (int i = 0; i < rowCount(base); ++i) {
        const auto child = index(i, 0, base);
        const auto name = fileName(child);
        if (name.startsWith(input.mid(split), Qt::CaseInsensitive) && isDir(child))
            return QDir::toNativeSeparators(parent + name + '/');
    }
    return text;
}
bool LocalFiles::up() {
    QDir dir(rootPath());
    return dir.cdUp() && browse(dir.absolutePath());
}
QStringList LocalFiles::range(int first, int last) const {
    const auto parent = folderIndex();
    if (first > last)
        std::swap(first, last);
    if (first < 0 || last >= rowCount(parent) || last - first >= 10000)
        return {};
    QStringList paths;
    for (int i = first; i <= last; ++i)
        paths.append(filePath(index(i, 0, parent)));
    return paths;
}
void LocalFiles::orderBy(int column, bool descending) {
    if (column == 0 || column == 1 || column == 3)
        sort(column, descending ? Qt::DescendingOrder : Qt::AscendingOrder);
}
QStringList LocalFiles::verifiedPaths(const QStringList &paths) const {
    for (const auto &path : paths) {
        const QFileInfo info(path);
        if (!info.exists() || info.isSymLink() || info.absoluteDir() != QDir(rootPath()))
            return {};
    }
    return paths;
}
QHash<int, QByteArray> LocalFiles::roleNames() const {
    auto roles = QFileSystemModel::roleNames();
    roles[Qt::UserRole + 24] = "folderEntry";
    roles[Qt::UserRole + 25] = "fileBytes";
    roles[Qt::UserRole + 26] = "fileDay";
    return roles;
}
QVariant LocalFiles::data(const QModelIndex &i, int role) const {
    if (role == Qt::UserRole + 25)
        return QString::number(size(i));
    if (role == Qt::UserRole + 26)
        return QLocale().toString(lastModified(i).date(), qtTrId("format.date"));
    return role == Qt::UserRole + 24 ? QVariant(isDir(i)) : QFileSystemModel::data(i, role);
}

QVariantList ArchiveTableModel::ranges() const {
    QVariantList out;
    if (paged()) {
        for (auto range : m_ranges) {
            out.append(range.first);
            out.append(range.second);
        }
    } else {
        for (int i = 0; i < rowCount(); ++i)
            if (isSelected(i)) {
                out.append(i);
                while (i + 1 < rowCount() && isSelected(i + 1))
                    ++i;
                out.append(i);
            }
    }
    return out;
}
QString BrowserController::stamp(const QString &path) {
    const QFileInfo f(path);
    if (!f.exists())
        return {};
    return QString::number(f.size()) + ":" + QString::number(f.lastModified().toMSecsSinceEpoch());
}
QVariantMap BrowserController::place(bool transient) const {
    if (!m_ready || m_sourcePath.isEmpty())
        return {};
    QVariantMap p{{"source", QFileInfo(m_sourcePath).absoluteFilePath()},
                  {"layers", m_layers},
                  {"folder", m_committedQuery.location},
                  {"sort", m_committedQuery.sort},
                  {"search", m_committedQuery.search},
                  {"stamp", stamp(m_sourcePath)},
                  {"scroll", m_scroll}};
    if (transient)
        p.insert("selection", m_model.ranges());
    return p;
}
void BrowserController::trackScroll(double offset) {
    if (!m_busy && m_destination.isEmpty() && std::isfinite(offset))
        m_scroll = qMax(0., offset);
}
static QString folderInput(QString text) {
    text.replace('\\', '/');
    while (text.startsWith('/'))
        text.remove(0, 1);
    return text;
}
QString BrowserController::completeFolder(const QString &text) const {
    const auto prefix = folderInput(text);
    QString match;
    for (auto it = m_directoryPaths.cbegin(); it != m_directoryPaths.cend(); ++it) {
        const auto &path = it.key();
        if (path.size() > prefix.size() && path.startsWith(prefix, Qt::CaseInsensitive) &&
            path.indexOf('/', prefix.size()) == path.size() - 1 &&
            (match.isEmpty() || path < match))
            match = path;
    }
    return match.isEmpty() ? text : match;
}
bool BrowserController::browseFolder(const QString &text) {
    if (!browserQueryAvailable() || archiveMutationPending())
        return false;
    auto path = folderInput(text);
    if (!path.isEmpty() && !path.endsWith('/'))
        path += '/';
    if (!path.isEmpty() && !m_directoryPaths.contains(path))
        return false;
    if (path.isEmpty())
        showRoot();
    else
        navigateDirectory(m_directoryPaths.value(path));
    return true;
}
QModelIndex BrowserController::currentDirectoryIndex() const {
    const auto *item = m_directoryItems.value(m_committedQuery.directory);
    return item ? item->index() : QModelIndex{};
}
void BrowserController::captureViewport(int first, double fraction, int focus) {
    if (first < 0 || first >= m_model.rowCount() || !std::isfinite(fraction))
        return;
    m_present.insert("first", first);
    m_present.insert("fraction", qBound(0., fraction, 1.));
    m_present.insert("cursor", focus);
    if (const auto *item = m_model.rowAt(first))
        m_present.insert("firstId", item->id);
}
int BrowserController::selectedInView(int first, int last) const {
    int count = 0;
    for (int i = qMax(0, first); i <= qMin(last, m_model.rowCount() - 1); ++i)
        count += m_model.isSelected(i);
    return count;
}
int BrowserController::nextSelected(int after) const {
    const auto pairs = m_model.ranges();
    for (int i = 0; i < pairs.size(); i += 2)
        if (pairs[i + 1].toInt() > after)
            return qMax(pairs[i].toInt(), after + 1);
    return pairs.isEmpty() ? -1 : pairs.first().toInt();
}
void BrowserController::travel(bool forward) {
    if (m_busy || !m_ready || !m_destination.isEmpty() || (forward ? !canForward() : !canBack()))
        return;
    m_direction = forward ? 1 : -1;
    if (!visit((forward ? m_forward : m_back).last()))
        m_direction = 0;
}
void BrowserController::abortVisit() {
    if (m_destination.isEmpty())
        return;
    m_destination.clear();
    m_direction = 0;
    m_toolbarError = qtTrId("nav.missing");
    emit navigationFailed();
    emit changed();
}
bool BrowserController::visit(const QVariantMap &p) {
    if (m_closing || m_browsingDetached || !m_destination.isEmpty() || archiveMutationPending() ||
        m_nestedFile || p.value("layers").toList().size() > 8 ||
        p.value("source").toString() != QFileInfo(m_sourcePath).absoluteFilePath() ||
        p.value("search").toString().size() > 4096 || p.value("sort").toInt() < 0 ||
        p.value("sort").toInt() > 12)
        return false;
    if (m_busy && m_result.kind != RequestKind::Open)
        return false;
    m_destination = p;
    if ((!p.value("layers").toList().isEmpty() || p.contains("focusId")) &&
        p.value("stamp").toString() != stamp(m_sourcePath)) {
        abortVisit();
        return false;
    }
    if (!m_ready) {
        if (!m_busy)
            abortVisit();
        return m_busy;
    }
    if (!continueVisit())
        arrived();
    return true;
}
bool BrowserController::continueVisit() {
    const auto layers = m_destination.value("layers").toList();
    int shared = 0;
    while (shared < layers.size() && shared < m_layers.size() &&
           layers.at(shared) == m_layers.at(shared))
        ++shared;
    if (shared < m_layers.size()) {
        returnToArchive("archive:" + m_parents.at(shared).session + ":");
        if (!m_busy)
            abortVisit();
        return true;
    }
    if (shared < layers.size()) {
        const auto layer = layers[shared].toMap();
        const auto id = layer.value("entry").toString();
        const auto size = layer.value("bytes").toString().toULongLong();
        if (!id.toULongLong() || size > (512ULL << 20) ||
            !submitEntryOpen(m_session, id, std::nullopt, {},
                             NestedFile{m_session,
                                        layer.value("name").toString(),
                                        {},
                                        m_pageQuery,
                                        size,
                                        false,
                                        id.toULongLong()}))
            abortVisit();
        return true;
    }
    const auto folder = m_destination.value("folder").toString();
    const auto search = m_destination.value("search").toString();
    const auto sort = m_destination.value("sort").toInt();
    if (!folder.isEmpty() && !m_directoryPaths.contains(folder)) {
        abortVisit();
        return true;
    }
    if (folder != m_committedQuery.location || search != m_committedQuery.search ||
        sort != m_committedQuery.sort) {
        m_directory = m_directoryPaths.value(folder);
        m_location = folder;
        m_search = search;
        m_sort = sort;
        start({});
        if (!m_busy)
            abortVisit();
        return true;
    }
    return false;
}
void BrowserController::arrived() {
    if (!m_ready)
        return;
    // An explicit ascent can return to a previously visited parent without
    // consuming the Back stack. Only reuse positions in the same ordering.
    if (m_destination.isEmpty() && m_present.value("layers").toList() == m_layers &&
        m_present.value("folder").toString().size() > m_committedQuery.location.size() &&
        m_present.value("folder").toString().startsWith(m_committedQuery.location)) {
        for (auto it = m_back.crbegin(); it != m_back.crend(); ++it) {
            if (it->value("layers").toList() == m_layers &&
                it->value("folder").toString() == m_committedQuery.location &&
                it->value("search").toString() == m_committedQuery.search &&
                it->value("sort").toInt() == m_committedQuery.sort &&
                it->value("session").toString() == m_session) {
                m_destination = *it;
                break;
            }
        }
    }
    const bool restoring = !m_destination.isEmpty();
    if (restoring && continueVisit())
        return;
    const auto p = place();
    if (!restoring && m_present.value("folder") != p.value("folder"))
        m_scroll = 0;
    auto push = [this](QList<QVariantMap> &stack) {
        if (m_present.isEmpty())
            return;
        if (stack.size() >= 64)
            stack.removeFirst();
        stack.append(m_present);
    };
    if (m_direction) {
        auto &from = m_direction > 0 ? m_forward : m_back;
        if (!from.isEmpty())
            from.removeLast();
        push(m_direction > 0 ? m_back : m_forward);
    } else if (!m_present.isEmpty() && (p.value("layers") != m_present.value("layers") ||
                                        p.value("folder") != m_present.value("folder") ||
                                        p.value("search") != m_present.value("search"))) {
        push(m_back);
        m_forward.clear();
    }
    m_present = p;
    m_direction = 0;
    if (restoring) {
        const auto dest = std::exchange(m_destination, {});
        int first = dest.value("first", -1).toInt();
        const bool same = dest.value("stamp") == p.value("stamp") &&
                          (!dest.contains("revision") ||
                           (dest.value("revision").toULongLong() == m_pageRevision &&
                            dest.value("session").toString() == m_session &&
                            dest.value("count").toInt() == m_model.rowCount()));
        if (same && !m_model.paged() && dest.contains("firstId")) {
            for (int row : m_model.cachedRows())
                if (m_model.rowAt(row)->id == dest.value("firstId").toString()) {
                    first = row;
                    break;
                }
        }
        if (dest.contains("selection") && same) {
            QList<int> pairs;
            for (const auto &v : dest.value("selection").toList())
                pairs.append(v.toInt());
            if (m_model.applyRanges(pairs)) {
                m_selectionAnchor = dest.value("anchor").toString();
                m_selectionAnchorRow = dest.value("anchorRow", -1).toInt();
                if (const int row = m_model.singleSelectedRow(); row >= 0)
                    showRowDetail(row);
            }
        }
        m_scroll = dest.value("scroll").toDouble();
        const auto id = dest.value("focusId").toULongLong();
        if (id && id <= quint64(m_archiveTotal) && dest.value("stamp") == p.value("stamp")) {
            const auto path = dest.value("focusPath").toString();
            const auto parent = path.left(path.lastIndexOf('/') + 1);
            auto hit = dest.value("focusHit").toMap();
            if (!hit.isEmpty()) {
                hit.insert("stamp", p.value("stamp"));
                hit.insert("path", path);
            }
            positionSearch({m_directoryPaths.value(parent), parent, {}, m_sort}, id, false, hit);
        } else if (id)
            m_toolbarError = qtTrId("nav.missing");
        first = qMin(first, m_model.rowCount() - 1);
        emit placeRestored(m_scroll, m_search, first, dest.value("fraction").toDouble(),
                           same ? dest.value("cursor", -1).toInt() : first);
    }
    emit placeChanged();
    emit changed();
}

void BrowserController::extractHere(const QString &folder, bool openFolderAfter) {
    if (!QFileInfo(folder).isDir() || !QDir::isAbsolutePath(folder))
        return;
    prepareExtractionIntent(false, {}, std::nullopt, false, folder, {}, openFolderAfter);
}
bool BrowserController::copyTo(BrowserController *target, const QString &directory) {
    return target && target->offerCopy(this, conversionSource(false), directory);
}
QString BrowserController::choosePaneLocation(bool folder, QWindow *owner) {
    QFileDialog dialog(nullptr, qtTrId(folder ? "panes.folder" : "panes.archive"),
                       containingFolder());
    dialog.setFileMode(folder ? QFileDialog::Directory : QFileDialog::ExistingFile);
    dialog.setOption(QFileDialog::ShowDirsOnly, folder);
    dialog.setOption(QFileDialog::DontResolveSymlinks);
    return execOwnedFileDialog(dialog, owner) && !dialog.selectedFiles().isEmpty()
               ? dialog.selectedFiles().first()
               : QString{};
}
QString BrowserController::containingFolder() const {
    return QFileInfo(m_sourcePath).absolutePath();
}
bool BrowserController::copyLocal(const QStringList &paths, const QString &target) {
    if (m_busy || m_closing || !runtimeAvailable() || paths.isEmpty() || paths.size() > 10000 ||
        !QFileInfo(target).isDir())
        return false;
    // The worker reopens all inputs and commits through the no-overwrite path.
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::PublishExport;
    command.all = true;
    command.path = target.toStdString();
    for (const auto &path : paths)
        command.inputs.emplace_back(path.toStdString());
    submit(std::move(command));
    return true;
}
bool BrowserController::requestPaneComparison(BrowserController *other, const QString &baseline,
                                              const QString &current, bool exact) {
    if (!runtimeAvailable() || !m_ready || m_busy || m_closing || archiveMutationPending() ||
        m_browsingDetached ||
        (other && (other == this || !other->ready() || other->busy() ||
                   other->archiveMutationPending() || !current.isEmpty())) ||
        (!other && !QFileInfo(baseline).isDir()) ||
        (!current.isEmpty() && !QFileInfo(current).isDir()))
        return false;
    m_compareSelectors.clear();
    m_comparisonRows.clear();
    m_compareSession = m_session;
    m_comparePeer = other;
    m_peerSnapshot = other ? other->sessionId() : QString{};
    m_comparisonPath = other ? other->sourcePath() : baseline;
    m_comparisonDirectory = directoryId();
    m_peerDirectory = other ? other->directoryId() : QString{};
    m_comparisonLocal = current;
    m_baselineFolder = !other;
    m_baselineStamp = stamp(m_comparisonPath);
    m_currentStamp = stamp(current.isEmpty() ? m_sourcePath : current);
    xdzip::reader::Command command{};
    command.kind = xdzip::reader::CommandKind::Compare;
    command.session = m_session.toULongLong();
    command.offset = m_peerSnapshot.toULongLong();
    command.all = true;
    command.path = (other ? other->directoryId() : baseline).toStdString();
    if (current.isEmpty())
        command.directory = directoryId().toStdString();
    else
        command.inputs.emplace_back(current.toStdString());
    command.exact = exact;
    m_copySource = other;
    submit(std::move(command));
    return true;
}
bool BrowserController::comparisonFolder() const {
    return m_baselineFolder;
}
bool BrowserController::currentComparison(const QString &session) const {
    return m_ready && !m_busy && !m_closing && !m_browsingDetached && !archiveMutationPending() &&
           session == m_session && session == m_compareSession && !m_baselineStamp.isEmpty() &&
           !m_currentStamp.isEmpty() && stamp(m_comparisonPath) == m_baselineStamp &&
           stamp(m_comparisonLocal.isEmpty() ? m_sourcePath : m_comparisonLocal) ==
               m_currentStamp &&
           (!m_comparisonDirectory || *m_comparisonDirectory == directoryId()) &&
           (m_peerSnapshot.isEmpty() ||
            (m_comparePeer && m_comparePeer->ready() && !m_comparePeer->busy() &&
             m_comparePeer->directoryId() == m_peerDirectory &&
             m_comparePeer->sessionId() == m_peerSnapshot));
}
QVariantMap BrowserController::differenceSource(const QString &session,
                                                const QStringList &ids) const {
    if (!currentComparison(session) || !m_comparisonLocal.isEmpty() || ids.isEmpty())
        return {};
    // Use the runtime's physical allowlist. A filter or an empty check set must
    // never resolve to the current browser selection or the whole archive.
    const QSet<QString> allowed(m_compareSelectors.cbegin(), m_compareSelectors.cend());
    QSet<QString> unique;
    for (const auto &id : ids) {
        if (!allowed.contains(id) || unique.contains(id))
            return {};
        unique.insert(id);
    }
    auto source = conversionSource(true);
    if (source.isEmpty())
        return {};
    source.insert("all", false);
    source.insert("count", ids.size());
    source.insert("selectors", ids);
    source.insert("singleFile", ids.size() == 1);
    source.insert("directory", m_comparisonDirectory.value_or(QString{}));
    source.insert("baseline", m_comparisonPath);
    return source;
}
bool BrowserController::extractDifferences(const QString &session, const QStringList &ids,
                                           const QString &target) {
    if (differenceSource(session, ids).isEmpty() ||
        (!target.isEmpty() && (!QFileInfo(target).isDir() || target != m_comparisonPath)))
        return false;
    prepareExtractionIntent(false, ids, std::nullopt, false, target,
                            m_comparisonDirectory.value_or(QString{}));
    return true;
}
bool BrowserController::updateDifferences(const QString &session, const QStringList &ids,
                                          BrowserController *target, bool root) {
    const auto source = differenceSource(session, ids);
    if (!target || source.isEmpty() || QFileInfo(target->sourcePath()) == QFileInfo(sourcePath()) ||
        (root && (QFileInfo(m_comparisonPath) != QFileInfo(target->sourcePath()) ||
                  !target->m_layers.isEmpty())))
        return false;
    return target->offerCopy(this, source, root ? QString{} : target->directoryId());
}
bool BrowserController::exportDifferences(const QString &session, const QVariantList &rows,
                                          QWindow *owner) {
    if (!currentComparison(session) || rows.isEmpty() || rows.size() > m_comparisonRows.size())
        return false;
    QFileDialog dialog;
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setNameFilter("JSON (*.json)");
    dialog.setDefaultSuffix("json");
    dialog.selectFile("comparison.json");
    QPointer<BrowserController> guard(this);
    if (!execOwnedFileDialog(dialog, owner) || dialog.selectedFiles().isEmpty())
        return true;
    if (!guard || !currentComparison(session) || m_comparisonRows.isEmpty())
        return false;
    const auto path = dialog.selectedFiles().first();
    const QFileInfo f(path);
    if (!f.isAbsolute() || f.isSymLink() || f.suffix().compare("json", Qt::CaseInsensitive) != 0 ||
        f == QFileInfo(m_sourcePath) || f == QFileInfo(m_comparisonPath))
        return false;
    const auto data = QJsonDocument::fromVariant(QVariantMap{{"entries", rows}}).toJson();
    // Write adjacent to the selected report. Failed commits leave existing files intact.
    QSaveFile out(path);
    out.setDirectWriteFallback(false);
    return out.open(QIODevice::WriteOnly) && out.write(data) == data.size() && out.commit();
}
