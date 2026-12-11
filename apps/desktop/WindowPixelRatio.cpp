#include "WindowPixelRatio.h"

#include <QEvent>
#include <QScreen>
#include <QWindow>

WindowPixelRatio *WindowPixelRatio::qmlAttachedProperties(QObject *object) {
    return new WindowPixelRatio(object);
}

WindowPixelRatio::WindowPixelRatio(QObject *object) : QObject(object) {
    if (auto *window = qobject_cast<QWindow *>(object)) {
        m_value = window->devicePixelRatio();
        window->installEventFilter(this);
        connect(window, &QWindow::screenChanged, this, &WindowPixelRatio::update);
    }
}

bool WindowPixelRatio::eventFilter(QObject *watched, QEvent *event) {
    if (event->type() == QEvent::DevicePixelRatioChange)
        update();
    return QObject::eventFilter(watched, event);
}

void WindowPixelRatio::update() {
    const qreal ratio = static_cast<QWindow *>(parent())->devicePixelRatio();
    if (qFuzzyCompare(m_value, ratio))
        return;
    m_value = ratio;
    emit valueChanged();
}
