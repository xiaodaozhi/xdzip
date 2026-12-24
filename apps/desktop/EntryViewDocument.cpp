#include "EntryViewDocument.h"

#include "BrowserController.h"
#include "ImagePreviewProcess.h"
#include "NativeDialogPolicy.h"
#include "PopupPresentation.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QAbstractEventDispatcher>
#include <QAbstractTextDocumentLayout>
#include <QAccessible>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QPainter>
#include <QQuickWindow>
#include <QScopedValueRollback>
#include <QStringDecoder>
#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextLayout>
#include <QThread>
#include <QThreadPool>
#include <QTimer>
#include <QTransform>
#include <algorithm>
#include <optional>
#include <utility>

#ifdef Q_OS_MACOS
void integrateMacTitlebar(QQuickWindow *window);
#endif

namespace {
constexpr qint64 EditableBytes = 16 * 1024 * 1024;
constexpr qint64 PageBytes = 512 * 1024;
constexpr int FindQueryLimit = 32767;
constexpr int FitImageSide = 2048;
constexpr qint64 ImageCacheBytes = 256 * 1024 * 1024;
constexpr qint64 FitImageCacheBytes = 32 * 1024 * 1024;
qint64 residentImages = 0, residentFitImages = 0; // GUI thread only

QThreadPool &entryWorker() {
    static QThreadPool worker;
    worker.setMaxThreadCount(1);
    return worker;
}

QThreadPool &findWorker() {
    static QThreadPool worker;
    worker.setMaxThreadCount(2);
    return worker;
}

QThreadPool &textReflowWorker() {
    static QThreadPool worker;
    worker.setMaxThreadCount(1);
    return worker;
}

enum Format { Utf8, Utf8Bom, Utf16Le, Utf16Be };
enum Newline { NoBreak, Lf, CrLf, Cr, Mixed };

QStringConverter::Encoding decoderFor(int format) {
    if (format == Utf16Le)
        return QStringConverter::Utf16LE;
    if (format == Utf16Be)
        return QStringConverter::Utf16BE;
    return QStringConverter::Utf8;
}

int bomBytes(int format) {
    return format == Utf8 ? 0 : format == Utf8Bom ? 3 : 2;
}

Format detectFormat(const QByteArray &first) {
    if (first.startsWith("\xef\xbb\xbf"))
        return Utf8Bom;
    if (first.startsWith("\xff\xfe"))
        return Utf16Le;
    if (first.startsWith("\xfe\xff"))
        return Utf16Be;
    return Utf8;
}

bool isBinaryHeader(const QByteArray &header) {
    return header.startsWith("%PDF-") || header.startsWith("PK\x03\x04") ||
           header.startsWith("\x7f"
                             "ELF") ||
           header.startsWith("!<arch>\n");
}

struct Loaded {
    QString text, error;
    QImage image, fitImage;
    QVector<QPair<qint64, qint64>> pages;
    qint64 size = 0;
    int format = Utf8, newline = NoBreak, kind = 0;
    int lines = 1;
    bool internal = true;
};

bool validTextTail(const QByteArray &last, qint64 size, int format) {
    if (size <= bomBytes(format))
        return true;
    if (format >= Utf16Le) {
        if (size % 2 || last.size() < 2)
            return false;
        const auto a = quint16(uchar(last.at(last.size() - 2)));
        const auto b = quint16(uchar(last.back()));
        const quint16 unit = format == Utf16Le ? a | (b << 8) : (a << 8) | b;
        return !QChar::isHighSurrogate(unit);
    }
    int continuations = 0;
    for (qsizetype at = last.size(); at > 0 && (uchar(last.at(at - 1)) & 0xc0) == 0x80; --at)
        ++continuations;
    if (continuations >= last.size())
        return false;
    const auto lead = uchar(last.at(last.size() - continuations - 1));
    const int expected = lead < 0x80 ? 0 : lead < 0xe0 ? 1 : lead < 0xf0 ? 2 : 3;
    return continuations == expected;
}

QByteArray pageBytes(QFile &file, qint64 size, int format) {
    auto bytes = file.read(PageBytes);
    if (file.pos() >= size || bytes.isEmpty())
        return bytes;
    const auto start = file.pos() - bytes.size();
    const int unit = format >= Utf16Le ? 2 : 1;
    while (!bytes.isEmpty() && !validTextTail(bytes.right(4), bytes.size(), format))
        bytes.chop(unit);
    const QByteArray cr = format == Utf16Be   ? QByteArray("\0\r", 2)
                          : format == Utf16Le ? QByteArray("\r\0", 2)
                                              : QByteArray("\r");
    if (bytes.endsWith(cr))
        bytes.chop(unit);
    if (!file.seek(start + bytes.size()))
        return {};
    return bytes;
}

QString decodePage(const QByteArray &bytes, int encoding) {
    QStringDecoder decoder(decoderFor(encoding), QStringConverter::Flag::ConvertInitialBom);
    QString text = decoder(bytes);
    return text.replace(QStringLiteral("\r\n"), QStringLiteral("\n")).replace(u'\r', u'\n');
}

QList<int> matchOffsets(QStringView text, QStringView query, int skip, int limit,
                        const std::atomic_bool &current) {
    QList<int> matches;
    qsizetype position = skip;
    while (current.load(std::memory_order_relaxed)) {
        position = text.indexOf(query, position, Qt::CaseInsensitive);
        if (position < 0 || position >= limit)
            break;
        matches.append(int(position));
        position += query.size();
    }
    return matches;
}

struct FindPageIndex {
    qint64 end = 0;
    int skip = 0;
};

struct FindPageText {
    QString text;
    QList<int> matches;
    int continuation = 0;
};

// Count a cross-page match on the page where it starts. Skip the consumed prefix
// when scanning the next page so the result is the same as a contiguous search.
std::optional<FindPageText> matchPage(QFile &file, qint64 offset, qint64 size, int encoding,
                                      QStringView query, int skip,
                                      const std::atomic_bool &current) {
    if (!file.seek(offset))
        return {};
    const auto bytes = pageBytes(file, size, encoding);
    if (bytes.isEmpty())
        return {};
    auto text = decodePage(bytes, encoding);
    const int length = int(text.size());
    if (file.pos() < size && query.size() > 1)
        text += decodePage(file.read(query.size() * 4 + 4), encoding).left(query.size() - 1);
    auto matches = matchOffsets(text, query, skip, length, current);
    const int continuation =
        matches.isEmpty() ? 0 : std::max(0, matches.last() + int(query.size()) - length);
    text.truncate(length + continuation);
    return FindPageText{std::move(text), std::move(matches), continuation};
}

qsizetype pageForMatch(const QList<FindPageIndex> &pages, qint64 index) {
    return std::lower_bound(pages.cbegin(), pages.cend(), index,
                            [](const auto &page, qint64 value) { return page.end < value; }) -
           pages.cbegin();
}

struct FindScan {
    QList<FindPageIndex> pages;
    FindPageText text;
    qsizetype page = 0;
    qint64 index = 0;
};

std::optional<FindScan> scanFind(const QString &path, const QVector<QPair<qint64, qint64>> &pages,
                                 qint64 size, int encoding, const QString &text,
                                 const QString &query, qsizetype anchorPage, int position,
                                 const std::atomic_bool &current) {
    FindScan result;
    if (pages.isEmpty()) {
        result.text.matches = matchOffsets(text, query, 0, int(text.size()), current);
        result.pages.append({result.text.matches.size(), 0});
        if (!result.text.matches.isEmpty()) {
            const auto match = std::lower_bound(result.text.matches.cbegin(),
                                                result.text.matches.cend(), position);
            result.index =
                match == result.text.matches.cend() ? 1 : match - result.text.matches.cbegin() + 1;
        }
        return result;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return {};
    qint64 count = 0;
    qint64 anchorIndex = 1;
    int skip = 0;
    FindPageText anchorText;
    for (qsizetype page = 0; page < pages.size() && current.load(); ++page) {
        auto matches = matchPage(file, pages.at(page).first, size, encoding, query, skip, current);
        if (!matches)
            return {};
        result.pages.append({count + matches->matches.size(), skip});
        if (page == anchorPage) {
            anchorIndex =
                count +
                (std::lower_bound(matches->matches.cbegin(), matches->matches.cend(), position) -
                 matches->matches.cbegin()) +
                1;
        }
        count += matches->matches.size();
        skip = matches->continuation;
        if (page == anchorPage)
            anchorText = std::move(*matches);
    }
    if (!current.load())
        return {};
    result.index = count == 0 ? 0 : (anchorIndex <= count ? anchorIndex : 1);
    result.page = result.index == 0 ? anchorPage : pageForMatch(result.pages, result.index);
    if (result.page == anchorPage) {
        result.text = std::move(anchorText);
    } else {
        auto matches = matchPage(file, pages.at(result.page).first, size, encoding, query,
                                 result.pages.at(result.page).skip, current);
        if (!matches)
            return {};
        result.text = std::move(*matches);
    }
    return result;
}

constexpr int FindFormat = QTextFormat::UserProperty;

// Layout formats leave the draft and its undo stack alone. Keep formats owned by the input method.
bool setFindFormats(const QTextBlock &block, const QList<QTextLayout::FormatRange> &matches) {
    auto *layout = block.layout();
    auto formats = layout->formats();
    formats.removeIf([](const auto &range) { return range.format.hasProperty(FindFormat); });
    const int preeditStart = layout->preeditAreaPosition();
    const auto preeditLength = layout->preeditAreaText().size();
    for (auto match : matches) {
        if (preeditLength > 0) {
            if (match.start >= preeditStart)
                match.start += preeditLength;
            else if (match.start + match.length > preeditStart)
                match.length += preeditLength;
        }
        formats.append(match);
    }
    if (formats == layout->formats())
        return false;
    layout->setFormats(formats);
    return true;
}

void repaintFindBlocks(QTextDocument *document, const QList<QTextBlock> &blocks) {
    if (blocks.isEmpty())
        return;
    const int start = blocks.first().position();
    const int end = blocks.last().position() + blocks.last().length();
    document->markContentsDirty(start, end - start);
    // Layout updates alone do not invalidate the Qt Quick text nodes for individual blocks.
    auto *layout = document->documentLayout();
    for (const auto &block : blocks)
        emit layout->updateBlock(block);
}

Loaded loadFile(const QString &path, const EntryViewDocument::Source &source,
                const std::atomic_bool &current) {
    Loaded result;
    const auto filename = source.name.toStdString();
    result.kind = xdzip::reader::viewer_image_kind(filename);
    if (result.kind ? !source.images : !source.text) {
        result.internal = false;
        return result;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        result.error = qtTrId("entryView.readFailed");
        return result;
    }
    result.size = file.size();
    if (result.kind) {
        if (result.size <= 0 || result.size > ImagePreview::EncodedLimit) {
            result.error = qtTrId("preview.imageLimit");
            return result;
        }
        auto bytes = file.read(ImagePreview::EncodedLimit + 1);
        if (xdzip::reader::valid_viewer_image(quint8(result.kind),
                                              {reinterpret_cast<const quint8 *>(bytes.constData()),
                                               static_cast<size_t>(bytes.size())})) {
            const auto worker = QCoreApplication::applicationDirPath() +
                                QStringLiteral("/xdzip-image-preview")
#ifdef Q_OS_WIN
                                + QStringLiteral(".exe")
#endif
                ;
            result.image = ImagePreview::render(
                worker, bytes, result.kind, [&] { return current.load(); },
                ImagePreview::FullDeadlineMs, true);
        }
        bytes.fill('\0');
        if (result.image.isNull())
            result.error = qtTrId("entryView.readFailed");
        else if (source.previewSide > 0) {
            if (std::max(result.image.width(), result.image.height()) > source.previewSide)
                result.image = result.image.scaled(source.previewSide, source.previewSide,
                                                   Qt::KeepAspectRatio, Qt::SmoothTransformation);
        } else if (current.load() &&
                   std::max(result.image.width(), result.image.height()) > FitImageSide)
            result.fitImage = result.image.scaled(FitImageSide, FitImageSide, Qt::KeepAspectRatio,
                                                  Qt::SmoothTransformation);
        return result;
    }
    const auto header = file.peek(16);
    if (isBinaryHeader(header)) {
        result.internal = false;
        return result;
    }
    result.format = detectFormat(header);
    file.seek(bomBytes(result.format));
    const bool paged = result.size > EditableBytes;
    QStringDecoder decoder(decoderFor(result.format), QStringConverter::Flag::ConvertInitialBom);
    bool pendingCr = false;
    bool invalid = false;
    qint64 line = 1;
    auto note = [&](int newline) {
        if (result.newline == NoBreak)
            result.newline = newline;
        else if (result.newline != newline)
            result.newline = Mixed;
        ++line;
    };
    while (!file.atEnd() && current.load()) {
        if (paged)
            result.pages.append({file.pos(), line + pendingCr});
        const auto bytes = pageBytes(file, result.size, result.format);
        if (bytes.isEmpty()) {
            invalid = true;
            break;
        }
        const QString part = decoder(bytes);
        if (decoder.hasError()) {
            invalid = true;
            break;
        }
        for (const auto unit : part) {
            if (pendingCr && unit == u'\n') {
                note(CrLf);
                pendingCr = false;
                continue;
            }
            if (pendingCr)
                note(Cr);
            pendingCr = unit == u'\r';
            if (unit == u'\n')
                note(Lf);
            else if (unit.category() == QChar::Other_Control && unit != u'\t' && unit != u'\r') {
                invalid = true;
                break;
            }
        }
        if (invalid)
            break;
        if (!paged || result.pages.size() == 1)
            result.text += part;
    }
    if (pendingCr)
        note(Cr);
    const auto tail = result.size >= 4 ? result.size - 4 : 0;
    if (invalid || !file.seek(tail) || !validTextTail(file.read(4), result.size, result.format)) {
        result.text.clear();
        result.internal = xdzip::reader::supports_preview_name(filename);
        result.error = qtTrId("preview.encoding");
    }
    result.text.replace(QStringLiteral("\r\n"), QStringLiteral("\n")).replace(u'\r', u'\n');
    result.lines = int(result.text.count(u'\n') + result.text.count(QChar::ParagraphSeparator)) + 1;
    return result;
}

struct InitialTextLayout {
    QFont font;
    QTextOption option;
    qreal width;
    qreal margin;
};

InitialTextLayout initialTextLayout(QQuickTextDocument *target, const QQuickItem *editor) {
    const auto *document = target->textDocument();
    const qreal padding =
        editor->property("leftPadding").toReal() + editor->property("rightPadding").toReal();
    return {document->defaultFont(), document->defaultTextOption(),
            std::max(1., editor->width() - padding), document->documentMargin()};
}

// The prepared layout must have the same starting direction as Qt Quick's plain-text editor.
Qt::LayoutDirection initialTextDirection(QStringView text, Qt::LayoutDirection fallback) {
    for (const auto character : text) {
        switch (character.direction()) {
        case QChar::DirL:
            return Qt::LeftToRight;
        case QChar::DirR:
        case QChar::DirAL:
        case QChar::DirAN:
            return Qt::RightToLeft;
        default:
            break;
        }
    }
    return fallback;
}
void finishTextLayout(QTextDocument &document, const std::atomic_bool &current) {
    document.setLayoutEnabled(true);
    document.size(); // Finish the lazy layout before handing the document to Qt Quick.
    // Drain Qt's zero-delay layout notification before changing the document's affinity.
    auto *dispatcher = QThread::currentThread()->eventDispatcher();
    while (current.load() && dispatcher &&
           !dispatcher->registeredTimers(document.documentLayout()).isEmpty()) {
        QEventLoop notifications;
        QTimer::singleShot(1, &notifications, &QEventLoop::quit);
        notifications.exec(QEventLoop::ExcludeUserInputEvents);
    }
}

void installEditorDocument(QQuickTextDocument *target, QQuickItem *editor,
                           QTextDocument *document) {
#if QT_CONFIG(accessibility)
    // Qt Quick's accessible text interface caches the previous QTextDocument.
    if (auto *iface = QAccessible::queryAccessibleInterface(editor))
        QAccessible::deleteAccessibleInterface(QAccessible::uniqueId(iface));
#endif
    target->setTextDocument(document);
}

void observeEditorDocument(QTextDocument *document, QQuickItem *editor) {
    // Qt 6.8 reconnects the text control but leaves these item-level notifications
    // connected only to the original document.
    QObject::connect(document, SIGNAL(contentsChange(int, int, int)), editor,
                     SLOT(q_contentsChange(int, int, int)), Qt::UniqueConnection);
    QObject::connect(document->documentLayout(), SIGNAL(updateBlock(QTextBlock)), editor,
                     SLOT(invalidateBlock(QTextBlock)), Qt::UniqueConnection);
    QObject::connect(document, SIGNAL(undoAvailable(bool)), editor, SIGNAL(canUndoChanged()),
                     Qt::UniqueConnection);
    QObject::connect(document, SIGNAL(redoAvailable(bool)), editor, SIGNAL(canRedoChanged()),
                     Qt::UniqueConnection);
}
} // namespace

struct EntryViewDocument::FindState {
    QPointer<QTextDocument> editor;
    // Cursors follow insertions and deletions until the next search clears their formats.
    QList<QTextCursor> highlightedBlocks;
    std::shared_ptr<std::atomic_bool> request = std::make_shared<std::atomic_bool>(true);
    QList<FindPageIndex> pages;
    QList<int> matches;
    QString query;
    QString searchedText;
    QColor color;
    qint64 index = 0;
    int revision = 0;
    bool pending = true;
    bool failed = false;
};

EntryViewDocument::EntryViewDocument(BrowserController *reader, Source source, QString file)
    : QObject(reader), m_reader(reader), m_source(std::move(source)), m_file(std::move(file)),
      m_originalFile(m_file),
      m_imageKind(xdzip::reader::viewer_image_kind(m_source.name.toStdString())) {
    connect(reader, &BrowserController::changed, this, &EntryViewDocument::updateSource);
}

EntryViewDocument::~EntryViewDocument() {
    clearPreviews();
    m_current->store(false);
    if (m_find) {
        m_find->request->store(false);
        clearFindHighlight();
        m_find.reset();
    }
    residentImages -= m_image.sizeInBytes();
    residentFitImages -= m_fitImage.sizeInBytes();
}

void EntryViewDocument::load() {
    entryWorker().start([guard = QPointer(this), source = m_source, path = m_file,
                         current = m_current] {
        if (!current->load())
            return;
        auto loaded = loadFile(path, source, *current);
        if (!current->load())
            return;
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, current, loaded = std::move(loaded)]() mutable {
                if (!guard || !current->load())
                    return;
                auto &doc = *guard;
                doc.m_size = loaded.size;
                doc.m_encoding = loaded.format;
                doc.m_newline = loaded.newline;
                doc.m_message = doc.m_source.builtInOnly && !loaded.internal
                                    ? qtTrId("entryView.unsupported")
                                    : loaded.error;
                if (!loaded.image.isNull() &&
                    loaded.image.sizeInBytes() <= ImageCacheBytes - residentImages) {
                    doc.m_image = std::move(loaded.image);
                    residentImages += doc.m_image.sizeInBytes();
                    if (loaded.fitImage.sizeInBytes() <= FitImageCacheBytes - residentFitImages) {
                        doc.m_fitImage = std::move(loaded.fitImage);
                        residentFitImages += doc.m_fitImage.sizeInBytes();
                    }
                } else if (!loaded.image.isNull()) {
                    doc.m_message = qtTrId("preview.imageBusy");
                }
                const bool readableText =
                    loaded.internal && loaded.error.isEmpty() && !doc.imageView();
                doc.m_paged = readableText && loaded.size > EditableBytes;
                // QTextDocument represents U+2029 and ordinary newlines as the
                // same block boundary. Such inputs are readable and exportable
                // as original bytes, but cannot safely be written from the editor.
                doc.m_editable = readableText && !doc.m_paged && doc.m_source.writable &&
                                 loaded.newline != Mixed &&
                                 !loaded.text.contains(QChar::ParagraphSeparator);
                doc.m_text = std::move(loaded.text);
                doc.m_pages = std::move(loaded.pages);
                if (readableText && doc.presented()) {
                    doc.m_initialTextPending = true;
                    emit doc.initialTextAvailable(loaded.lines);
                    return;
                }
                doc.finishLoading(loaded.internal || doc.m_source.builtInOnly,
                                  readableText || !doc.m_image.isNull());
            },
            Qt::QueuedConnection);
    });
}

void EntryViewDocument::finishLoading(bool internal, bool ready) {
    m_initialTextPending = false;
    emit pageChanged();
    m_contentReady = ready;
    m_loading = false;
    emit changed();
    emit this->ready(internal);
}

void EntryViewDocument::prepareInitialText(QQuickTextDocument *target, QQuickItem *editor) {
    if (!m_initialTextPending || m_initialTarget || !target || !editor)
        return;
    m_initialTarget = target;
    m_initialEditor = editor;
    prepareInitialTextLayout();
}

void EntryViewDocument::prepareInitialTextLayout(QTextDocument *reusable) {
    const auto layout = initialTextLayout(m_initialTarget, m_initialEditor);
    auto *gui = thread();
    entryWorker().start([guard = QPointer(this), current = m_current, text = m_text, layout, gui,
                         document = std::unique_ptr<QTextDocument>(reusable)]() mutable {
        if (document)
            document->moveToThread(QThread::currentThread());
        if (!current->load())
            return;
        const bool fresh = !document;
        if (fresh)
            document = std::make_unique<QTextDocument>();
        document->setLayoutEnabled(false);
        document->setDefaultFont(layout.font);
        document->setDocumentMargin(layout.margin);
        auto option = layout.option;
        option.setTextDirection(initialTextDirection(text, option.textDirection()));
        document->setDefaultTextOption(option);
        document->setTextWidth(layout.width);
        if (fresh) {
            document->setUndoRedoEnabled(false);
            document->setPlainText(text);
            document->setUndoRedoEnabled(true);
        }
        if (!current->load())
            return;
        document->setModified(false);
        finishTextLayout(*document, *current);
        if (!current->load())
            return;
        document->moveToThread(gui);
        const auto dispose = [](QTextDocument *doc) { doc->deleteLater(); };
        std::unique_ptr<QTextDocument, decltype(dispose)> prepared(document.release(), dispose);
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, current, layout, prepared = std::move(prepared)]() mutable {
                if (!guard || !current->load() || !guard->m_initialTarget ||
                    !guard->m_initialEditor)
                    return;
                auto *target = guard->m_initialTarget.data();
                auto *editor = guard->m_initialEditor.data();
                const auto latest = initialTextLayout(target, editor);
                if (layout.width != latest.width || layout.font != latest.font ||
                    layout.option.useDesignMetrics() != latest.option.useDesignMetrics() ||
                    layout.option.textDirection() != latest.option.textDirection()) {
                    // A resize or a font change must not cause a fresh layout on the GUI thread.
                    prepared->moveToThread(nullptr);
                    guard->prepareInitialTextLayout(prepared.release());
                    return;
                }
                auto *document = prepared.release();
                document->setParent(editor);
                editor->setFlag(QQuickItem::ItemObservesViewport, guard->m_text.size() > 10000);
                installEditorDocument(target, editor, document);
                observeEditorDocument(document, editor);
                guard->finishLoading(true, true);
            },
            Qt::QueuedConnection);
    });
}

bool EntryViewDocument::reflowText(qreal width) {
    if (!m_contentReady || m_paged || m_busy || m_reflowing || finding() || !m_initialTarget ||
        !m_initialEditor)
        return false;
    auto *editor = m_initialEditor.data();
    auto *document = m_initialTarget->textDocument();
    const qreal padding =
        editor->property("leftPadding").toReal() + editor->property("rightPadding").toReal();
    const qreal textWidth = std::max(1., width - padding);
    if (document->textWidth() == textWidth)
        return false;

    m_reflowing = true;
    emit changed();
    if (m_find) {
        clearFindHighlight();
        m_find->editor.clear();
    }
    // Keep the original document, including edits and undo. Qt Quick and accessibility
    // see only the placeholder while the worker owns the document.
    auto *placeholder = new QTextDocument(editor);
    placeholder->setDefaultFont(document->defaultFont());
    installEditorDocument(m_initialTarget, editor, placeholder);
    disconnect(document, nullptr, editor, nullptr);
    disconnect(document->documentLayout(), nullptr, editor, nullptr);
    editor->setProperty("layoutWidth", width);
    document->setParent(nullptr);
    document->moveToThread(nullptr);
    auto *gui = thread();
    textReflowWorker().start([guard = QPointer(this), current = m_current, textWidth, gui,
                              document = std::unique_ptr<QTextDocument>(document)]() mutable {
        document->moveToThread(QThread::currentThread());
        if (!current->load())
            return;
        document->setLayoutEnabled(false);
        document->setTextWidth(textWidth);
        finishTextLayout(*document, *current);
        if (!current->load())
            return;
        document->moveToThread(gui);
        const auto dispose = [](QTextDocument *doc) { doc->deleteLater(); };
        std::unique_ptr<QTextDocument, decltype(dispose)> prepared(document.release(), dispose);
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, current, prepared = std::move(prepared)]() mutable {
                if (!guard || !current->load() || !guard->m_initialTarget ||
                    !guard->m_initialEditor)
                    return;
                auto *target = guard->m_initialTarget.data();
                auto *editor = guard->m_initialEditor.data();
                auto *placeholder = target->textDocument();
                auto *document = prepared.release();
                document->setParent(editor);
                installEditorDocument(target, editor, document);
                observeEditorDocument(document, editor);
                placeholder->deleteLater();
                if (guard->m_find) {
                    guard->m_find->editor = document;
                    guard->m_find->revision = document->revision();
                    guard->m_findViewportLast = -1;
                }
                guard->m_reflowing = false;
                emit guard->changed();
                emit guard->textReflowed();
            },
            Qt::QueuedConnection);
    });
    return true;
}

void EntryViewDocument::failLoading(const QString &error) {
    if (!m_loading)
        return;
    m_current->store(false);
    m_file.clear();
    m_originalFile.clear();
    m_loading = false;
    m_message = error.isEmpty() ? qtTrId("entryView.readFailed") : error;
    emit changed();
}

QString EntryViewDocument::encoding() const {
    return m_encoding >= Utf16Le ? QStringLiteral("UTF-16") : QStringLiteral("UTF-8");
}
QString EntryViewDocument::location() const {
    const auto path = m_source.path.split(u'/', Qt::KeepEmptyParts).join(QStringLiteral(" / "));
    return QFileInfo(m_source.archive).fileName() + QStringLiteral(" / ") + path;
}
QString EntryViewDocument::imageFormat() const {
    if (m_imageKind == 6)
        return QStringLiteral("ICO/CUR");
    if (m_imageKind == 12)
        return QStringLiteral("HEIC/HEIF");
    return QString::fromLatin1(ImagePreview::format(m_imageKind)).toUpper();
}
QString EntryViewDocument::newline() const {
    switch (m_newline) {
    case CrLf:
        return QStringLiteral("CRLF");
    case Cr:
        return QStringLiteral("CR");
    case Mixed:
        return qtTrId("entryView.mixed");
    default:
        return QStringLiteral("LF");
    }
}
QString EntryViewDocument::readOnlyReason() const {
    if (!m_contentReady || m_editable || imageView())
        return {};
    if (m_paged)
        return qtTrId("entryView.large");
    if (m_newline == Mixed)
        return qtTrId("entryView.mixed");
    if (m_text.contains(QChar::ParagraphSeparator))
        return qtTrId("entryView.unicodeParagraph");
    return qtTrId("entryView.readOnly");
}
bool EntryViewDocument::canSave() const {
    return writable() && m_dirty && !m_busy && !m_reflowing &&
           m_reader->canWriteEntry(m_source.session);
}
void EntryViewDocument::setDirty(bool dirty) {
    if (writable() && m_dirty != dirty) {
        m_dirty = dirty;
        emit changed();
    }
}
bool EntryViewDocument::prepareDraft() {
    auto *document = m_initialTarget ? m_initialTarget->textDocument() : nullptr;
    if (!document)
        return false;
    // The QML text getter uses toPlainText(), which also folds NBSP and U+2028.
    // Only convert the paragraph boundaries used for editor newlines.
    const auto text = document->toRawText();
    if (text.size() > EditableBytes) {
        m_message = qtTrId("entryView.large");
        emit changed();
        return false;
    }
    auto normalized = text;
    normalized.replace(QChar::ParagraphSeparator, u'\n');
    if (m_newline == CrLf)
        normalized.replace(QStringLiteral("\n"), QStringLiteral("\r\n"));
    else if (m_newline == Cr)
        normalized.replace(u'\n', u'\r');
    QStringEncoder encoder(decoderFor(m_encoding), m_encoding == Utf8
                                                       ? QStringConverter::Flag::Default
                                                       : QStringConverter::Flag::WriteBom);
    auto bytes = QByteArray(encoder(normalized));
    if (encoder.hasError() || bytes.size() > EditableBytes) {
        m_message = qtTrId("entryView.large");
        emit changed();
        return false;
    }
    auto draft =
        std::make_unique<QTemporaryFile>(QDir::tempPath() + QStringLiteral("/xdzip-text-XXXXXX"));
    const bool written = draft->open() && draft->write(bytes) == bytes.size() && draft->flush();
    bytes.fill('\0');
    if (!written) {
        m_message = qtTrId("entryView.writeFailed");
        emit changed();
        return false;
    }
    draft->close();
    m_draft = std::move(draft);
    return true;
}
bool EntryViewDocument::save() {
    if (!canSave() || !prepareDraft())
        return false;
    return m_reader->writeEntryDocument(this, {}, false);
}
void EntryViewDocument::exportToDisk(QWindow *owner) {
    if (m_busy || m_reflowing || !fileAvailable())
        return;
    QFileDialog dialog;
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setFileMode(QFileDialog::AnyFile);
    dialog.setWindowTitle(qtTrId("entryView.export"));
    dialog.selectFile(filename());
    if (!execOwnedFileDialog(dialog, owner) || dialog.selectedFiles().isEmpty())
        return;
    if (m_editable && m_dirty && !prepareDraft())
        return;
    m_reader->writeEntryDocument(this, dialog.selectedFiles().constFirst(), true);
}
void EntryViewDocument::openAssociated() {
    if (!fileAvailable())
        return;
    if (!m_reader->openEntryWithSystem(m_source.session, m_source.entry, m_expectedIdentity)) {
        m_message = qtTrId("entryView.sourceChanged");
        emit changed();
    }
}
void EntryViewDocument::showPage(qsizetype index, QString text) {
    m_page = index;
    m_text = std::move(text);
    emit pageChanged();
}
void EntryViewDocument::readPage(qsizetype index) {
    QFile file(m_file);
    if (!file.open(QIODevice::ReadOnly) || !file.seek(m_pages.at(index).first)) {
        m_message = qtTrId("entryView.readFailed");
        emit changed();
        return;
    }
    showPage(index, decodePage(pageBytes(file, m_size, m_encoding), m_encoding));
}
void EntryViewDocument::page(bool forward) {
    if (!contentReady() || finding() || !(forward ? hasNext() : hasPrevious()))
        return;
    const qsizetype page = m_page + (forward ? 1 : -1);
    if (!m_find || m_find->pages.isEmpty() || m_find->failed) {
        readPage(page);
        return;
    }
    const qint64 before = page > 0 ? m_find->pages.at(page - 1).end : 0;
    readFindPage(page, before < m_find->pages.at(page).end ? before + 1 : 0);
}
void EntryViewDocument::cancelFind() {
    if (!m_find)
        return;
    m_find->request->store(false);
    clearFindHighlight();
    m_find.reset();
    emit findChanged();
}
qint64 EntryViewDocument::findCount() const {
    return m_find && !m_find->pages.isEmpty() ? m_find->pages.last().end : 0;
}

qint64 EntryViewDocument::findIndex() const {
    return m_find ? m_find->index : 0;
}

bool EntryViewDocument::finding() const {
    return m_find && m_find->pending;
}

bool EntryViewDocument::findFailed() const {
    return m_find && m_find->failed;
}

bool EntryViewDocument::findTextChanged() {
    if (m_updatingFindHighlight)
        return false;
    if (!m_find || !m_find->editor)
        return true;
    const auto revision = m_find->editor->revision();
    if (revision == m_find->revision)
        return false;
    // Deferred Qt layout notifications can advance the revision without changing the text.
    if (m_find->editor->toRawText() != m_find->searchedText)
        return true;
    m_find->revision = revision;
    return false;
}

void EntryViewDocument::startFind(QQuickTextDocument *document, const QString &query, int position,
                                  const QColor &highlight) {
    if (!contentReady() || m_reflowing)
        return;
    cancelFind();
    if (imageView() || query.isEmpty() || query.size() > FindQueryLimit)
        return;
    auto *editor = document ? document->textDocument() : nullptr;
    if (!m_paged && !editor)
        return;
    m_find = std::make_unique<FindState>();
    m_find->editor = editor;
    m_find->revision = editor ? editor->revision() : 0;
    if (!m_paged)
        m_find->searchedText = editor->toRawText();
    m_find->query = query;
    m_find->color = highlight;
    emit findChanged();
    const auto text = m_find->searchedText;
    const auto pages = m_paged ? m_pages : QVector<QPair<qint64, qint64>>{};
    findWorker().start([guard = QPointer(this), request = m_find->request, path = m_file, pages,
                        first = m_page, size = m_size, format = m_encoding, query, text, position,
                        workspace = m_source.workspace] {
        auto result = scanFind(path, pages, size, format, text, query, first, position, *request);
        if (!request->load())
            return;
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, request, result = std::move(result)]() mutable {
                if (!guard || !request->load())
                    return;
                auto &state = *guard->m_find;
                if (!guard->m_paged && guard->findTextChanged()) {
                    guard->cancelFind();
                    return;
                }
                if (!result) {
                    guard->reportFindFailure();
                    return;
                }
                state.pages = std::move(result->pages);
                guard->applyFindPage(result->page, result->index, std::move(result->text.text),
                                     std::move(result->text.matches));
            },
            Qt::QueuedConnection);
    });
}

void EntryViewDocument::readFindPage(qsizetype page, qint64 index) {
    m_find->pending = true;
    emit findChanged();
    findWorker().start([guard = QPointer(this), request = m_find->request, path = m_file, page,
                        index, offset = m_pages.at(page).first, size = m_size, format = m_encoding,
                        query = m_find->query, skip = m_find->pages.at(page).skip,
                        workspace = m_source.workspace] {
        QFile file(path);
        auto result = file.open(QIODevice::ReadOnly)
                          ? matchPage(file, offset, size, format, query, skip, *request)
                          : std::nullopt;
        if (!request->load())
            return;
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, request, result = std::move(result), page, index]() mutable {
                if (!guard || !request->load())
                    return;
                if (!result) {
                    guard->reportFindFailure();
                    return;
                }
                guard->applyFindPage(page, index, std::move(result->text),
                                     std::move(result->matches));
            },
            Qt::QueuedConnection);
    });
}

void EntryViewDocument::applyFindPage(qsizetype page, qint64 index, QString text,
                                      QList<int> positions) {
    const qint64 before = page > 0 ? m_find->pages.at(page - 1).end : 0;
    if (m_find->pages.at(page).end - before != positions.size()) {
        reportFindFailure();
        return;
    }
    m_find->matches = std::move(positions);
    m_find->index = index;
    m_find->pending = false;
    if (m_paged && (page != m_page || text != m_text)) {
        clearFindHighlight();
        m_findViewportLast = -1;
        showPage(page, std::move(text));
    }
    updateFindHighlight();
    emit findChanged();
    if (index > 0)
        emit matchFound(m_find->matches.at(index - before - 1), int(m_find->query.size()));
}

void EntryViewDocument::reportFindFailure() {
    m_find->pending = false;
    m_find->failed = true;
    emit findChanged();
}

void EntryViewDocument::setFindHighlight(const QColor &color) {
    if (!m_find || m_find->color == color)
        return;
    m_find->color = color;
    updateFindHighlight();
}

void EntryViewDocument::setFindViewport(int first, int last) {
    if (m_findViewportFirst == first && m_findViewportLast == last)
        return;
    m_findViewportFirst = first;
    m_findViewportLast = last;
    updateFindHighlight();
}

void EntryViewDocument::clearFindHighlight() {
    if (!m_find->editor || m_find->highlightedBlocks.isEmpty())
        return;
    const QScopedValueRollback updating(m_updatingFindHighlight, true);
    QList<QTextBlock> changed;
    for (const auto &cursor : std::as_const(m_find->highlightedBlocks)) {
        if (setFindFormats(cursor.block(), {}))
            changed.append(cursor.block());
    }
    m_find->highlightedBlocks.clear();
    repaintFindBlocks(m_find->editor, changed);
}

void EntryViewDocument::updateFindHighlight() {
    if (!m_find || !m_find->editor || m_find->pages.isEmpty() || m_updatingFindHighlight ||
        m_findViewportLast < m_findViewportFirst)
        return;
    auto *editor = m_find->editor.data();
    if (!m_paged && editor->revision() != m_find->revision)
        return;

    // Qt can emit editor text-change notifications while reformatting the document.
    const QScopedValueRollback updating(m_updatingFindHighlight, true);
    const auto firstBlock = editor->findBlock(m_findViewportFirst);
    const auto lastBlock = editor->findBlock(m_findViewportLast);
    if (!firstBlock.isValid() || !lastBlock.isValid())
        return;

    // Flush the old viewport separately so a distant jump does not dirty the intervening text.
    QList<QTextBlock> changed;
    for (const auto &cursor : std::as_const(m_find->highlightedBlocks)) {
        const auto block = cursor.block();
        if ((block < firstBlock || lastBlock < block) && setFindFormats(block, {}))
            changed.append(block);
    }
    repaintFindBlocks(editor, changed);
    changed.clear();
    m_find->highlightedBlocks.clear();

    QTextCharFormat format;
    format.setBackground(m_find->color);
    format.setProperty(FindFormat, true);
    const int length = int(m_find->query.size());
    const auto end = m_find->matches.cend();
    auto match = std::lower_bound(m_find->matches.cbegin(), end, m_findViewportFirst - length + 1);
    for (auto block = firstBlock; block.isValid() && !(lastBlock < block); block = block.next()) {
        const int start = block.position();
        const int stop = start + block.length() - 1;
        QList<QTextLayout::FormatRange> formats;
        while (match != end && *match < stop && *match <= m_findViewportLast) {
            if (*match >= start)
                formats.append({*match - start, std::min(length, stop - *match), format});
            ++match;
        }
        if (setFindFormats(block, formats))
            changed.append(block);
        if (!formats.isEmpty()) {
            QTextCursor anchor(block);
            anchor.setKeepPositionOnInsert(true);
            m_find->highlightedBlocks.append(anchor);
        }
    }
    repaintFindBlocks(editor, changed);
    m_find->revision = editor->revision();
}

void EntryViewDocument::moveMatch(bool forward) {
    const qint64 count = findCount();
    if (count == 0 || finding() || findFailed())
        return;
    const qint64 before = m_page > 0 ? m_find->pages.at(m_page - 1).end : 0;
    qint64 index =
        m_find->index > 0 ? m_find->index + (forward ? 1 : -1) : before + (forward ? 1 : 0);
    index = index > count ? 1 : index < 1 ? count : index;
    const qsizetype page = pageForMatch(m_find->pages, index);
    if (page != m_page) {
        readFindPage(page, index);
        return;
    }
    m_find->index = index;
    emit findChanged();
    emit matchFound(m_find->matches.at(index - before - 1), int(m_find->query.size()));
}

int EntryViewDocument::replaceMatches(const QString &replacement, bool all) {
    if (!writable() || m_busy || !m_find || finding() || findFailed() || !m_find->editor ||
        m_find->index < 1)
        return -1;
    auto *editor = m_find->editor.data();
    const auto text = editor->toRawText();
    if (text != m_find->searchedText)
        return -1;
    const int length = int(m_find->query.size());
    const int position = m_find->matches.at(m_find->index - 1);
    const auto newSize =
        text.size() + (replacement.size() - length) * (all ? m_find->matches.size() : 1);
    if (newSize > EditableBytes) {
        m_message = qtTrId("entryView.large");
        emit changed();
        return -1;
    }
    QTextCursor cursor(editor);
    QString draft = replacement;
    if (all) {
        draft.clear();
        draft.reserve(newSize);
        qsizetype from = 0;
        for (const int match : m_find->matches) {
            draft += QStringView(text).sliced(from, match - from);
            draft += replacement;
            from = match + length;
        }
        draft += QStringView(text).sliced(from);
        cursor.select(QTextCursor::Document);
    } else {
        cursor.setPosition(position);
        cursor.setPosition(position + length, QTextCursor::KeepAnchor);
    }
    if (all ? draft == text : QStringView(text).sliced(position, length) == replacement)
        return all ? position : position + int(replacement.size());
    cancelFind();
    cursor.beginEditBlock();
    cursor.insertText(draft);
    cursor.endEditBlock();
    setDirty(editor->isModified());
    return all ? int(std::min<qsizetype>(position, newSize)) : position + int(replacement.size());
}
qint64 EntryViewDocument::firstLineNumber() const {
    return m_paged ? m_pages.at(m_page).second : 1;
}

int EntryViewDocument::lineCount(QQuickTextDocument *document) const {
    return document && document->textDocument() ? document->textDocument()->blockCount() : 1;
}

QVariantList EntryViewDocument::lineNumbers(QQuickTextDocument *document, int first,
                                            int last) const {
    QVariantList lines;
    if (!document || !document->textDocument())
        return lines;
    const auto start = firstLineNumber();
    for (auto block = document->textDocument()->findBlock(first);
         block.isValid() && block.position() <= last; block = block.next()) {
        lines.append(QVariantMap{{"position", block.position()},
                                 {"endPosition", block.position() + block.length() - 1},
                                 {"number", start + block.blockNumber()}});
    }
    return lines;
}
QPoint EntryViewDocument::cursorLocation(QQuickTextDocument *document, int position) const {
    if (!document || !document->textDocument())
        return {};
    const auto block = document->textDocument()->findBlock(position);
    const auto start = firstLineNumber();
    return block.isValid()
               ? QPoint(position - block.position() + 1, int(start + block.blockNumber()))
               : QPoint{};
}
void EntryViewDocument::taskFinished(bool save, bool succeeded, const QString &error,
                                     quint64 replacement, const QString &identity) {
    m_busy = false;
    m_message = error;
    if (save && succeeded) {
        m_file = m_draft->fileName();
        m_savedCopy = std::move(m_draft);
        m_dirty = false;
        m_rebind = replacement != 0;
        if (m_rebind) {
            m_source.entry = QString::number(replacement);
            m_expectedIdentity = identity;
        }
    }
    m_draft.reset();
    emit changed();
    if (save)
        emit saveFinished(succeeded);
}
bool EntryViewDocument::canNavigateImages() const {
    return m_sequence.size() > 1 && !m_loading && !m_busy && m_current->load() &&
           m_reader->ready() && !m_reader->m_closing && !m_reader->m_browsingDetached &&
           m_source.session == m_reader->sessionId();
}

QString EntryViewDocument::pageName(int index) const {
    return index >= 0 && index < m_sequence.size() ? m_sequence.at(index).path : QString{};
}

QImage EntryViewDocument::pageImage(int index) const {
    return index == m_displayedImage ? m_image : m_previews.value(index);
}

void EntryViewDocument::clearPreviews() {
    for (const auto &image : std::as_const(m_previews))
        residentFitImages -= image.sizeInBytes();
    m_previews.clear();
    ++m_previewRevision;
}

void EntryViewDocument::cancelImage() {
    if (auto *pending = m_pendingPage.data()) {
        m_pendingPage.clear();
        pending->editorClosed();
    }
}

void EntryViewDocument::goToImage(int index) {
    if (!canNavigateImages() || index < 0 || index >= imageCount() ||
        (index == m_imageIndex && (m_imagePending || m_contentReady)))
        return;
    cancelImage();
    m_imageIndex = index;
    m_imagePending = index != m_displayedImage || !m_contentReady;
    m_message.clear();
    clearPreviews();
    emit sequenceChanged();
    emit changed();
    scheduleImage();
}

void EntryViewDocument::setReadingLayout(bool thumbnails, bool continuous, bool spread) {
    if (m_thumbnails == thumbnails && m_continuous == continuous && m_spread == spread)
        return;
    m_thumbnails = thumbnails;
    m_continuous = continuous;
    m_spread = spread;
    if (!m_imagePending)
        cancelImage();
    clearPreviews();
    emit sequenceChanged();
    scheduleImage();
}

void EntryViewDocument::scheduleImage() {
    if (m_pageScheduled || m_pendingPage || !canNavigateImages())
        return;
    m_pageScheduled = true;
    QTimer::singleShot(30, this, [this] {
        m_pageScheduled = false;
        if (m_pendingPage || !canNavigateImages() || m_reader->busy() ||
            m_reader->archiveMutationPending())
            return; // updateSource resumes on the acknowledgement.
        if (m_imagePending) {
            requestImage(m_imageIndex, 0);
            return;
        }
        // Only the visible neighbours are eligible for speculative reads.
        // Encrypted pages always wait for explicit navigation.
        for (const int offset : {1, -1, 2, -2}) {
            const int index = m_imageIndex + offset;
            const bool large = (m_spread && offset == 1) || (m_continuous && qAbs(offset) == 1);
            if ((!large && !m_thumbnails) || index < 0 || index >= imageCount() ||
                m_sequence.at(index).encrypted || m_previews.contains(index))
                continue;
            requestImage(index, large ? 1280 : 160);
            return;
        }
    });
}

void EntryViewDocument::requestImage(int index, int previewSide) {
    const auto &entry = m_sequence.at(index);
    Source source{m_source.session,
                  m_source.archive,
                  entry.entry,
                  entry.path.section('/', -1),
                  entry.path,
                  false,
                  false,
                  true,
                  true,
                  {},
                  previewSide};
    auto *page = new EntryViewDocument(m_reader, std::move(source));
    page->setParent(this);
    page->m_auxiliary = true;
    m_pendingPage = page;
    connect(
        page, &EntryViewDocument::changed, this,
        [this, page = QPointer(page), index] {
            if (page && m_pendingPage == page && !page->loading())
                completeImage(page, index);
        },
        Qt::QueuedConnection);
    if (!m_reader->submitEntryOpen(m_source.session, entry.entry, {}, {}, {}, page))
        page->failLoading(qtTrId("entryView.readFailed"));
}

void EntryViewDocument::completeImage(EntryViewDocument *page, int index) {
    m_pendingPage.clear();
    page->deleteLater();
    if (!canNavigateImages())
        return;
    if (page->m_source.previewSide) {
        // A null slot also records a failed attempt, so a bad image cannot
        // cause an endless retry or block its neighbours.
        auto &cached = m_previews[index];
        const auto bytes = page->m_image.sizeInBytes();
        if (bytes <= FitImageCacheBytes - residentFitImages) {
            cached = std::move(page->m_image);
            residentImages -= bytes;
            residentFitImages += bytes;
        }
    } else {
        residentImages -= m_image.sizeInBytes();
        residentFitImages -= m_fitImage.sizeInBytes();
        m_image = std::exchange(page->m_image, {});
        m_fitImage = std::exchange(page->m_fitImage, {});
        m_source = std::move(page->m_source);
        m_imageKind = page->m_imageKind;
        m_file = m_originalFile = page->m_originalFile;
        m_archivePaths = std::move(page->m_archivePaths);
        m_archiveIdentities = std::move(page->m_archiveIdentities);
        m_size = page->m_size;
        m_message = page->m_message;
        m_contentReady = page->m_contentReady;
        m_displayedImage = index;
        m_imagePending = false;
        emit pageChanged();
    }
    ++m_previewRevision;
    emit sequenceChanged();
    emit changed();
    scheduleImage();
}

void EntryViewDocument::updateSource() {
    if (!m_sequence.isEmpty()) {
        if (m_reader->m_closing || m_reader->m_browsingDetached ||
            m_reader->sessionId() != m_source.session) {
            cancelImage();
            clearPreviews();
            m_imagePending = false;
            m_imageIndex = m_displayedImage = -1;
            m_sequence.clear();
            emit sequenceChanged();
        } else if (m_imagePending || m_thumbnails || m_continuous || m_spread)
            scheduleImage();
    }
    if (m_rebind && m_reader->ready() && !m_reader->browsingBusy() &&
        m_reader->sourcePath() == m_source.archive && m_reader->sessionId() != m_source.session) {
        m_source.session = m_reader->sessionId();
        m_rebind = false;
    }
    emit changed();
}
void EntryViewDocument::attachWindow(QQuickWindow *window) {
    m_window = window;
#ifdef Q_OS_MACOS
    if (window)
        integrateMacTitlebar(window);
#endif
}
void EntryViewDocument::raise() {
    if (!m_window)
        return;
    if (m_window->visibility() == QWindow::Minimized)
        m_window->show();
    PopupPresentation::present(m_window, true);
}
void EntryViewDocument::editorClosed() {
    m_current->store(false);
    cancelImage();
    m_window.clear();
    if (m_loading)
        m_reader->cancelEntryOpen(this);
    deleteLater();
}
void EntryViewDocument::closeDecision(bool accepted) {
    emit closeDecided(accepted);
}
void EntryViewDocument::requestCloseDecision() {
    emit closeRequested();
}
void EntryViewDocument::finalizeClose() {
    emit closeFinalized();
}

void EntryImageSurface::setImage(const QImage &image) {
    const bool resized = m_image.size() != image.size();
    m_image = image;
    if (resized)
        emit pixelSizeChanged();
    emit changed();
    update();
}
void EntryImageSurface::setFitImage(const QImage &image) {
    m_fitImage = image;
    emit changed();
    update();
}
void EntryImageSurface::setScaleFactor(qreal scale) {
    m_scale = scale;
    emit changed();
    update();
}
void EntryImageSurface::setTurns(int turns) {
    m_turns = turns;
    emit changed();
    update();
}
void EntryImageSurface::setOffset(QPointF offset) {
    m_offset = offset;
    emit changed();
    update();
}
void EntryImageSurface::paint(QPainter *painter) {
    if (m_image.isNull() || m_scale <= 0)
        return;
    const auto ratio = painter->device()->devicePixelRatioF();
    const bool actual = qAbs(m_scale * ratio - 1) < 0.0001;
    painter->setRenderHint(QPainter::SmoothPixmapTransform, !actual);
    const auto viewport = boundingRect();
    const auto center = viewport.center() + m_offset;
    QTransform imageToItem;
    imageToItem.translate(center.x(), center.y());
    imageToItem.rotate(m_turns * 90);
    imageToItem.scale(m_scale, m_scale);
    imageToItem.translate(-m_image.width() / 2.0, -m_image.height() / 2.0);
    if (actual) {
        const auto transform = imageToItem * painter->worldTransform();
        const auto origin = transform.map(QPointF());
        const QPointF snapped(qRound(origin.x() * ratio) / ratio,
                              qRound(origin.y() * ratio) / ratio);
        const auto correction = transform.inverted().map(snapped);
        imageToItem.translate(correction.x(), correction.y());
    }
    // The painter already includes Qt Quick's device scaling. The viewport is in item coordinates.
    const auto visible =
        imageToItem.inverted().mapRect(viewport).toAlignedRect().intersected(m_image.rect());
    if (visible.isEmpty())
        return;
    painter->setWorldTransform(imageToItem, true);
    const qreal screenScale = m_scale * ratio;
    if (!m_fitImage.isNull() && screenScale * m_image.width() <= m_fitImage.width() &&
        screenScale * m_image.height() <= m_fitImage.height()) {
        painter->drawImage(QRectF(m_image.rect()), m_fitImage);
        return;
    }
    constexpr int tile = 512;
    for (int y = visible.top() / tile * tile; y <= visible.bottom(); y += tile) {
        for (int x = visible.left() / tile * tile; x <= visible.right(); x += tile) {
            const auto area = QRect(x, y, tile, tile).intersected(m_image.rect());
            painter->drawImage(area, m_image, area);
        }
    }
}
