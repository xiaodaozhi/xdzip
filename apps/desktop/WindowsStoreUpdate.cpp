#include "WindowsStoreUpdate.h"
#include "ApplicationSessions.h"
#include <QApplication>
#include <QWindow>

WindowsStoreUpdate::WindowsStoreUpdate(ApplicationSessions *sessions,
                                       std::shared_ptr<StoreUpdateSource> source)
    : QObject(sessions), m_sessions(sessions), m_source(std::move(source)) {
    m_poll.setInterval(std::chrono::minutes(5));
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(250);
    connect(&m_poll, &QTimer::timeout, this, &WindowsStoreUpdate::schedule);
    connect(&m_debounce, &QTimer::timeout, this, &WindowsStoreUpdate::check);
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
    m_poll.start();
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
    if (m_checking)
        m_invalidated = true;
    else
        m_debounce.start();
}

void WindowsStoreUpdate::check() {
    m_idle = m_sessions->idleForStoreUpdate();
    if (m_checking || !m_idle)
        return;
    m_checking = true;
    m_invalidated = false;
    m_source->query();
}

void WindowsStoreUpdate::checked(bool blocked) {
    if (!m_checking)
        return;
    m_checking = false;
    if (m_invalidated) {
        schedule();
        return;
    }
    if (!blocked || !m_sessions->idleForStoreUpdate()) {
        m_confirming = false;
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
