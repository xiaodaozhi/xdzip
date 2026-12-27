#pragma once

#include <QFileInfo>
#include <QSaveFile>
#ifdef Q_OS_WIN
#include <QThread>
#endif

namespace xdzip {
// Callers serialize writes to the same target. A failure leaves the previous
// file in place, including when Windows denies the final rename.
inline bool atomicWrite(const QString &path, const QByteArray &bytes) {
#ifdef Q_OS_WIN
    unsigned int attempt = 0;
#endif
    for (;;) {
        if (QFileInfo(path).isSymLink())
            return false;
        QSaveFile output(path);
        output.setDirectWriteFallback(false);
        if (!output.open(QIODevice::WriteOnly))
            return false;
        output.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
        if (output.write(bytes) != bytes.size())
            return false;
        if (output.commit())
            return true;
#ifdef Q_OS_WIN
        // A reader that omits delete sharing can temporarily deny Windows rename.
        // Qt exposes RenameError, not a stable native error code after cleanup.
        // Failed commit consumes its temporary file; recreate it with the same
        // bytes while the caller's lock remains held, never writing in place.
        if (output.error() != QFileDevice::RenameError || attempt >= 4)
            return false;
        // Four backoffs total 75 ms; do not process events and re-enter save.
        QThread::msleep(5UL << attempt++);
#else
        return false;
#endif
    }
}
} // namespace xdzip
