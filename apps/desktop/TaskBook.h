#pragma once
#include "xdzip-qt-bridge/src/lib.rs.h"
#include <QLockFile>
#include <QObject>
#include <QSet>
#include <QVariantMap>
#include <memory>

struct TaskClaim {
    QStringList reads;
    QString write;
    QByteArray device;
    qint64 freeBytes = -1;
    int units = 1;
    bool exclusive = true;
    static TaskClaim capture(const xdzip::reader::Command &command, const QString &source,
                             bool local);
    bool conflicts(const TaskClaim &other) const;
    QString blocked(const QList<TaskClaim> &active, int limit) const;
};

class TaskBook final : public QObject {
    Q_OBJECT
    Q_PROPERTY(int limit READ limit NOTIFY changed)
    Q_PROPERTY(int retention READ retention NOTIFY changed)
    Q_PROPERTY(bool failed READ failed NOTIFY changed)
    Q_PROPERTY(QVariantList records READ records NOTIFY changed)
    Q_PROPERTY(bool recovery READ recovery NOTIFY changed)
  public:
    TaskBook();
    int limit() const {
        return m_limit;
    }
    int retention() const {
        return m_days;
    }
    bool failed() const {
        return m_failed;
    }
    bool recovery() const;
    QVariantList records() const;
    Q_INVOKABLE void configure(int limit, int days);
    Q_INVOKABLE void remove(const QString &id);
    Q_INVOKABLE void clearHistory();
    Q_INVOKABLE bool clearRecords(const QStringList &ids);
    Q_INVOKABLE bool exportReport(const QStringList &ids);
    QByteArray report(const QStringList &ids) const;
    QVariantMap plan(const QString &id) const;
    static QString stamp(const QString &path);
    static QVariantMap describe(const xdzip::reader::Command &cmd, const QString &source,
                                bool local);
    QString begin(QVariantMap plan);
    void update(const QString &id, const QVariantMap &snapshot);
    void abandon(const QString &id);
  signals:
    void changed();

  private:
    bool save();
    void prune();
    void load();
    std::unique_ptr<QLockFile> m_lock;
    QString m_path;
    int m_limit = 1, m_days = 0;
    bool m_failed = false;
    QList<QVariantMap> m_rows;
    QSet<QString> m_running;
};
