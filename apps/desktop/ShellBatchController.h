#pragma once
#include "BrowserController.h"
#include "ShellActionRequest.h"
#include <QSet>

class ShellBatchController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(BrowserController *reader READ reader CONSTANT)
    Q_PROPERTY(QString presetName READ presetName NOTIFY changed)
    Q_PROPERTY(bool active READ active NOTIFY changed)
    Q_PROPERTY(bool finished READ finished NOTIFY changed)
    Q_PROPERTY(bool choosing READ choosing NOTIFY changed)
    Q_PROPERTY(QVariantList actions READ actions NOTIFY changed)
    Q_PROPERTY(QVariantList results READ results NOTIFY changed)
    Q_PROPERTY(QString summary READ summary NOTIFY changed)
    Q_PROPERTY(int archiveCount READ archiveCount NOTIFY changed)
    Q_PROPERTY(bool creating READ creating NOTIFY changed)
    Q_PROPERTY(int retryCount READ retryCount NOTIFY changed)
  public:
    explicit ShellBatchController(QObject *parent = nullptr);
    BrowserController *reader() {
        return &m_reader;
    }
    void begin(const ShellActionRequest &request, const QString &config = {},
               const QVariantList &items = {});
    QString presetName() const {
        return m_presetName;
    }
    bool active() const;
    bool finished() const {
        return m_stage == Finished;
    }
    bool choosing() const {
        return m_stage == Choosing;
    }
    bool creating() const {
        return m_request.action == "zip" || m_request.action == "7z" ||
               m_request.action == "create" || m_request.action == "separate-zip";
    }
    int archiveCount() const {
        return m_request.paths.size();
    }
    QVariantList actions() const;
    QVariantList results() const {
        return m_results;
    }
    QString summary() const;
    Q_INVOKABLE void choose(const QString &action);
    Q_INVOKABLE void cancel();
    int retryCount() const;
    Q_INVOKABLE void retryFailed(const QString &target);
    Q_INVOKABLE void openTarget(int index);
    Q_INVOKABLE void configureExtraction(const QString &target, int layout, int conflict,
                                         bool highRatio, bool openAfter,
                                         const QString &identity = {},
                                         const QVariantMap &rules = {});
    Q_INVOKABLE void configuringCreation();
  signals:
    void changed();
    void configureCreate(const QVariantList &inputs, const QString &target, const QString &name,
                         bool sevenZip);
    void configureExtract();
    void creationRejected();
    void showTask(const QString &id);
    void showSummary();

  private:
    friend class ShellTest;
    std::function<bool(const QString &)> m_directoryOpener;
    enum Stage { Choosing, Configuring, Opening, Target, Submitting, Running, Finished };
    void startAction(const QString &action);
    void schedule();
    void step();
    void next();
    void record(const QString &status, const QString &error = {}, const QString &target = {},
                bool cleanupWarning = false, bool outcomeUncertain = false,
                const QVariantMap &task = {});
    void accepted(const QString &id);
    BrowserController m_reader;
    ShellActionRequest m_request;
    QString m_menuConfig, m_presetName;
    QVariantList m_menuItems;
    QVariantMap m_rules, m_completedOutput;
    bool m_unavailable = false, m_incomplete = false;
    Stage m_stage = Choosing;
    QList<QStringList> m_jobs;
    QVariantList m_results;
    QVariantList m_retryJobs;
    bool m_retryTargetChanged = false;
    QSet<QString> m_groups;
    QString m_task, m_target, m_targetIdentity;
    int m_index = 0, m_layout = 2, m_conflict = 0;
    bool m_scheduled = false, m_cancelled = false, m_highRatio = false, m_openAfter = false;
    bool m_chooseTarget = false;
    bool m_configuredCreation = false;
};
