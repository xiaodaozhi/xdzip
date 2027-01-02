#include "EntryViewDocument.h"
#include "EditorLatency.h"

#include "BrowserController.h"
#include "EntryTextLayout.h"
#include "ImagePreviewProcess.h"
#include "NativeDialogPolicy.h"
#include "PopupPresentation.h"
#include "UiBackground.h"
#include "UiFonts.h"
#include "UiText.h"
#include "ViewerProcesses.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QAbstractEventDispatcher>
#include <QAbstractTextDocumentLayout>
#include <QAccessible>
#include <QClipboard>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QLockFile>
#include <QPainter>
#include <QQuickWindow>
#include <QRegularExpression>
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
#include <QUuid>
#include <algorithm>
#include <optional>
#include <utility>

#ifdef Q_OS_MACOS
void integrateMacTitlebar(QQuickWindow *window);
#endif

namespace {
constexpr qint64 EditableBytes = 16 * 1024 * 1024;
constexpr qint64 EncodingProbeBytes = 256 * 1024;
constexpr qint64 PageBytes = 512 * 1024;
constexpr int FindQueryLimit = 32767;
constexpr int FitImageSide = 2048;
constexpr int ReaderThumbnailSide = ImagePreview::ViewerThumbnailSide;
constexpr int ReaderPagePreviewSide = 1280;
constexpr qint64 ImageCacheBytes = 256 * 1024 * 1024;
constexpr qint64 FitImageCacheBytes = 32 * 1024 * 1024;
qint64 residentImages = 0, residentFitImages = 0; // GUI thread only

void cacheFitImage(QImage &slot, QImage image) {
    const auto additionalBytes = image.sizeInBytes() - slot.sizeInBytes();
    if (!image.isNull() && additionalBytes <= FitImageCacheBytes - residentFitImages) {
        slot = std::move(image);
        residentFitImages += additionalBytes;
    }
}

QImage takeFitImage(QImage &slot) {
    residentFitImages -= slot.sizeInBytes();
    return std::exchange(slot, {});
}

QImage scalePreview(const QImage &image, int side) {
    return std::max(image.width(), image.height()) > side
               ? image.scaled(side, side, Qt::KeepAspectRatio, Qt::SmoothTransformation)
               : image;
}

QThreadPool &entryWorker() {
    static QThreadPool worker;
    worker.setMaxThreadCount(1);
    return worker;
}

QThreadPool &readerPreviewWorker() {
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

enum Format {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Utf16LeRaw,
    Utf16BeRaw,
    Gb18030,
    Big5,
    ShiftJis,
    Western
};
const QStringList &formats() {
    static const QStringList labels{"UTF-8",     "UTF-8 BOM",   "UTF-16LE BOM", "UTF-16BE BOM",
                                    "UTF-16LE",  "UTF-16BE",    "GB18030",      "Big5",
                                    "Shift_JIS", "windows-1252"};
    return labels;
}
bool legacy(int format) {
    return format >= Gb18030;
}
bool wide(int format) {
    return format >= Utf16Le && format <= Utf16BeRaw;
}

QString decodeLegacy(const QByteArray &bytes, int format) {
    const auto result = xdzip::reader::editor_decode(
        rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t *>(bytes.constData()),
                                        bytes.size()),
        formats().at(format).toStdString());
    return QString::fromUtf8(result.data(), qsizetype(result.size()));
}

QByteArray encodeLegacy(const QString &text, int format) {
    const auto result =
        xdzip::reader::editor_encode(text.toStdString(), formats().at(format).toStdString());
    return QByteArray(reinterpret_cast<const char *>(result.data()), qsizetype(result.size()));
}

enum Newline { NoBreak, Lf, CrLf, Cr, Mixed };

QStringConverter::Encoding decoderFor(int format) {
    if (format == Utf16Le || format == Utf16LeRaw)
        return QStringConverter::Utf16LE;
    if (format == Utf16Be || format == Utf16BeRaw)
        return QStringConverter::Utf16BE;
    return QStringConverter::Utf8;
}

int bomBytes(int format) {
    return format == Utf8Bom ? 3 : format == Utf16Le || format == Utf16Be ? 2 : 0;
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
    return xdzip::reader::editor_binary_header(rust::Slice<const std::uint8_t>(
        reinterpret_cast<const std::uint8_t *>(header.constData()), size_t(header.size())));
}

struct Loaded {
    QString text, error, exif;
    QImage image, fitImage, thumbnail;
    QVector<QPair<qint64, qint64>> pages;
    QVector<QPair<QString, QString>> edges;
    qint64 size = 0;
    int format = Utf8, newline = NoBreak, kind = 0;
    int lines = 1;
    bool internal = true, reversible = true;
};

bool validTextTail(const QByteArray &last, qint64 size, int format) {
    if (size <= bomBytes(format))
        return true;
    if (wide(format)) {
        if (size % 2 || last.size() < 2)
            return false;
        const auto a = quint16(uchar(last.at(last.size() - 2)));
        const auto b = quint16(uchar(last.back()));
        const quint16 unit =
            decoderFor(format) == QStringConverter::Utf16LE ? a | (b << 8) : (a << 8) | b;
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
    const int unit = wide(format) ? 2 : 1;
    if (legacy(format)) {
        // Only a trailing partial character can be retried on the next page.
        for (int retry = 0; retry < 3 && !bytes.isEmpty() && decodeLegacy(bytes, format).isEmpty();
             ++retry)
            bytes.chop(1);
    } else {
        while (!bytes.isEmpty() && !validTextTail(bytes.right(4), bytes.size(), format))
            bytes.chop(unit);
    }
    const QByteArray cr = decoderFor(format) == QStringConverter::Utf16BE   ? QByteArray("\0\r", 2)
                          : decoderFor(format) == QStringConverter::Utf16LE ? QByteArray("\r\0", 2)
                                                                            : QByteArray("\r");
    if (bytes.endsWith(cr))
        bytes.chop(unit);
    if (!file.seek(start + bytes.size()))
        return {};
    return bytes;
}

QString decodePage(const QByteArray &bytes, int encoding) {
    QStringDecoder decoder(decoderFor(encoding), QStringConverter::Flag::ConvertInitialBom);
    QString text = legacy(encoding) ? decodeLegacy(bytes, encoding) : QString(decoder(bytes));
    return text.replace(QStringLiteral("\r\n"), QStringLiteral("\n")).replace(u'\r', u'\n');
}

struct FindPattern {
    QString query;
    std::optional<QRegularExpression> regex;
    Qt::CaseSensitivity sensitivity = Qt::CaseInsensitive;
    bool wholeWord = false;
};

std::optional<FindPattern> makeFindPattern(const QString &query, bool regex, bool caseSensitive,
                                           bool wholeWord) {
    FindPattern pattern;
    pattern.query = query;
    pattern.sensitivity = caseSensitive ? Qt::CaseSensitive : Qt::CaseInsensitive;
    pattern.wholeWord = wholeWord;
    if (regex) {
        if (query.size() > 1024) {
            return std::nullopt;
        }
        auto options =
            QRegularExpression::UseUnicodePropertiesOption | QRegularExpression::MultilineOption;
        if (!caseSensitive)
            options |= QRegularExpression::CaseInsensitiveOption;
        pattern.regex.emplace(QStringLiteral("(*LIMIT_MATCH=100000)(*LIMIT_DEPTH=1000)") + query,
                              options);
    }
    return pattern;
}

bool wordCharacterAt(QStringView text, qsizetype position) {
    const auto unit = text.at(position);
    auto scalar = char32_t(unit.unicode());
    if (unit.isLowSurrogate() && position > 0 && text.at(position - 1).isHighSurrogate())
        scalar = QChar::surrogateToUcs4(text.at(position - 1), unit);
    else if (unit.isHighSurrogate() && position + 1 < text.size() &&
             text.at(position + 1).isLowSurrogate())
        scalar = QChar::surrogateToUcs4(unit, text.at(position + 1));
    return QChar::isLetterOrNumber(scalar) || QChar::isMark(scalar) ||
           QChar::category(scalar) == QChar::Punctuation_Connector;
}

struct WordEdges {
    bool before = false;
    bool after = false;

    bool encloses(QStringView text, qsizetype start, qsizetype end) const {
        return !(start > 0 ? wordCharacterAt(text, start - 1) : before) &&
               !(end < text.size() ? wordCharacterAt(text, end) : after);
    }
};

QList<int> matchOffsets(QStringView text, const FindPattern &pattern, int skip, int limit,
                        WordEdges edges, const std::atomic_bool &current) {
    QList<int> matches;
    qsizetype position = skip;
    while (current.load(std::memory_order_relaxed)) {
        position = text.indexOf(pattern.query, position, pattern.sensitivity);
        if (position < 0 || position >= limit)
            break;
        if (pattern.wholeWord && !edges.encloses(text, position, position + pattern.query.size())) {
            ++position;
            continue;
        }
        matches.append(int(position));
        position += pattern.query.size();
    }
    return matches;
}

struct FindPageIndex {
    qint64 end = 0;
    int skip = 0;
    bool previousWord = false;
};

struct Captures {
    int stride = 0;
    QVector<QPair<int, int>> ranges;
};
struct FindPageText {
    QString text;
    QList<int> matches;
    int continuation = 0;
    Captures groups;
    bool endsInWord = false;
};

bool collectRegex(FindPageText &page, const FindPattern &pattern, QString text, WordEdges edges,
                  const std::atomic_bool &current) {
    const auto &regex = *pattern.regex;
    if (!regex.isValid() || regex.captureCount() > 32)
        return false;
    text.replace(QChar::ParagraphSeparator, u'\n');
    const int stride = regex.captureCount() + 1;
    page.groups.stride = stride;
    auto iter = regex.globalMatch(text);
    int examined = 0;
    while (iter.hasNext()) {
        if (!current.load() || examined++ >= 100000)
            return false;
        const auto match = iter.next();
        if (match.capturedStart() < 0 || match.capturedLength() < 0)
            return false;
        if (pattern.wholeWord &&
            (match.capturedLength() == 0 ||
             !edges.encloses(text, match.capturedStart(), match.capturedEnd())))
            continue;
        if (page.groups.ranges.size() + stride > 1000000)
            return false;
        page.matches.append(int(match.capturedStart()));
        for (int i = 0; i < stride; ++i)
            page.groups.ranges.append({int(match.capturedStart(i)), int(match.capturedLength(i))});
    }
    return iter.isValid();
}

// Count a cross-page match on the page where it starts. Skip the consumed prefix
// when scanning the next page so the result is the same as a contiguous search.
std::optional<FindPageText> matchPage(QFile &file, qint64 offset, qint64 size, int encoding,
                                      const FindPattern &pattern, int skip, bool previousWord,
                                      const std::atomic_bool &current) {
    if (!file.seek(offset))
        return {};
    const auto bytes = pageBytes(file, size, encoding);
    if (bytes.isEmpty())
        return {};
    auto text = decodePage(bytes, encoding);
    const bool endsInWord =
        pattern.wholeWord && !text.isEmpty() && wordCharacterAt(text, text.size() - 1);
    const auto overlap = pattern.regex ? (pattern.wholeWord ? 2 : 0)
                                       : pattern.query.size() + (pattern.wholeWord ? 1 : -1);
    const auto suffix = file.pos() < size && overlap > 0
                            ? decodePage(legacy(encoding) ? pageBytes(file, size, encoding)
                                                          : file.read(overlap * 4 + 4),
                                         encoding)
                                  .left(overlap)
                            : QString{};
    if (pattern.regex) {
        FindPageText page;
        page.text = std::move(text);
        page.endsInWord = endsInWord;
        const WordEdges edges{previousWord, !suffix.isEmpty() && wordCharacterAt(suffix, 0)};
        if (!collectRegex(page, pattern, page.text, edges, current))
            return {};
        return page;
    }
    const int length = int(text.size());
    text += suffix;
    auto matches = matchOffsets(text, pattern, skip, length, {previousWord, false}, current);
    const int continuation =
        matches.isEmpty() ? 0 : std::max(0, matches.last() + int(pattern.query.size()) - length);
    text.truncate(length + continuation);
    return FindPageText{std::move(text), std::move(matches), continuation, {}, endsInWord};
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
                                 const FindPattern &pattern, qsizetype anchorPage, int position,
                                 const std::atomic_bool &current) {
    FindScan result;
    if (pages.isEmpty()) {
        if (pattern.regex) {
            if (!collectRegex(result.text, pattern, text, {}, current))
                return {};
        } else
            result.text.matches = matchOffsets(text, pattern, 0, int(text.size()), {}, current);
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
    bool previousWord = false;
    FindPageText anchorText;
    for (qsizetype page = 0; page < pages.size() && current.load(); ++page) {
        auto matches = matchPage(file, pages.at(page).first, size, encoding, pattern, skip,
                                 previousWord, current);
        if (!matches)
            return {};
        result.pages.append({count + matches->matches.size(), skip, previousWord});
        if (page == anchorPage) {
            anchorIndex =
                count +
                (std::lower_bound(matches->matches.cbegin(), matches->matches.cend(), position) -
                 matches->matches.cbegin()) +
                1;
        }
        count += matches->matches.size();
        skip = matches->continuation;
        previousWord = matches->endsInWord;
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
        const auto &page = result.pages.at(result.page);
        auto matches = matchPage(file, pages.at(result.page).first, size, encoding, pattern,
                                 page.skip, page.previousWord, current);
        if (!matches)
            return {};
        result.text = std::move(*matches);
    }
    return result;
}

constexpr int FindFormat = QTextFormat::UserProperty;

QString preserveReplacementCase(QStringView matched, QString replacement) {
    if (matched.isEmpty() || replacement.isEmpty())
        return replacement;

    const auto sharesSeparator = [&](QChar separator) {
        const auto count = matched.count(separator);
        return count > 0 && count == replacement.count(separator);
    };
    const bool hyphens = sharesSeparator(u'-');
    const bool underscores = sharesSeparator(u'_');
    if (hyphens != underscores) {
        const QChar separator = hyphens ? u'-' : u'_';
        const auto originals = matched.split(separator);
        auto parts = replacement.split(separator);
        for (qsizetype i = 0; i < parts.size(); ++i)
            parts[i] = preserveReplacementCase(originals.at(i), std::move(parts[i]));
        return parts.join(separator);
    }

    const auto original = matched.toString();
    const auto upper = original.toUpper();
    const auto lower = original.toLower();
    if (upper == lower)
        return replacement;
    if (original == upper)
        return replacement.toUpper();
    if (original == lower)
        return replacement.toLower();

    const auto leadingLength = [](QStringView value) {
        return value.size() > 1 && value.at(0).isHighSurrogate() && value.at(1).isLowSurrogate()
                   ? 2
                   : 1;
    };
    const auto leading = matched.first(leadingLength(matched)).toString();
    const auto leadingUpper = leading.toUpper();
    const auto leadingLower = leading.toLower();
    if (leadingUpper != leadingLower) {
        const int length = leadingLength(replacement);
        const auto first = replacement.first(length);
        replacement.replace(0, length, leading == leadingLower ? first.toLower() : first.toUpper());
    }
    return replacement;
}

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
                const std::atomic_bool &current, int requested, bool sequencePage) {
    Loaded result;
    const auto filename = source.name.toStdString();
    result.kind = xdzip::reader::viewer_image_kind(filename);
    if (!source.hexOnly && (result.kind ? !source.images : !source.text)) {
        result.internal = false;
        return result;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        result.error = qtTrId("entryView.readFailed");
        return result;
    }
    result.size = file.size();
    if (source.hexOnly)
        return result;
    // PDF bytes never enter the text decoder or the editable draft.
    if (source.name.endsWith(".pdf", Qt::CaseInsensitive)) {
        if (result.size > 32 * 1024 * 1024)
            result.error = qtTrId("preview.entryLimit");
        return result;
    }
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
            if (!source.previewSide) {
                const auto fields =
                    xdzip::reader::viewer_exif({reinterpret_cast<const quint8 *>(bytes.constData()),
                                                static_cast<size_t>(bytes.size())});
                QStringList parts;
                for (size_t i = 0; i < fields.size(); ++i) {
                    const auto field =
                        QString::fromUtf8(fields[i].data(), qsizetype(fields[i].size()));
                    if (!field.isEmpty())
                        parts.append(i == 0 ? qtTrId("viewer.orientation").arg(field) : field);
                }
                result.exif = parts.join(QStringLiteral(", "));
            }
            result.image = ImagePreview::render(
                worker, bytes, result.kind, [&] { return current.load(); },
                ImagePreview::FullDeadlineMs,
                source.previewSide == ReaderThumbnailSide ? ImagePreview::Mode::ViewerThumbnail
                                                          : ImagePreview::Mode::Full);
        }
        bytes.fill('\0');
        if (result.image.isNull()) {
            result.error = qtTrId("entryView.readFailed");
        } else if (current.load()) {
            if (sequencePage && source.previewSide != ReaderThumbnailSide)
                result.thumbnail = scalePreview(result.image, ReaderThumbnailSide);
            if (source.previewSide > 0)
                result.image = scalePreview(result.image, source.previewSide);
            else if (std::max(result.image.width(), result.image.height()) > FitImageSide)
                result.fitImage = scalePreview(result.image, FitImageSide);
        }
        return result;
    }
    const auto header = file.peek(16);
    if (requested < 0 && isBinaryHeader(header)) {
        result.internal = false;
        return result;
    }
    result.format = requested < 0 ? detectFormat(header) : requested;
    if (requested < 0 && result.format == Utf8) {
        const auto probe = result.size <= header.size() ? header : file.peek(EncodingProbeBytes);
        const auto encoding = xdzip::reader::editor_detect_text_encoding(
            filename,
            rust::Slice<const std::uint8_t>(
                reinterpret_cast<const std::uint8_t *>(probe.constData()), size_t(probe.size())),
            result.size == probe.size());
        const auto detected =
            formats().indexOf(QString::fromUtf8(encoding.data(), qsizetype(encoding.size())));
        if (detected >= 0)
            result.format = detected;
    }
    if ((bomBytes(result.format) && detectFormat(header) != result.format) ||
        !file.seek(bomBytes(result.format))) {
        result.error = qtTrId("preview.encoding");
        return result;
    }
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
        const QString part =
            legacy(result.format) ? decodeLegacy(bytes, result.format) : QString(decoder(bytes));
        if (decoder.hasError() || (legacy(result.format) && part.isEmpty())) {
            invalid = true;
            break;
        }
        if (legacy(result.format) && !paged && encodeLegacy(part, result.format) != bytes)
            result.reversible = false;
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
        // The two short fragments let the viewport highlight a word split by
        // the byte boundary without reading either neighbour on the UI thread.
        if (paged)
            result.edges.append({part.left(64), part.right(64)});
        if (!paged || result.pages.size() == 1)
            result.text += part;
    }
    if (pendingCr)
        note(Cr);
    const auto tail = result.size >= 4 ? result.size - 4 : 0;
    if (invalid || !file.seek(tail) ||
        (!legacy(result.format) && !validTextTail(file.read(4), result.size, result.format))) {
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
    qreal height;
};

InitialTextLayout initialTextLayout(QQuickTextDocument *target, const QQuickItem *editor) {
    const auto *document = target->textDocument();
    const qreal padding =
        editor->property("leftPadding").toReal() + editor->property("rightPadding").toReal();
    return {document->defaultFont(), document->defaultTextOption(),
            std::max(1., editor->width() - padding), document->documentMargin(),
            (editor->window() ? editor->window()->height() : editor->height())};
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
void finishTextLayout(QTextDocument &document, const std::atomic_bool &current, qreal height) {
    document.setLayoutEnabled(true);
    if (auto *layout = dynamic_cast<EntryTextLayout *>(document.documentLayout())) {
        layout->viewport(0, 2 * height);
        return;
    }
    document.size();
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
    const auto start = xdzip::editorTimeUs();
    target->setTextDocument(document);
    xdzip::traceEditorStage(u"layout.install", xdzip::editorTimeUs() - start);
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
    QString searchedText;
    FindPattern pattern;
    Captures groups;
    int length(qsizetype ordinal) const {
        return groups.stride ? groups.ranges.at(ordinal * groups.stride).second
                             : int(pattern.query.size());
    }
    QColor color;
    qint64 index = 0;
    int revision = 0;
    bool pending = true;
    bool failed = false;
};

EntryViewDocument::EntryViewDocument(BrowserController *reader, Source source, QString file)
    : QObject(reader), m_reader(reader), m_source(std::move(source)), m_file(std::move(file)),
      m_originalFile(m_file),
      m_imageKind(
          m_source.hexOnly ? 0 : xdzip::reader::viewer_image_kind(m_source.name.toStdString())) {
    if (reader)
        connect(reader, &BrowserController::changed, this, &EntryViewDocument::updateSource);
}

EntryViewDocument::~EntryViewDocument() {
    if (m_scan)
        m_scan->store(false);
    clearPreviews();
    m_current->store(false);
    if (m_find) {
        m_find->request->store(false);
        clearFindHighlight();
        m_find.reset();
    }
    residentImages -= m_image.sizeInBytes() + m_reference.sizeInBytes();
    residentFitImages -= m_fitImage.sizeInBytes() + m_thumbnail.sizeInBytes();
}

void EntryViewDocument::load(int format) {
    cancelScan();
    m_timeBounds.clear();
    if (m_remote) {
        m_remote->deliver(this);
        return;
    }
    ++m_pageRequest;
    if (m_source.smallText)
        xdzip::traceEditorStage(u"decode.queued");
    auto &worker = m_source.previewSide ? readerPreviewWorker() : entryWorker();
    worker.start([guard = QPointer(this), source = m_source, path = m_file, current = m_current,
                  format, sequencePage = m_auxiliary || imageCount() > 1] {
        if (!current->load())
            return;
        if (source.smallText)
            xdzip::traceEditorStage(u"decode.begin");
        const auto requested =
            format < 0 && !source.hit.isEmpty() ? source.hit.value("encoding").toInt() : format;
        auto loaded = loadFile(path, source, *current, requested, sequencePage);
        if (source.smallText)
            xdzip::traceEditorStage(u"decode.end");
        if (!current->load())
            return;
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, current, format, loaded = std::move(loaded)]() mutable {
                if (!guard || !current->load())
                    return;
                auto &doc = *guard;
                if (doc.m_source.smallText)
                    xdzip::traceEditorStage(u"decode.delivered");
                if (format >= 0 && (!loaded.error.isEmpty() || !loaded.internal)) {
                    doc.m_loading = false;
                    doc.m_message =
                        loaded.error.isEmpty() ? qtTrId("preview.encoding") : loaded.error;
                    emit doc.changed();
                    return;
                }
                doc.m_page = 0;
                doc.m_size = loaded.size;
                doc.m_output = doc.m_encoding = loaded.format;
                doc.m_newline = loaded.newline;
                doc.m_message = doc.m_source.builtInOnly && !loaded.internal
                                    ? qtTrId("entryView.unsupported")
                                    : loaded.error;
                if (!loaded.image.isNull() &&
                    loaded.image.sizeInBytes() <= ImageCacheBytes - residentImages) {
                    doc.m_exif = std::move(loaded.exif);
                    doc.m_image = std::move(loaded.image);
                    residentImages += doc.m_image.sizeInBytes();
                    cacheFitImage(doc.m_thumbnail, std::move(loaded.thumbnail));
                    cacheFitImage(doc.m_fitImage, std::move(loaded.fitImage));
                } else if (!loaded.image.isNull()) {
                    doc.m_message = qtTrId("preview.imageBusy");
                }
                const bool readableText =
                    loaded.internal && loaded.error.isEmpty() && !doc.imageView() && !doc.hexOnly();
                const bool pdf = doc.documentKind() == "pdf";
                doc.m_paged = readableText && !pdf && loaded.size > EditableBytes;
                // QTextDocument represents U+2029 and ordinary newlines as the
                // same block boundary. Such inputs are readable and exportable
                // as original bytes, but cannot safely be written from the editor.
                if (!loaded.reversible)
                    doc.m_message = qtTrId("editor.loss");
                doc.m_editable = readableText && !pdf && loaded.reversible && !doc.m_paged &&
                                 doc.m_source.writable && loaded.newline != Mixed &&
                                 !loaded.text.contains(QChar::ParagraphSeparator);
                doc.m_text = std::move(loaded.text);
                doc.m_pages = std::move(loaded.pages);
                doc.m_pageEdges = std::move(loaded.edges);
                if (readableText && doc.presented()) {
                    doc.m_initialText = InitialText::Pending;
                    emit doc.initialTextAvailable(loaded.lines);
                    // The editor has installed a bounded ASCII draft by the
                    // time the signal returns. Present it without another GUI turn.
                    if (guard && current->load() && doc.m_initialText == InitialText::InlineReady)
                        doc.finishLoading(true, true);
                    return;
                }
                doc.finishLoading(loaded.internal || doc.m_source.builtInOnly,
                                  readableText || !doc.m_image.isNull());
            },
            Qt::QueuedConnection);
    });
}

void EntryViewDocument::finishLoading(bool internal, bool ready) {
    m_initialText = InitialText::Idle;
    emit pageChanged();
    m_contentReady = ready;
    m_loading = false;
    if (imageCount() > 1) {
        ++m_previewRevision;
        emit sequenceChanged();
        if (m_thumbnails || m_continuous || m_spread)
            scheduleImage();
    }
    if (m_source.smallText)
        xdzip::traceEditorStage(u"viewer.content.ready");
    emit changed();
    if (internal)
        presentPendingWindow();
    emit this->ready(internal);
}

void EntryViewDocument::prepareInitialText(QQuickTextDocument *target, QQuickItem *editor) {
    if (m_initialText != InitialText::Pending || !target || !editor)
        return;
    m_initialText = InitialText::Idle;
    m_initialTarget = target;
    m_initialEditor = editor;
    if (!m_originalEditorText)
        m_originalEditorText = target->textDocument();
    // A bounded ASCII draft has no font fallback or expensive line shaping.
    // Keep Qt Quick's own document and avoid a second worker trip and handoff.
    if (!m_ownedText && !m_paged && m_text.size() <= 1024 &&
        std::all_of(m_text.cbegin(), m_text.cend(), [](QChar character) {
            return (character >= u' ' && character <= u'~') || character == u'\n' ||
                   character == u'\t';
        })) {
        editor->setProperty("text", m_text);
        target->textDocument()->setModified(false);
        m_initialText = InitialText::InlineReady;
        return;
    }
    // Paint a bounded, disabled excerpt while the worker builds the editable
    // block index. It never participates in save, undo, find or selection.
    if (!m_ownedText && m_source.hit.isEmpty() &&
        editor->property("logicalLineCount").toInt() >= 2000) {
        const int rows =
            qMax(1, qCeil((editor->window() ? editor->window()->height() : editor->height()) /
                          qMax(1., QFontMetricsF(target->textDocument()->defaultFont()).height())) +
                        2);
        auto prefix = QStringView(m_text).left(qMin<qsizetype>(m_text.size(), 16384));
        int remaining = rows;
        for (int i = 0; i < prefix.size(); ++i) {
            if (prefix[i] == u'\n' && --remaining == 0) {
                prefix = prefix.left(i);
                break;
            }
        }
        if (!prefix.isEmpty() && prefix.back().isHighSurrogate())
            prefix.chop(1);
        auto *preview = target->textDocument();
        UiFonts::installEditorFonts(preview, systemUserDataFamily());
        preview->setPlainText(prefix.toString());
        preview->setModified(false);
    }
    prepareInitialTextLayout();
}

void EntryViewDocument::prepareInitialTextLayout(QTextDocument *reusable) {
    const auto layout = initialTextLayout(m_initialTarget, m_initialEditor);
    const auto systemFamily = systemUserDataFamily();
    auto *gui = thread();
    entryWorker().start([guard = QPointer(this), current = m_current, text = m_text, layout, gui,
                         systemFamily,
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
            const bool virtualized = text.size() >= 10000 && text.count(u'\n') >= 2000;
            if (virtualized) {
                const bool windows = QGuiApplication::platformName() == "windows";
                document->setDocumentLayout(
                    new EntryTextLayout(document.get(), windows ? systemFamily : QString()));
            }
            document->setPlainText(text);
            if (virtualized) {
                // Qt 6.8 QQuickTextEdit::updateTotalLines visits every block on
                // handoff. Allocate empty layouts here while keeping line shaping
                // and glyph caching limited to requested paragraphs.
                const auto start = xdzip::editorTimeUs();
                for (auto block = document->begin(); block.isValid(); block = block.next()) {
                    if (!current->load())
                        return;
                    (void)block.layout();
                }
                xdzip::traceEditorStage(u"layout.blocks", xdzip::editorTimeUs() - start);
            } else {
                UiFonts::installEditorFonts(document.get(), systemFamily);
            }
            document->setUndoRedoEnabled(true);
        }
        if (!current->load())
            return;
        document->setModified(false);
        finishTextLayout(*document, *current, layout.height);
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
                auto *previous = guard->m_ownedText.data();
                installEditorDocument(target, editor, document);
                guard->m_ownedText = document;
                if (previous)
                    previous->deleteLater();
                observeEditorDocument(document, editor);
                guard->finishLoading(true, true);
            },
            Qt::QueuedConnection);
    });
}

bool EntryViewDocument::reflowText(qreal width) {
    // Short texts use Qt Quick's own document and follow the item width directly.
    if (!m_ownedText || !m_contentReady || m_paged || m_busy || m_reflowing || finding() ||
        !m_initialTarget || !m_initialEditor)
        return false;
    auto *editor = m_initialEditor.data();
    auto *document = m_initialTarget->textDocument();
    const qreal padding =
        editor->property("leftPadding").toReal() + editor->property("rightPadding").toReal();
    const qreal textWidth = std::max(1., width - padding);
    if (document->textWidth() == textWidth)
        return false;

    highlightCode(m_initialTarget, 0, 0, false, false);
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
    textReflowWorker().start(
        [guard = QPointer(this), current = m_current, textWidth, gui,
         height = (editor->window() ? editor->window()->height() : editor->height()),
         document = std::unique_ptr<QTextDocument>(document)]() mutable {
            document->moveToThread(QThread::currentThread());
            if (!current->load())
                return;
            document->setLayoutEnabled(false);
            document->setTextWidth(textWidth);
            finishTextLayout(*document, *current, height);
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
    if (m_remote)
        m_remote->deliver(this, m_message);
    emit changed();
    presentPendingWindow();
}

QStringList EntryViewDocument::encodings() const {
    return formats();
}
void EntryViewDocument::reopenText(int format) {
    if (imageView() || hexOnly() || !fileAvailable() || m_reflowing || m_busy || dirty() ||
        format < 0 || format >= formats().size())
        return;
    cancelFind();
    m_codeBlocks.clear();
    m_loading = true;
    m_message.clear();
    emit changed();
    load(format);
}

void EntryViewDocument::setOutputFormat(int format) {
    if (!writable() || m_busy || m_reflowing || format < 0 || format >= formats().size())
        return;
    m_output = format;
    m_message.clear();
    emit changed();
}

int EntryViewDocument::jumpToLine(QQuickTextDocument *document, qint64 line) {
    if ((!m_paged && (!document || !document->textDocument())) || line < 1 || line > INT_MAX ||
        imageView() || !contentReady() || loading() || m_reflowing || m_busy)
        return -1;
    cancelFind();
    if (m_paged) {
        // A long line can span several pages with the same first line number.
        // Look in the preceding page for the first character of that line.
        auto it =
            std::lower_bound(m_pages.cbegin(), m_pages.cend(), line,
                             [](const auto &page, qint64 value) { return page.second < value; });
        qsizetype index = std::max<qsizetype>(0, it - m_pages.cbegin() - 1);
        QFile file(m_file);
        if (!file.open(QIODevice::ReadOnly) || !file.seek(m_pages.at(index).first))
            return -1;
        auto text = decodePage(pageBytes(file, m_size, m_encoding), m_encoding);
        qint64 remaining = line - m_pages.at(index).second;
        qsizetype at = 0;
        while (remaining-- > 0) {
            at = text.indexOf(u'\n', at);
            if (at < 0)
                return -1;
            ++at;
        }
        if (at == text.size() && index + 1 < m_pages.size()) {
            ++index;
            text = decodePage(pageBytes(file, m_size, m_encoding), m_encoding);
            at = 0;
        }
        showPage(index, std::move(text));
        return int(at);
    }
    const auto block = document->textDocument()->findBlockByNumber(int(line - 1));
    return block.isValid() ? block.position() : -1;
}

bool EntryViewDocument::formatJson() {
    if (!writable() || m_busy || m_reflowing || !m_initialTarget)
        return false;
    auto *document = m_initialTarget->textDocument();
    auto original = document->toRawText().replace(QChar::ParagraphSeparator, u'\n');
    if (original.size() > 1024 * 1024 || !original.isValidUtf16()) {
        m_message = qtTrId("editor.jsonError");
        emit changed();
        return false;
    }
    const auto result = xdzip::reader::editor_json(original.toStdString());
    if (result.empty()) {
        m_message = qtTrId("editor.jsonError");
        emit changed();
        return false;
    }
    const auto pretty = QString::fromUtf8(result.data(), qsizetype(result.size()));
    m_message.clear();
    if (pretty != original) {
        cancelFind();
        QTextCursor cursor(document);
        cursor.beginEditBlock();
        cursor.select(QTextCursor::Document);
        cursor.insertText(pretty);
        cursor.endEditBlock();
        setDirty(document->isModified());
    }
    emit changed();
    return true;
}

QVariantList EntryViewDocument::compareDraft() const {
    if (!writable() || m_busy || m_reflowing || !m_initialTarget)
        return {};
    const auto after =
        m_initialTarget->textDocument()->toRawText().replace(QChar::ParagraphSeparator, u'\n');
    if (after == m_text)
        return {};

    // Skip complete, unchanged lines at both ends before bounding the comparison.
    qsizetype first = 0, left = m_text.size(), right = after.size();
    int line = 1;
    for (qsizetype i = 0; i < left && i < right && m_text.at(i) == after.at(i); ++i) {
        if (m_text.at(i) == u'\n') {
            first = i + 1;
            ++line;
        }
    }
    for (qsizetype i = left, j = right; i > first && j > first;) {
        if (m_text.at(--i) != after.at(--j))
            break;
        if (m_text.at(i) == u'\n') {
            left = i;
            right = j;
        }
    }
    constexpr int maxLines = 256;
    const auto lines = [&](const QString &text, qsizetype end) {
        QList<QStringView> result;
        qsizetype at = first;
        for (int i = 0; i <= maxLines; ++i) {
            const auto next = text.indexOf(u'\n', at);
            const auto last = next < 0 ? end : std::min(next, end);
            result.append(QStringView(text).sliced(at, last - at));
            if (last == end)
                break;
            at = last + 1;
        }
        return result;
    };
    const auto beforeLines = lines(m_text, left), afterLines = lines(after, right);
    const int n = std::min<int>(maxLines, beforeLines.size());
    const int m = std::min<int>(maxLines, afterLines.size());
    // Align unchanged lines between edits. Views refer to the two live snapshots.
    QVector<int> lengths((n + 1) * (m + 1));
    const auto common = [&](int i, int j) -> int & { return lengths[i * (m + 1) + j]; };
    for (int i = n - 1; i >= 0; --i)
        for (int j = m - 1; j >= 0; --j)
            common(i, j) = beforeLines[i] == afterLines[j]
                               ? 1 + common(i + 1, j + 1)
                               : std::max(common(i + 1, j), common(i, j + 1));
    QVariantList rows;
    const auto append = [&](const QString &kind, int number, QStringView value) {
        auto display = value.left(512).toString();
        if (value.size() > 512) {
            if (display.back().isHighSurrogate())
                display.chop(1);
            display += QChar(0x2026);
        }
        rows.append(QVariantMap{{"kind", kind}, {"number", number}, {"text", display}});
    };
    for (int i = 0, j = 0; i < n || j < m;) {
        if (i < n && j < m && beforeLines[i] == afterLines[j]) {
            append(QStringLiteral("same"), line + j, afterLines[j]);
            ++i;
            ++j;
        } else if (j == m || (i < n && common(i + 1, j) >= common(i, j + 1))) {
            append(QStringLiteral("remove"), line + i, beforeLines[i]);
            ++i;
        } else {
            append(QStringLiteral("add"), line + j, afterLines[j]);
            ++j;
        }
    }
    if (beforeLines.size() > n || afterLines.size() > m)
        append(QStringLiteral("gap"), 0, u"…");
    return rows;
}

constexpr qint64 HexBytes = 4096;
void EntryViewDocument::cancelScan() {
    if (!m_scan)
        return;
    m_scan->store(false);
    m_scan.reset();
    emit scanningChanged();
}

void EntryViewDocument::restorePage(int page) {
    cancelScan();
    cancelFind();
    if (!m_paged || page < 0 || page >= m_pages.size() || page == m_page)
        return;
    QFile file(m_file);
    if (file.open(QIODevice::ReadOnly) && file.seek(m_pages.at(page).first))
        showPage(page, decodePage(pageBytes(file, m_size, m_encoding), m_encoding));
}

namespace {
struct TimeResult {
    QVector<QPair<int, int>> bounds;
    int page = -1, position = -1;
};
// Keep a time-of-day range per decoded page. Overlap covers a split ISO prefix
// and clock. No ordering assumption: repeated times resolve to the first hit.
TimeResult scanClock(const QString &path, qint64 size, int format, int pages, QString text,
                     const QString &date, int wanted, TimeResult result,
                     const std::atomic_bool &running,
                     const QVector<QPair<qint64, qint64>> &offsets) {
    QFile file(path);
    if (pages && !file.open(QIODevice::ReadOnly))
        return result;
    result.bounds.resize(std::max(1, pages), {-1, -1});
    const QRegularExpression pattern(
        QStringLiteral(R"((?<!\d)([01]\d|2[0-3]):([0-5]\d):([0-5]\d)(?!\d))"));
    QString tail;
    for (int page = 0; page < std::max(1, pages) && running.load(); ++page) {
        auto &range = result.bounds[page];
        const auto skip = [wanted](const auto &entry) {
            return entry.first >= 0 && (wanted < entry.first || wanted > entry.second);
        };
        // A skipped page may still supply the prefix for the next match.
        if (skip(range) && (page + 1 >= pages || skip(result.bounds.at(page + 1)))) {
            tail.clear();
            continue;
        }
        if (pages) {
            if (!file.seek(offsets.at(page).first))
                return result;
            text = decodePage(pageBytes(file, size, format), format);
        }
        if (skip(range)) {
            tail = text.right(24);
            continue;
        }
        const int prefix = int(tail.size());
        const auto part = tail + text;
        auto matches = pattern.globalMatch(part);
        int low = 86400, high = -1;
        while (running.load() && matches.hasNext()) {
            const auto m = matches.next();
            const int at = int(m.capturedStart());
            if ((prefix && at == 0) || m.capturedEnd() < prefix ||
                (page + 1 < pages && m.capturedEnd() == part.size()))
                continue;
            const int clock = m.capturedView(1).toInt() * 3600 + m.capturedView(2).toInt() * 60 +
                              m.capturedView(3).toInt();
            low = std::min(low, clock);
            high = std::max(high, clock);
            if (clock != wanted)
                continue;
            if (!date.isEmpty() && (at < 11 || QStringView(part).mid(at - 11, 10) != date ||
                                    (part.at(at - 1) != u'T' && part.at(at - 1) != u' ')))
                continue;
            result.page = page;
            result.position = at - prefix;
            if (result.position < 0) {
                --result.page;
                if (result.page < 0 || !file.seek(offsets.at(result.page).first))
                    return result;
                result.position += int(decodePage(pageBytes(file, size, format), format).size());
            }
            return result;
        }
        if (running.load())
            range = {low, high};
        tail = part.right(24);
    }
    return result;
}
} // namespace
void EntryViewDocument::seekTime(QQuickTextDocument *target, const QString &query) {
    cancelScan();
    const auto key = query.trimmed();
    const auto clock = QTime::fromString(key.right(8), QStringLiteral("HH:mm:ss"));
    const auto date = key.size() == 19 ? key.left(10) : QString{};
    if (!clock.isValid() ||
        (key.size() != 8 && (date.isEmpty() || !QDate::fromString(date, Qt::ISODate).isValid() ||
                             (key.at(10) != u'T' && key.at(10) != u' '))) ||
        !contentReady() || imageView() || hexOnly() ||
        (!m_paged && (!target || !target->textDocument()))) {
        emit timeFound(-1);
        return;
    }
    cancelFind();
    ++m_pageRequest;
    const auto request = m_scan = std::make_shared<std::atomic_bool>(true);
    emit scanningChanged();
    const auto current = m_paged ? QString{} : target->textDocument()->toPlainText();
    xdzip::runForUi(
        this,
        [request, path = m_file, size = m_size, format = m_encoding, pages = m_pages, current, date,
         wanted = clock.msecsSinceStartOfDay() / 1000, bounds = m_timeBounds] {
            return scanClock(path, size, format, int(pages.size()), current, date, wanted, {bounds},
                             *request, pages);
        },
        [this, request](TimeResult result) {
            if (m_scan != request)
                return;
            cancelScan();
            if (m_paged)
                m_timeBounds = std::move(result.bounds);
            if (result.page >= 0)
                restorePage(result.page);
            emit timeFound(result.position);
        });
}

void EntryViewDocument::findBytes(const QString &query, qint64 from) {
    cancelScan();
    auto digits = query;
    digits.remove(QRegularExpression(QStringLiteral("\\s+")));
    const auto bytes = QByteArray::fromHex(digits.toLatin1());
    if (!fileAvailable() || imageView() || bytes.isEmpty() || bytes.size() > 4096 ||
        bytes.size() * 2 != digits.size() || from < 0 || from > m_size) {
        emit bytesFound(-1, 0);
        return;
    }
    const auto request = m_scan = std::make_shared<std::atomic_bool>(true);
    emit scanningChanged();
    xdzip::runForUi(
        this,
        [request, path = m_file, size = m_size, bytes, from]() -> qint64 {
            QFile file(path);
            if (!file.open(QIODevice::ReadOnly))
                return -1;
            for (int pass = 0; pass < (from ? 2 : 1); ++pass) {
                const auto limit = pass ? std::min<qint64>(size, from + bytes.size() - 1) : size;
                if (!file.seek(pass ? 0 : from))
                    return -1;
                QByteArray carry;
                while (request->load() && file.pos() < limit) {
                    const auto base = file.pos() - carry.size();
                    auto chunk = file.read(std::min<qint64>(256 * 1024, limit - file.pos()));
                    if (chunk.isEmpty())
                        return -1;
                    carry += chunk;
                    const auto hit = carry.indexOf(bytes);
                    if (hit >= 0)
                        return base + hit;
                    carry = carry.right(bytes.size() - 1);
                }
            }
            return -1;
        },
        [this, request, length = int(bytes.size())](qint64 offset) {
            if (m_scan != request)
                return;
            cancelScan();
            emit bytesFound(offset, length);
        });
}

namespace {
// Each full row has an address, two spaces, 49 hex columns, 16 ASCII columns
// and a newline. The short final row has no padding in its ASCII column.
struct HexRow {
    explicit HexRow(qint64 size)
        : digits(std::max(8, int(QString::number(std::max<qint64>(0, size - 1), 16).size()))) {}
    int digits;
    int first = digits + 2, ascii = first + 49, width = ascii + 17;
};
} // namespace
QVariantMap EntryViewDocument::inspectBytes(const QString &offset, int length) const {
    const auto raw = offset.trimmed();
    const bool hex = raw.startsWith("0x", Qt::CaseInsensitive);
    bool ok = false;
    const auto at = raw.toLongLong(&ok, hex ? 16 : 10);
    if (!ok || at < 0 || at >= m_size || length < 1 || length > HexBytes || !fileAvailable() ||
        imageView())
        return {};
    QFile file(m_file);
    if (!file.open(QIODevice::ReadOnly) || !file.seek(at))
        return {};
    const auto bytes = file.read(length);
    if (bytes.size() != length)
        return {};
    const int local = int(at % HexBytes);
    const HexRow row(m_size);
    const auto cursor = [row](int i) { return (i / 16) * row.width + row.first + (i % 16) * 3; };
    const int visible = std::min(int(HexBytes) - local, length);
    QVariantMap result{{"offset", at},
                       {"length", length},
                       {"page", at / HexBytes},
                       {"start", cursor(local)},
                       {"end", cursor(local + visible - 1) + 2},
                       {"hex", QString::fromLatin1(bytes.toHex(' ').toUpper())}};
    if (length <= 8) {
        quint64 little = 0, big = 0;
        for (int i = 0; i < length; ++i) {
            const quint64 byte = quint8(bytes.at(i));
            big = (big << 8) | byte;
            little |= byte << (8 * i);
        }
        result.insert("little", QString::number(little));
        result.insert("big", QString::number(big));
    }
    return result;
}

QVariantMap EntryViewDocument::hexSelection(qint64 page, int start, int end) const {
    const HexRow row(m_size);
    if (start < 0 || end <= start || end > row.width * 256 || page < 0 || page >= hexPages())
        return {};
    const bool ascii = start % row.width >= row.ascii;
    const int base = ascii ? row.ascii : row.first, step = ascii ? 1 : 3;
    int first = -1, last = -1;
    for (int i = start / row.width * 16;
         i < HexBytes && i / 16 <= end / row.width && page * HexBytes + i < m_size; ++i) {
        const int pos = i / 16 * row.width + base + i % 16 * step;
        if (pos >= end || pos + (ascii ? 1 : 2) <= start)
            continue;
        if (first < 0)
            first = i;
        last = i;
    }
    if (first < 0)
        return {};
    return inspectBytes(QString::number(page * HexBytes + first), last - first + 1);
}
void EntryViewDocument::copyBytes(const QString &offset, int length) const {
    const auto hex = inspectBytes(offset, length).value("hex").toString();
    if (!hex.isEmpty())
        QGuiApplication::clipboard()->setText(hex);
}

qint64 EntryViewDocument::hexPages() const {
    return std::max<qint64>(1, (m_size + HexBytes - 1) / HexBytes);
}
QString EntryViewDocument::hexPage(qint64 page) const {
    if (!fileAvailable() || imageView() || page < 0 || page >= hexPages())
        return {};
    QFile file(m_file);
    if (!file.open(QIODevice::ReadOnly) || !file.seek(page * HexBytes))
        return qtTrId("entryView.readFailed");
    const auto bytes = file.read(HexBytes);
    const HexRow columns(m_size);
    QString result;
    for (int i = 0; i < bytes.size(); i += 16) {
        const auto row = bytes.mid(i, 16);
        result += QString::number(page * HexBytes + i, 16)
                      .toUpper()
                      .rightJustified(columns.digits, u'0') +
                  QStringLiteral("  ");
        result += QString::fromLatin1(row.toHex(' ').toUpper()).leftJustified(49);
        for (const auto c : row)
            result += c >= 32 && c <= 126 ? QChar::fromLatin1(c) : u'.';
        result += u'\n';
    }
    return result;
}

void EntryViewDocument::setKeywords(const QString &text) {
    m_keywords.clear();
    for (const auto &part : text.left(512).split(u';', Qt::SkipEmptyParts)) {
        const auto word = part.trimmed();
        if (!word.isEmpty() && word.size() <= 64 && !m_keywords.contains(word, Qt::CaseInsensitive))
            m_keywords.append(word);
        if (m_keywords.size() == 8)
            break;
    }
}

void EntryViewDocument::highlightCode(QQuickTextDocument *target, int first, int last, bool enabled,
                                      bool dark) {
    if (!target || !target->textDocument() || m_updatingFindHighlight || m_reflowing || m_loading)
        return;
    auto *document = target->textDocument();
    const QScopedValueRollback guard(m_updatingFindHighlight, true);
    constexpr int syntax = QTextFormat::UserProperty + 1;
    // Use transient layout ranges, like find highlights. No HTML, font changes,
    // extra undo records or processing the rest of a paged file.
    static const QRegularExpression tokens(QStringLiteral(
        R"code((//[^\n]*|#[^\n]*)|("(?:\\.|[^"\\])*+"|'(?:\\.|[^'\\])*+')|(\b(?:true|false|null|None|True|False|const|let|var|fn|def|function|class|struct|public|private|return|if|else|for|while|import|from|export|async|await|match|use|int|void|bool|string|auto|new|switch|case|break|continue|try|catch|throw)\b)|(\b\d+(?:\.\d+)?\b))code"));
    const QColor colors[] = {
        QColor(dark ? "#91A1B7" : "#64748B"), QColor(dark ? "#7DD9B4" : "#11704E"),
        QColor(dark ? "#CEABFF" : "#7943AA"), QColor(dark ? "#FFB879" : "#A14C10")};
    QMap<int, QTextBlock> blocks;
    for (const auto &anchor : std::as_const(m_codeBlocks)) {
        if (!anchor.isNull() && anchor.document() == document)
            blocks.insert(anchor.block().position(), anchor.block());
    }
    m_codeBlocks.clear();
    if (enabled || !m_keywords.isEmpty())
        for (auto b = document->findBlock(first); b.isValid() && b.position() <= last; b = b.next())
            blocks.insert(b.position(), b);
    QList<QTextBlock> changed;
    for (const auto &block : std::as_const(blocks)) {
        auto *layout = block.layout();
        auto formats = layout->formats();
        formats.removeIf([](const auto &range) { return range.format.hasProperty(syntax); });
        if (enabled && block.position() <= last && block.position() + block.length() > first &&
            block.length() <= 16384 && layout->preeditAreaText().isEmpty()) {
            auto it = tokens.globalMatch(block.text());
            int count = 0;
            while (it.hasNext() && count++ < 2048) {
                const auto match = it.next();
                QTextCharFormat style;
                style.setForeground(colors[match.lastCapturedIndex() - 1]);
                style.setProperty(syntax, true);
                formats.append({int(match.capturedStart()), int(match.capturedLength()), style});
            }
            if (count)
                m_codeBlocks.append(QTextCursor(block));
        }
        if (!m_keywords.isEmpty() && block.position() <= last &&
            block.position() + block.length() > first && layout->preeditAreaText().isEmpty()) {
            const QString body = block.text();
            const int start = std::max(0, first - block.position() - 64);
            const auto segment =
                QStringView(body).mid(start, std::min(65536, last - block.position() - start + 65));
            QString prefix, suffix;
            if (m_paged && !block.position() && start == 0 && m_page > 0)
                prefix = m_pageEdges.at(m_page - 1).second;
            if (m_paged && block == document->lastBlock() &&
                start + segment.size() == body.size() && m_page + 1 < m_pageEdges.size())
                suffix = m_pageEdges.at(m_page + 1).first;
            QString window = prefix;
            window.append(segment).append(suffix);
            int count = 0;
            for (int i = 0; i < m_keywords.size(); ++i) {
                const auto &word = m_keywords.at(i);
                QTextCharFormat style;
                style.setProperty(syntax, true);
                style.setBackground(
                    QColor::fromHsv((45 + 113 * i) % 360, dark ? 148 : 78, dark ? 102 : 255));
                for (qsizetype at = 0;
                     count < 2048 && (at = window.indexOf(word, at, Qt::CaseInsensitive)) >= 0;
                     at += word.size()) {
                    const auto left = std::max<qsizetype>(0, at - prefix.size());
                    const auto right = std::min(segment.size(), at - prefix.size() + word.size());
                    if (left >= right)
                        continue;
                    formats.append({start + int(left), int(right - left), style});
                    ++count;
                }
            }
            if (count)
                m_codeBlocks.append(QTextCursor(block));
        }
        if (formats != layout->formats()) {
            layout->setFormats(formats);
            changed.append(block);
        }
    }
    repaintFindBlocks(document, changed);
}

QString EntryViewDocument::encoding() const {
    return formats().at(m_output);
}
QString EntryViewDocument::undoNotice() const {
    if (m_client)
        return m_undoNotice.isEmpty() ? qtTrId("editing.undoUnavailable") : m_undoNotice;
    return BrowserController::undoNoticeForArchive(m_source.archive);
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
    if (documentKind() == "pdf")
        return {};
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
    return writable() && dirty() && !m_loading && !m_busy && !m_reflowing &&
           (m_client ? m_writeAllowed : m_reader && m_reader->canWriteEntry(m_source.session));
}
void EntryViewDocument::setDirty(bool dirty) {
    if (writable() && m_dirty != dirty) {
        m_dirty = dirty;
        emit changed();
    }
}
namespace {
struct DraftResult {
    std::unique_ptr<QTemporaryFile> file;
    QString error;
};

DraftResult encodeDraft(const QString &text, int newline, int output, const QString &directory) {
    auto normalized = text;
    normalized.replace(QChar::ParagraphSeparator, u'\n');
    if (newline == CrLf)
        normalized.replace(QStringLiteral("\n"), QStringLiteral("\r\n"));
    else if (newline == Cr)
        normalized.replace(u'\n', u'\r');
    if (!normalized.isValidUtf16()) {
        return {nullptr, qtTrId("editor.loss")};
    }
    QStringEncoder encoder(decoderFor(output), bomBytes(output) ? QStringConverter::Flag::WriteBom
                                                                : QStringConverter::Flag::Default);
    auto bytes =
        legacy(output) ? encodeLegacy(normalized, output) : QByteArray(encoder(normalized));
    if (encoder.hasError() || (legacy(output) && !normalized.isEmpty() && bytes.isEmpty())) {
        return {nullptr, qtTrId("editor.loss")};
    }
    if (bytes.size() > EditableBytes) {
        return {nullptr, qtTrId("entryView.large")};
    }
    auto draft = std::make_unique<QTemporaryFile>(directory + QStringLiteral("/xdzip-text-XXXXXX"));
    const bool written = draft->open() && draft->write(bytes) == bytes.size() && draft->flush();
    bytes.fill('\0');
    if (!written) {
        return {nullptr, qtTrId("entryView.writeFailed")};
    }
    draft->close();
    return {std::move(draft), {}};
}
} // namespace

bool EntryViewDocument::prepareDraft(const QString &target) {
    auto *document = m_initialTarget ? m_initialTarget->textDocument() : nullptr;
    if (!document || m_busy)
        return false;
    // Snapshot on the owner thread. toPlainText() would fold NBSP and U+2028.
    const auto text = document->toRawText();
    if (text.size() > EditableBytes) {
        m_message = qtTrId("entryView.large");
        emit changed();
        return false;
    }
    const auto revision = document->revision();
    m_busy = true;
    m_message.clear();
    emit changed();
    entryWorker().start([guard = QPointer(this), current = m_current, text, target,
                         newline = m_newline, output = m_output, revision, gui = thread(),
                         directory = m_client ? m_workspacePath : QDir::tempPath()] {
        if (!current->load())
            return;
        auto result = encodeDraft(text, newline, output, directory);
        if (!current->load())
            return;
        // The closed file auto-removes on failure or abandonment. Transfer ownership
        // to the GUI thread before handing it to the existing archive transaction.
        if (result.file)
            result.file->moveToThread(gui);
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [guard, current, result = std::move(result), target, output, revision]() mutable {
                if (!guard || !current->load())
                    return;
                const auto *editor =
                    guard->m_initialTarget ? guard->m_initialTarget->textDocument() : nullptr;
                if (!result.file || !editor || editor->revision() != revision ||
                    guard->m_output != output) {
                    guard->taskFinished(target.isEmpty(), false,
                                        result.error.isEmpty() ? qtTrId("entryView.sourceChanged")
                                                               : result.error);
                    return;
                }
                guard->m_draft = std::move(result.file);
                if (guard->m_client)
                    guard->m_client->write(guard, target);
                else
                    guard->m_reader->writeEntryDocument(guard, target, !target.isEmpty());
            },
            Qt::QueuedConnection);
    });
    return true;
}
bool EntryViewDocument::save() {
    return canSave() && prepareDraft({});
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
    const auto target = dialog.selectedFiles().constFirst();
    if (dirty())
        prepareDraft(target);
    else if (m_client)
        m_client->write(this, target);
    else
        m_reader->writeEntryDocument(this, target, true);
}
void EntryViewDocument::openAssociated() {
    if (!fileAvailable())
        return;
    if (m_client) {
        m_client->associated(this);
        return;
    }
    if (!m_reader->openEntryWithSystem(m_source.session, m_source.entry, m_expectedIdentity)) {
        m_message = qtTrId("entryView.sourceChanged");
        emit changed();
    }
}
void EntryViewDocument::showPage(qsizetype index, QString text) {
    ++m_pageRequest;
    m_page = index;
    m_text = std::move(text);
    emit pageChanged();
}
void EntryViewDocument::readPage(qsizetype index) {
    const auto request = ++m_pageRequest;
    xdzip::runForUi(
        this,
        [path = m_file, offset = m_pages.at(index).first, size = m_size,
         encoding = m_encoding]() -> std::optional<QString> {
            QFile file(path);
            if (!file.open(QIODevice::ReadOnly) || !file.seek(offset))
                return std::nullopt;
            return decodePage(pageBytes(file, size, encoding), encoding);
        },
        [this, request, index](std::optional<QString> text) {
            if (request != m_pageRequest || !m_current->load())
                return;
            if (!text) {
                m_message = qtTrId("entryView.readFailed");
                emit changed();
                return;
            }
            showPage(index, std::move(*text));
        });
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

QVariantMap EntryViewDocument::pdfMatch() const {
    if (!m_find || m_find->index < 1 || documentKind() != "pdf")
        return {};
    const auto ordinal = m_find->index - 1;
    return {{"page", int(pageForMatch(m_find->pages, m_find->index))},
            {"offset", m_find->matches.at(ordinal)},
            {"length", m_find->length(ordinal)}};
}

void EntryViewDocument::startPdfFind(const QVariantList &pages, const QString &query, bool regex,
                                     bool caseSensitive, bool wholeWord) {
    if (documentKind() != "pdf")
        return;
    cancelFind();
    if (query.isEmpty() || pages.isEmpty())
        return;
    m_find = std::make_unique<FindState>();
    const auto pattern = makeFindPattern(query, regex, caseSensitive, wholeWord);
    if (!pattern || query.size() > FindQueryLimit) {
        reportFindFailure();
        return;
    }
    m_find->pattern = *pattern;
    emit findChanged();
    // PDF page boundaries are hard breaks. Keep offsets in page-local UTF-16 units
    // so the plain-text view can select a hit without constructing an editable draft.
    findWorker().start(
        [guard = QPointer(this), request = m_find->request, pages, pattern = *pattern] {
            QList<FindPageIndex> ends;
            QList<int> offsets;
            Captures groups;
            for (const auto &page : pages) {
                if (!request->load())
                    return;
                const auto text = page.toMap().value("text").toString();
                if (pattern.regex) {
                    FindPageText result;
                    if (!collectRegex(result, pattern, text, {}, *request))
                        break;
                    groups.stride = 1;
                    for (int i = 0; i < result.groups.ranges.size(); i += result.groups.stride)
                        groups.ranges.append(result.groups.ranges.at(i));
                    offsets.append(result.matches);
                } else {
                    offsets.append(matchOffsets(text, pattern, 0, int(text.size()), {}, *request));
                }
                if (offsets.size() > 100000)
                    break;
                ends.append(FindPageIndex{offsets.size()});
            }
            QMetaObject::invokeMethod(QCoreApplication::instance(),
                                      [guard, request, valid = ends.size() == pages.size(),
                                       ends = std::move(ends), offsets = std::move(offsets),
                                       groups = std::move(groups)]() mutable {
                                          if (!guard || !request->load())
                                              return;
                                          if (!valid) {
                                              guard->reportFindFailure();
                                              return;
                                          }
                                          auto &state = *guard->m_find;
                                          state.pages = std::move(ends);
                                          state.matches = std::move(offsets);
                                          state.groups = std::move(groups);
                                          state.index = state.matches.isEmpty() ? 0 : 1;
                                          state.pending = false;
                                          emit guard->findChanged();
                                      });
        });
}

void EntryViewDocument::startFind(QQuickTextDocument *document, const QString &query, int position,
                                  const QColor &highlight, bool regex, bool caseSensitive,
                                  bool wholeWord) {
    ++m_pageRequest;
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
    const auto compiled = makeFindPattern(query, regex, caseSensitive, wholeWord);
    if (!compiled) {
        reportFindFailure();
        return;
    }
    m_find->pattern = *compiled;
    const auto &pattern = m_find->pattern;
    m_find->color = highlight;
    emit findChanged();
    const auto text = m_find->searchedText;
    const auto pages = m_paged ? m_pages : QVector<QPair<qint64, qint64>>{};
    findWorker().start([guard = QPointer(this), request = m_find->request, path = m_file, pages,
                        first = m_page, size = m_size, format = m_encoding, pattern, text, position,
                        workspace = m_source.workspace] {
        auto result = scanFind(path, pages, size, format, text, pattern, first, position, *request);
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
                state.groups = std::move(result->text.groups);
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
                        pattern = m_find->pattern, pageIndex = m_find->pages.at(page),
                        workspace = m_source.workspace] {
        QFile file(path);
        auto result = file.open(QIODevice::ReadOnly)
                          ? matchPage(file, offset, size, format, pattern, pageIndex.skip,
                                      pageIndex.previousWord, *request)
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
                guard->m_find->groups = std::move(result->groups);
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
        emit matchFound(m_find->matches.at(index - before - 1), m_find->length(index - before - 1));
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
    const auto end = m_find->matches.cend();
    auto match = std::lower_bound(m_find->matches.cbegin(), end, m_findViewportFirst);
    if (match != m_find->matches.cbegin())
        --match;
    for (auto block = firstBlock; block.isValid() && !(lastBlock < block); block = block.next()) {
        const int start = block.position();
        const int stop = start + block.length() - 1;
        QList<QTextLayout::FormatRange> formats;
        while (match != end && *match < stop && *match <= m_findViewportLast) {
            const int finish = *match + m_find->length(match - m_find->matches.cbegin());
            const int begin = std::max(start, *match);
            if (finish > begin)
                formats.append({begin - start, std::min(stop, finish) - begin, format});
            if (finish > stop)
                break;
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
    if (documentKind() == "pdf") {
        m_find->index = index;
        emit findChanged();
        return;
    }
    const qsizetype page = pageForMatch(m_find->pages, index);
    if (page != m_page) {
        readFindPage(page, index);
        return;
    }
    m_find->index = index;
    emit findChanged();
    emit matchFound(m_find->matches.at(index - before - 1), m_find->length(index - before - 1));
}

int EntryViewDocument::replaceMatches(const QString &replacement, bool all, bool preserveCase) {
    if (!writable() || m_busy || !m_find || finding() || findFailed() || !m_find->editor ||
        m_find->index < 1)
        return -1;
    auto *editor = m_find->editor.data();
    const auto text = editor->toRawText();
    if (text != m_find->searchedText)
        return -1;
    const int position = m_find->matches.at(m_find->index - 1);
    const auto &groups = m_find->groups;
    const auto adjusted = [&](qsizetype match, QString value) {
        return preserveCase
                   ? preserveReplacementCase(
                         QStringView(text).sliced(m_find->matches.at(match), m_find->length(match)),
                         std::move(value))
                   : value;
    };
    const auto appendReplacement = [&](QString &draft, qsizetype match) {
        if (!groups.stride) {
            draft += adjusted(match, replacement);
            return draft.size() <= EditableBytes;
        }
        const qsizetype start = draft.size();
        bool usesCapture = false;
        for (qsizetype i = 0; i < replacement.size(); ++i) {
            const QChar c = replacement.at(i);
            if (c == u'$' && i + 1 < replacement.size() && replacement.at(i + 1) == u'$') {
                ++i;
                draft += c;
            } else if (c == u'$' && i + 1 < replacement.size() && replacement.at(i + 1).isDigit()) {
                int capture = replacement.at(++i).digitValue();
                if (i + 1 < replacement.size() && replacement.at(i + 1).isDigit())
                    capture = capture * 10 + replacement.at(++i).digitValue();
                if (capture >= groups.stride)
                    return false;
                usesCapture = true;
                const auto [offset, length] = groups.ranges.at(match * groups.stride + capture);
                if (offset >= 0)
                    draft += QStringView(text).sliced(offset, length);
            } else
                draft += c;
            if (draft.size() > EditableBytes)
                return false;
        }
        if (preserveCase && !usesCapture) {
            const auto value = adjusted(match, draft.sliced(start));
            draft.truncate(start);
            draft += value;
        }
        return draft.size() <= EditableBytes;
    };
    const auto fail = [this] {
        m_message = qtTrId("editor.replaceError");
        emit changed();
        return -1;
    };
    const int length = m_find->length(m_find->index - 1);
    QTextCursor cursor(editor);
    QString draft;
    if (all) {
        qsizetype from = 0;
        for (qsizetype i = 0; i < m_find->matches.size(); ++i) {
            const int match = m_find->matches.at(i);
            if (match < from)
                return fail();
            draft += QStringView(text).sliced(from, match - from);
            if (!appendReplacement(draft, i))
                return fail();
            from = match + m_find->length(i);
        }
        draft += QStringView(text).sliced(from);
        cursor.select(QTextCursor::Document);
    } else {
        if (!appendReplacement(draft, m_find->index - 1))
            return fail();
        cursor.setPosition(position);
        cursor.setPosition(position + length, QTextCursor::KeepAnchor);
    }
    const qsizetype newSize = all ? draft.size() : text.size() - length + draft.size();
    if (newSize > EditableBytes)
        return fail();
    if (all ? draft == text : QStringView(text).sliced(position, length) == draft)
        return all ? position : position + int(draft.size());
    cancelFind();
    cursor.beginEditBlock();
    cursor.insertText(draft);
    cursor.endEditBlock();
    setDirty(editor->isModified());
    return all ? int(std::min<qsizetype>(position, newSize)) : position + int(draft.size());
}
qint64 EntryViewDocument::firstLineNumber() const {
    return m_paged ? m_pages.at(m_page).second : 1;
}

qreal EntryViewDocument::layoutViewport(QQuickTextDocument *target, qreal top, qreal bottom) {
    if (!target || !target->textDocument() || m_reflowing)
        return 0;
    auto *layout = dynamic_cast<EntryTextLayout *>(target->textDocument()->documentLayout());
    return layout ? layout->viewport(top, bottom) : 0;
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
    if (m_remote) {
        if (save && succeeded) {
            m_file = m_remoteDraft;
            m_dirty = false;
            m_rebind = replacement != 0;
            if (m_rebind) {
                m_source.entry = QString::number(replacement);
                m_expectedIdentity = identity;
            }
        }
        m_remoteDraft.clear();
        m_writing = false;
        m_remote->written(this, save, succeeded, error);
        return;
    }
    if (save && succeeded) {
        m_file = m_draft->fileName();
        m_savedCopy = std::move(m_draft);
        m_size = QFileInfo(m_file).size();
        m_encoding = m_output;
        if (m_initialTarget && m_initialTarget->textDocument())
            m_text = m_initialTarget->textDocument()->toRawText().replace(QChar::ParagraphSeparator,
                                                                          u'\n');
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
QString EntryViewDocument::documentKind() const {
    if (hexOnly() || imageView())
        return {};
    const auto suffix = QFileInfo(filename()).suffix().toLower();
    static const QStringList kinds{"pdf", "md", "markdown", "csv", "tsv", "json", "xml"};
    return kinds.contains(suffix) ? suffix : QString{};
}
bool EntryViewDocument::requestInlineImage(const QString &relative) {
    if (!canNavigateImages() || m_pendingPage || relative.contains(':') ||
        relative.contains('\\') || relative.startsWith('/') || relative.split('/').contains(".."))
        return false;
    const QString path = m_source.path.left(m_source.path.lastIndexOf('/') + 1) + relative;
    int match = -1;
    for (int i = 0; i < m_sequence.size(); ++i) {
        if (m_sequence.at(i).path != path)
            continue;
        if (match >= 0 || m_sequence.at(i).encrypted)
            return false;
        match = i;
    }
    if (match < 0)
        return false;
    m_inlinePath = relative;
    requestImage(match, ReaderPagePreviewSide);
    return true;
}
bool EntryViewDocument::pinReference(bool pin) {
    if (pin && (m_image.isNull() || m_imagePending || !canNavigateImages() ||
                m_image.sizeInBytes() > ImageCacheBytes - residentImages)) {
        m_message = qtTrId("preview.imageBusy");
        emit changed();
        return false;
    }
    residentImages -= m_reference.sizeInBytes();
    m_reference = pin ? m_image : QImage{};
    residentImages += m_reference.sizeInBytes();
    emit referenceChanged();
    return true;
}

namespace {
QString comicPath() {
    return QFileInfo(uiSettingsPath()).dir().filePath("reading.ini");
}
bool recordingAllowed() {
    QSettings settings(uiSettingsPath(), QSettings::IniFormat);
    settings.sync();
    return !settings.value("privacy/enabled", false).toBool() &&
           settings.value("privacy/recentEnabled", true).toBool() &&
           settings.status() == QSettings::NoError;
}
QString readingHash(const QString &input) {
    return QString::fromLatin1(
        QCryptographicHash::hash(input.toUtf8(), QCryptographicHash::Sha256).toHex());
}
} // namespace

// Only the archive owner has the canonical source. The viewer receives an
// opaque key, never a new filesystem capability or the source path.
void EntryViewDocument::identifyReadingSource() {
    if (m_auxiliary || hexOnly())
        return;
    const QFileInfo file(m_source.archive);
    const auto path = file.canonicalFilePath();
    if (path.isEmpty() || !file.isFile())
        return;
    if (m_source.text && documentKind() != "pdf") {
        m_textKey = readingHash(path + QChar::Null + QString::number(file.size()) + u'/' +
                                QString::number(file.lastModified().toMSecsSinceEpoch()) +
                                QChar::Null + m_archiveIdentities.join(u'/') + QChar::Null +
                                m_source.entry + QChar::Null + m_source.path);
    }
    if (imageCount() < 2 || !m_source.archive.endsWith(".cbz", Qt::CaseInsensitive))
        return;
    m_comicKey = readingHash(path + QChar::Null + QString::number(file.size()) + u'/' +
                             QString::number(file.lastModified().toMSecsSinceEpoch()) + u'/' +
                             QString::number(imageCount()) + u'/' + m_archiveIdentities.join(u'/'));
}

QVariantMap EntryViewDocument::resumeComic() {
    if (!comic() || !recordingAllowed())
        return {};
    QSettings records(comicPath(), QSettings::IniFormat);
    records.sync();
    m_rememberComic = records.value("enabled", false).toBool();
    emit changed();
    if (!m_rememberComic || m_imageIndex != 0)
        return {};
    const auto state = records.value("books/" + m_comicKey).toMap();
    const auto index = state.value("page", -1).toInt();
    const auto zoom = state.value("zoom").toDouble();
    const auto mode = state.value("layout", -1).toInt();
    if (index < 0 || index >= imageCount() || m_sequence.at(index).encrypted ||
        readingHash(pageName(index)) != state.value("identity").toString() ||
        !(zoom >= 0.025 && zoom <= 8) || mode < 0 || mode > 2)
        return {};
    return state;
}

bool EntryViewDocument::comicPreference(bool enabled, bool clear) {
    return comic() && readingPreference(false, enabled, clear);
}
bool EntryViewDocument::textPreference(bool enabled, bool clear) {
    return !m_textKey.isEmpty() && readingPreference(true, enabled, clear);
}
QVariantMap EntryViewDocument::resumeText() {
    if (m_textKey.isEmpty() || !recordingAllowed() || QFileInfo(comicPath()).isSymLink())
        return {};
    QSettings records(comicPath(), QSettings::IniFormat);
    records.sync();
    m_rememberText = records.value("textEnabled", false).toBool();
    m_textEpoch = records.value("textEpoch").toString();
    emit changed();
    if (!m_rememberText)
        return {};
    const auto state = records.value("texts/" + m_textKey).toMap();
    const int page = state.value("page", -1).toInt();
    if (page < 0 || (page && (!paged() || page >= m_pages.size())) ||
        state.value("encoding", -1).toInt() != int(m_encoding))
        return {};
    return state;
}
void EntryViewDocument::saveText(int cursor, int anchor, double inset, bool wrap) {
    if (!m_rememberText || m_textKey.isEmpty() || !contentReady() || dirty() || m_busy ||
        cursor < 0 || anchor < 0 || !qIsFinite(inset))
        return;
    storeReading(true, {{"page", textPage()},
                        {"cursor", cursor},
                        {"anchor", anchor},
                        {"inset", inset},
                        {"wrap", wrap},
                        {"encoding", int(m_encoding)}});
}
bool EntryViewDocument::readingPreference(bool text, bool enabled, bool clear) {
    const QString setting = text ? "textEnabled" : "enabled";
    const auto failure = [this] {
        m_message = qtTrId("ui.c43b29d7cbdf");
        emit changed();
        return false;
    };
    const auto path = comicPath();
    QLockFile lock(path + ".gate");
    if (!QDir().mkpath(QFileInfo(path).absolutePath()) || !lock.tryLock(0) ||
        QFileInfo(path).isSymLink())
        return failure();
    QSettings records(path, QSettings::IniFormat);
    records.sync();
    if (clear) {
        records.remove(text ? "texts" : "books");
        if (text)
            records.setValue("textEpoch", QUuid::createUuid().toString());
    } else {
        if (enabled && !recordingAllowed()) {
            m_message = qtTrId("viewer.privacy");
            emit changed();
            return false;
        }
        records.setValue(setting, enabled);
        if (text && !enabled)
            records.setValue("textEpoch", QUuid::createUuid().toString());
    }
    records.sync();
    if (records.status() != QSettings::NoError)
        return failure();
    if (text) {
        m_rememberText = records.value(setting, false).toBool();
        if (!clear)
            m_textEpoch = records.value("textEpoch").toString();
    } else
        m_rememberComic = records.value(setting, false).toBool();
    m_message.clear();
    emit changed();
    return true;
}

void EntryViewDocument::saveComic(int layout, bool rtl, bool fit, double zoom) {
    if (!comic() || !m_rememberComic || m_displayedImage < 0 || m_displayedImage >= imageCount() ||
        !contentReady() || m_imagePending || layout < 0 || layout > 2 ||
        !(zoom >= 0.025 && zoom <= 8))
        return;
    storeReading(false, QVariantMap{{"page", m_displayedImage},
                                    {"identity", readingHash(pageName(m_displayedImage))},
                                    {"layout", layout},
                                    {"rtl", rtl},
                                    {"fit", fit},
                                    {"zoom", zoom}});
}
void EntryViewDocument::storeReading(bool text, const QVariantMap &state) {
    const auto &key = text ? m_textKey : m_comicKey;
    const auto path = comicPath();
    QLockFile lock(path + ".gate");
    if (!lock.tryLock(0) || QFileInfo(path).isSymLink() || !recordingAllowed())
        return;
    QSettings records(path, QSettings::IniFormat);
    records.sync();
    if (!records.value(text ? "textEnabled" : "enabled", false).toBool() ||
        (text && m_textEpoch != records.value("textEpoch").toString()))
        return;
    records.beginGroup(text ? "texts" : "books");
    auto order = records.value("order").toStringList();
    order.removeAll(key);
    order.prepend(key);
    while (order.size() > 100) {
        const auto old = order.takeLast();
        if (old.size() == 64 && !old.contains(u'/') && !old.contains(u'\\'))
            records.remove(old);
    }
    records.setValue("order", order);
    records.setValue(key, state);
    records.sync();
}

bool EntryViewDocument::canNavigateImages() const {
    return m_sequence.size() > (imageView() ? 1 : 0) && !m_loading && !m_busy &&
           m_current->load() &&
           (m_client
                ? m_navigationAllowed
                : m_reader && m_reader->ready() && !m_reader->m_closing &&
                      !m_reader->m_browsingDetached && m_source.session == m_reader->sessionId());
}

QString EntryViewDocument::pageName(int index) const {
    return index >= 0 && index < m_sequence.size() ? m_sequence.at(index).path : QString{};
}

QImage EntryViewDocument::pageImage(int index) const {
    if (index == m_displayedImage && !m_image.isNull())
        return m_fitImage.isNull() ? m_image : m_fitImage;
    const auto preview = m_previews.value(index);
    return preview.page.isNull() ? preview.thumbnail : preview.page;
}

QImage EntryViewDocument::thumbnailImage(int index) const {
    const auto thumbnail = m_previews.value(index).thumbnail;
    return thumbnail.isNull() && index == m_displayedImage ? m_thumbnail : thumbnail;
}

bool EntryViewDocument::thumbnailPending(int index) const {
    if (!m_thumbnails || index < 0 || index >= imageCount() || !thumbnailImage(index).isNull())
        return false;
    if (index == m_imageIndex)
        return m_imagePending || m_loading;
    return neighbourPreviewSide(index) > 0 && !m_previews.value(index).attemptedSide;
}

int EntryViewDocument::neighbourPreviewSide(int index) const {
    if (index < 0 || index >= imageCount() || index == m_imageIndex ||
        m_sequence.at(index).encrypted)
        return 0;
    const int offset = index - m_imageIndex;
    if ((m_spread && offset == 1) || (m_continuous && qAbs(offset) == 1))
        return ReaderPagePreviewSide;
    return m_thumbnails && qAbs(offset) <= 2 ? ReaderThumbnailSide : 0;
}

bool EntryViewDocument::keepsReaderPage(int index) const {
    if (index < 0 || index >= imageCount())
        return false;
    const int offset = index - m_imageIndex;
    return (m_continuous && qAbs(offset) <= 1) || (m_spread && (offset == 0 || offset == 1));
}

bool EntryViewDocument::keepsPreview(int index) const {
    return keepsReaderPage(index) ||
           (m_thumbnails && index >= 0 && index < imageCount() && qAbs(index - m_imageIndex) <= 2);
}

void EntryViewDocument::trimPreviews() {
    for (auto it = m_previews.begin(); it != m_previews.end();) {
        if (keepsPreview(it.key())) {
            if (!it->page.isNull() && !keepsReaderPage(it.key())) {
                takeFitImage(it->page);
                it->attemptedSide = it->thumbnail.isNull() ? 0 : ReaderThumbnailSide;
            }
            ++it;
        } else {
            residentFitImages -= it->page.sizeInBytes() + it->thumbnail.sizeInBytes();
            it = m_previews.erase(it);
        }
    }
    ++m_previewRevision;
}

void EntryViewDocument::cachePreview(int index, int side, QImage image, QImage thumbnail) {
    auto &cached = m_previews[index];
    if (cached.thumbnail.isNull())
        cacheFitImage(cached.thumbnail,
                      side == ReaderThumbnailSide ? std::move(image) : std::move(thumbnail));
    if (side == ReaderPagePreviewSide)
        cacheFitImage(cached.page, std::move(image));
    // A failed attempt can still leave a smaller preview usable.
    cached.attemptedSide = std::max(cached.attemptedSide, side);
}

void EntryViewDocument::clearPreviews() {
    for (const auto &preview : std::as_const(m_previews))
        residentFitImages -= preview.page.sizeInBytes() + preview.thumbnail.sizeInBytes();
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
    trimPreviews();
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
    if (!m_imagePending && m_pendingPage && !neighbourPreviewSide(m_pendingPage->m_imageIndex))
        cancelImage();
    trimPreviews();
    emit sequenceChanged();
    scheduleImage();
}

void EntryViewDocument::scheduleImage() {
    if (m_pageScheduled || m_pendingPage || !canNavigateImages())
        return;
    m_pageScheduled = true;
    QTimer::singleShot(30, this, [this] {
        m_pageScheduled = false;
        if (m_pendingPage || !canNavigateImages() ||
            (m_client ? m_readerBusy : m_reader->busy() || m_reader->archiveMutationPending()))
            return; // updateSource resumes on the acknowledgement.
        if (m_imagePending) {
            requestImage(m_imageIndex, 0);
            return;
        }
        // Only the visible neighbours are eligible for speculative reads.
        // Encrypted pages always wait for explicit navigation.
        for (const int offset : {1, -1, 2, -2}) {
            const int index = m_imageIndex + offset;
            const int side = neighbourPreviewSide(index);
            if (side <= m_previews.value(index).attemptedSide)
                continue;
            requestImage(index, side);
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
    page->m_imageIndex = index;
    m_pendingPage = page;
    if (m_remote) {
        page->m_remote = m_remote;
        page->m_viewKey = m_viewKey;
        page->m_remotePage = m_remotePage;
        if (!m_reader->submitEntryOpen(m_source.session, entry.entry, {}, {}, {}, page))
            page->failLoading(qtTrId("entryView.readFailed"));
        return;
    }
    connect(
        page, &EntryViewDocument::changed, this,
        [this, page = QPointer(page), index] {
            if (page && m_pendingPage == page && !page->loading())
                completeImage(page, index);
        },
        Qt::QueuedConnection);
    if (m_client) {
        m_client->requestPage(this, page, index);
        return;
    }
    if (!m_reader->submitEntryOpen(m_source.session, entry.entry, {}, {}, {}, page))
        page->failLoading(qtTrId("entryView.readFailed"));
}

void EntryViewDocument::completeImage(EntryViewDocument *page, int index) {
    m_pendingPage.clear();
    page->deleteLater();
    if (!canNavigateImages())
        return;
    if (page->m_source.previewSide) {
        if (m_client)
            m_client->close(page);
        if (!m_inlinePath.isEmpty()) {
            emit inlineImage(std::exchange(m_inlinePath, {}), page->m_image);
            return;
        }
        residentImages -= page->m_image.sizeInBytes();
        cachePreview(index, page->m_source.previewSide, std::exchange(page->m_image, {}),
                     takeFitImage(page->m_thumbnail));
    } else {
        auto previousThumbnail = takeFitImage(m_thumbnail);
        auto previousFit = takeFitImage(m_fitImage);
        if (keepsPreview(m_displayedImage)) {
            cachePreview(m_displayedImage, ReaderThumbnailSide, std::move(previousThumbnail));
            auto &previous = m_previews[m_displayedImage];
            if (keepsReaderPage(m_displayedImage) && previous.page.isNull())
                cacheFitImage(previous.page,
                              previousFit.isNull() ? m_image : std::move(previousFit));
        }
        residentImages -= m_image.sizeInBytes();
        m_image = std::exchange(page->m_image, {});
        m_fitImage = std::exchange(page->m_fitImage, {});
        m_thumbnail = std::exchange(page->m_thumbnail, {});
        m_source = std::move(page->m_source);
        m_exif = page->m_exif;
        m_imageKind = page->m_imageKind;
        m_file = m_originalFile = page->m_originalFile;
        m_archivePaths = std::move(page->m_archivePaths);
        m_archiveIdentities = std::move(page->m_archiveIdentities);
        m_size = page->m_size;
        m_message = page->m_message;
        m_contentReady = page->m_contentReady;
        m_displayedImage = index;
        m_imagePending = false;
        if (m_client)
            m_client->pageDisplayed(this);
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
    if (!window)
        return;
    if (m_source.smallText && PopupPresentation::supportsEditorRenderingReuse()) {
        window->setPersistentGraphics(true);
        window->setPersistentSceneGraph(true);
    }
    m_waitingToPresent = true;
    if (m_source.smallText && m_loading) {
        // A fast read presents the loaded editor immediately in finishLoading().
        PopupPresentation::polish(window->contentItem());
        QTimer::singleShot(100, this, [this] {
            // Keep the initial deadline for extraction, including queued and
            // password-protected reads. A short file already in the cache can
            // finish decoding without competing with an empty window's first frame.
            if (m_waitingToPresent && m_loading && !m_file.isEmpty())
                QTimer::singleShot(60, this, &EntryViewDocument::presentPendingWindow);
            else
                presentPendingWindow();
        });
    } else {
        presentPendingWindow();
    }
}

void EntryViewDocument::presentPendingWindow() {
    if (!m_waitingToPresent || !m_window)
        return;
    m_waitingToPresent = false;
#ifdef Q_OS_WIN
    // The first-frame gate activates the window on reveal. Don't transfer
    // foreground ownership while it is still cloaked and the menu is closing.
    if (m_client && QGuiApplication::platformName() == QStringLiteral("windows")) {
        const auto previous = m_window->property("_q_showWithoutActivating");
        m_window->setProperty("_q_showWithoutActivating", true);
        PopupPresentation::present(m_window, true);
        if (m_window)
            m_window->setProperty("_q_showWithoutActivating", previous);
        return;
    }
#endif
    PopupPresentation::present(m_window, true);
}
void EntryViewDocument::raise() {
    if (m_remote) {
        m_remote->command(this, "raise");
        return;
    }
    if (!m_window)
        return;
    if (m_window->visibility() == QWindow::Minimized)
        m_window->show();
    PopupPresentation::present(m_window, true);
}
bool EntryViewDocument::canRecycleEditor() const {
    return m_source.smallText && contentReady() && !m_loading && !m_busy && !m_reflowing &&
           !m_paged && m_originalEditorText && m_initialTarget && m_initialEditor &&
           m_initialTarget->textDocument()->characterCount() <= 64 * 1024 + 1;
}

void EntryViewDocument::resetTextEditor() {
    if (!canRecycleEditor())
        return;
    cancelFind();
    auto *original = m_originalEditorText.data();
    auto *previous = m_initialTarget->textDocument();
    if (previous != original) {
        original->setDefaultFont(m_initialEditor->property("font").value<QFont>());
        installEditorDocument(m_initialTarget, m_initialEditor, original);
        if (previous == m_ownedText)
            previous->deleteLater();
        m_ownedText.clear();
    }
    m_initialEditor->setFlag(QQuickItem::ItemObservesViewport, false);
    m_initialEditor->setProperty("text", QString());
    original->clear();
    original->setModified(false);
    m_initialTarget.clear();
    m_initialEditor.clear();
}

void EntryViewDocument::editorClosed() {
    cancelScan();
    m_current->store(false);
    cancelImage();
    m_window.clear();
    if (m_client)
        m_client->close(this);
    else if (m_loading && m_reader)
        m_reader->cancelEntryOpen(this);
    deleteLater();
}
void EntryViewDocument::closeDecision(bool accepted) {
    emit closeDecided(accepted);
}
void EntryViewDocument::requestCloseDecision() {
    if (m_remote) {
        m_deciding = true;
        m_remote->command(this, "decide");
    } else {
        emit closeRequested();
    }
}
void EntryViewDocument::cancelCloseDecision() {
    if (remoteWindow())
        m_remote->command(this, "resume");
}
void EntryViewDocument::stepFile(int direction) {
    if ((direction != -1 && direction != 1) || !contentReady() || m_busy || m_retired ||
        hexOnly() || m_imagePending)
        return;
    if (dirty()) {
        m_message = qtTrId("viewer.saveFirst");
        emit changed();
        return;
    }
    if (m_client)
        m_client->send({{"op", "step"}, {"id", m_viewKey}, {"direction", direction}});
    else if (m_reader)
        m_reader->stepViewer(this, direction);
}
void EntryViewDocument::stepUnavailable() {
    if (m_remote)
        return m_remote->command(this, "stepUnavailable");
    m_message = qtTrId("viewer.noNeighbor");
    emit changed();
}
void EntryViewDocument::closeIfClean() {
    if (dirty() || busy() || m_retired || m_deciding || m_imagePending)
        return;
    if (m_remote)
        return m_remote->command(this, "closeIfClean");
    if (m_window)
        m_window->close();
}
void EntryViewDocument::finalizeClose() {
    if (m_remote) {
        m_remote->command(this, "finish");
        m_retired = true;
    } else {
        emit closeFinalized();
    }
}

void EntryImageSurface::setImage(const QImage &image) {
    if (m_image.cacheKey() == image.cacheKey())
        return;
    const bool resized = m_image.size() != image.size();
    m_image = image;
    if (resized)
        emit pixelSizeChanged();
    emit changed();
    update();
}
void EntryImageSurface::setFitImage(const QImage &image) {
    if (m_fitImage.cacheKey() == image.cacheKey())
        return;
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
