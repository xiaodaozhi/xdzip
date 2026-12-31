#include "TaskBook.h"
#include "ArchiveCredentials.h"
#include "UiText.h"
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFileDialog>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStorageInfo>
#include <QTimeZone>
#include <QTimer>
#include <QUuid>
#include <algorithm>
#ifdef Q_OS_WIN
#include <qt_windows.h>
#elif defined(Q_OS_MACOS)
#include <mach/mach.h>
#endif

namespace {
using Kind = xdzip::reader::CommandKind;
QString str(const rust::String &s) {
    return QString::fromUtf8(s.data(), qsizetype(s.size()));
}
QString key(const QString &path) {
    const auto canonical = QFileInfo(path).canonicalFilePath();
    return QDir::fromNativeSeparators(canonical)
        .normalized(QString::NormalizationForm_C)
        .toCaseFolded();
}
bool overlap(const QString &a, const QString &b) {
    if (a.isEmpty() || b.isEmpty())
        return false;
    return a == b || a.startsWith(b.endsWith('/') ? b : b + '/') ||
           b.startsWith(a.endsWith('/') ? a : a + '/');
}
// Check memory pressure only when adding a concurrent job. An unavailable
// reading keeps the bounded unit policy in effect and never stalls the first job.
bool memoryPressure(int units) {
    const auto needed = quint64(units) * 128 * 1024 * 1024;
#ifdef Q_OS_WIN
    MEMORYSTATUSEX info{};
    info.dwLength = sizeof(info);
    return GlobalMemoryStatusEx(&info) && info.ullAvailPhys < needed;
#elif defined(Q_OS_LINUX)
    QFile file("/proc/meminfo");
    if (file.open(QIODevice::ReadOnly)) {
        for (const auto &line : file.read(16384).split('\n')) {
            if (!line.startsWith("MemAvailable:"))
                continue;
            bool valid = false;
            const auto kib = line.simplified().split(' ').value(1).toULongLong(&valid);
            return valid && kib < needed / 1024;
        }
    }
    return false;
#elif defined(Q_OS_MACOS)
    const auto host = mach_host_self();
    vm_statistics64_data_t stats{};
    mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
    vm_size_t size = 0;
    const bool ok = host_page_size(host, &size) == KERN_SUCCESS &&
                    host_statistics64(host, HOST_VM_INFO64, reinterpret_cast<host_info64_t>(&stats),
                                      &count) == KERN_SUCCESS;
    mach_port_deallocate(mach_task_self(), host);
    return ok && (quint64(stats.free_count) + stats.inactive_count) * size < needed;
#else
    Q_UNUSED(needed)
    return false;
#endif
}
constexpr qsizetype maxBytes = 4 * 1024 * 1024;
constexpr int maxRecords = 200;
QByteArray compact(const QVariant &data) {
    return QJsonDocument::fromVariant(data).toJson(QJsonDocument::Compact);
}
bool terminal(const QString &s) {
    return s == "succeeded" || s == "cancelled" || s == "failed";
}
} // namespace
TaskClaim TaskClaim::capture(const xdzip::reader::Command &c, const QString &source, bool local) {
    TaskClaim r;
    if (c.kind == Kind::Create) {
        if (c.inputs.empty() || c.inputs.size() > 128 || c.volume_bytes || !c.creation_plan.empty())
            return r;
        for (const auto &input : c.inputs)
            r.reads.append(key(str(input)));
        r.units = 2;
    } else if (local && (c.kind == Kind::Check || c.kind == Kind::Extract) && !c.large_extraction &&
               !c.batches) {
        r.reads.append(key(source));
    } else
        return r;
    if (r.reads.contains(QString{}))
        return r;
    if (c.kind != Kind::Check) {
        const auto path = str(c.path);
        r.write = key(path);
        QStorageInfo storage(path);
        if (r.write.isEmpty() || !storage.isValid() || !storage.isReady())
            return r;
        r.device = storage.device();
        r.freeBytes = storage.bytesAvailable();
    }
    r.exclusive = false;
    return r;
}
bool TaskClaim::conflicts(const TaskClaim &other) const {
    if (exclusive || other.exclusive || overlap(write, other.write))
        return true;
    for (const auto &path : reads)
        if (overlap(path, other.write))
            return true;
    for (const auto &path : other.reads)
        if (overlap(path, write))
            return true;
    return false;
}
QString TaskClaim::blocked(const QList<TaskClaim> &active, int limit) const {
    int cost = units, writers = write.isEmpty() ? 0 : 1;
    for (const auto &other : active) {
        if (conflicts(other))
            return "path";
        cost += other.units;
        if (!write.isEmpty() && !other.write.isEmpty() && device == other.device)
            ++writers;
    }
    // Admission estimates supplement, never replace, per-stream quotas and live space checks.
    if (cost > 4 || writers > 2 || (!active.isEmpty() && limit > 1 && memoryPressure(cost)) ||
        (writers > 1 && freeBytes < qint64(writers) * 512 * 1024 * 1024))
        return "budget";
    return active.size() >= limit ? QStringLiteral("limit") : QString{};
}

QString TaskBook::stamp(const QString &path) {
    const auto bytes = path.toUtf8();
    return str(
        xdzip::reader::task_source_stamp(rust::Str(bytes.constData(), size_t(bytes.size()))));
}
QVariantMap TaskBook::describe(const xdzip::reader::Command &c, const QString &source, bool local) {
    if (c.kind != Kind::Create && c.kind != Kind::Check && c.kind != Kind::Extract)
        return {};
    const bool creation = c.kind == Kind::Create;
    const QString kind = creation ? "create" : c.kind == Kind::Extract ? "extract" : "check";
    const auto name = QFileInfo(creation ? str(c.text) : source).fileName();
    QVariantMap plan{{"kind", kind}, {"archive", name}, {"creating", creation}};
    const auto target = str(c.path);
    QVariantMap params;
    if (creation) {
        if (name != str(c.text) || c.encrypt || !c.password.empty() || !c.creation_plan.empty() ||
            c.inputs.empty() || c.inputs.size() > 128 || c.volume_bytes || c.conflict != 0)
            return plan;
        QStringList inputs, versions;
        for (const auto &input : c.inputs) {
            auto path = str(input);
            auto version = stamp(path);
            if (version.isEmpty())
                return plan;
            inputs.append(path);
            versions.append(version);
        }
        params = {{"inputs", inputs},
                  {"versions", versions},
                  {"method", int(c.method)},
                  {"level", int(c.level)},
                  {"solid", c.solid},
                  {"manifest", c.sha256_manifest},
                  {"exclusions", str(c.exclusions)}};
    } else {
        if (!local || !QDir::isAbsolutePath(source))
            return plan;
        const auto version = stamp(source);
        if (version.isEmpty())
            return plan;
        params = {{"source", source}, {"version", version}};
        if (c.kind == Kind::Extract) {
            if (c.large_extraction || c.shell_layout || c.allow_high_ratio ||
                c.selectors.size() > 4096 || c.target_identity.empty())
                return plan;
            QStringList selected;
            for (const auto &item : c.selectors) {
                const auto id = str(item);
                if (id.startsWith('q'))
                    return plan;
                selected.append(id);
            }
            if (!c.all && selected.isEmpty())
                return plan;
            params.insert("batches", c.batches);
            params.insert("all", c.all);
            params.insert("selected", selected);
            params.insert("directory", str(c.directory));
            params.insert("folder", c.create_folder);
            params.insert("types", str(c.exclusions));
            params.insert("mode", int(c.output_mode));
            params.insert("only", c.include_only);
            params.insert("flat", c.flat);
            params.insert("strip", int(c.strip));
            // A fingerprint is compared only after a fresh authorization.
            params.insert("destination", str(c.target_identity));
            plan.insert("resumable", !c.output_mode && !c.flat && !c.strip);
        }
    }
    if (!target.isEmpty())
        params.insert("target", target);
    if (compact(params).size() < 65536)
        plan.insert("params", params);
    else
        plan.remove("resumable");
    return plan;
}

TaskBook::TaskBook() {
    const auto dir = QFileInfo(uiSettingsPath()).dir();
    m_path = dir.filePath("tasks-v1.json");
    m_lock = std::make_unique<QLockFile>(m_path + ".lock");
    m_lock->setStaleLockTime(0);
    if (!dir.mkpath(".") || !m_lock->tryLock()) {
        m_failed = true;
        return;
    }
    load();
    QTimer *timer = new QTimer(this);
    connect(timer, &QTimer::timeout, this, [this] {
        const auto size = m_rows.size();
        prune();
        if (size != m_rows.size())
            save();
    });
    timer->start(3600000);
}
void TaskBook::load() {
    QFile file(m_path);
    if (!file.exists())
        return;
    m_failed = true;
    if (QFileInfo(file).isSymLink() || !file.open(QIODevice::ReadOnly) || file.size() > maxBytes)
        return;
    const auto bytes = file.read(maxBytes + 1);
    if (bytes.size() < 66 || bytes.size() > maxBytes || bytes[64] != '\n')
        return;
    const auto body = bytes.mid(65);
    if (QCryptographicHash::hash(body, QCryptographicHash::Sha256).toHex() != bytes.left(64))
        return;
    const auto data = QJsonDocument::fromJson(body).object();
    if (data.value("schema").toInt() != 1 || !data.value("rows").isArray())
        return;
    const auto days = data.value("days").toInt(-1), parallel = data.value("limit").toInt();
    if (!QList<int>{0, 1, 7, 30, 90}.contains(days) || parallel < 1 || parallel > 4)
        return;
    QList<QVariantMap> rows;
    QSet<QString> seen;
    for (const auto &item : data.value("rows").toVariant().toList()) {
        auto row = item.toMap();
        const auto id = row.value("id").toString();
        if (QUuid(id).isNull() || seen.contains(id) || row.value("time").toLongLong() <= 0 ||
            rows.size() >= maxRecords + 64)
            return;
        seen.insert(id);
        if (row.value("status") == "interrupted") {
            if (row.value("kind") != "extract" || !row.value("resumable").toBool() ||
                row.value("params").toMap().isEmpty())
                return;
        } else if (!terminal(row.value("status").toString()))
            return;
        rows.append(row);
    }
    m_rows = rows;
    m_limit = parallel;
    m_days = days;
    m_failed = false;
    prune();
    if (m_rows.size() != rows.size())
        save();
}
bool TaskBook::save() {
    prune();
    QVariantList rows;
    for (const auto &r : m_rows) {
        if (r.value("status") == "interrupted" ? r.value("resumable").toBool() : m_days > 0)
            rows.append(r);
    }
    auto payload = [&] {
        return compact(
            QVariantMap{{"schema", 1}, {"days", m_days}, {"limit", m_limit}, {"rows", rows}});
    };
    auto body = payload();
    while (body.size() + 65 > maxBytes) {
        auto it = std::find_if(rows.rbegin(), rows.rend(), [](const QVariant &v) {
            return v.toMap().value("status") != "interrupted";
        });
        if (it == rows.rend())
            break;
        rows.erase(std::prev(it.base()));
        body = payload();
    }
    const auto bytes =
        QCryptographicHash::hash(body, QCryptographicHash::Sha256).toHex() + '\n' + body;
    QSaveFile file(m_path);
    m_failed = !m_lock->isLocked() || bytes.size() > maxBytes || QFileInfo(m_path).isSymLink() ||
               !file.open(QIODevice::WriteOnly) ||
               !file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner) ||
               file.write(bytes) != bytes.size() || !file.commit();
    emit changed();
    return !m_failed;
}
void TaskBook::prune() {
    const auto now = QDateTime::currentMSecsSinceEpoch();
    int kept = 0;
    m_rows.removeIf([&](const QVariantMap &r) {
        if (r.value("status") == "interrupted")
            return false;
        return ++kept > maxRecords ||
               (m_days > 0 && r.value("time").toLongLong() < now - qint64(m_days) * 86400000);
    });
}
bool TaskBook::recovery() const {
    return std::any_of(m_rows.cbegin(), m_rows.cend(), [this](const QVariantMap &r) {
        return r.value("status") == "interrupted" && !m_running.contains(r.value("id").toString());
    });
}
QVariantList TaskBook::records() const {
    QVariantList result;
    for (auto r : m_rows) {
        if (m_running.contains(r.value("id").toString()))
            continue;
        const auto params = r.take("params").toMap();
        r["replayable"] = !params.isEmpty();
        r["source"] = QDir::toNativeSeparators(params.value("source").toString());
        r["target"] = QDir::toNativeSeparators(params.value("target").toString());
        result.append(r);
    }
    return result;
}
QVariantMap TaskBook::plan(const QString &id) const {
    for (const auto &r : m_rows)
        if (r.value("id") == id && !m_running.contains(id))
            return r;
    return {};
}
void TaskBook::configure(int count, int days) {
    if (count < 1 || count > 4 || !QList<int>{0, 1, 7, 30, 90}.contains(days))
        return;
    m_limit = count;
    m_days = days;
    save();
}
void TaskBook::clearHistory() {
    m_rows.removeIf([](const auto &r) { return terminal(r.value("status").toString()); });
    save();
}
bool TaskBook::clearRecords(const QStringList &ids) {
    const QSet<QString> targets(ids.cbegin(), ids.cend());
    if (targets.isEmpty())
        return false;
    // Only remove the terminal identities confirmed by the user. New completions
    // and interrupted records can appear while the confirmation is visible.
    const auto previous = m_rows;
    const auto removed = m_rows.removeIf([&](const auto &row) {
        const auto id = row.value("id").toString();
        return targets.contains(id) && !m_running.contains(id) &&
               terminal(row.value("status").toString());
    });
    if (!removed || save())
        return true;
    m_rows = previous;
    emit changed();
    return false;
}
void TaskBook::remove(const QString &id) {
    if (m_running.contains(id))
        return;
    if (m_rows.removeIf([&](const auto &r) { return r.value("id") == id; }))
        save();
}
QString TaskBook::begin(QVariantMap row) {
    if (row.isEmpty() || ArchiveCredentials::privateMode())
        return {};
    const auto id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    row.insert("id", id);
    row.insert("status", "interrupted");
    row.insert("time", QDateTime::currentMSecsSinceEpoch());
    m_rows.prepend(row);
    m_running.insert(id);
    if (row.value("resumable").toBool())
        save();
    return id;
}
void TaskBook::abandon(const QString &id) {
    if (m_running.remove(id))
        remove(id);
}
void TaskBook::update(const QString &id, const QVariantMap &snapshot) {
    if (!m_running.contains(id))
        return;
    for (int i = 0; i < m_rows.size(); ++i) {
        auto &r = m_rows[i];
        if (r.value("id") != id)
            continue;
        const bool done = snapshot.value("terminal").toBool();
        if (!done) {
            if (!r.value("resumable").toBool() ||
                snapshot.value("committedFiles") == r.value("committedFiles") ||
                QDateTime::currentMSecsSinceEpoch() -
                        r.value("checkpoint", r.value("time")).toLongLong() <
                    1500)
                return;
            r["checkpoint"] = QDateTime::currentMSecsSinceEpoch();
        }
        for (const auto *key : {"committedFiles", "skippedFiles", "verifiedFiles", "files",
                                "elapsedMs", "errorCode", "committedBytes", "verifiedBytes"})
            if (snapshot.contains(key))
                r.insert(QString::fromLatin1(key), snapshot.value(key));
        if (done) {
            m_running.remove(id);
            r["status"] = snapshot.value("status");
            r["time"] = QDateTime::currentMSecsSinceEpoch();
            r["partial"] =
                r.value("committedFiles").toLongLong() > 0 && r.value("status") != "succeeded";
            m_rows.move(i, 0);
        }
        save();
        return;
    }
}
QByteArray TaskBook::report(const QStringList &ids) const {
    QVariantList rows;
    for (const auto &v : records()) {
        auto row = v.toMap();
        if (!ids.contains(row.value("id").toString()))
            continue;
        for (const auto *k :
             {"source", "target", "params", "replayable", "checkpoint", "resumable"})
            row.remove(QString::fromLatin1(k));
        row["time"] =
            QDateTime::fromMSecsSinceEpoch(row.value("time").toLongLong(), QTimeZone::utc())
                .toString(Qt::ISODateWithMs);
        rows.append(row);
    }
    return QJsonDocument::fromVariant(rows).toJson();
}
bool TaskBook::exportReport(const QStringList &ids) {
    const auto data = report(ids);
    const auto fileName = QFileDialog::getSaveFileName(nullptr, qtTrId("center.export"),
                                                       "tasks.json", "JSON (*.json)");
    if (fileName.isEmpty())
        return true;
    if (QFileInfo(fileName) == QFileInfo(m_path) || QFileInfo(fileName).isSymLink())
        return false;
    QSaveFile file(fileName);
    return file.open(QIODevice::WriteOnly) && file.write(data) == data.size() && file.commit();
}
