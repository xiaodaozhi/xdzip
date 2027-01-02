#pragma once

#include <QColor>
#include <QImage>
#include <QMap>
#include <QObject>
#include <QPointer>
#include <QQuickPaintedItem>
#include <QQuickTextDocument>
#include <QQuickWindow>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTemporaryFile>
#include <QTextCursor>
#include <QVariantList>
#include <QVector>
#include <QtQml/qqmlregistration.h>
#include <atomic>
#include <memory>

class BrowserController;
class ViewerLink;
class ViewerClient;

class EntryViewDocument : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("The archive reader creates entry documents")
    Q_PROPERTY(QString documentKind READ documentKind CONSTANT)
    Q_PROPERTY(QString filename READ filename NOTIFY pageChanged)
    Q_PROPERTY(int imageIndex READ imageIndex NOTIFY sequenceChanged)
    Q_PROPERTY(int imageCount READ imageCount NOTIFY sequenceChanged)
    Q_PROPERTY(bool canNavigateImages READ canNavigateImages NOTIFY changed)
    Q_PROPERTY(bool imagePending READ imagePending NOTIFY sequenceChanged)
    Q_PROPERTY(int previewRevision READ previewRevision NOTIFY sequenceChanged)
    Q_PROPERTY(QString location READ location NOTIFY pageChanged)
    Q_PROPERTY(QVariantMap searchHit READ searchHit CONSTANT)
    Q_PROPERTY(QString text READ text NOTIFY pageChanged)
    Q_PROPERTY(QString encoding READ encoding NOTIFY changed)
    Q_PROPERTY(int inputFormat READ inputFormat NOTIFY changed)
    Q_PROPERTY(int outputFormat READ outputFormat NOTIFY changed)
    Q_PROPERTY(qint64 hexPages READ hexPages NOTIFY changed)
    Q_PROPERTY(bool hexOnly READ hexOnly CONSTANT)
    Q_PROPERTY(QString newline READ newline NOTIFY pageChanged)
    Q_PROPERTY(QImage image READ image NOTIFY pageChanged)
    Q_PROPERTY(QImage fitImage READ fitImage NOTIFY pageChanged)
    Q_PROPERTY(QSize imageSize READ imageSize NOTIFY pageChanged)
    Q_PROPERTY(QString imageFormat READ imageFormat NOTIFY pageChanged)
    Q_PROPERTY(bool imageView READ imageView CONSTANT)
    Q_PROPERTY(bool writable READ writable NOTIFY changed)
    Q_PROPERTY(bool canSave READ canSave NOTIFY changed)
    Q_PROPERTY(bool dirty READ dirty NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    Q_PROPERTY(bool reflowing READ reflowing NOTIFY changed)
    Q_PROPERTY(bool fileAvailable READ fileAvailable NOTIFY changed)
    Q_PROPERTY(bool contentReady READ contentReady NOTIFY changed)
    Q_PROPERTY(bool paged READ paged NOTIFY pageChanged)
    Q_PROPERTY(qint64 firstLineNumber READ firstLineNumber NOTIFY pageChanged)
    Q_PROPERTY(bool hasPrevious READ hasPrevious NOTIFY pageChanged)
    Q_PROPERTY(bool hasNext READ hasNext NOTIFY pageChanged)
    Q_PROPERTY(qint64 findCount READ findCount NOTIFY findChanged)
    Q_PROPERTY(qint64 findIndex READ findIndex NOTIFY findChanged)
    Q_PROPERTY(bool finding READ finding NOTIFY findChanged)
    Q_PROPERTY(bool findFailed READ findFailed NOTIFY findChanged)
    Q_PROPERTY(QVariantMap pdfMatch READ pdfMatch NOTIFY findChanged)
    Q_PROPERTY(bool scanning READ scanning NOTIFY scanningChanged)
    Q_PROPERTY(int textPage READ textPage NOTIFY pageChanged)
    Q_PROPERTY(QImage reference READ reference NOTIFY referenceChanged)
    Q_PROPERTY(QSize referenceSize READ referenceSize NOTIFY referenceChanged)
    Q_PROPERTY(QString exif READ exif NOTIFY pageChanged)
    Q_PROPERTY(bool comic READ comic NOTIFY changed)
    Q_PROPERTY(bool rememberText READ rememberText NOTIFY changed)
    Q_PROPERTY(bool rememberComic READ rememberComic NOTIFY changed)
    Q_PROPERTY(QString message READ message NOTIFY changed)
    Q_PROPERTY(QString readOnlyReason READ readOnlyReason NOTIFY changed)

  public:
    struct Source {
        QString session, archive, entry, name, path;
        bool writable = false;
        bool text = false;
        bool images = false;
        bool builtInOnly = false;
        std::shared_ptr<QTemporaryDir> workspace;
        int previewSide = 0;
        bool hexOnly = false;
        QVariantMap hit = {};
        bool smallText = false;
    };
    explicit EntryViewDocument(BrowserController *reader, Source source, QString file = {});
    ~EntryViewDocument() override;
    void load(int format = -1);
    void taskFinished(bool save, bool succeeded, const QString &error, quint64 replacement = 0,
                      const QString &identity = {});
    QVariantMap searchHit() const {
        return m_source.hit;
    }
    QString documentKind() const;
    QString filename() const {
        return m_source.name;
    }
    QString location() const;
    Q_INVOKABLE QString undoNotice() const;
    QString text() const {
        return m_text;
    }
    QString encoding() const;
    QString newline() const;
    QImage image() const {
        return m_image;
    }
    QImage fitImage() const {
        return m_fitImage;
    }
    QSize imageSize() const {
        return m_image.size();
    }
    QString imageFormat() const;
    bool imageView() const {
        return m_imageKind != 0;
    }
    bool writable() const {
        return m_contentReady && m_editable && !m_loading;
    }
    bool canSave() const;
    bool dirty() const {
        return m_editable && (m_dirty || m_output != m_encoding);
    }
    bool busy() const {
        return m_busy;
    }
    bool loading() const {
        return m_loading;
    }
    bool reflowing() const {
        return m_reflowing;
    }
    bool fileAvailable() const {
        return !m_loading && !m_imagePending && !m_originalFile.isEmpty();
    }
    bool contentReady() const {
        return m_contentReady;
    }
    bool presented() const {
        return !m_window.isNull() || (m_remote && !m_retired);
    }
    bool paged() const {
        return m_paged;
    }
    qint64 firstLineNumber() const;
    bool hasPrevious() const {
        return m_page > 0;
    }
    bool hasNext() const {
        return m_paged && m_page + 1 < m_pages.size();
    }
    QString message() const {
        return m_message;
    }
    QString readOnlyReason() const;
    Q_INVOKABLE void setDirty(bool dirty);
    Q_INVOKABLE QStringList encodings() const;
    int inputFormat() const {
        return m_encoding;
    }
    int outputFormat() const {
        return m_output;
    }
    Q_INVOKABLE void reopenText(int format);
    Q_INVOKABLE void setOutputFormat(int format);
    Q_INVOKABLE int jumpToLine(QQuickTextDocument *document, qint64 line);
    Q_INVOKABLE bool formatJson();
    Q_INVOKABLE QVariantList compareDraft() const;
    int textPage() const {
        return int(m_page);
    }
    bool scanning() const {
        return bool(m_scan);
    }
    QImage reference() const {
        return m_reference;
    }
    QSize referenceSize() const {
        return m_reference.size();
    }
    Q_INVOKABLE bool pinReference(bool pin);
    QString exif() const {
        return m_exif;
    }
    bool comic() const {
        return !m_comicKey.isEmpty() && imageCount() > 1;
    }
    bool rememberComic() const {
        return m_rememberComic;
    }
    bool rememberText() const {
        return m_rememberText;
    }
    Q_INVOKABLE bool textPreference(bool enabled, bool clear);
    Q_INVOKABLE QVariantMap resumeText();
    Q_INVOKABLE void saveText(int cursor, int anchor, double inset, bool wrap);
    Q_INVOKABLE void stepFile(int direction);
    Q_INVOKABLE bool comicPreference(bool enabled, bool clear);
    Q_INVOKABLE void saveComic(int layout, bool rtl, bool fit, double zoom);
    Q_INVOKABLE QVariantMap resumeComic();
    Q_INVOKABLE void cancelScan();
    Q_INVOKABLE void seekTime(QQuickTextDocument *target, const QString &query);
    Q_INVOKABLE void restorePage(int page);
    Q_INVOKABLE void findBytes(const QString &query, qint64 from);
    Q_INVOKABLE QVariantMap inspectBytes(const QString &offset, int length) const;
    Q_INVOKABLE QVariantMap hexSelection(qint64 page, int start, int end) const;
    Q_INVOKABLE void copyBytes(const QString &offset, int length) const;
    Q_INVOKABLE void setKeywords(const QString &text);
    Q_INVOKABLE QString hexPage(qint64 page) const;
    qint64 hexPages() const;
    bool hexOnly() const {
        return m_source.hexOnly;
    }
    Q_INVOKABLE void highlightCode(QQuickTextDocument *document, int first, int last, bool enabled,
                                   bool dark);
    Q_INVOKABLE bool save();
    Q_INVOKABLE void exportToDisk(QWindow *owner);
    Q_INVOKABLE void openAssociated();
    Q_INVOKABLE void page(bool forward);
    int imageIndex() const {
        return m_imageIndex;
    }
    int imageCount() const {
        return int(m_sequence.size());
    }
    bool canNavigateImages() const;
    bool imagePending() const {
        return m_imagePending;
    }
    int previewRevision() const {
        return m_previewRevision;
    }
    Q_INVOKABLE void goToImage(int index);
    Q_INVOKABLE void setReadingLayout(bool thumbnails, bool continuous, bool spread);
    Q_INVOKABLE QImage pageImage(int index) const;
    Q_INVOKABLE QImage thumbnailImage(int index) const;
    Q_INVOKABLE bool thumbnailPending(int index) const;
    Q_INVOKABLE QString pageName(int index) const;
    qint64 findCount() const;
    qint64 findIndex() const;
    bool finding() const;
    bool findFailed() const;
    QVariantMap pdfMatch() const;
    Q_INVOKABLE void startPdfFind(const QVariantList &pages, const QString &query, bool regex,
                                  bool caseSensitive, bool wholeWord);
    Q_INVOKABLE void startFind(QQuickTextDocument *document, const QString &query, int position,
                               const QColor &highlight, bool regex = false,
                               bool caseSensitive = false, bool wholeWord = false);
    Q_INVOKABLE void moveMatch(bool forward);
    Q_INVOKABLE void cancelFind();
    Q_INVOKABLE bool findTextChanged();
    Q_INVOKABLE void setFindHighlight(const QColor &color);
    Q_INVOKABLE void setFindViewport(int first, int last);
    Q_INVOKABLE int replaceMatches(const QString &replacement, bool all, bool preserveCase = false);
    Q_INVOKABLE qreal layoutViewport(QQuickTextDocument *document, qreal top, qreal bottom);
    Q_INVOKABLE int lineCount(QQuickTextDocument *document) const;
    Q_INVOKABLE QVariantList lineNumbers(QQuickTextDocument *document, int first, int last) const;
    Q_INVOKABLE QPoint cursorLocation(QQuickTextDocument *document, int position) const;
    Q_INVOKABLE void attachWindow(QQuickWindow *window);
    Q_INVOKABLE void prepareInitialText(QQuickTextDocument *target, QQuickItem *editor);
    Q_INVOKABLE bool canRecycleEditor() const;
    Q_INVOKABLE void resetTextEditor();
    Q_INVOKABLE bool reflowText(qreal width);
    Q_INVOKABLE void editorClosed();
    Q_INVOKABLE void closeDecision(bool accepted);
    bool remoteWindow() const {
        return m_remote && !m_retired;
    }
    void cancelCloseDecision();
    void requestCloseDecision();
    void finalizeClose();
    void raise();

  signals:
    void inlineImage(const QString &path, const QImage &image);
    void referenceChanged();
    void scanningChanged();
    void timeFound(int position);
    void bytesFound(qint64 offset, int length);
    void pageChanged();
    void sequenceChanged();
    void initialTextAvailable(int lineCount);
    void textReflowed();
    void matchFound(int position, int length);
    void findChanged();
    void changed();
    void ready(bool internal);
    void saveFinished(bool succeeded);
    void closeRequested();
    void closeDecided(bool accepted);
    void closeFinalized();

  private:
    friend class DocumentPreview;
    friend class PdfPageSurface;
    bool requestInlineImage(const QString &relative);
    QString m_inlinePath;
    friend class BrowserController;
    friend class ViewerLink;
    friend class ViewerClient;
    friend class ViewerProcesses;
    struct ImagePage {
        QString entry, path;
        bool encrypted;
    };
    struct PagePreview {
        QImage page, thumbnail;
        int attemptedSide = 0;
    };
    QList<ImagePage> m_sequence;
    QPointer<EntryViewDocument> m_pendingPage;
    QMap<int, PagePreview> m_previews;
    int m_imageIndex = -1, m_displayedImage = -1, m_previewRevision = 0;
    bool m_imagePending = false, m_thumbnails = false, m_continuous = false, m_spread = false;
    bool m_pageScheduled = false, m_auxiliary = false;
    void scheduleImage();
    void requestImage(int index, int previewSide);
    void completeImage(EntryViewDocument *page, int index);
    void cancelImage();
    int neighbourPreviewSide(int index) const;
    bool keepsReaderPage(int index) const;
    bool keepsPreview(int index) const;
    void trimPreviews();
    void cachePreview(int index, int side, QImage image, QImage thumbnail = {});
    void clearPreviews();
    void failLoading(const QString &error);
    void finishLoading(bool internal, bool ready);
    void prepareInitialTextLayout(QTextDocument *reusable = nullptr);
    bool prepareDraft(const QString &target);
    quint64 m_pageRequest = 0;
    void showPage(qsizetype index, QString text);
    void readPage(qsizetype index);
    void readFindPage(qsizetype page, qint64 index);
    void applyFindPage(qsizetype page, qint64 index, QString text, QList<int> positions);
    void reportFindFailure();
    void clearFindHighlight();
    void updateFindHighlight();
    void updateSource();
    ViewerLink *m_remote = nullptr;
    ViewerClient *m_client = nullptr;
    QString m_viewKey, m_workspacePath, m_remoteDraft, m_undoNotice;
    bool m_retired = false, m_writing = false, m_deciding = false;
    bool m_writeAllowed = false, m_navigationAllowed = false, m_readerBusy = false;
    int m_remotePage = 0;
    BrowserController *m_reader;
    Source m_source;
    QString m_file;
    QString m_originalFile;
    QStringList m_archivePaths, m_archiveIdentities;
    QString m_expectedIdentity;
    QPointer<QQuickWindow> m_window;
    bool m_waitingToPresent = false;
    void presentPendingWindow();
    QList<QTextCursor> m_codeBlocks;
    QPointer<QTextDocument> m_ownedText;
    QPointer<QTextDocument> m_originalEditorText;
    QPointer<QQuickTextDocument> m_initialTarget;
    QPointer<QQuickItem> m_initialEditor;
    std::shared_ptr<std::atomic_bool> m_current = std::make_shared<std::atomic_bool>(true);
    std::unique_ptr<QTemporaryFile> m_draft;
    std::unique_ptr<QTemporaryFile> m_savedCopy;
    QString m_text, m_message;
    QImage m_reference;
    QString m_exif, m_comicKey, m_textKey, m_textEpoch;
    bool m_rememberText = false;
    bool readingPreference(bool text, bool enabled, bool clear);
    void storeReading(bool text, const QVariantMap &state);
    void closeIfClean();
    void stepUnavailable();
    int m_listRow = -1;
    quint64 m_listQuery = 0;
    void identifyReadingSource();
    bool m_rememberComic = false;
    std::shared_ptr<std::atomic_bool> m_scan;
    QStringList m_keywords;
    QVector<QPair<int, int>> m_timeBounds;
    QVector<QPair<QString, QString>> m_pageEdges;
    QImage m_image, m_fitImage, m_thumbnail;
    QVector<QPair<qint64, qint64>> m_pages;
    qint64 m_size = 0;
    qsizetype m_page = 0;
    struct FindState;
    std::unique_ptr<FindState> m_find;
    int m_findViewportFirst = 0, m_findViewportLast = -1;
    int m_output = 0;
    int m_encoding = 0, m_newline = 0, m_imageKind = 0;
    bool m_editable = false, m_paged = false, m_dirty = false, m_busy = false;
    bool m_loading = true, m_contentReady = false;
    enum class InitialText { Idle, Pending, InlineReady };
    InitialText m_initialText = InitialText::Idle;
    bool m_reflowing = false;
    bool m_updatingFindHighlight = false;
    bool m_rebind = false;
};

class EntryImageSurface : public QQuickPaintedItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QImage image READ image WRITE setImage NOTIFY changed)
    Q_PROPERTY(QImage fitImage READ fitImage WRITE setFitImage NOTIFY changed)
    Q_PROPERTY(QSize pixelSize READ pixelSize NOTIFY pixelSizeChanged)
    Q_PROPERTY(qreal scaleFactor READ scaleFactor WRITE setScaleFactor NOTIFY changed)
    Q_PROPERTY(int turns READ turns WRITE setTurns NOTIFY changed)
    Q_PROPERTY(QPointF offset READ offset WRITE setOffset NOTIFY changed)

  public:
    using QQuickPaintedItem::QQuickPaintedItem;
    QImage image() const {
        return m_image;
    }
    QSize pixelSize() const {
        return m_image.size();
    }
    void setImage(const QImage &image);
    QImage fitImage() const {
        return m_fitImage;
    }
    void setFitImage(const QImage &image);
    qreal scaleFactor() const {
        return m_scale;
    }
    void setScaleFactor(qreal scale);
    int turns() const {
        return m_turns;
    }
    void setTurns(int turns);
    QPointF offset() const {
        return m_offset;
    }
    void setOffset(QPointF offset);
    void paint(QPainter *painter) override;
  signals:
    void changed();
    void pixelSizeChanged();

  private:
    QImage m_image, m_fitImage;
    qreal m_scale = 1;
    int m_turns = 0;
    QPointF m_offset;
};
