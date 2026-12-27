#include "LandscapeCache.h"
#include "UiFileWrite.h"
#include "UiText.h"
#include <QBuffer>
#include <QCryptographicHash>
#include <QDir>
#include <QFileInfo>
#include <QImageReader>
#include <QImageWriter>
#include <QJSEngine>
#include <QLockFile>
#include <QPainter>
#include <QPainterPath>
#include <QPromise>
#include <QStandardPaths>
#include <QThreadPool>
#include <QtMath>

namespace {
constexpr int maxWidth = 4096;
constexpr int maxFileBytes = 8 * 1024 * 1024;

QSize landscapeSize(int width) {
    return {width, qRound(width * 542. / 1024)};
}

QString cachePath(const QString &name) {
    const auto root = qEnvironmentVariableIsEmpty("XDZIP_SETTINGS_PATH")
                          ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation)
                          : QFileInfo(uiSettingsPath()).absolutePath();
    if (root.isEmpty())
        return {};
    return QDir(root).filePath("landscapes/" + name + ".png");
}

QImage cachedImage(const QString &path, const QString &key, int minimumWidth) {
    QFileInfo info(path);
    if (path.isEmpty() || !info.isFile() || info.isSymLink() || info.size() > maxFileBytes)
        return {};
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return {};
    QByteArray bytes = file.read(maxFileBytes + 1);
    if (bytes.size() > maxFileBytes ||
        !bytes.endsWith(QByteArray::fromHex("0000000049454e44ae426082")))
        return {};
    QBuffer input(&bytes);
    input.open(QIODevice::ReadOnly);
    QImageReader reader(&input, "png");
    reader.setAutoDetectImageFormat(false);
    const QSize size = reader.size();
    if (size.width() < minimumWidth || size.width() > maxWidth ||
        size != landscapeSize(size.width()))
        return {};
    auto image = reader.read();
    if (image.isNull() || image.text("XDZipLandscape") != key)
        return {};
    return image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

// One replaceable PNG per preset. A cache write failure must never prevent
// displaying the freshly rendered image or replace a previous file in place.
void storeImage(const QString &path, const QString &key, const QImage &image) {
    if (path.isEmpty() || !QDir().mkpath(QFileInfo(path).absolutePath()))
        return;
    QByteArray bytes;
    QBuffer output(&bytes);
    output.open(QIODevice::WriteOnly);
    QImageWriter writer(&output, "png");
    writer.setText("XDZipLandscape", key);
    if (!writer.write(image) || bytes.size() > maxFileBytes)
        return;
    QLockFile lock(path + ".lock");
    if (!lock.tryLock(0))
        return;
    // A second window or process may already have finished a larger drawing.
    if (!cachedImage(path, key, image.width()).isNull())
        return;
    xdzip::atomicWrite(path, bytes);
}

// The QML artwork only uses hex colors and literal CSS rgba() values.
QColor paintColor(const QString &s) {
    if (!s.startsWith("rgba("))
        return QColor::fromString(s);
    const auto parts = s.mid(5, s.size() - 6).split(',');
    if (parts.size() != 4)
        return {};
    return QColor(parts[0].toInt(), parts[1].toInt(), parts[2].toInt(),
                  qRound(255 * parts[3].toDouble()));
}

class Stops final : public QObject {
    Q_OBJECT
  public:
    Stops(const QGradient &g, QObject *parent) : QObject(parent), gradient(g) {}
    Q_INVOKABLE void addColorStop(double position, const QString &color) {
        gradient.setColorAt(position, paintColor(color));
    }
    QGradient gradient;
};

// Implement the subset of Canvas 2D used by Landscapes.js. No QQuickItem,
// window or GUI engine crosses threads. All paths, brushes and JS objects are
// local to one render and use the exact same recipe as the QML previews.
class LandscapePainter final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QJSValue fillStyle READ fillStyle WRITE setFillStyle)
    Q_PROPERTY(double globalAlpha MEMBER alpha)
    QPainter painter;
    QPainterPath path;
    QJSValue style;
    double alpha = 1;
    int savedStates = 0;
    QPromise<QImage> &job;
    QJSEngine &engine;
    QBrush brush() {
        painter.setOpacity(alpha);
        if (const auto *stops = qobject_cast<Stops *>(style.toQObject()))
            return QBrush(stops->gradient);
        return QBrush(paintColor(style.toString()));
    }

  public:
    LandscapePainter(QImage &image, QPromise<QImage> &promise, QJSEngine &js)
        : painter(&image), job(promise), engine(js) {}
    QJSValue fillStyle() const {
        return style;
    }
    void setFillStyle(const QJSValue &value) {
        style = value;
    }
    Q_INVOKABLE void reset() {
        painter.resetTransform();
        painter.setRenderHint(QPainter::Antialiasing);
    }
    Q_INVOKABLE void scale(double x, double y) {
        painter.scale(x, y);
    }
    Q_INVOKABLE void translate(double x, double y) {
        painter.translate(x, y);
    }
    Q_INVOKABLE void rotate(double radians) {
        painter.rotate(qRadiansToDegrees(radians));
    }
    Q_INVOKABLE void save() {
        painter.save();
        ++savedStates;
    }
    Q_INVOKABLE void restore() {
        painter.restore();
        --savedStates;
    }
    Q_INVOKABLE void beginPath() {
        // Stop between shapes, outside any save/restore pair in the recipe.
        if (!savedStates && job.isCanceled())
            engine.setInterrupted(true);
        path.clear();
        path.setFillRule(Qt::WindingFill);
    }
    Q_INVOKABLE void moveTo(double x, double y) {
        path.moveTo(x, y);
    }
    Q_INVOKABLE void lineTo(double x, double y) {
        path.lineTo(x, y);
    }
    Q_INVOKABLE void closePath() {
        path.closeSubpath();
    }
    Q_INVOKABLE void quadraticCurveTo(double x, double y, double u, double v) {
        path.quadTo(x, y, u, v);
    }
    Q_INVOKABLE void bezierCurveTo(double x, double y, double u, double v, double a, double b) {
        path.cubicTo(x, y, u, v, a, b);
    }
    Q_INVOKABLE void arc(double x, double y, double r, double from, double to) {
        const QRectF bounds(x - r, y - r, 2 * r, 2 * r);
        path.arcMoveTo(bounds, -qRadiansToDegrees(from));
        path.arcTo(bounds, -qRadiansToDegrees(from), qRadiansToDegrees(from - to));
    }
    Q_INVOKABLE void fill() {
        painter.fillPath(path, brush());
    }
    Q_INVOKABLE void fillRect(double x, double y, double w, double h) {
        painter.fillRect(QRectF(x, y, w, h), brush());
    }
    Q_INVOKABLE QObject *createLinearGradient(double x, double y, double u, double v) {
        return new Stops(QLinearGradient(x, y, u, v), this);
    }
    Q_INVOKABLE QObject *createRadialGradient(double x, double y, double inner, double u, double v,
                                              double outer) {
        return new Stops(QRadialGradient(QPointF(u, v), outer, QPointF(x, y), inner), this);
    }
};

QImage draw(const QByteArray &script, const QString &name, int width, QPromise<QImage> &job) {
    QImage image(landscapeSize(width), QImage::Format_ARGB32_Premultiplied);
    if (image.isNull())
        return {};
    image.fill(Qt::transparent);
    QJSEngine js;
    LandscapePainter canvas(image, job, js);
    QJSEngine::setObjectOwnership(&canvas, QJSEngine::CppOwnership);
    auto drawScene = js.evaluate(QString::fromUtf8(script) + "\ndraw", "Landscapes.js");
    if (!drawScene.isCallable())
        return {};
    const auto result = drawScene.call({js.newQObject(&canvas), name, width, image.height()});
    if (job.isCanceled() || result.isError())
        return {};
    return image;
}
} // namespace

bool LandscapeCache::isPreset(const QString &source) {
    return source == "builtin:mountains" || source == "builtin:jade" || source == "builtin:ember" ||
           source == "builtin:luna" || source == "builtin:beacon" || source == "builtin:harvest" ||
           source == "builtin:aurora";
}

QFuture<QImage> LandscapeCache::request(const QString &source, int width) {
    QPromise<QImage> job;
    auto future = job.future();
    job.start();
    job.setProgressRange(0, 2);
    if (!isPreset(source) || width < 1536 || width > maxWidth) {
        job.addResult(QImage());
        job.finish();
        return future;
    }
    const auto name = source.mid(8);
    const auto path = cachePath(name);
    QThreadPool::globalInstance()->start([name, path, width, job = std::move(job)]() mutable {
        if (job.isCanceled())
            return;
        QFile input(":/xdzip/ui/Landscapes.js");
        if (!input.open(QIODevice::ReadOnly)) {
            job.addResult(QImage());
            job.finish();
            return;
        }
        const auto script = input.readAll();
        const auto revision = QCryptographicHash::hash(script, QCryptographicHash::Sha256).toHex();
        const auto key = "canvas-1/" + name + "/" + QString::fromLatin1(revision);
        auto image = cachedImage(path, key, width);
        const bool miss = image.isNull();
        if (miss && !job.isCanceled()) {
            job.setProgressValue(1);
            image = draw(script, name, width, job);
        }
        if (job.isCanceled())
            return;
        job.addResult(image);
        job.finish();
        // Publish before PNG compression. The writer owns its QImage copy even
        // if every window closes or another background is selected meanwhile.
        if (miss && !image.isNull())
            storeImage(path, key, image);
    });
    return future;
}

#include "LandscapeCache.moc"
