#include "ImagePreviewProcess.h"
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QProcess>
#include <QProcessEnvironment>
#include <algorithm>

QImage ImagePreview::render(const QString &worker, const QByteArray &bytes, int kind,
                            const std::function<bool()> &current, int deadlineMs, bool full) {
    if (bytes.isEmpty() || bytes.size() > EncodedLimit || format(kind).isEmpty() ||
        deadlineMs < 1 || deadlineMs > (full ? FullDeadlineMs : DeadlineMs))
        return {};
    QProcess process;
    QProcessEnvironment environment;
    const auto inherited = QProcessEnvironment::systemEnvironment();
    for (const auto *name : {"SystemRoot", "WINDIR", "PATH", "LD_LIBRARY_PATH", "DYLD_LIBRARY_PATH",
                             "DYLD_FRAMEWORK_PATH"}) {
        if (inherited.contains(name))
            environment.insert(name, inherited.value(name));
    }
    environment.insert("QT_QPA_PLATFORM", "offscreen");
    environment.insert("QT_PLUGIN_PATH",
                       QCoreApplication::libraryPaths().join(QDir::listSeparator()));
    process.setProcessEnvironment(environment);
    process.setStandardErrorFile(QProcess::nullDevice());
    process.setProgram(worker);
    if (full)
        process.setArguments({QStringLiteral("--viewer")});
#ifdef Q_OS_WIN
    process.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
        args->flags |= 0x08000000; // CREATE_NO_WINDOW for the private console worker.
    });
#endif
    QElapsedTimer timer;
    timer.start();
    struct Reap {
        QProcess &process;
        ~Reap() {
            if (process.state() != QProcess::NotRunning) {
                process.kill();
                process.waitForFinished(1000);
            }
        }
    } reap{process};
    process.start();
    while (process.state() == QProcess::Starting) {
        if (timer.elapsed() >= deadlineMs || !current())
            return {};
        process.waitForStarted(50);
    }
    if (process.state() != QProcess::Running)
        return {};
    QByteArray header(full ? "XIP2" : "XIP1", 4);
    ImagePreview::append32(header, quint32(kind));
    ImagePreview::append32(header, quint32(bytes.size()));
    if (process.write(header) != header.size() || process.write(bytes) != bytes.size())
        return {};
    process.closeWriteChannel();
    QByteArray output;
    QImage image;
    qsizetype received = 0;
    do {
        if (timer.elapsed() >= deadlineMs || !current()) {
            output.fill('\0');
            return {};
        }
        if (process.bytesAvailable() == 0 && process.state() != QProcess::NotRunning)
            process.waitForReadyRead(50);
        if (image.isNull()) {
            output += process.read(16 - output.size());
            if (output.size() == 16) {
                const auto width = read32(output, 4);
                const auto height = read32(output, 8);
                const auto length = read32(output, 12);
                const auto limit = quint32(full ? SourceDimension : ThumbnailSide);
                if (output.first(4) != (full ? "XIR2" : "XIR1") || width == 0 || height == 0 ||
                    width > limit || height > limit || quint64(width) * height * 4 != length ||
                    length > quint64(full ? FullOutputLimit : OutputLimit))
                    return {};
                image = QImage(int(width), int(height), QImage::Format_RGBA8888);
                if (image.isNull())
                    return {};
            }
        }
        if (!image.isNull() && process.bytesAvailable()) {
            const auto count =
                std::min<qint64>(process.bytesAvailable(), image.sizeInBytes() - received);
            if (!count)
                return {};
            const auto n = process.read(reinterpret_cast<char *>(image.bits()) + received, count);
            if (n <= 0)
                return {};
            received += n;
        }
    } while (process.state() != QProcess::NotRunning || process.bytesAvailable());
    if (!current() || timer.elapsed() >= deadlineMs ||
        process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0 || image.isNull() ||
        received != image.sizeInBytes()) {
        return {};
    }
    return image;
}
