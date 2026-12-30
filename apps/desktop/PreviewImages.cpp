#include "PreviewImages.h"
#include "ImagePreviewProcess.h"
#include <QCoreApplication>
#include <QDir>
#include <QHash>
#include <QMutex>
#include <QMutexLocker>
#include <QQmlEngine>
#include <QQuickImageProvider>
#include <QSemaphore>
#include <QThread>
#include <QUuid>

namespace {
struct EncodedImage {
    QByteArray bytes;
    int kind;
    QImage rendered;
    qsizetype size() const {
        return bytes.size() + rendered.sizeInBytes();
    }
};
QMutex mutex;
QHash<QString, EncodedImage> images;
qsizetype retainedBytes = 0;
QSemaphore decoders(2);
bool current(const QString &id) {
    QMutexLocker lock(&mutex);
    return images.contains(id);
}
QString previewWorker() {
    return QDir(QCoreApplication::applicationDirPath())
        .filePath(
#ifdef Q_OS_WIN
            "xdzip-image-preview.exe"
#else
            "xdzip-image-preview"
#endif
        );
}
class Provider final : public QQuickImageProvider {
  public:
    Provider()
        : QQuickImageProvider(QQuickImageProvider::Image,
                              QQmlImageProviderBase::ForceAsynchronousImageLoading) {}
    QImage requestImage(const QString &id, QSize *size, const QSize &) override {
        if (QThread::currentThread() == QCoreApplication::instance()->thread())
            return {};
        EncodedImage input;
        {
            QMutexLocker lock(&mutex);
            auto found = images.find(id);
            if (found == images.end())
                return {};
            input = found.value();
        }
        if (!input.rendered.isNull()) {
            if (size)
                *size = input.rendered.size();
            return input.rendered;
        }
        while (!decoders.tryAcquire(1, 50)) {
            if (!current(id)) {
                input.bytes.fill('\0');
                return {};
            }
        }
        struct Release {
            ~Release() {
                decoders.release();
            }
        } release;
        QImage image = current(id) ? ImagePreview::render(previewWorker(), input.bytes, input.kind,
                                                          [id] { return current(id); })
                                   : QImage{};
        input.bytes.fill('\0');
        if (image.isNull())
            return {};
        if (size)
            *size = image.size();
        return image;
    }
};
} // namespace
PreviewImages *PreviewImages::create(QQmlEngine *engine, QJSEngine *) {
    engine->addImageProvider(QStringLiteral("contentpreview"), new Provider);
    return new PreviewImages;
}
QString PreviewImages::store(QByteArray bytes, int kind) {
    if ((kind != ImagePreview::FontKind && ImagePreview::format(kind).isEmpty()) ||
        bytes.isEmpty() || bytes.size() > ImagePreview::EncodedLimit)
        return {};
    QMutexLocker lock(&mutex);
    if (retainedBytes + bytes.size() > ImagePreview::PendingLimit)
        return {};
    const QString token = QUuid::createUuid().toString(QUuid::WithoutBraces);
    retainedBytes += bytes.size();
    images.insert(token, EncodedImage{std::move(bytes), kind, {}});
    return QStringLiteral("image://contentpreview/") + token;
}
QString PreviewImages::storeSample(QImage image) {
    QMutexLocker lock(&mutex);
    if (image.isNull() || retainedBytes + image.sizeInBytes() > ImagePreview::PendingLimit)
        return {};
    const auto token = QUuid::createUuid().toString(QUuid::WithoutBraces);
    retainedBytes += image.sizeInBytes();
    images.insert(token, EncodedImage{{}, ImagePreview::FontKind, std::move(image)});
    return QStringLiteral("image://contentpreview/") + token;
}

QImage PreviewImages::sample(const QString &token, ImagePreview::FontSample &request,
                             const std::function<bool()> &active) {
    const auto id = token.section('/', -1);
    while (!decoders.tryAcquire(1, 50))
        if (!active())
            return {};
    QSemaphoreReleaser release(decoders);
    QByteArray bytes;
    {
        QMutexLocker lock(&mutex);
        const auto found = images.constFind(id);
        if (found == images.cend() || found->kind != ImagePreview::FontKind || !active())
            return {};
        bytes = found->bytes;
    }
    return ImagePreview::render(previewWorker(), bytes, ImagePreview::FontKind, active,
                                ImagePreview::DeadlineMs, ImagePreview::Mode::Card, &request);
}
void PreviewImages::remove(const QString &url) {
    const auto token = url.section('/', -1);
    QMutexLocker lock(&mutex);
    auto found = images.find(token);
    if (found == images.end())
        return;
    retainedBytes -= found->size();
    found->bytes.fill('\0');
    images.erase(found);
}
