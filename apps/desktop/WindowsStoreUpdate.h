#pragma once
#include <QObject>
#include <QTimer>
#include <memory>

class ApplicationSessions;

// The worker owns the WinRT objects. Only queued notifications cross to the UI.
class StoreUpdateSource : public QObject {
    Q_OBJECT
  public:
    virtual void query() = 0;
  signals:
    void changed();
    void checked(bool blocked);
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
    void checked(bool blocked);
    ApplicationSessions *m_sessions;
    std::shared_ptr<StoreUpdateSource> m_source;
    QTimer m_poll, m_debounce;
    bool m_idle = false, m_checking = false, m_invalidated = false, m_confirming = false;
};

void watchWindowsStoreUpdates(ApplicationSessions *sessions);
