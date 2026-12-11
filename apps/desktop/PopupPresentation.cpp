#include "PopupPresentation.h"

#include <QGuiApplication>
#include <QTimer>

namespace {
void activateWindow(QQuickWindow *window) {
    window->raise();
    window->requestActivate();
}

class FirstFrame : public QObject {
    Q_OBJECT

  public:
    FirstFrame(QQuickWindow *window, bool activate)
        : QObject(window), m_window(window), m_opacity(window->opacity()), m_activate(activate) {
        connect(window, &QWindow::visibleChanged, this, [this](bool visible) {
            if (!visible)
                finish();
        });
        // Synchronization happens with the GUI thread blocked. Arm the swap
        // here so a frame already rendering before present() cannot reveal it.
        m_sync = connect(
            window, &QQuickWindow::afterSynchronizing, this,
            [this] {
                connect(
                    m_window, &QQuickWindow::frameSwapped, this, [this] { finish(); },
                    static_cast<Qt::ConnectionType>(Qt::QueuedConnection |
                                                    Qt::SingleShotConnection));
            },
            static_cast<Qt::ConnectionType>(Qt::DirectConnection | Qt::SingleShotConnection));
        // A minimized owner, suspended renderer or lost surface can prevent
        // swaps. Do not leave an invisible modal window blocking input.
        QTimer::singleShot(500, this, [this] { finish(); });
        window->setOpacity(0);
    }

    bool pending() const {
        return !m_finished;
    }
    void requestActivation() {
        m_activate = true;
    }

  private:
    void finish() {
        if (m_finished)
            return;
        m_finished = true;
        disconnect(m_sync);
        m_window->setOpacity(m_opacity);
        if (m_activate && m_window->isVisible() && m_window->visibility() != QWindow::Minimized)
            activateWindow(m_window);
        deleteLater();
    }

    QQuickWindow *m_window;
    qreal m_opacity;
    bool m_activate;
    bool m_finished = false;
    QMetaObject::Connection m_sync;
};

} // namespace

void PopupPresentation::polish(QQuickItem *item) {
    item->ensurePolished();
    for (auto *child : item->childItems())
        child->ensurePolished();
}

void PopupPresentation::present(QQuickWindow *window, bool activate) {
    if (window->isVisible()) {
        const auto gates = window->findChildren<FirstFrame *>(Qt::FindDirectChildrenOnly);
        for (auto *gate : gates) {
            if (!gate->pending())
                continue;
            if (activate)
                gate->requestActivation();
            return;
        }
        if (activate)
            activateWindow(window);
        return;
    }
    polish(window->contentItem());
    // The Windows platform plugin can expose an opacity-zero native window
    // while Qt Quick renders. Use normal platform presentation elsewhere.
    const bool waitForFrame =
        QGuiApplication::platformName() == QStringLiteral("windows") && window->opacity() > 0;
    if (waitForFrame)
        new FirstFrame(window, activate);
    window->show();
    if (!waitForFrame && activate)
        activateWindow(window);
}

#include "PopupPresentation.moc"
