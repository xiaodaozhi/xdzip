#pragma once
#include <QDeadlineTimer>
#include <QObject>
#include <QTimer>
#include <memory>

class ApplicationSessions;

// The worker owns the WinRT objects. Only queued notifications cross to the UI.
class StoreUpdateSource : public QObject {
    Q_OBJECT
  public:
    enum class State { Missing, Active, Blocked, Inactive };
    Q_ENUM(State)
    virtual void query() = 0;
  signals:
    void deploymentChanged(bool active);
    void changed();
    void checked(State state);
    void unavailable();
};

class WindowsStoreUpdate final : public QObject {
  public:
    WindowsStoreUpdate(ApplicationSessions *sessions, std::shared_ptr<StoreUpdateSource> source);

  private:
    bool eventFilter(QObject *object, QEvent *event) override;
    void activityChanged();
    void schedule();
    void check();
    void checked(StoreUpdateSource::State state);
    ApplicationSessions *m_sessions;
    std::shared_ptr<StoreUpdateSource> m_source;
    QTimer m_poll, m_debounce;
    QDeadlineTimer m_discovery;
    bool m_active = false;
    bool m_idle = false, m_checking = false, m_invalidated = false, m_confirming = false;
};

void watchWindowsStoreUpdates(ApplicationSessions *sessions);
