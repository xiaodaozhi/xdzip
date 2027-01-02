#pragma once
#include "EntryViewDocument.h"
#include "NativeExport.h"
#include "RuntimeConnection.h"
#include "TaskBook.h"
#include <QAbstractListModel>
#include <QAbstractTableModel>
#include <QFileSystemModel>
#include <QFileSystemWatcher>
#include <QMap>
#include <QObject>
#include <QQueue>
#include <QQuickItem>
#include <QSet>
#include <QStandardItemModel>
#include <QStringList>
#include <QTimer>
#include <QUrl>
#include <QVariantMap>
#include <QWindow>
#include <QtQml/qqmlregistration.h>
#include <atomic>
#include <functional>
#include <limits>
#include <map>
#include <memory>

// Only file views and their delegates opt into type-ahead. The focused item
// remains the input method client so its candidate window tracks the cursor.
class QProcess;
class EntryNameInput : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString preedit READ preedit NOTIFY preeditChanged)
  public:
    Q_INVOKABLE void attach(QQuickItem *item);
    QString preedit() const {
        return m_preedit;
    }
  signals:
    void committed(const QString &text);
    void preeditChanged();

  private:
    bool eventFilter(QObject *target, QEvent *event) override;
    QString m_preedit;
};

// QFileSystemModel enumerates and monitors the chosen directory on its worker.
class LocalFiles : public QFileSystemModel {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QString folder READ rootPath NOTIFY folderChanged)
    Q_PROPERTY(QModelIndex folderIndex READ folderIndex NOTIFY folderChanged)
  public:
    LocalFiles();
    QModelIndex folderIndex() const {
        return index(rootPath());
    }
    Q_INVOKABLE bool browse(const QString &path);
    Q_INVOKABLE QString completeFolder(const QString &text) const;
    Q_INVOKABLE bool up();
    Q_INVOKABLE QStringList range(int first, int last) const;
    Q_INVOKABLE void orderBy(int column, bool descending);
    Q_INVOKABLE QStringList verifiedPaths(const QStringList &paths) const;
    QHash<int, QByteArray> roleNames() const override;
    QVariant data(const QModelIndex &, int) const override;
  signals:
    void folderChanged();
};

// A bounded display page; large queries retain logical rows independently of this cache.
struct BrowserRow {
    QString id;
    QStringList cells;
    bool directory = false;
    bool navigable = false;
    QString method;
    QString status;
    bool attention = false;
    QString path;
    QString navigationId;
    bool physical = true;
    bool sizeKnown = true;
    QString modifiedDateTime = {};
    QString encryptionMethod = {};
    QString crc = {};
    QString attributes = {};
    QString comment = {};
};
class ArchiveTableModel final : public QAbstractTableModel {
    Q_OBJECT
  public:
    explicit ArchiveTableModel(QObject *parent = nullptr) : QAbstractTableModel(parent) {}
    int rowCount(const QModelIndex &parent = {}) const override;
    int columnCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    void replace(QList<BrowserRow> rows);
    void replacePaged(int total, QList<BrowserRow> rows, const QString &identity);
    void installPage(int offset, QList<BrowserRow> rows);
    bool paged() const {
        return m_pagedCount >= 0;
    }
    QList<int> cachedRows() const;
    QStringList physicalSelectedIds() const;
    int cachedCount() const {
        return paged() ? m_cache.size() : m_rows.size();
    }
    const BrowserRow *rowAt(int row) const;
    static constexpr int MaxSelectionRanges = 4096;
    bool select(int row);
    bool isSelected(int row) const;
    void selectOnly(int row);
    void selectAll(bool selected);
    QVariantList ranges() const;
    bool applyRanges(const QList<int> &pairs);
    bool invert();
    void selectRange(int first, int last);
    QStringList selectedIds() const;
    int singleSelectedRow() const;
    quint64 selectionRevision() const {
        return m_selectionRevision;
    }
    int selectedCount() const;
  signals:
    void pageNeeded(int offset) const;

  private:
    int m_pagedCount = -1;
    QMap<int, BrowserRow> m_cache;
    QQueue<int> m_cacheOrder;
    QList<QPair<int, int>> m_ranges;
    QString m_queryIdentity;
    bool rangeSelected(int row) const;
    bool setRange(int first, int last, bool selected);
    QList<BrowserRow> m_rows;
    QSet<QString> m_selected;
    quint64 m_selectionRevision = 0;
};

// A view projection of bounded task snapshots. Rows retain their identity while
// progress changes; the runtime remains the owner of task state and ordering.
class TaskListModel final : public QAbstractListModel {
    Q_OBJECT
  public:
    enum { TaskDataRole = Qt::UserRole + 1 };
    explicit TaskListModel(QObject *parent = nullptr) : QAbstractListModel(parent) {}
    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;
    void sync(const QVariantList &snapshots);

  private:
    QList<QVariantMap> m_rows;
};

class BrowserController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QAbstractItemModel *entries READ entries CONSTANT)
    Q_PROPERTY(bool separateViewers READ separateViewers CONSTANT)
    Q_PROPERTY(QAbstractItemModel *directories READ directories CONSTANT)
    Q_PROPERTY(QString formatLabel READ formatLabel NOTIFY changed)
    Q_PROPERTY(QString volumeName READ volumeName NOTIFY changed)
    Q_PROPERTY(bool filenameEncodingSupported READ filenameEncodingSupported NOTIFY changed)
    Q_PROPERTY(QString filenameEncoding READ filenameEncoding NOTIFY changed)
    Q_PROPERTY(bool archiveCommentSupported READ archiveCommentSupported NOTIFY changed)
    Q_PROPERTY(QString directoryId READ directoryId NOTIFY changed)
    Q_PROPERTY(QVariantList breadcrumbs READ breadcrumbs NOTIFY changed)
    Q_PROPERTY(QVariantList parentBreadcrumbs READ parentBreadcrumbs NOTIFY changed)
    Q_PROPERTY(bool navigationLimited READ navigationLimited NOTIFY changed)
    Q_PROPERTY(int navigationWidth READ navigationWidth NOTIFY changed)
    Q_PROPERTY(int sortOrder READ sortOrder NOTIFY changed)
    Q_PROPERTY(QVariantMap preflightReport READ preflightReport NOTIFY changed)
    Q_PROPERTY(QVariantMap detail READ detail NOTIFY changed)
    Q_PROPERTY(QVariantMap contentPreview READ contentPreview NOTIFY changed)
    Q_PROPERTY(bool canPreview READ canPreview NOTIFY changed)
    Q_PROPERTY(int selectedCount READ selectedCount NOTIFY changed)
    Q_PROPERTY(QVariantList previewSelectionEntries READ previewSelectionEntries NOTIFY changed)
    Q_PROPERTY(QVariantMap externalChange READ externalChange NOTIFY externalChangeChanged)
    Q_PROPERTY(bool canEditEntries READ canEditEntries NOTIFY changed)
    Q_PROPERTY(QString editReason READ editReason NOTIFY changed)
    Q_PROPERTY(int protectionMode READ protectionMode NOTIFY changed)
    Q_PROPERTY(bool canUpdateArchive READ canUpdateArchive NOTIFY changed)
    Q_PROPERTY(QString addDropMessage READ addDropMessage NOTIFY changed)
    Q_PROPERTY(bool canPreflight READ canPreflight NOTIFY changed)
    Q_PROPERTY(QString selectedBytes READ selectedBytes NOTIFY changed)
    Q_PROPERTY(QString location READ location NOTIFY changed)
    Q_PROPERTY(bool runtimeAvailable READ runtimeAvailable NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(int sourceChange READ sourceChange NOTIFY sourceStatusUpdated)
    Q_PROPERTY(QString editContext READ editContext NOTIFY changed)
    Q_PROPERTY(QString undoProof READ undoProof NOTIFY changed)
    Q_PROPERTY(bool inputActionsEnabled READ inputActionsEnabled NOTIFY changed)
    Q_PROPERTY(bool taskStarting READ taskStarting NOTIFY changed)
    Q_PROPERTY(bool browsingBusy READ browsingBusy NOTIFY changed)
    Q_PROPERTY(QString archiveOperation READ archiveOperation NOTIFY changed)
    Q_PROPERTY(QString entryEditError READ entryEditError NOTIFY changed)
    Q_PROPERTY(bool archiveCancelling READ archiveCancelling NOTIFY changed)
    Q_PROPERTY(bool browserQueryAvailable READ browserQueryAvailable NOTIFY changed)
    Q_PROPERTY(bool queryAvailable READ queryAvailable NOTIFY changed)
    Q_PROPERTY(bool ready READ ready NOTIFY changed)
    Q_PROPERTY(QString openErrorCode READ openErrorCode NOTIFY changed)
    Q_PROPERTY(QString sourcePath READ sourcePath NOTIFY changed)
    Q_PROPERTY(bool canBack READ canBack NOTIFY changed)
    Q_PROPERTY(bool canForward READ canForward NOTIFY changed)
    Q_PROPERTY(bool comparisonFolder READ comparisonFolder NOTIFY changed)
    Q_PROPERTY(bool restoringPlace READ restoringPlace NOTIFY changed)
    Q_PROPERTY(QString queryToken READ queryToken NOTIFY changed)
    Q_PROPERTY(bool searchActive READ searchActive NOTIFY changed)
    Q_PROPERTY(QString searchText READ searchText NOTIFY changed)
    Q_PROPERTY(bool canReturnToResults READ canReturnToResults NOTIFY changed)
    Q_PROPERTY(QString title READ title NOTIFY changed)
    Q_PROPERTY(QString archiveFolder READ archiveFolder NOTIFY changed)
    Q_PROPERTY(QString toolbarError READ toolbarError NOTIFY changed)
    Q_PROPERTY(QString message READ message NOTIFY changed)
    Q_PROPERTY(QString creationError READ creationError NOTIFY changed)
    Q_PROPERTY(QVariantList creationInputs READ creationInputs NOTIFY creationInputsChanged)
    Q_PROPERTY(QVariantMap additionReview READ additionReview NOTIFY additionReviewChanged)
    Q_PROPERTY(int total READ total NOTIFY changed)
    Q_PROPERTY(int archiveTotal READ archiveTotal NOTIFY changed)
    Q_PROPERTY(QVariantMap archiveStatistics READ archiveStatistics NOTIFY changed)
    Q_PROPERTY(QString volumeAvailable READ volumeAvailable NOTIFY changed)
    Q_PROPERTY(QVariantMap extractionIntent READ extractionIntent NOTIFY extractionChanged)
    Q_PROPERTY(QVariantMap targetCheck READ targetCheck NOTIFY extractionChanged)
    Q_PROPERTY(QVariantMap creationTargetCheck READ creationTargetCheck NOTIFY extractionChanged)
    Q_PROPERTY(QVariantList tasks READ tasks NOTIFY tasksChanged)
    Q_PROPERTY(bool hasFinishedTasks READ hasFinishedTasks NOTIFY tasksChanged)
    Q_PROPERTY(bool nativeDragActive READ nativeDragActive NOTIFY changed)
    Q_PROPERTY(QAbstractItemModel *taskModel READ taskModel CONSTANT)
    Q_PROPERTY(int activeTaskCount READ activeTaskCount NOTIFY tasksChanged)
    Q_PROPERTY(QVariantMap passwordPrompt READ passwordPrompt NOTIFY tasksChanged)
    Q_PROPERTY(QString sessionId READ sessionId NOTIFY changed)
    Q_PROPERTY(bool openTextInternally MEMBER m_openTextInternally)
    Q_PROPERTY(bool openPdfInternally MEMBER m_openPdfInternally)
    Q_PROPERTY(QString archiveOpenMode MEMBER m_archiveOpenMode)
    Q_PROPERTY(bool openImagesInternally MEMBER m_openImagesInternally)
  public:
    enum EntryOpenMode { UsePreference, UseBuiltIn, UseAssociation, UseApplication, UseHex };
    Q_ENUM(EntryOpenMode)
    enum PaneFileOpenResult {
        PaneFileArchive,
        PaneFileOpened,
        PaneFileMissing,
        PaneFileOpenFailed
    };
    Q_ENUM(PaneFileOpenResult)
    explicit BrowserController(QObject *parent = nullptr);
    std::function<void(const QString &)> openIntent;
    bool shellOperation = false;
    QString volumeName() const {
        return m_ready ? m_volumeName : QString{};
    }
    QString sourceGroup() const {
        return m_sourceGroup;
    }
    QString openErrorCode() const {
        return m_openErrorCode;
    }
    QString sourcePath() const {
        return m_sourcePath;
    }
    QString archiveFolder() const {
        return m_archiveFolder;
    }
    QString toolbarError() const {
        return m_toolbarError;
    }
    void discardBrowsing();
    bool archiveMutationPending() const {
        return m_updateActive || (m_busy && m_result.kind == RequestKind::ArchiveEdit);
    }
    bool shutdownComplete() const {
        return m_connection->stopped();
    }
    Q_INVOKABLE void requestOpen(const QString &path) {
        ++m_recentRequest;
        if (openIntent)
            openIntent(path);
        else
            openPath(path);
    }
    Q_INVOKABLE void requestOpenRecent(const QString &path);
    Q_INVOKABLE void restoreRecentFolder(const QString &folder);
    QVariantMap archiveStatistics() const {
        return m_ready ? m_archiveStatistics : QVariantMap{};
    }
    QString volumeAvailable() const {
        return m_ready ? m_volumeAvailable : QString{};
    }
    ~BrowserController() override;
    QAbstractItemModel *entries() {
        return &m_model;
    }
    QAbstractItemModel *directories() {
        return &m_directories;
    }
    QString directoryId() const {
        return m_directory;
    }
    QVariantList breadcrumbs() const;
    QVariantList parentBreadcrumbs() const;
    Q_INVOKABLE void navigateUp();
    bool navigationLimited() const {
        return m_navigationLimited;
    }
    int navigationWidth() const {
        return m_navigationWidth;
    }
    int sortOrder() const {
        return m_sort;
    }
    QVariantMap contentPreview() const {
        return m_contentPreview;
    }
    bool canPreview() const {
        return m_ready && !m_busy && !m_updateActive && !m_previewRequest && !m_waitingPreview &&
               m_openPasswordPrompt.isEmpty() && runtimeAvailable() &&
               m_model.selectedCount() == 1 && m_detail.value("previewSupported").toBool();
    }
    Q_INVOKABLE void requestFontSample(const QString &id, const QString &sample, int pixels,
                                       bool dark);
    Q_INVOKABLE void requestPreview(const QString &id);
    Q_INVOKABLE void continueContentPreview(const QString &id);
    void clearContentPreview();
    Q_INVOKABLE void hideContentPreview();
    Q_INVOKABLE void cancelContentPreview();
    Q_INVOKABLE void navigateDirectory(const QString &id);
    Q_INVOKABLE QStringList directoryAncestors(const QString &id) const;
    // Columns 0..4 toggle ascending/descending; -1 restores archive order.
    Q_INVOKABLE void sortByColumn(int column);
    bool runtimeAvailable() const {
        return !m_closing && !m_faulted && !m_connection->stopped();
    }
    bool queryAvailable() const {
        return m_ready && !archiveMutationPending() && !m_closing &&
               m_result.kind != RequestKind::Nested && m_result.kind != RequestKind::Preflight &&
               m_result.kind != RequestKind::CloseSession && !taskStarting() &&
               m_result.kind != RequestKind::CheckTarget;
    }
    bool taskStarting() const {
        return m_busy && !m_closing && !m_faulted && m_result.startsTask();
    }
    bool browsingBusy() const {
        // Operation preparation and drag manifests keep the committed browser snapshot.
        return archiveMutationPending() ||
               (m_busy &&
                (m_closing || m_faulted ||
                 (!m_result.survivesDetach() && m_result.kind != RequestKind::ViewportPage)));
    }
    QString archiveOperation() const {
        return runtimeAvailable() && browsingBusy() ? m_archiveOperation : QString{};
    }
    QString entryEditError() const {
        return m_entryEditError;
    }
    bool archiveCancelling() const {
        return !archiveOperation().isEmpty() && m_archiveCancellationRequested;
    }
    bool browserQueryAvailable() const {
        return m_ready && !m_updateActive && runtimeAvailable() &&
               (queryAvailable() || !browsingBusy());
    }
    bool busy() const {
        return m_busy;
    }
    bool inputActionsEnabled() const {
        return runtimeAvailable() && (!m_busy || m_result.kind == RequestKind::CheckTarget ||
                                      m_result.kind == RequestKind::InspectInputs);
    }
    bool ready() const {
        return m_ready;
    }
    QString queryToken() const {
        return QString::number(m_pageQuery);
    }
    quint64 committedQueryId() const {
        return m_pageQuery;
    }
    QString searchText() const {
        return m_ready ? m_committedQuery.search : QString{};
    }
    bool canReturnToResults() const {
        return m_ready && m_returnSearch.has_value();
    }
    Q_INVOKABLE bool canLocateResult(int row) const;
    Q_INVOKABLE void locateResult(int row, const QString &id);
    Q_INVOKABLE QStringList chooseHashFiles(QWindow *owner);
    Q_INVOKABLE QString chooseManifest(bool save, const QString &extension, const QString &folder,
                                       QWindow *owner);
    Q_INVOKABLE bool discover(QVariantMap options, const QString &output);
    Q_INVOKABLE QString chooseInventory(const QString &format, QWindow *owner);
    Q_INVOKABLE void cancelDiscovery();
    Q_INVOKABLE bool requestHash(const QString &session, bool selection, const QStringList &inputs,
                                 const QString &algorithm, const QString &check,
                                 const QString &output, bool discover = false);
    Q_INVOKABLE void cancelHash();
    Q_INVOKABLE QString chooseRecoveryFile(QWindow *owner);
    Q_INVOKABLE QString recoveryDropPath(const QList<QUrl> &urls) const;
    Q_INVOKABLE bool openRecoveryDirectory();
    Q_INVOKABLE bool requestRecovery(const QString &path, const QString &directory,
                                     const QString &expected);
    Q_INVOKABLE void cancelRecovery();
    Q_INVOKABLE void copyDigest(const QString &text);
    Q_INVOKABLE QString choosePaneLocation(bool folder, QWindow *owner);
    Q_INVOKABLE PaneFileOpenResult openPaneFile(const QString &path);
    Q_INVOKABLE QString containingFolder() const;
    Q_INVOKABLE bool copyLocal(const QStringList &paths, const QString &target);
    Q_INVOKABLE bool requestPaneComparison(BrowserController *other, const QString &baseline,
                                           const QString &current, bool exact);
    Q_INVOKABLE QString chooseComparisonBase(bool folder, QWindow *owner);
    Q_INVOKABLE bool requestMaintenance(int mode, const QString &path, const QString &proof,
                                        const QStringList &removed);
    Q_INVOKABLE void invertSelection();
    Q_INVOKABLE bool requestComparison(const QString &path, bool exact);
    Q_INVOKABLE void dismissComparison(const QString &session);
    bool comparisonFolder() const;
    bool canBack() const {
        return !m_back.isEmpty() && m_destination.isEmpty();
    }
    bool canForward() const {
        return !m_forward.isEmpty() && m_destination.isEmpty();
    }
    bool restoringPlace() const {
        return !m_destination.isEmpty();
    }
    Q_INVOKABLE QVariantMap place(bool transient = false) const;
    Q_INVOKABLE bool visit(const QVariantMap &location);
    Q_INVOKABLE void travel(bool forward);
    Q_INVOKABLE void trackScroll(double offset);
    Q_INVOKABLE void captureViewport(int first, double fraction, int focus);
    Q_INVOKABLE QModelIndex currentDirectoryIndex() const;
    Q_INVOKABLE QString completeFolder(const QString &text) const;
    Q_INVOKABLE bool browseFolder(const QString &text);
    Q_INVOKABLE int selectedInView(int first, int last) const;
    Q_INVOKABLE int nextSelected(int after) const;
    Q_INVOKABLE void seekName(const QString &prefix, int start);
    Q_INVOKABLE void stopSeeking() {
        m_seekRemaining = 0;
    }
    Q_INVOKABLE void extractHere(const QString &folder, bool openFolderAfter = true);
    Q_INVOKABLE bool copyTo(BrowserController *target, const QString &directory);
    Q_INVOKABLE QVariantMap differenceSource(const QString &session, const QStringList &ids) const;
    Q_INVOKABLE bool extractDifferences(const QString &session, const QStringList &ids,
                                        const QString &target);
    Q_INVOKABLE bool updateDifferences(const QString &session, const QStringList &ids,
                                       BrowserController *target, bool root);
    Q_INVOKABLE bool exportDifferences(const QString &session, const QVariantList &rows,
                                       QWindow *owner);
    Q_INVOKABLE bool extractComparison(const QString &session);
    Q_PROPERTY(QString suggestedName READ suggestedName NOTIFY changed)
    QString suggestedName() const {
        return m_suggestedName;
    }
    Q_INVOKABLE bool correctName(const QString &session, const QString &leaf);
    Q_INVOKABLE bool requestAnalysis(bool inspect = false, int entry = 0);
    Q_INVOKABLE void dismissAnalysis(const QString &session);
    Q_INVOKABLE bool locateAnalysis(const QString &session, const QString &parent, int id);
    Q_INVOKABLE bool exportAnalysis(const QString &session, QWindow *owner);
    bool writeAnalysisReport(const QString &session, const QString &path) const;
    Q_INVOKABLE void returnToResults();
    Q_INVOKABLE void extractMatches();
    bool searchActive() const {
        // The visible rows still belong to the last committed query during a retry or cancellation.
        return m_ready && !m_committedQuery.search.isEmpty();
    }
    QString formatLabel() const {
        return m_format;
    }
    bool archiveCommentSupported() const {
        return m_format == "ZIP" || m_format == "RAR";
    }
    QString title() const {
        return m_title;
    }
    QString message() const {
        return m_message;
    }
    int total() const {
        return m_total;
    }
    int archiveTotal() const {
        return m_archiveTotal;
    }
    QString sessionId() const {
        return m_session;
    }
    QVariantMap detail() const {
        return m_detail;
    }
    int selectedCount() const {
        return m_model.selectedCount();
    }
    QVariantList previewSelectionEntries() const;
    QString selectedBytes() const;
    bool canPreflight() const;
    QString location() const {
        return m_location;
    }
    QVariantMap preflightReport() const {
        return m_preflightReport;
    }
    QVariantMap extractionIntent() const {
        return m_extractionIntent;
    }
    QVariantMap targetCheck() const {
        return m_targetCheck;
    }
    QVariantMap creationTargetCheck() const {
        return m_creationTargetCheck;
    }
    QVariantList tasks() const;
    bool hasFinishedTasks() const;
    Q_INVOKABLE void clearFinishedTasks();
    bool nativeDragActive() const {
        return m_nativeDragActive;
    }
    QAbstractItemModel *taskModel() {
        return &m_taskModel;
    }
    int activeTaskCount() const;
    QVariantMap passwordPrompt() const;
    bool canEditEntries() const {
        return m_ready && m_updateAllowed && !m_busy && !m_closing && !m_browsingDetached &&
               !archiveMutationPending();
    }
    QString editContext() const {
        return m_session + "/" + queryToken() + "/" + QString::number(m_model.selectionRevision());
    }
    int sourceChange() const {
        return m_sourceChange;
    }
    QString undoProof() const {
        return m_planMode == 0 && m_planSession == m_session && !m_sourceChange && canEditEntries()
                   ? m_quickUndo
                   : QString{};
    }
    Q_INVOKABLE bool refreshModifiedSource();
    Q_INVOKABLE bool undoRecentEdit(const QString &session, const QString &proof);
    QString editReason() const;
    Q_INVOKABLE QString undoNotice() const;
    static QString undoNoticeForArchive(const QString &path);
    QVariantMap externalChange() const;
    Q_INVOKABLE bool resolveExternal(const QString &token, int action, QWindow *owner);
    Q_INVOKABLE QVariantMap prepareNewEntry(bool directory);
    Q_INVOKABLE QVariantMap previewNames(const QString &token, int mode, const QString &pattern,
                                         const QString &replacement);
    int protectionMode() const {
        return canUpdateArchive() && canEditEntries() && m_parents.isEmpty() ? m_protectionMode : 0;
    }
    Q_INVOKABLE bool changePassword(const QString &session, const QString &password, bool headers,
                                    bool remove, bool confirmed);
    Q_INVOKABLE bool validCreationSecret(const QString &value) const;
    Q_INVOKABLE bool answerPassword(const QString &id, const QString &prompt, const QString &value,
                                    bool remember, bool saved);
    bool canUpdateArchive() const {
        return m_ready && m_updateAllowed && !m_updateActive && !browsingBusy() &&
               !taskStarting() && m_search.isEmpty();
    }
    QString addDropMessage() const;
    Q_INVOKABLE bool canAddDroppedUrls(const QList<QUrl> &urls) const;
    Q_INVOKABLE void addDroppedUrls(const QList<QUrl> &urls);
    QVariantMap additionReview() const {
        return m_addition.review;
    }
    Q_INVOKABLE void inspectAddition(const QStringList &paths, const QString &session,
                                     const QString &directory);
    Q_INVOKABLE void discardAddition();
    Q_INVOKABLE void confirmAddition(const QStringList &paths);
    void startUpdate(const QStringList &inputs, const QString &session, const QString &directory,
                     int conflict, const QStringList &receipts = {});
    Q_INVOKABLE QVariantMap prepareEntryEdit(int row, const QString &session,
                                             const QString &entryId, bool rename);
    Q_INVOKABLE bool entryEditCurrent(const QString &token) const;
    Q_INVOKABLE void discardEntryEdit(const QString &token);
    Q_INVOKABLE bool validEntryName(const QString &name) const;
    Q_INVOKABLE bool startEntryEdit(const QString &token, const QString &name);
    Q_INVOKABLE bool requestArchiveComment();
    Q_INVOKABLE bool saveArchiveComment(const QString &session, const QString &text);
    Q_INVOKABLE int archiveCommentBytes(const QString &text) const;
    Q_INVOKABLE bool validArchiveComment(const QString &text) const;
    Q_INVOKABLE QString directoryForRow(int row) const;
    Q_INVOKABLE QString beginInternalDrag(int row, QWindow *owner = nullptr);
    Q_INVOKABLE bool internalDragCurrent(const QString &token) const;
    Q_INVOKABLE QVariantMap internalDragPreview(const QString &token) const;
    Q_INVOKABLE QVariantMap moveDropState(const QString &token, const QString &target) const;
    Q_INVOKABLE void moveInternalDrag(const QString &token, const QString &target);
    Q_INVOKABLE void exportInternalDrag(const QString &token, QWindow *owner);
    Q_INVOKABLE void cancelInternalDrag(const QString &token);
    Q_INVOKABLE void beginExport(int row, QWindow *owner);
    void prepareExternalExport();
    void startPreparedDrag();
    void launchExternalExport();
    void pollExternalExport();
    void finishCloseWhenTransfersDrain();
    void refreshAfterUpdate(const QString &session, const QString &source);
    void refreshAfterPeerUpdate(const QString &source);
    Q_INVOKABLE void prepareExtraction(bool all, const QStringList &selectors = {});
    Q_INVOKABLE void quickExtract(const QString &destination);
    Q_INVOKABLE void revealArchiveLocation();
    Q_INVOKABLE bool revealExtracted(const QString &taskId, const QString &name);
    Q_INVOKABLE QString chooseTarget(const QString &initial, QWindow *owner = nullptr);
    Q_INVOKABLE QStringList chooseCreationInputs(bool directories, QWindow *owner = nullptr);
    Q_INVOKABLE void inspectCreationInputs(const QStringList &paths);
    QVariantList creationInputs() const {
        return m_creationInputs;
    }
    Q_INVOKABLE QString defaultTargetDirectory() const;
    QString creationError() const {
        return m_creationError;
    }
    Q_INVOKABLE void clearCreationError() {
        m_creationError.clear();
        emit changed();
    }
    Q_INVOKABLE void previewCreation(const QVariantMap &options);
    Q_INVOKABLE void cancelCreationPreview();
    Q_INVOKABLE QStringList creationNames(const QVariantList &inputs, const QString &pattern,
                                          const QString &suffix, bool separate,
                                          const QDateTime &when) const;
    Q_INVOKABLE bool validOutputTypes(const QString &text, bool includeOnly) const;
    Q_INVOKABLE bool discoverySourceValid(const QVariantMap &place) const;
    Q_INVOKABLE QVariantMap searchConditions(const QString &text) const;
    Q_INVOKABLE bool validCreationExclusions(const QString &text) const;
    Q_INVOKABLE void reportConversionUnavailable();
    Q_INVOKABLE QVariantMap conversionSource(bool all) const;
    Q_INVOKABLE void startCreation(const QStringList &inputs, const QString &target,
                                   const QString &name, int method, int level,
                                   qulonglong volumeBytes = 0, const QString &password = QString(),
                                   bool solid = false, bool encryptHeaders = false,
                                   const QString &exclusions = {},
                                   const QVariantMap &conversion = {}, bool sha256Manifest = false,
                                   const QVariantMap &plan = {});
    Q_INVOKABLE void checkTarget(const QString &path, const QString &identity = {});
    Q_INVOKABLE void checkCreationTarget(const QString &path);
    Q_INVOKABLE bool targetMatches(const QString &path) const;
    Q_INVOKABLE bool creationTargetMatches(const QString &path) const;
    Q_INVOKABLE void invalidateTarget();
    Q_INVOKABLE void invalidateCreationTarget();
    Q_INVOKABLE bool retryExtraction(const QString &id, const QString &target = {});
    bool submitExtractionRetry(quint64 task, const QString &target, const QString &identity);
    void setTaskBook(TaskBook *book) {
        m_book = book;
    }
    void replayAfterOpen(const QVariantMap &plan, bool resume);
    Q_INVOKABLE void startExtraction(const QString &target, bool all, bool createFolder,
                                     int conflict, bool allowHighRatio, bool openAfter,
                                     int shellLayout = 0, const QVariantMap &rules = {});
    Q_INVOKABLE bool confirmLargeExtraction(const QString &token);
    Q_INVOKABLE void dismissLargeExtraction();
    Q_INVOKABLE void startArchiveTest();
    Q_INVOKABLE void moveQueuedTask(const QString &id, int step);
    Q_INVOKABLE void setTaskPaused(const QString &id, bool paused);
    Q_INVOKABLE void cancelTask(const QString &id);
    Q_INVOKABLE bool decideTask(const QString &id, const QString &prompt, int policy, bool all);
    Q_INVOKABLE bool submitPassword(const QString &id, const QString &prompt,
                                    const QString &password);
    Q_INVOKABLE void openOutput(const QString &id);
    Q_INVOKABLE void inspectSelection();
    Q_INVOKABLE void selectRow(int row);
    Q_INVOKABLE void selectOnlyRow(int row);
    Q_INVOKABLE void selectRangeTo(int row);
    Q_INVOKABLE void selectForContext(int row);
    Q_INVOKABLE void selectAll(bool selected);
    Q_INVOKABLE void copySelection(bool includeArchivePath);
    QString selectionText(bool includeArchivePath) const;
    bool offerCopy(BrowserController *source, const QVariantMap &selection,
                   const QString &directory);
    Q_INVOKABLE void confirmCopy(const QString &token, int conflict);
    Q_INVOKABLE void discardCopy(const QString &token);
    Q_INVOKABLE void enterDirectory(int row);
    Q_INVOKABLE QVariantMap entryMenuContext(int row) const;
    Q_INVOKABLE bool canOpenEntryBuiltIn(int row) const;
    Q_INVOKABLE void openContextEntry(const QString &session, const QString &entry,
                                      EntryOpenMode mode = UsePreference);
    Q_INVOKABLE void showRoot();
    Q_INVOKABLE void search(const QString &text);
    Q_INVOKABLE bool diagnoseVolumes();
    Q_INVOKABLE QString chooseImageFile(const QString &kind, QWindow *owner);
    Q_INVOKABLE bool importGhost(const QVariantMap &options);
    Q_INVOKABLE void cancelGhostImport();
    Q_INVOKABLE void retryWithParent(const QString &parent);
    Q_INVOKABLE bool openSourceFolder();
    Q_INVOKABLE void openPath(const QString &path);
    Q_INVOKABLE void changeFilenameEncoding(const QString &encoding);
    bool filenameEncodingSupported() const {
        return m_ready && m_parents.isEmpty() &&
               (m_format == QStringLiteral("ZIP") || m_format == QStringLiteral("TAR") ||
                m_format == QStringLiteral("PEA") || m_format.startsWith(QStringLiteral("TAR.")));
    }
    QString filenameEncoding() const {
        return m_filenameEncoding;
    }
    Q_INVOKABLE void chooseArchive(QWindow *owner = nullptr);
    Q_INVOKABLE QString chooseWallpaper(QWindow *owner = nullptr);
    Q_INVOKABLE bool canOpenDroppedUrls(const QList<QUrl> &urls) const;
    Q_INVOKABLE bool openDroppedUrls(const QList<QUrl> &urls);
    Q_INVOKABLE void closeArchive();
    Q_INVOKABLE void cancel();
    Q_INVOKABLE bool requestClose();
    bool canWriteEntry(const QString &session) const;
    bool openEntryWithSystem(const QString &session, const QString &entry,
                             const QString &identity = {});
    bool writeEntryDocument(EntryViewDocument *document, const QString &target, bool overwrite);
    QList<EntryViewDocument *> entryDocuments() const;
    bool separateViewers() const;
    Q_INVOKABLE void prepareViewers();
    Q_INVOKABLE EntryViewDocument *createEditorPlaceholder(QObject *owner);
    enum CompletionAction {
        OpenFolder = 1,
        LocateOutput = 2,
        CompletionSound = 4,
        CloseSource = 8
    };
    static int completionActions(bool open, const QVariantMap &rules);
    static bool completedOutput(const QVariantMap &task);
    void finishExtraction(const QVariantMap &task, int actions);
  signals:
    void ghostStatus(const QString &stage);
    void closeExtractedSource(const QString &sourceSession);
    void archiveContentsCommitted(const QString &source);
    void editCommitted(bool offerUndo);
    void sourceStatusUpdated();
    void editCorrectionAvailable();
    void changed();
    void volumeReport(const QVariantMap &report);
    void placeChanged();
    void nameLocated(int row);
    void captureRequested();
    void placeRestored(double offset, const QString &search, int first, double fraction, int focus);
    void navigationFailed();
    void searchPositioned(int row, const QString &text);
    void readyToClose();
    void externalChangeChanged();
    void archiveOpened(const QString &path);
    void recoverySuggested(const QString &path);
    void archiveRenamed(const QString &oldPath, const QString &newPath);
    void recentFolderVisited(const QString &path, const QString &folder);
    void preflightReady();
    void extractionChanged();
    void extractionReady();
    void taskQueued(const QString &id);
    void extractionStarted(const QString &task);
    void creationReviewed(const QVariantMap &report);
    void creationStarted(const QString &task);
    void updateStarted(const QString &task);
    void archiveCommentLoaded(const QVariantMap &comment);
    void discoveryProgress(const QVariantMap &report);
    void discoveryLoaded(const QVariantMap &report);
    void hashLoaded(const QVariantMap &report);
    void recoveryLoaded(const QVariantMap &report);
    void maintenanceLoaded(int mode, const QVariantMap &report);
    void comparisonLoaded(const QVariantMap &report);
    void analysisLoaded(const QVariantMap &report);
    void archiveCommentSaveChanged(const QVariantMap &task);
    void entryViewOpening(EntryViewDocument *document);
    void entryViewReady(EntryViewDocument *document);
    void additionRequested(const QStringList &paths, const QVariantMap &destination);
    void clipboardFilesReady(const QByteArray &token);
    void copyRequested(const QVariantMap &draft);
    void archiveTestStarted(const QString &task);
    void creationInputsChanged();
    void additionReviewChanged();
    void tasksChanged();

  private:
    friend class EntryViewDocument;
    friend class ViewerLink;
    void presentEntry(EntryViewDocument *document);
    friend class BrowserRequestTests;
    friend class ShellTest;
    bool openDirectory(const QString &directory);
    void revealPath(const QString &path);
    QString m_recoveryDirectory;
    std::function<bool(const QString &)> m_directoryOpener;
    friend class BrowserTest; // The native test suite injects a receiver-fault event.
    friend class ApplicationSessions;
    friend class UpdateControllerTest; // Controlled task states exercise the global update barrier.
    struct DirectoryRow {
        QString id, parent, name, path;
        int count = 0;
    };
    struct QueryState {
        QString directory, location, search;
        int sort = 0;
    };
    enum class RequestKind {
        None,
        Open,
        Nested,
        Query,
        ViewportPage,
        Snapshot,
        CloseSession,
        FreezeSelection,
        Preflight,
        CheckTarget,
        InspectInputs,
        Extraction,
        Creation,
        ArchiveEdit,
        ArchiveComment,
        Discover,
        Hash,
        Recovery,
        Comparison,
        Analysis,
        VolumeReport,
        CorrectName,
        ArchiveCheck,
        EntryExport,
        ExportManifest,
        Export,
    };
    struct QuickExtraction {
        QString target;
        bool createFolder = false;
    };
    struct ArchiveParent {
        QString session, title, encoding;
        QueryState query;
        QVariantList trail;
        quint64 bytes;
    };
    struct NestedFile {
        QString parentSession, name, path;
        quint64 query, bytes;
        bool separate = false;
        quint64 entry = 0;
    };
    QList<ArchiveParent> m_parents;
    std::optional<NestedFile> m_nestedFile;
    void openNestedFile(const QString &password = {});
    void returnToArchive(const QString &id);
    void clearNestedState();
    struct EntryOpen {
        QPointer<EntryViewDocument> document;
        // A closing viewer must not remove a directory still owned by the runtime task.
        std::shared_ptr<QTemporaryDir> workspace;
        std::optional<NestedFile> nested;
    };
    struct ExtractionReview {
        xdzip::reader::Command command;
        quint64 targetRevision;
        int openAfter;
    };
    struct Result {
        std::optional<ExtractionReview> review;
        RequestKind kind = RequestKind::None;
        bool isQuery() const {
            return kind == RequestKind::Open || kind == RequestKind::Nested ||
                   kind == RequestKind::Query;
        }
        bool isCreationTask() const {
            return kind == RequestKind::Creation || kind == RequestKind::ArchiveEdit;
        }
        bool isExtractionTask() const {
            return kind == RequestKind::Extraction || kind == RequestKind::Export ||
                   kind == RequestKind::EntryExport;
        }
        bool startsTask() const {
            return isCreationTask() || isExtractionTask() || kind == RequestKind::ArchiveCheck;
        }
        bool survivesDetach() const {
            return startsTask() || kind == RequestKind::CheckTarget ||
                   kind == RequestKind::InspectInputs || kind == RequestKind::ExportManifest;
        }
        QStringList frozenSelectors;
        QString preferredFolder;
        bool openFolderAfter = true;
        std::optional<QuickExtraction> quickExtraction;
        QStringList previewPaths;
        QVariantList inputInfo;
        quint64 additionRevision = 0;
        QVariantList inputConflicts;
        QStringList inputReceipts;
        QString ticket;
        QVariantMap preparingTask, historyPlan;
        QString replaces;
        QString taskId;
        quint64 observedTask = 0;
        quint64 taskSession = 0;
        quint64 retryTask = 0;
        quint64 leftovers = 0;
        QString targetIdentity;
        QVariantMap report;
        QByteArray analysis;
        QList<BrowserRow> rows;
        QList<DirectoryRow> directories;
        bool replaceDirectories = false;
        int parentIndex = -1;
        QString format, archiveFolder, sourceGroup, volumeName, suggestedName;
        int protectionMode = 0;
        bool updateAllowed = false;
        int editRestriction = 4;
        bool navigationLimited = false;
        QString error;
        QString session;
        QueryState criteria;
        QVariantMap discoveryHit;
        quint64 focusEntry = 0;
        bool fromSearchResult = false;
        int focusRow = -1;
        bool seeking = false;
        int maintenance = -1;
        QList<int> restored;
        quint64 query = 0, generation = 0, revision = 0;
        int total = 0;
        int archiveTotal = 0;
        QVariantMap statistics;
        int viewportOffset = 0;
        std::optional<BrowserRow> activation;
        EntryOpenMode activationMode = UsePreference;
        QPointer<EntryViewDocument> stepping;
        int stepRow = -1, stepDirection = 0;
        bool locating = false;
        std::optional<EntryOpen> entryView;
        QPointer<EntryViewDocument> entryDocument;
        bool entrySave = false;
        QString externalEntry, externalLabel, externalWrite;
    };
    struct DeferredQuery {
        xdzip::reader::Command command;
        QueryState criteria;
    };
    struct TargetRequest {
        QString path, session;
        quint64 revision = 0, sequence = 0;
        bool creation = false;
        QString identity;
        std::optional<bool> quickCreateFolder;
    };
    std::optional<DeferredQuery> m_deferredQuery;
    quint64 m_generation = 0;
    QueryState m_committedQuery;
    struct SavedResult {
        QueryState query;
        quint64 entry;
    };
    std::optional<SavedResult> m_returnSearch;
    QString m_compareSession;
    QString m_comparisonPath, m_baselineStamp, m_currentStamp;
    static QString stamp(const QString &path);
    bool currentComparison(const QString &session) const;
    QPointer<BrowserController> m_comparePeer;
    QString m_peerSnapshot, m_comparisonLocal, m_peerDirectory;
    std::optional<QString> m_comparisonDirectory;
    bool m_baselineFolder = false;
    QVariantList m_comparisonRows;
    QVariantList m_layers;
    QList<QVariantMap> m_back, m_forward;
    QVariantMap m_destination, m_present;
    int m_direction = 0;
    double m_scroll = 0;
    QString m_seekPrefix;
    int m_seekRow = 0, m_seekRemaining = 0;
    void advanceSeek();
    void arrived();
    void abortVisit();
    bool continueVisit();
    QString m_planSession, m_planProof, m_planDirectory;
    int m_planMode = -1;
    QStringList m_compareSelectors;
    QByteArray m_analysis;
    QString m_analysisSession;
    void positionSearch(const QueryState &criteria, quint64 entry, bool fromSearchResult = false,
                        const QVariantMap &hit = {});
    void restoreQuery();
    void fetchPage(int offset);
    void prepareExtractionIntent(bool all, const QStringList &selectors,
                                 std::optional<QuickExtraction> quick, bool matches = false,
                                 const QString &preferredFolder = {},
                                 const QString &selectorDirectory = {},
                                 bool openFolderAfter = true);
    void presentExtractionIntent(bool all, const std::optional<QuickExtraction> &quick,
                                 const QString &preferredFolder, bool openFolderAfter);
    void startContentPreview(quint64 entry, const QString &password = {}, bool supplied = false,
                             bool extended = false);
    void submitContentPreview();
    bool submitEntryOpen(const QString &session, const QString &entry,
                         std::optional<EntryViewDocument::Source> view,
                         const QString &identity = {}, std::optional<NestedFile> nested = {},
                         EntryViewDocument *page = nullptr, EntryViewDocument *previous = nullptr);
    void cancelEntryOpen(EntryViewDocument *document);
    struct ExternalCopy {
        QString session, entry, label, path, saved, current, token, submitted;
        QStringList paths, identities, stamps;
        bool sourceChanged = false;
        bool acknowledged = false;
        QPointer<QTimer> debounce;
        bool writing = false;
        bool checking = false;
        bool rescan = false;
    };
    QMap<QString, ExternalCopy> m_externalCopies;
    QHash<quint64, ExternalCopy> m_externalReads;
    QHash<quint64, QString> m_externalWrites;
    void watchExternal(quint64 task, ExternalCopy copy);
    void checkExternal(const QString &path, class QFileSystemWatcher *watcher);
    QSet<quint64> m_preparingExternal;
    void externalFinished(const QString &path, bool success, quint64 replacement,
                          const QString &identity);
    void trackEntryTask(quint64 task);
    bool finishEntryOpen(quint64 task, const QString &path, QStringList paths,
                         QStringList identities);
    void finishEntryTask(quint64 task, bool succeeded, const QString &error, quint64 replacement,
                         const QString &identity);
    QHash<quint64, EntryOpen> m_entryReadTasks;
    QHash<quint64, QPair<QPointer<EntryViewDocument>, bool>> m_entryWriteTasks;
    bool m_openTextInternally = false;
    bool m_openPdfInternally = false;
    QString m_archiveOpenMode = QStringLiteral("browse");
    bool m_openImagesInternally = false;
    void receiveContentPreview(const xdzip::reader::Event &event);
    QVariantMap m_contentPreview;
    quint64 m_previewEntry = 0, m_previewRequest = 0;
    int m_previewAttempts = 0;
    bool m_previewExtended = false;
    quint8 m_previewKind = 0;
    QByteArray m_previewBytes;
    QString m_fontToken;
    std::shared_ptr<std::atomic_bool> m_fontRequest;
    void releaseFont();
    std::optional<xdzip::reader::Command> m_waitingPreview;
    QTimer m_previewAdmissionRetry;
    int m_previewAdmissionAttempts = 0;
    void drainPage();
    int m_desiredPage = -1;
    int m_selectionAnchorRow = -1;
    int m_deferredDetailRow = -1;
    quint64 m_pageQuery = 0, m_pageGeneration = 0, m_pageRevision = 0;
    void clearListing();
    void invalidateSnapshot();
    void showRowDetail(int row);
    void activateRow(int row, EntryOpenMode mode);
    void activateEntry(const BrowserRow &item, EntryOpenMode mode,
                       EntryViewDocument *previous = nullptr);
    void stepViewer(EntryViewDocument *document, int direction, int row = -1,
                    bool locating = false);
    void updateSelectionSummary() const;
    bool openTemporaryOutput(quint64 id);
    bool openAssociatedFile(const QUrl &url);
    std::function<bool(const QUrl &)> m_fileOpener;
    QString m_temporaryCacheOverride;
    mutable quint64 m_summaryRevision = std::numeric_limits<quint64>::max();
    mutable QString m_summaryBytes;
    mutable bool m_summaryPhysical = true;
    void start(const QString &path, const QString &password = {}, bool withPassword = false);
    void openPathWithEncoding(const QString &path, const QString &encoding);
    static QString explain(const QString &code);
    void replaceDirectories(const QList<DirectoryRow> &rows);
    ArchiveTableModel m_model;
    TaskListModel m_taskModel;
    QString m_selectionAnchor;
    int m_archiveTotal = 0;
    QVariantMap m_archiveStatistics;
    QString m_volumeAvailable;
    void refreshVolumeAvailable();
    quint64 m_volumeRequest = 0;
    quint64 m_recentRequest = 0;
    QStandardItemModel m_directories;
    QHash<QString, QStandardItem *> m_directoryItems;
    QHash<QString, QString> m_directoryPaths;
    bool m_navigationLimited = false;
    int m_navigationWidth = 160;
    int m_sort = 0;
    // Declared first so the runtime releases its handles before auto-removal.
    std::unique_ptr<QTemporaryDir> m_privateNested;
    std::unique_ptr<RuntimeConnection> m_connection;
    quint64 m_pending = 0;
    // One bounded command may await admission; retries never occupy the GUI thread.
    std::optional<xdzip::reader::Command> m_waiting;
    quint64 m_inputRevision = 0;
    bool m_capturingInputs = false;
    QTimer m_admissionRetry;
    QTimer m_progressRefresh;
    int m_admissionAttempts = 0;
    Result m_result;
    TaskClaim m_waitingClaim;
    QPointer<TaskBook> m_book;
    QHash<quint64, QString> m_recordIds;
    QVariantMap m_replay;
    void replayAfterTarget();
    bool m_hasPayload = false;
    enum class OpenCancellation { None, AwaitingOpen, Snapshot, Closing };
    OpenCancellation m_openCancellation = OpenCancellation::None;
    quint64 m_cancelledOpenSession = 0;
    void beginCancelledOpenCleanup();
    void finishCancelledOpenCleanup(const QString &error);
    void receive(const xdzip::reader::Event &event);
    void receiveTaskUpdate(const xdzip::reader::Event &event);
    QVariantMap projectTaskSnapshot(const xdzip::reader::TaskSnapshot &snapshot,
                                    const QString &status, bool terminal) const;
    void receivePage(const xdzip::reader::Event &event);
    void finishRequest(const xdzip::reader::Event &event);
    static RequestKind requestKind(xdzip::reader::CommandKind command);
    void submit(xdzip::reader::Command command);
    void submitQuery(xdzip::reader::Command command, QueryState criteria);
    void submitPrepared(xdzip::reader::Command command, Result result);
    void attemptSubmission();
    void submitAdmitted();
    bool acquireTaskSlot();
    void clearWaiting();
    static void refreshQueue();
    QVariantMap m_queuedTask;
    bool m_busy = false;
    bool m_ready = false;
    bool m_browsingDetached = false;
    void beginFileExport(QStringList selectors, QWindow *owner, const QByteArray &token = {});
    std::shared_ptr<NativeExportState> m_export;
    QPointer<QWindow> m_exportOwner;
    QStringList m_exportSelectors;
    QString m_exportSession, m_exportDirectory, m_exportCache, m_exportKey;
    quint64 m_exportTask = 0, m_exportCopyTask = 0;
    std::shared_ptr<NativeExportCopy> m_exportCopy;
    void publishExternalExport(const std::shared_ptr<NativeExportCopy> &request);
    bool handleTransferEvent(const xdzip::reader::Event &event);
    void handleTransferTask(const xdzip::reader::TaskSnapshot &task);
    QString editUnavailableMessage() const;
    void submitArchiveEdit(xdzip::reader::Command command);
    struct EntryEditIntent {
        QString token, session, directory, originalName;
        QStringList selectors;
        quint64 generation, selectionRevision;
        bool rename;
        bool creating = false, folder = false;
        QStringList paths{}, names{};
        QList<bool> directories{};
    };
    std::optional<EntryEditIntent> m_entryEdit;
    int m_editRestriction = 4;
    struct CopyDraft {
        QPointer<BrowserController> source;
        QString token, sourceSession, directory, targetSession, targetDirectory;
        QStringList selectors;
    };
    std::optional<CopyDraft> m_copyDraft;
    QPointer<BrowserController> m_copySource;
    QString m_moveToken, m_moveSession, m_moveDirectory, m_moveAnchor;
    QStringList m_moveSelectors;
    std::shared_ptr<void> m_moveGesture;
    QSet<QString> m_moveFolders;
    quint64 m_moveGeneration = 0, m_moveSelectionRevision = 0;
    int m_protectionMode = 0;
    QString m_sourceCredential;
    QString m_openStamp, m_quickUndo, m_observedStamp;
    quint64 m_extractionRevision = 0;
    QFileSystemWatcher m_sourceWatcher;
    QTimer m_sourceDelay;
    int m_sourceChange = 0;
    bool m_announceEdit = false, m_offerUndo = false;
    void watchSource(const QString &path);
    void checkSourceChange();
    struct PendingSecret {
        QString key, prompt;
        QByteArray value;
        ~PendingSecret() {
            value.fill(char(0));
        }
    };
    std::map<QString, PendingSecret> m_secrets;
    QString credentialKey(const QString &task) const;
    void finishCredential(const QString &request, bool success);
    bool m_updateAllowed = false;
    bool m_updateActive = false;
    QString m_archiveOperation;
    QString m_entryEditError;
    QString m_toolbarError;
    bool m_archiveCancellationRequested = false;
    bool m_restoreAfterUpdate = false;
    QString m_updateLocation, m_updateSearch;
    QString m_editableCommentSession;
    int m_updateSort = 0;
    QString m_peerArchiveRefreshPath;
    QMetaObject::Connection m_peerArchiveRefreshConnection;
    void drainPeerArchiveRefresh();
    bool restoreUpdatedLocation();
    bool m_closing = false;
    bool m_faulted = false;
    QVariantMap m_extractionIntent, m_targetCheck, m_creationTargetCheck;
    QStringList m_extractionSelectors;
    QString m_extractionDirectory, m_sourcePath, m_openErrorCode;
    QString m_filenameEncoding;
    QString m_selectedParent;
    QProcess *m_ghost = nullptr;
    QMap<quint64, QVariantMap> m_tasks;
    QSet<quint64> m_hiddenFinishedTasks;
    QSet<quint64> m_cancellingTasks;
    bool m_nativeDragActive = false;
    void setNativeDragActive(bool active);
    QVariantMap m_openPasswordPrompt;
    quint64 m_openPasswordGeneration = 0;
    QHash<quint64, int> m_openAfterTasks;
    int m_pendingOpenAfter = 0;
    QString m_creationError;
    QVariantList m_creationInputs;
    bool offerLocalFiles(const QList<QUrl> &urls, const QString &directory);
    struct AdditionDraft {
        QString viewDirectory;
        QString session;
        QString directory;
        QStringList paths;
        QStringList receipts;
        QVariantMap review;
        bool pending = false;
    } m_addition;
    quint64 m_additionRevision = 0;
    void finishAdditionReview(const QString &error);
    QStringList m_creationPreviewPaths;
    bool m_creationPreviewPending = false;
    quint64 m_planRevision = 0;
    std::function<void()> m_stopPlan;
    quint64 m_creationTargetRevision = 0, m_targetRevision = 0, m_targetSequence = 0;
    std::optional<TargetRequest> m_pendingCreationTarget, m_pendingTarget, m_activeTarget;
    void queueTargetCheck(const QString &path, bool creation, const QString &identity = {},
                          std::optional<bool> quickCreateFolder = std::nullopt);
    std::optional<bool> finishTargetCheck(const QString &error, quint64 leftovers = 0,
                                          const QString &identity = {});
    void deferActiveTarget();
    QStringList m_createdArchivesToOpen;
    void drainCreationUiWhenIdle();
    QVariantMap m_preflightReport;
    std::optional<ExtractionReview> m_largeReview;
    quint64 m_reviewSequence = 0;
    QVariantMap m_detail;
    QString m_directory;
    QString m_location;
    QString m_search;
    QString m_title;
    QString m_format, m_suggestedName;
    QString m_archiveFolder, m_sourceGroup, m_volumeName;
    QString m_message;
    QString m_session;
    int m_total = 0;
};
