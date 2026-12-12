#pragma once
#include "UiFont.h"
#include <QDesktopServices>
#include <QFileDialog>
#include <QFileInfo>
#include <QGuiApplication>
#include <QPointer>
#include <QTimer>
#include <QUrl>
#include <QWindow>
#ifdef Q_OS_MACOS
#include "MacArchiveLocation.h"
#endif

inline bool openOutputDirectory(const QString &directory) {
#ifdef Q_OS_MACOS
    return showDirectoryInFinder(directory);
#else
    return !directory.isEmpty() && QFileInfo(directory).isDir() &&
           QDesktopServices::openUrl(QUrl::fromLocalFile(directory));
#endif
}

// Keep the native selector independent, but give it the window that initiated it.
// A guarded pointer prevents a queued focus restoration from reviving a closed owner.
inline bool execOwnedFileDialog(QFileDialog &dialog, QWindow *caller) {
    const QPointer<QWindow> owner(caller ? caller : QGuiApplication::focusWindow());
    dialog.setWindowModality(Qt::ApplicationModal);
    dialog.setFont(systemUserDataFont(dialog.font()));
    dialog.winId();
    if (owner)
        dialog.windowHandle()->setTransientParent(owner);
    const bool accepted = dialog.exec() == QDialog::Accepted;
    QTimer::singleShot(0, qApp, [owner] {
        if (owner && owner->isVisible()) {
            owner->raise();
            owner->requestActivate();
        }
    });
    return accepted;
}
