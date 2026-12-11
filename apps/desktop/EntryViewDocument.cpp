#include "EntryViewDocument.h"

#include "BrowserController.h"
#include "ImagePreviewProcess.h"
#include "NativeDialogPolicy.h"
#include "PopupPresentation.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QPainter>
#include <QQuickWindow>
#include <QStringDecoder>
#include <QTextBlock>
#include <QTextDocument>
#include <QThreadPool>
#include <algorithm>

#ifdef Q_OS_MACOS
void integrateMacTitlebar(QQuickWindow *window);
#endif

namespace {
constexpr qint64 EditableBytes = 16 * 1024 * 1024;
constexpr qint64 PageBytes = 512 * 1024;
constexpr qint64 ImageCacheBytes = 256 * 1024 * 1024;
qint64 residentImages = 0; // GUI thread only

QThreadPool &entryWorker() {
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
    QImage image;
    QVector<QPair<qint64, qint64>> pages;
    qint64 size = 0;
    int format = Utf8, newline = NoBreak, kind = 0;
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
        if (!paged)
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
    return result;
}
} // namespace

EntryViewDocument::EntryViewDocument(BrowserController *reader, Source source, QString file)
    : QObject(reader), m_reader(reader), m_source(std::move(source)), m_file(std::move(file)),
      m_originalFile(m_file) {
    connect(reader, &BrowserController::changed, this, &EntryViewDocument::updateSource);
}

EntryViewDocument::~EntryViewDocument() {
    m_current->store(false);
    cancelFind();
    residentImages -= m_image.sizeInBytes();
}

void EntryViewDocument::load() {
    entryWorker().start(
        [guard = QPointer(this), source = m_source, path = m_file, current = m_current] {
            if (!current->load())
                return;
            auto loaded = loadFile(path, source, *current);
            if (!current->load())
                return;
            QMetaObject::invokeMethod(
                QCoreApplication::instance(),
                [guard, loaded = std::move(loaded)]() mutable {
                    if (!guard)
                        return;
                    auto &doc = *guard;
                    doc.m_size = loaded.size;
                    doc.m_encoding = loaded.format;
                    doc.m_newline = loaded.newline;
                    doc.m_imageKind = loaded.kind;
                    doc.m_message = doc.m_source.builtInOnly && !loaded.internal
                                        ? qtTrId("entryView.unsupported")
                                        : loaded.error;
                    if (!loaded.image.isNull() &&
                        loaded.image.sizeInBytes() <= ImageCacheBytes - residentImages) {
                        doc.m_image = std::move(loaded.image);
                        residentImages += doc.m_image.sizeInBytes();
                    } else if (!loaded.image.isNull()) {
                        doc.m_message = qtTrId("preview.imageBusy");
                    }
                    const bool readableText =
                        loaded.internal && loaded.error.isEmpty() && !doc.imageView();
                    doc.m_paged = readableText && loaded.size > EditableBytes;
                    doc.m_editable = readableText && !doc.m_paged && doc.m_source.writable &&
                                     loaded.newline != Mixed;
                    doc.m_text = std::move(loaded.text);
                    doc.m_pages = std::move(loaded.pages);
                    if (doc.m_paged)
                        doc.readPage(0);
                    emit doc.ready(loaded.internal || doc.m_source.builtInOnly);
                },
                Qt::QueuedConnection);
        });
}

QString EntryViewDocument::encoding() const {
    return m_encoding >= Utf16Le ? QStringLiteral("UTF-16") : QStringLiteral("UTF-8");
}
QString EntryViewDocument::location() const {
    return QFileInfo(m_source.archive).fileName() + QStringLiteral(" / ") + m_source.path;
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
    if (m_editable || imageView())
        return {};
    if (m_paged)
        return qtTrId("entryView.large");
    if (m_newline == Mixed)
        return qtTrId("entryView.mixed");
    return qtTrId("entryView.readOnly");
}
bool EntryViewDocument::canSave() const {
    return m_editable && m_dirty && !m_busy && m_reader->canWriteEntry(m_source.session);
}
void EntryViewDocument::setDirty(bool dirty) {
    if (m_editable && m_dirty != dirty) {
        m_dirty = dirty;
        emit changed();
    }
}
bool EntryViewDocument::prepareDraft(const QString &text) {
    if (text.size() > EditableBytes) {
        m_message = qtTrId("entryView.large");
        emit changed();
        return false;
    }
    auto normalized = text;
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
bool EntryViewDocument::save(const QString &text) {
    if (!canSave() || !prepareDraft(text))
        return false;
    return m_reader->writeEntryDocument(this, {}, false);
}
void EntryViewDocument::exportToDisk(const QString &text, QWindow *owner) {
    if (m_busy)
        return;
    QFileDialog dialog;
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setFileMode(QFileDialog::AnyFile);
    dialog.setWindowTitle(qtTrId("entryView.export"));
    dialog.selectFile(filename());
    if (!execOwnedFileDialog(dialog, owner) || dialog.selectedFiles().isEmpty())
        return;
    if (m_editable && m_dirty && !prepareDraft(text))
        return;
    m_reader->writeEntryDocument(this, dialog.selectedFiles().constFirst(), true);
}
void EntryViewDocument::openAssociated() {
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
    cancelFind();
    if (forward ? hasNext() : hasPrevious())
        readPage(m_page + (forward ? 1 : -1));
}
void EntryViewDocument::cancelFind() {
    if (m_search)
        m_search->store(false);
}
void EntryViewDocument::findNext(const QString &query, int position) {
    cancelFind();
    if (!m_paged || query.isEmpty() || query.size() > 1024)
        return;
    const auto request = std::make_shared<std::atomic_bool>(true);
    m_search = request;
    entryWorker().start([guard = QPointer(this), request, current = m_current, path = m_file,
                         pages = m_pages, first = m_page, size = m_size, format = m_encoding, query,
                         position, workspace = m_source.workspace] {
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly))
            return;
        for (qsizetype step = 0; step <= pages.size() && request->load() && current->load();
             ++step) {
            const auto index = (first + step) % pages.size();
            if (!file.seek(pages.at(index).first))
                break;
            QString text = decodePage(pageBytes(file, size, format), format);
            const auto length = text.size();
            if (index + 1 < pages.size() && query.size() > 1)
                text += decodePage(file.read(query.size() * 4 + 4), format).left(query.size() - 1);
            const auto match = text.indexOf(query, step == 0 ? position : 0, Qt::CaseInsensitive);
            if (match < 0 || match >= length)
                continue;
            text.truncate(std::max(length, match + query.size()));
            QMetaObject::invokeMethod(
                QCoreApplication::instance(),
                [guard, request, index, text = std::move(text), match, length = query.size()] {
                    if (guard && request->load()) {
                        guard->showPage(index, text);
                        emit guard->matchFound(int(match), int(length));
                    }
                },
                Qt::QueuedConnection);
            return;
        }
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, request] {
                if (guard && request->load())
                    emit guard->matchFound(-1, 0);
            },
            Qt::QueuedConnection);
    });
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
        lines.append(
            QVariantMap{{"position", block.position()}, {"number", start + block.blockNumber()}});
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
void EntryViewDocument::updateSource() {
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
    m_window.clear();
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
    m_image = image;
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
    painter->translate(boundingRect().center() + m_offset);
    painter->rotate(m_turns * 90);
    painter->scale(m_scale, m_scale);
    painter->translate(-m_image.width() / 2.0, -m_image.height() / 2.0);
    if (actual) {
        const auto transform = painter->worldTransform();
        const auto origin = transform.map(QPointF());
        const QPointF snapped(qRound(origin.x() * ratio) / ratio,
                              qRound(origin.y() * ratio) / ratio);
        painter->translate(transform.inverted().map(snapped));
    }
    const auto visible = painter->worldTransform()
                             .inverted()
                             .mapRect(boundingRect())
                             .toAlignedRect()
                             .intersected(m_image.rect());
    if (visible.isEmpty())
        return;
    constexpr int tile = 512;
    for (int y = visible.top() / tile * tile; y <= visible.bottom(); y += tile) {
        for (int x = visible.left() / tile * tile; x <= visible.right(); x += tile) {
            const auto area = QRect(x, y, tile, tile).intersected(m_image.rect());
            painter->drawImage(area, m_image, area);
        }
    }
}
