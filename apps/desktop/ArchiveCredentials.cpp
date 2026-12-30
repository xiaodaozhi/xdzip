#include "ArchiveCredentials.h"
#include "UiText.h"
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QSettings>
#ifdef Q_OS_WIN
#include <windows.h>

#include <wincred.h>
#elif defined(Q_OS_MACOS)
#include <Security/Security.h>
#elif defined(Q_OS_LINUX)
#include <QProcess>
#endif

namespace {
QString indexPath() {
    return QFileInfo(uiSettingsPath()).dir().filePath("credentials.ini");
}
bool valid(const QString &id) {
    return id.size() == 64 && QByteArray::fromHex(id.toLatin1()).toHex() == id.toLatin1();
}
enum class Action { Save, Read, Erase };
bool vault(Action action, const QString &id, const QByteArray &secret, QByteArray *out = nullptr) {
    if (!valid(id))
        return false;
    const auto account = QStringLiteral("XDZip/Archive/v1/") + id;
#ifdef Q_OS_WIN
    auto target = account.toStdWString();
    if (action == Action::Erase)
        return CredDeleteW(target.c_str(), CRED_TYPE_GENERIC, 0) ||
               GetLastError() == ERROR_NOT_FOUND;
    if (action == Action::Read) {
        PCREDENTIALW item = nullptr;
        if (!CredReadW(target.c_str(), CRED_TYPE_GENERIC, 0, &item))
            return false;
        if (item->CredentialBlobSize <= 1024)
            *out = QByteArray(reinterpret_cast<const char *>(item->CredentialBlob),
                              item->CredentialBlobSize);
        SecureZeroMemory(item->CredentialBlob, item->CredentialBlobSize);
        CredFree(item);
        return !out->isEmpty();
    }
    CREDENTIALW item{};
    item.Type = CRED_TYPE_GENERIC;
    item.TargetName = target.data();
    item.Persist = CRED_PERSIST_LOCAL_MACHINE;
    item.CredentialBlobSize = static_cast<DWORD>(secret.size());
    item.CredentialBlob = reinterpret_cast<LPBYTE>(const_cast<char *>(secret.constData()));
    return CredWriteW(&item, 0);
#elif defined(Q_OS_MACOS)
    auto query = CFDictionaryCreateMutable(nullptr, 0, &kCFTypeDictionaryKeyCallBacks,
                                           &kCFTypeDictionaryValueCallBacks);
    CFDictionarySetValue(query, kSecClass, kSecClassGenericPassword);
    CFDictionarySetValue(query, kSecAttrService, CFSTR("XDZip Archive"));
    auto name = account.toCFString();
    CFDictionarySetValue(query, kSecAttrAccount, name);
    CFRelease(name);
    OSStatus result = errSecParam;
    if (action == Action::Erase) {
        result = SecItemDelete(query);
        if (result == errSecItemNotFound)
            result = errSecSuccess;
    } else if (action == Action::Read) {
        CFDictionarySetValue(query, kSecReturnData, kCFBooleanTrue);
        CFTypeRef value = nullptr;
        result = SecItemCopyMatching(query, &value);
        if (value) {
            if (CFGetTypeID(value) == CFDataGetTypeID() &&
                CFDataGetLength(static_cast<CFDataRef>(value)) <= 1024)
                *out = QByteArray::fromCFData(static_cast<CFDataRef>(value));
            CFRelease(value);
        }
    } else {
        auto data = secret.toCFData();
        auto fields = CFDictionaryCreateMutable(nullptr, 0, &kCFTypeDictionaryKeyCallBacks,
                                                &kCFTypeDictionaryValueCallBacks);
        CFDictionarySetValue(fields, kSecValueData, data);
        result = SecItemUpdate(query, fields);
        if (result == errSecItemNotFound) {
            CFDictionarySetValue(query, kSecValueData, data);
            result = SecItemAdd(query, nullptr);
        }
        CFRelease(fields);
        CFRelease(data);
    }
    CFRelease(query);
    return result == errSecSuccess;
#elif defined(Q_OS_LINUX)
    // libsecret accepts the value on a non-terminal stdin. Never put it on the command line.
    QProcess process;
    QStringList args;
    if (action == Action::Save)
        args << "store" << "--label=XDZip";
    else
        args << (action == Action::Read ? "lookup" : "clear");
    args << "application" << "xdzip" << "archive" << account;
    process.setStandardErrorFile(QProcess::nullDevice());
    process.start("/usr/bin/secret-tool", args);
    if (!process.waitForStarted(1000))
        return false;
    if (action == Action::Save)
        process.write(secret);
    process.closeWriteChannel();
    if (!process.waitForFinished(4000)) {
        process.kill();
        process.waitForFinished(1000);
        return false;
    }
    if (process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0)
        return false;
    if (out)
        *out = process.read(1025);
    return true;
#else
    return false;
#endif
}
} // namespace
ArchiveCredentials &ArchiveCredentials::instance() {
    static ArchiveCredentials notifier;
    return notifier;
}
bool ArchiveCredentials::privateMode() {
    QSettings profile(uiSettingsPath(), QSettings::IniFormat);
    profile.sync();
    return profile.status() != QSettings::NoError ||
           profile.value("privacy/enabled", false).toBool();
}
bool ArchiveCredentials::available() {
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
    return !privateMode();
#elif defined(Q_OS_LINUX)
    return !privateMode() && QFileInfo("/usr/bin/secret-tool").isExecutable() &&
           !qEnvironmentVariableIsEmpty("DBUS_SESSION_BUS_ADDRESS");
#else
    return false;
#endif
}
QString ArchiveCredentials::key(const QString &path, const QString &version) {
    if (version.isEmpty() || path.isEmpty())
        return {};
    auto name = QFileInfo(path).absoluteFilePath();
#ifdef Q_OS_WIN
    name = name.toCaseFolded();
#endif
    return QString::fromLatin1(QCryptographicHash::hash(name.toUtf8() + '\0' + version.toUtf8(),
                                                        QCryptographicHash::Sha256)
                                   .toHex());
}
QVariantList ArchiveCredentials::entries() {
    QVariantList list;
    if (privateMode())
        return list;
    QSettings index(indexPath(), QSettings::IniFormat);
    for (const auto &id : index.childKeys())
        if (valid(id))
            list.append(QVariantMap{{"id", id},
                                    {"name", index.value(id).toString()},
                                    {"linked", !index.contains("disabled/" + id)},
                                    {"saved", index.value("dates/" + id).toString()}});
    return list;
}
bool ArchiveCredentials::contains(const QString &id) {
    if (!valid(id) || !available())
        return false;
    QSettings index(indexPath(), QSettings::IniFormat);
    return index.contains(id) && !index.contains("disabled/" + id);
}
bool ArchiveCredentials::setLinked(const QString &id, bool linked) {
    if (!valid(id) || privateMode() || QFileInfo(indexPath()).isSymLink())
        return false;
    QSettings index(indexPath(), QSettings::IniFormat);
    if (!index.contains(id))
        return false;
    if (linked)
        index.remove("disabled/" + id);
    else
        index.setValue("disabled/" + id, true);
    index.sync();
    emit instance().changed();
    return index.status() == QSettings::NoError;
}
bool ArchiveCredentials::save(const QString &id, const QString &name, const QByteArray &secret) {
    if (!available() || !valid(id) || secret.isEmpty() || secret.size() > 1024 ||
        QFileInfo(indexPath()).isSymLink())
        return false;
    QSettings index(indexPath(), QSettings::IniFormat);
    if (!index.isWritable() || !vault(Action::Save, id, secret))
        return false;
    index.setValue(id, QFileInfo(name).fileName());
    index.setValue("dates/" + id, QDateTime::currentDateTime().toString("yyyy-MM-dd HH:mm"));
    index.remove("disabled/" + id);
    index.sync();
    if (index.status() != QSettings::NoError) {
        vault(Action::Erase, id, {});
        return false;
    }
    emit instance().changed();
    return true;
}
QByteArray ArchiveCredentials::load(const QString &id) {
    QByteArray value;
    if (!contains(id) || !vault(Action::Read, id, {}, &value) || value.size() > 1024) {
        value.fill(char(0));
        return {};
    }
    return value;
}
bool ArchiveCredentials::forget(const QString &id) {
    if (!valid(id) || QFileInfo(indexPath()).isSymLink())
        return false;
    QSettings index(indexPath(), QSettings::IniFormat);
    if (!index.contains(id))
        return true;
    if (!vault(Action::Erase, id, {}))
        return false;
    index.remove(id);
    index.remove("dates/" + id);
    index.remove("disabled/" + id);
    index.sync();
    emit instance().changed();
    return index.status() == QSettings::NoError;
}
