#include "PopupPresentation.h"
#include "EditorLatency.h"

#include <QEvent>
#include <QGuiApplication>
#include <QPointer>
#include <QSGRendererInterface>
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

#ifdef Q_OS_WIN
HWND cloakWindow(QQuickWindow *window) {
    window->create();
    if (!window->handle())
        return nullptr;
    const auto hwnd = reinterpret_cast<HWND>(window->winId());
    DWORD cloaked = 0;
    const BOOL hide = TRUE;
    if (FAILED(DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &cloaked, sizeof(cloaked))) ||
        (cloaked & DWM_CLOAKED_APP) ||
        FAILED(DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &hide, sizeof(hide))))
        return nullptr;
    return hwnd;
}

void uncloakWindow(QQuickWindow *window, HWND hwnd) {
    if (window->handle() && reinterpret_cast<HWND>(window->winId()) == hwnd) {
        const BOOL hide = FALSE;
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &hide, sizeof(hide));
    }
}

#endif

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
        m_cloakedWindow = cloakWindow(window);
        if (m_cloakedWindow)
            return;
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
            uncloakWindow(m_window, m_cloakedWindow);
        } else
#endif
        {
            m_window->setOpacity(m_opacity);
        }
        if (m_activate && m_window->isVisible() && m_window->visibility() != QWindow::Minimized)
            activateWindow(m_window);
        if (m_window->objectName() == "entryViewerWindow" && m_window->isVisible())
            xdzip::traceEditorStage(u"viewer.reveal");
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

void PopupPresentation::configureRendering() {
#ifdef Q_OS_WIN
    // Qt 6.8's D3D11 beginFrame waits on the DXGI latency object before
    // synchronizing the scene, while the GUI thread is blocked. Keep vsync
    // at Present, but skip that extra wait. Respect explicit driver tuning.
    if (QGuiApplication::platformName() == QStringLiteral("windows") &&
        !qEnvironmentVariableIsSet("QT_D3D_MAX_FRAME_LATENCY") &&
        QQuickWindow::graphicsApi() == QSGRendererInterface::Direct3D11)
        qputenv("QT_D3D_MAX_FRAME_LATENCY", "0");
#endif
}

void PopupPresentation::polish(QQuickItem *item) {
    item->ensurePolished();
    for (auto *child : item->childItems())
        child->ensurePolished();
}

bool PopupPresentation::supportsEditorRenderingReuse() {
#ifdef Q_OS_WIN
    return QGuiApplication::platformName() == QStringLiteral("windows") &&
           QQuickWindow::graphicsApi() == QSGRendererInterface::Direct3D11;
#else
    return false;
#endif
}

bool PopupPresentation::idleForEditorPreparation() {
#ifdef Q_OS_WIN
    LASTINPUTINFO input{sizeof(LASTINPUTINFO), 0};
    return !GetLastInputInfo(&input) || DWORD(GetTickCount() - input.dwTime) >= 250;
#else
    return true;
#endif
}

void PopupPresentation::traceEditorStage(const QString &stage) {
    xdzip::traceEditorStage(stage);
}

void PopupPresentation::prepareHidden(QQuickWindow *window) {
    if (!window || window->isVisible())
        return;
    xdzip::traceEditorStage(u"warm.native.begin");
    polish(window->contentItem());
#ifdef Q_OS_WIN
    // An expose waits for the render thread to create the D3D11 device and
    // submit a frame. Keep the idle window genuinely unexposed.
    if (QGuiApplication::platformName() == QStringLiteral("windows"))
        window->create();
#endif
    xdzip::traceEditorStage(u"warm.native.end");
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
    const bool editor = window->objectName() == "entryViewerWindow";
    if (editor) {
        if (!window->isSceneGraphInitialized()) {
            QObject::connect(
                window, &QQuickWindow::sceneGraphInitialized, window,
                [] { xdzip::traceEditorStage(u"viewer.graphics.ready"); },
                static_cast<Qt::ConnectionType>(Qt::DirectConnection | Qt::SingleShotConnection));
        }
        xdzip::traceEditorStage(u"viewer.show.begin");
    }
    window->show();
    if (editor)
        xdzip::traceEditorStage(u"viewer.show.end");
    // Native creation can consume the entire fallback interval on a cold show.
    if (firstFrame)
        firstFrame->startFallbackTimer();
    else if (!waitForFrame && activate)
        activateWindow(window);
}

#include "PopupPresentation.moc"
