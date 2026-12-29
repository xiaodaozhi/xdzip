#pragma once
#include <QQuickWindow>

// Geometry tests may set up a dialog directly. Use its production factory
// so finding it does not require every new tab to instantiate every window.
inline QQuickWindow *sessionDialog(QObject *owner, const QString &name) {
    if (auto *existing = owner->findChild<QQuickWindow *>(name))
        return existing;
    auto *page = owner->property("activePage").value<QObject *>();
    if (!page)
        page = owner;
    QVariant dialog;
    if (page->metaObject()->indexOfMethod("ensureSessionDialog(QString)") >= 0)
        QMetaObject::invokeMethod(page, "ensureSessionDialog", Q_RETURN_ARG(QVariant, dialog),
                                  Q_ARG(QString, name));
    return dialog.value<QQuickWindow *>();
}
