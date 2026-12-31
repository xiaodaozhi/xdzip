#pragma once

#include <QObject>
#include <QRect>
#include <QtQml/qqmlregistration.h>

class QWindow;
class QScreen;

class WindowWorkArea : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("WindowWorkArea is attached to a window")
    QML_ATTACHED(WindowWorkArea)
    Q_PROPERTY(QRect geometry READ geometry NOTIFY geometryChanged)

  public:
    static WindowWorkArea *qmlAttachedProperties(QObject *object);
    QRect geometry() const;
    Q_INVOKABLE void keepVisible();

  signals:
    void geometryChanged();
    void placementRequested();

  private:
    explicit WindowWorkArea(QWindow *window);
    void watch(QScreen *screen);
    QWindow *const m_window;
    QMetaObject::Connection m_available;
};
