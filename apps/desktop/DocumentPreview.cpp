#include "DocumentPreview.h"
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QBuffer>
#include <QClipboard>
#include <QElapsedTimer>
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QPainter>
#include <QProcess>
#include <QThreadPool>
#include <QtEndian>
#include <utility>
#ifdef Q_OS_WIN
#include <qt_windows.h>
#else
#include <sys/resource.h>
#endif

namespace {
constexpr int MaxPdf = 32 * 1024 * 1024, MaxOutput = 24 * 1024 * 1024;
using Token = std::shared_ptr<std::atomic_bool>;

QThreadPool &previewPool() {
    static QThreadPool pool;
    static const bool configured = (pool.setMaxThreadCount(2), true);
    Q_UNUSED(configured);
    return pool;
}

QByteArray convert(const QByteArray &bytes, const QString &kind, int option, const Token &active) {
    if (!active->load())
        return {};
    QProcess process;
    process.setStandardErrorFile(QProcess::nullDevice());
#ifdef Q_OS_WIN
    process.setCreateProcessArgumentsModifier(
        [](QProcess::CreateProcessArguments *args) { args->flags |= CREATE_NO_WINDOW; });
#endif
    process.start(QCoreApplication::applicationFilePath(),
                  {"--internal-document-preview", kind, QString::number(option)});
    if (!process.waitForStarted(3000))
        return {};
    QElapsedTimer timer;
    timer.start();
    QByteArray reply;
    if (process.write(bytes) == bytes.size()) {
        process.closeWriteChannel();
        while (active->load() && timer.elapsed() < 15000 && reply.size() <= MaxOutput) {
            if (process.state() != QProcess::NotRunning)
                process.waitForReadyRead(40);
            reply += process.readAllStandardOutput();
            if (process.state() == QProcess::NotRunning)
                return process.exitStatus() == QProcess::NormalExit && process.exitCode() == 0 &&
                               reply.size() <= MaxOutput
                           ? reply
                           : QByteArray{};
        }
    }
    process.kill();
    process.waitForFinished(1000);
    return {};
}
QByteArray readPdf(const QString &path) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly) || file.size() > MaxPdf)
        return {};
    auto bytes = file.read(MaxPdf + 1);
    return bytes.size() == file.size() && bytes.size() <= MaxPdf ? bytes : QByteArray{};
}
} // namespace

int runDocumentWorker(int argc, char **argv) {
    if (argc != 4)
        return 1;
    constexpr size_t budget = 768 * 1024 * 1024;
#ifdef Q_OS_WIN
    // Keep this non-inheritable job open until the worker exits. Fail closed if
    // the host job does not permit a nested memory limit.
    HANDLE job = CreateJobObjectW(nullptr, nullptr);
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limits.ProcessMemoryLimit = budget;
    if (!job ||
        !SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits, sizeof(limits)) ||
        !AssignProcessToJobObject(job, GetCurrentProcess()))
        return 1;
    auto input = GetStdHandle(STD_INPUT_HANDLE), output = GetStdHandle(STD_OUTPUT_HANDLE);
    if (GetFileType(input) != FILE_TYPE_PIPE || GetFileType(output) != FILE_TYPE_PIPE)
        return 1;
    QByteArray data;
    char buf[16384];
    DWORD n = 0;
    while (ReadFile(input, buf, sizeof(buf), &n, nullptr) && n) {
        data.append(buf, n);
        if (data.size() > MaxPdf)
            return 1;
    }
#else
    const struct rlimit limits {
        budget, budget
    };
#ifdef Q_OS_MACOS
    if (setrlimit(RLIMIT_DATA, &limits) != 0)
        return 1;
#else
    if (setrlimit(RLIMIT_AS, &limits) != 0)
        return 1;
#endif
    QFile input, output;
    if (!input.open(0, QIODevice::ReadOnly) || !output.open(1, QIODevice::WriteOnly))
        return 1;
    const auto data = input.read(MaxPdf + 1);
    if (data.size() > MaxPdf)
        return 1;
#endif
    bool ok = false;
    int option = QString::fromLatin1(argv[3]).toInt(&ok);
    if (!ok || option < -2 || option >= 500)
        return 1;
    const auto out = xdzip::reader::document_preview(
        {reinterpret_cast<const quint8 *>(data.constData()), size_t(data.size())},
        rust::Str(argv[2]), option);
    if (out.empty() || out.size() > MaxOutput)
        return 1;
#ifdef Q_OS_WIN
    return WriteFile(output, out.data(), DWORD(out.size()), &n, nullptr) && n == out.size() ? 0 : 1;
#else
    return output.write(reinterpret_cast<const char *>(out.data()), qint64(out.size())) ==
                       qint64(out.size()) &&
                   output.flush()
               ? 0
               : 1;
#endif
}

DocumentPreview::~DocumentPreview() {
    if (m_active)
        m_active->store(false);
}
void DocumentPreview::cancel() {
    if (m_active) {
        m_active->store(false);
        m_active.reset();
        emit changed();
    }
}
void DocumentPreview::open(EntryViewDocument *doc, const QString &source, int option) {
    // Keep the current page surface while the first search reads the text layer.
    // An explicit refresh still discards the old raster and reads the document again.
    const bool addingText = m_doc && m_doc == doc && doc->documentKind() == "pdf" && option == -1 &&
                            m_result.contains("pages") &&
                            !m_result.value("pages").toList().value(0).toMap().contains("text");
    cancel();
    if (m_doc)
        disconnect(m_doc, nullptr, this, nullptr);
    m_doc = doc;
    m_input.clear();
    m_images.clear();
    m_data.clear();
    m_next = 0;
    m_query.clear();
    m_collapsed.clear();
    if (!doc || !doc->contentReady() || doc->documentKind().isEmpty())
        return;
    const auto kind = doc->documentKind();
    const auto path = doc->m_originalFile;
    if (kind != "pdf") {
        if (source.size() > 4 * 1024 * 1024) {
            complete({{"error", "limit"}});
            return;
        }
        m_input = source.toUtf8();
        if (m_input.size() > 4 * 1024 * 1024) {
            complete({{"error", "limit"}});
            return;
        }
    }
    m_active = std::make_shared<std::atomic_bool>(true);
    if (!addingText)
        m_result.clear();
    emit changed();
    previewPool().start(
        [self = QPointer(this), active = m_active, path, kind, option, bytes = m_input] {
            if (!active->load())
                return;
            const auto reply = convert(kind == "pdf" ? readPdf(path) : bytes, kind, option, active);
            auto result = QJsonDocument::fromJson(reply).object();
            if (result.isEmpty())
                result.insert("error", "invalid");
            QMetaObject::invokeMethod(qApp, [self, active, result] {
                if (self && active->load())
                    self->complete(result);
            });
        });
}

void DocumentPreview::complete(QJsonObject result) {
    m_active.reset();
    m_tree = result.contains("nodes");
    m_records = result.take(m_tree ? "nodes" : "records").toArray();
    m_columns = m_tree ? 1 : result.value("columns").toInt();
    for (const auto &item : result.take("images").toArray())
        m_images << item.toString();
    m_result = result.toVariantMap();
    m_result.insert("total", total());
    filter({});
    emit changed();
    if (!m_images.isEmpty() && m_doc) {
        connect(m_doc, &EntryViewDocument::inlineImage, this,
                [this](const QString &path, const QImage &image) {
                    if (m_next <= 0 || path != m_images.value(m_next - 1))
                        return;
                    if (!image.isNull()) {
                        QBuffer buffer;
                        buffer.open(QIODevice::WriteOnly);
                        if (image
                                .scaled(image.size().boundedTo({640, 480}), Qt::KeepAspectRatio,
                                        Qt::SmoothTransformation)
                                .save(&buffer, "PNG"))
                            m_data.insert(m_next - 1,
                                          QString::fromLatin1(buffer.data().toBase64()));
                    }
                    emit imagesChanged();
                    nextImage();
                });
        nextImage();
    }
}
void DocumentPreview::nextImage() {
    while (m_doc && m_next < m_images.size()) {
        const auto path = m_images.at(m_next++);
        if (m_doc->requestInlineImage(path))
            return;
    }
}
QString DocumentPreview::section(int index) const {
    QString html = m_result.value("parts").toList().value(index).toMap().value("html").toString();
    const auto missing = qtTrId("doc.missing").toHtmlEscaped();
    html.replace("<img src=\"xdzip:missing\">", missing);
    for (int i = 0; i < m_images.size(); ++i)
        html.replace(
            QStringLiteral("<img src=\"xdzip:%1\">").arg(i),
            m_data.contains(i)
                ? QStringLiteral("<img src=\"data:image/png;base64,%1\">").arg(m_data.value(i))
                : missing);
    return html;
}
int DocumentPreview::sourcePosition(int offset) const {
    return int(QString::fromUtf8(m_input.left(qMax(0, offset))).size());
}

int DocumentPreview::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : count();
}
int DocumentPreview::columnCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : m_columns;
}
QVariant DocumentPreview::data(const QModelIndex &idx, int role) const {
    if (role != Qt::DisplayRole || !idx.isValid() || idx.row() >= count())
        return {};
    auto row = m_records.at(m_rows.at(idx.row())).toArray();
    return idx.column() < row.size() ? row.at(idx.column()).toString() : QString{};
}
void DocumentPreview::filter(const QString &query) {
    beginResetModel();
    m_query = query;
    m_rows.clear();
    int collapsed = -1;
    for (int i = 0; i < m_records.size(); ++i) {
        const auto row = m_records.at(i);
        if (m_tree) {
            const auto item = row.toObject();
            int depth = item.value("depth").toInt();
            if (query.isEmpty()) {
                if (collapsed >= 0 && depth > collapsed)
                    continue;
                collapsed = m_collapsed.contains(i) ? depth : -1;
            } else if (!item.value("name").toString().contains(query, Qt::CaseInsensitive) &&
                       !item.value("value").toString().contains(query, Qt::CaseInsensitive))
                continue;
        } else if (!query.isEmpty()) {
            bool found = false;
            for (const auto &cell : row.toArray())
                if (cell.toString().contains(query, Qt::CaseInsensitive)) {
                    found = true;
                    break;
                }
            if (!found)
                continue;
        }
        m_rows.append(i);
    }
    endResetModel();
    emit filtered();
}
QVariantMap DocumentPreview::node(int index) const {
    if (index < 0 || index >= count())
        return {};
    int i = m_rows.at(index);
    auto item = m_records.at(i).toObject().toVariantMap();
    item["branch"] =
        m_query.isEmpty() && i + 1 < m_records.size() &&
        m_records.at(i + 1).toObject().value("depth").toInt() > item.value("depth").toInt();
    item["expanded"] = !m_collapsed.contains(i);
    return item;
}
void DocumentPreview::toggle(int index) {
    if (!node(index).value("branch").toBool())
        return;
    int i = m_rows.at(index);
    if (!m_collapsed.remove(i))
        m_collapsed.insert(i);
    filter({});
}
void DocumentPreview::copyPath(int index) {
    auto path = node(index).value("path").toString();
    if (!path.isEmpty())
        QGuiApplication::clipboard()->setText(path);
}
PdfPageSurface::~PdfPageSurface() {
    if (m_active)
        m_active->store(false);
}
void PdfPageSurface::request(EntryViewDocument *doc, int page) {
    if (m_active)
        m_active->store(false);
    m_image = {};
    if (!doc || doc->documentKind() != "pdf" || page < 0 || page >= 500)
        return;
    m_failed = false;
    m_active = std::make_shared<std::atomic_bool>(true);
    previewPool().start(
        [self = QPointer(this), active = m_active, path = doc->m_originalFile, page] {
            if (!active->load())
                return;
            auto bytes = convert(readPdf(path), "pdf", page, active);
            QImage image;
            if (bytes.startsWith("RGBA") && bytes.size() >= 8) {
                int w = qFromLittleEndian<quint16>(bytes.constData() + 4),
                    h = qFromLittleEndian<quint16>(bytes.constData() + 6);
                if (w && h && w <= 2401 && h <= 2401 && bytes.size() == 8 + 4 * w * h)
                    image = QImage(reinterpret_cast<const uchar *>(bytes.constData() + 8), w, h,
                                   w * 4, QImage::Format_RGBA8888_Premultiplied)
                                .copy();
            }
            QMetaObject::invokeMethod(qApp, [active, self, image] {
                if (!active->load() || !self)
                    return;
                self->m_image = image;
                self->m_failed = image.isNull();
                emit self->changed();
                self->update();
            });
        });
}
void PdfPageSurface::paint(QPainter *painter) {
    painter->fillRect(boundingRect(), Qt::white);
    if (!m_image.isNull()) {
        painter->setRenderHint(QPainter::SmoothPixmapTransform);
        painter->drawImage(boundingRect(), m_image);
    }
}
