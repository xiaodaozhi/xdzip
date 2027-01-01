// apps/desktop/ApplicationSessions.h

#pragma once
#include "BrowserController.h"
#include "ShellActionRequest.h"
#include <QPointer>
#include <QQuickWindow>
#include <memory>
#include <vector>
class QQmlEngine;
class DesktopIntegration;
class UiPreferences;
class QMessageBox;

class ApplicationSessions final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool shellTrayAvailable READ shellTrayAvailable NOTIFY sessionsChanged)
    Q_PROPERTY(bool taskEntryAvailable READ taskEntryAvailable NOTIFY sessionsChanged)
    Q_PROPERTY(QObject *taskBook READ taskBook CONSTANT)
    Q_PROPERTY(QVariantList tasks READ tasks NOTIFY tasksChanged)
    Q_PROPERTY(bool hasFinishedTasks READ hasFinishedTasks NOTIFY tasksChanged)
    Q_PROPERTY(QAbstractItemModel *taskModel READ taskModel CONSTANT)
    Q_PROPERTY(int activeTaskCount READ activeTaskCount NOTIFY tasksChanged)
    Q_PROPERTY(bool hasFileClipboard READ hasFileClipboard NOTIFY sessionsChanged)
    Q_PROPERTY(QString copyOrigin READ copyOrigin NOTIFY sessionsChanged)
    Q_PROPERTY(int sessionCount READ sessionCount NOTIFY sessionsChanged)
    Q_PROPERTY(bool quitDecisionPending READ quitDecisionPending NOTIFY quitDecisionPendingChanged)
  public:
    ApplicationSessions(QQmlEngine *engine, UiPreferences *settings, QObject *parent = nullptr);
    ~ApplicationSessions() override;
    void adopt(QQuickWindow *window);
    void setDesktop(DesktopIntegration *desktop);
    void open(const QStringList &paths);
    bool shellAction(const QJsonObject &request);
    bool shellTrayAvailable() const;
    bool taskEntryAvailable() const;
    bool ownsTaskPrompt(QQuickWindow *window) const;
    Q_INVOKABLE void showMainWindow();
    Q_SLOT void checkShellWindows();
    Q_SLOT void shellAvailabilityChanged();
    Q_INVOKABLE void openPath(const QString &path);
    Q_INVOKABLE void cancelPendingOpen(const QString &id);
    Q_INVOKABLE void newSession();
    Q_INVOKABLE QObject *panePage(const QString &owner, bool right);
    Q_INVOKABLE void releasePanes(const QString &owner);
    Q_INVOKABLE QObject *peer(const QString &id) const;
    Q_INVOKABLE QStringList discoverySources(BrowserController *active) const;
    Q_INVOKABLE bool openPlace(const QVariantMap &place);
    Q_INVOKABLE bool reopenTab();
    Q_INVOKABLE void saveWorkspace();
    Q_INVOKABLE bool updateCompared(BrowserController *source, const QString &session,
                                    const QStringList &ids, const QString &path);
    void restoreWorkspace();
    Q_INVOKABLE void activateId(const QString &id);
    Q_INVOKABLE QVariantList conversionControllers(QQuickWindow *window) const;
    bool hasFileClipboard() const;
    QString copyOrigin() const;
    bool canPaste(BrowserController *target) const;
    Q_INVOKABLE void copyEntries(const QString &id);
    Q_INVOKABLE bool pasteEntries(const QString &id, const QString &directory);
    Q_INVOKABLE QVariantMap copyTargetAt(const QString &id, const QPointF &global) const;
    Q_INVOKABLE bool dropEntries(const QString &id, const QString &token,
                                 const QVariantMap &destination);
    Q_INVOKABLE void togglePinned(const QString &id);
    Q_INVOKABLE void moveTab(const QString &id, int targetIndex);
    Q_INVOKABLE void closeSession(const QString &id);
    Q_INVOKABLE void closeOtherSessions(const QString &id);
    Q_INVOKABLE void closeSessionsToRight(const QString &id);
    Q_INVOKABLE void closeWindow(QQuickWindow *window);
    Q_INVOKABLE void focusWindow(QQuickWindow *window);
    Q_INVOKABLE void command(const QString &command);
    QObject *taskBook() {
        return &m_book;
    }
    Q_INVOKABLE bool replayRecord(const QString &id, bool resume);
    Q_INVOKABLE void controlTask(const QString &identity, const QString &action);
    Q_INVOKABLE void showTask(const QString &identity);
    Q_INVOKABLE void clearFinishedTasks();
    bool hasFinishedTasks() const;
    Q_INVOKABLE void requestQuit();
    Q_INVOKABLE void requestRestart();
    // Called only after an update provider has prepared its installation handoff.
    // Busy tasks are never cancelled implicitly for an update.
    bool prepareForUpdate();
#ifdef Q_OS_WIN
    bool idleForStoreUpdate() const;
    bool quitForStoreUpdate();
#endif
    bool updatePending() const {
        return m_updatePending;
    }
    bool quitDecisionPending() const {
        return m_quitDecisionPending;
    }
    Q_INVOKABLE void cancelQuit() {
        if (m_quitting)
            return;
        m_wait = false;
        m_restart = false;
        setQuitDecisionPending(false);
    }
    bool restartRequested() const {
        return m_restart;
    }
    bool isClosing() const {
        return m_quitting;
    }
    Q_INVOKABLE void confirmQuit(bool wait);
    QVariantList tasks() const;
    int activeTaskCount() const;
    int sessionCount() const {
        return int(m_sessions.size());
    }
    QAbstractItemModel *taskModel() {
        return &m_tasks;
    }
    QQuickWindow *activeWindow() const {
        return m_active;
    }
    QList<QQuickWindow *> windows() const;
  signals:
    void tasksChanged();
    void sessionsChanged();
    void quitDecisionPendingChanged();
    void closing();
    void readyToQuit();
    void readyForUpdate();

  private:
    bool visitResolved(const QVariantMap &place, const QString &identity);
    void openResolved(const QString &path, const QString &identity);
    struct Session {
        QString id, path, pendingPath;
        quint64 tabOrder = 0;
        bool pinned = false;
        QPointer<QObject> page;
        QPointer<BrowserController> controller;
        QPointer<QQuickWindow> window;
        QString paneOwner;
        bool rightPane = false;
        bool operationOnly = false;
        bool closed = false;
        bool retiring = false;
    };
    Session *copySession(const QString &id) const;
    bool clipboardMatchesCopy() const;
    void clearCopy();
    void publishClipboardFiles(const QByteArray &token);
    std::shared_ptr<NativeExportState> m_copyFiles;
    quint32 m_localCopySequence = 0;
    QString m_copyOrigin;
    QList<QVariantMap> m_closedTabs;
    bool m_restoringTabs = false;
    QByteArray m_copyToken;
    QVariantMap m_copySelection;
    Session *add(QQuickWindow *window, QObject *page);
    Session *create(bool newWindow, QQuickWindow *target = nullptr);
    void ensureWelcome(QQuickWindow *window);
    bool archiveMutationPending(const Session *session) const;
    void schedulePendingOpens();
    void cancelPendingActivation();
    Session *current() const;
    std::vector<Session *> visibleTabs(QQuickWindow *window) const;
    void activate(Session *session, bool reveal = true);
    void refresh();
    void reap(Session *session);
    void closeTabSet(Session *anchor, const std::vector<Session *> &targets);
    void closeAround(const QString &id, bool rightOnly);
    void closeWindowDialogs(Session *session);
    bool deferEntryWindowClose(const std::vector<Session *> &sessions, std::function<void()> retry);
    void continueEntryWindowClose(bool accepted);
    void checkQuit();
    bool canPrepareForUpdate() const;
    void setQuitDecisionPending(bool pending) {
        if (m_quitDecisionPending == pending)
            return;
        m_quitDecisionPending = pending;
        emit quitDecisionPendingChanged();
    }
    QQmlEngine *m_engine;
    UiPreferences *m_settings;
    QPointer<DesktopIntegration> m_desktop;
    QPointer<QQuickWindow> m_traySettings;
    QPointer<QQuickWindow> m_active;
    QList<QPointer<QQuickWindow>> m_windows;
    std::vector<std::unique_ptr<Session>> m_sessions;
    TaskBook m_book;
    TaskListModel m_tasks;
    bool m_offeredRecovery = false;
    QHash<QString, QByteArray> m_shellRequests;
    bool m_quitting = false, m_wait = false, m_quitEmitted = false, m_restart = false;
    bool m_presentationReady = false;
    bool m_updatePending = false;
    bool m_pendingOpenDrainScheduled = false;
    bool m_quitDecisionPending = false;
    QList<QPointer<EntryViewDocument>> m_entryWindowsToClose;
    qsizetype m_entryCloseIndex = 0;
    QMetaObject::Connection m_entryDecision;
    std::function<void()> m_afterEntryClose;
    quint64 m_activationGeneration = 0;
    QList<QMetaObject::Connection> m_modalConnections;
    QPointer<QMessageBox> m_limitDialog;
};
