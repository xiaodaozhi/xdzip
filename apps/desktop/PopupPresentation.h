#pragma once

#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml/qqmlregistration.h>
#include <functional>

class PopupPresentation : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

  public:
    using QObject::QObject;

    static void configureRendering();
    static void prepareViewerGraphics(QQuickWindow *window, std::function<void(bool)> finished);
    Q_INVOKABLE static void polish(QQuickItem *item);
    Q_INVOKABLE static bool supportsEditorRenderingReuse();
    Q_INVOKABLE static bool idleForEditorPreparation();
    Q_INVOKABLE static void traceEditorStage(const QString &stage);
    Q_INVOKABLE static void prepareHidden(QQuickWindow *window);
    Q_INVOKABLE static void present(QQuickWindow *window, bool activate);
};
