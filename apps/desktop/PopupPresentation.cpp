#include "PopupPresentation.h"

#include <QEvent>
#include <QGuiApplication>
#include <QPointer>
#include <QTimer>

#ifdef Q_OS_WIN
#include <qt_windows.h>

#include <dwmapi.h>
#endif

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
        window->installEventFilter(this);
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
#ifdef Q_OS_WIN
        // Cloak the native frame and shadow during preparation. Keep the
        // window's real opacity so Qt can retain its existing layered style.
        window->create();
        if (window->handle()) {
            const auto nativeWindow = reinterpret_cast<HWND>(window->winId());
            DWORD cloaked = 0;
            const BOOL hide = TRUE;
            if (SUCCEEDED(DwmGetWindowAttribute(nativeWindow, DWMWA_CLOAKED, &cloaked,
                                                sizeof(cloaked))) &&
                !(cloaked & DWM_CLOAKED_APP) &&
                SUCCEEDED(DwmSetWindowAttribute(nativeWindow, DWMWA_CLOAK, &hide, sizeof(hide)))) {
                m_cloakedWindow = nativeWindow;
                return;
            }
        }
#endif
        m_window->setOpacity(0);
    }

    void startFallbackTimer() {
        // Count time spent waiting for a frame, including when a minimized
        // owner or suspended renderer prevents swaps.
        QTimer::singleShot(500, this, [this] { finish(); });
    }

    bool pending() const {
        return !m_finished;
    }
    void requestActivation() {
        m_activate = true;
    }

  private:
    bool eventFilter(QObject *, QEvent *event) override {
        // Qt sends Hide after the native hide. visibleChanged(false) can
        // arrive earlier and would briefly reveal a canceled window.
        if (event->type() == QEvent::Hide)
            finish();
        return false;
    }

    void finish() {
        if (m_finished)
            return;
        m_finished = true;
        disconnect(m_sync);
        m_window->removeEventFilter(this);
#ifdef Q_OS_WIN
        if (m_cloakedWindow) {
            if (m_window->handle() &&
                reinterpret_cast<HWND>(m_window->winId()) == m_cloakedWindow) {
                const BOOL hide = FALSE;
                DwmSetWindowAttribute(m_cloakedWindow, DWMWA_CLOAK, &hide, sizeof(hide));
            }
        } else
#endif
        {
            m_window->setOpacity(m_opacity);
        }
        if (m_activate && m_window->isVisible() && m_window->visibility() != QWindow::Minimized)
            activateWindow(m_window);
        deleteLater();
    }

    QQuickWindow *m_window;
    qreal m_opacity;
    bool m_activate;
    bool m_finished = false;
    QMetaObject::Connection m_sync;
#ifdef Q_OS_WIN
    HWND m_cloakedWindow = nullptr;
#endif
};

FirstFrame *pendingFirstFrame(QQuickWindow *window) {
    const auto gates = window->findChildren<FirstFrame *>(Qt::FindDirectChildrenOnly);
    for (auto *gate : gates)
        if (gate->pending())
            return gate;
    return nullptr;
}

} // namespace

void PopupPresentation::polish(QQuickItem *item) {
    item->ensurePolished();
    for (auto *child : item->childItems())
        child->ensurePolished();
}

void PopupPresentation::prepareHidden(QQuickWindow *window) {
    if (!window || window->isVisible())
        return;
    polish(window->contentItem());
#ifdef Q_OS_WIN
    // Also arm the compositor gate while idle. It has no timeout until show()
    // and the native window stays hidden throughout preparation.
    if (QGuiApplication::platformName() == QStringLiteral("windows") && window->opacity() > 0 &&
        !pendingFirstFrame(window))
        new FirstFrame(window, false);
#endif
}

void PopupPresentation::present(QQuickWindow *window, bool activate) {
    QPointer<FirstFrame> firstFrame = pendingFirstFrame(window);
    if (firstFrame && activate)
        firstFrame->requestActivation();
    if (window->isVisible()) {
        if (!firstFrame && activate)
            activateWindow(window);
        return;
    }
    polish(window->contentItem());
    // Wait for the first Qt Quick frame on Windows. Use normal platform
    // presentation elsewhere.
    const bool waitForFrame =
        QGuiApplication::platformName() == QStringLiteral("windows") && window->opacity() > 0;
    if (waitForFrame && !firstFrame)
        firstFrame = new FirstFrame(window, activate);
    window->show();
    // Native creation can consume the entire fallback interval on a cold show.
    if (firstFrame)
        firstFrame->startFallbackTimer();
    else if (!waitForFrame && activate)
        activateWindow(window);
}

#include "PopupPresentation.moc"
