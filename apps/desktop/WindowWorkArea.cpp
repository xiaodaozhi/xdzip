#include "WindowWorkArea.h"

#include <QGuiApplication>
#include <QScreen>
#include <QWindow>

WindowWorkArea *WindowWorkArea::qmlAttachedProperties(QObject *object) {
    auto *window = qobject_cast<QWindow *>(object);
    return window ? new WindowWorkArea(window) : nullptr;
}

WindowWorkArea::WindowWorkArea(QWindow *window) : QObject(window), m_window(window) {
    watch(window->screen());
    connect(window, &QWindow::screenChanged, this, [this](QScreen *screen) {
        watch(screen);
        emit geometryChanged();
        // Let the native move continue across the seam. Only an oversized frame
        // needs intervention on a normal screen transition.
        const auto frame = m_window->frameGeometry().size();
        const auto area = geometry().size();
        if (area.isValid() && frame.boundedTo(area) != frame)
            emit placementRequested();
    });
    // Qt migrates windows after notifying observers. Only repair windows on the
    // departing display, after Qt has chosen their replacement screen.
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, [this](QScreen *screen) {
        if (m_window->screen() == screen)
            emit placementRequested();
    });
}

void WindowWorkArea::watch(QScreen *screen) {
    disconnect(m_available);
    if (screen) {
        m_available = connect(screen, &QScreen::availableGeometryChanged, this, [this] {
            emit geometryChanged();
            emit placementRequested();
        });
    }
}

QRect WindowWorkArea::geometry() const {
    auto *screen = m_window->screen();
    if (!screen)
        screen = QGuiApplication::primaryScreen();
    return screen ? screen->availableGeometry() : QRect{};
}

void WindowWorkArea::keepVisible() {
    const auto area = geometry();
    if (!area.isValid() || m_window->visibility() != QWindow::Windowed)
        return;
    const auto margins = m_window->frameMargins();
    const auto capacity = area.marginsRemoved(margins).size().expandedTo(m_window->minimumSize());
    const auto size = m_window->size()
                          .expandedTo(m_window->minimumSize())
                          .boundedTo(m_window->maximumSize())
                          .boundedTo(capacity);
    if (size != m_window->size())
        m_window->resize(size);
    if (QGuiApplication::platformName().startsWith(QStringLiteral("wayland")))
        return;
    const auto frame = m_window->frameGeometry();
    const QPoint position(
        qBound(area.x(), frame.x(), area.x() + qMax(0, area.width() - frame.width())),
        qBound(area.y(), frame.y(), area.y() + qMax(0, area.height() - frame.height())));
    if (position != frame.topLeft())
        m_window->setFramePosition(position);
}
