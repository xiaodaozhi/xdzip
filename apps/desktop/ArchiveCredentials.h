#pragma once
#include <QObject>
#include <QVariantList>

// GUI thread only. The local index stores labels, link state and timestamps, never the secret.
class ArchiveCredentials final : public QObject {
    Q_OBJECT
  public:
    static ArchiveCredentials &instance();
    static bool privateMode();
    static bool available();
    static QString key(const QString &path, const QString &version);
    static QVariantList entries();
    static bool contains(const QString &id);
    static bool save(const QString &id, const QString &name, const QByteArray &secret);
    static QByteArray load(const QString &id);
    static bool setLinked(const QString &id, bool linked);
    static bool forget(const QString &id);
  signals:
    void changed();
};
