#include "WindowsStoreUpdate.h"
#include "ApplicationSessions.h"
#include <QApplication>
#include <QWindow>

namespace {
using namespace std::chrono_literals;
constexpr auto normalInterval = 5min;
constexpr auto activeInterval = 2s;
constexpr auto discoveryWindow = 30s;
} // namespace

WindowsStoreUpdate::WindowsStoreUpdate(ApplicationSessions *sessions,
                                       std::shared_ptr<StoreUpdateSource> source)
    : QObject(sessions), m_sessions(sessions), m_source(std::move(source)) {
    m_poll.setSingleShot(true);
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(250);
    connect(&m_poll, &QTimer::timeout, this, &WindowsStoreUpdate::check);
    connect(&m_debounce, &QTimer::timeout, this, &WindowsStoreUpdate::check);
    connect(
        m_source.get(), &StoreUpdateSource::deploymentChanged, this,
        [this](bool active) {
            // The catalog can announce a new package before the Store lists it.
            m_discovery = active ? QDeadlineTimer(discoveryWindow) : QDeadlineTimer();
            m_active = active;
            schedule();
        },
        Qt::QueuedConnection);
    connect(m_source.get(), &StoreUpdateSource::changed, this, &WindowsStoreUpdate::schedule,
            Qt::QueuedConnection);
    connect(m_source.get(), &StoreUpdateSource::checked, this, &WindowsStoreUpdate::checked,
            Qt::QueuedConnection);
    connect(m_source.get(), &StoreUpdateSource::unavailable, this, &QObject::deleteLater,
            Qt::QueuedConnection);
    connect(sessions, &ApplicationSessions::sessionsChanged, this,
            &WindowsStoreUpdate::activityChanged);
    connect(sessions, &ApplicationSessions::closing, this, &QObject::deleteLater);
    qApp->installEventFilter(this);
    m_poll.start(normalInterval);
    activityChanged();
}

bool WindowsStoreUpdate::eventFilter(QObject *object, QEvent *event) {
    if ((event->type() == QEvent::Show || event->type() == QEvent::Hide) && object->isWindowType())
        QTimer::singleShot(0, this, &WindowsStoreUpdate::schedule);
    return false;
}

void WindowsStoreUpdate::activityChanged() {
    const bool idle = m_sessions->idleForStoreUpdate();
    if (idle == m_idle)
        return;
    m_idle = idle;
    schedule();
}

void WindowsStoreUpdate::schedule() {
    m_confirming = false;
    m_poll.stop();
    if (m_checking)
        m_invalidated = true;
    else if (!m_debounce.isActive())
        m_debounce.start();
}

void WindowsStoreUpdate::check() {
    m_idle = m_sessions->idleForStoreUpdate();
    if (m_checking)
        return;
    if (!m_idle && !m_active) {
        m_poll.start(normalInterval);
        return;
    }
    m_checking = true;
    m_invalidated = false;
    m_source->query();
}

void WindowsStoreUpdate::checked(StoreUpdateSource::State state) {
    using State = StoreUpdateSource::State;
    if (!m_checking)
        return;
    m_checking = false;
    if (m_invalidated) {
        schedule();
        return;
    }
    if (state != State::Missing)
        m_discovery = QDeadlineTimer();
    m_active = state == State::Active || !m_discovery.hasExpired();
    if (state != State::Blocked || !m_sessions->idleForStoreUpdate()) {
        m_confirming = false;
        // A slow read must finish before the next poll can be armed.
        m_poll.start(m_active ? activeInterval : normalInterval);
        return;
    }
    if (!m_confirming) {
        // Never act on a cached event. Give queued activations a turn and read
        // the current queue and registration again before committing to exit.
        m_confirming = true;
        m_debounce.start();
        return;
    }
    m_confirming = false;
    m_sessions->quitForStoreUpdate();
}
