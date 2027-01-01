#include "ShellBatchController.h"
#include "NativeDialogPolicy.h"
#include "shell/MenuModel.h"
#include <QCoreApplication>
#include <QFileInfo>
#include <QTimer>

namespace {
QString base(const QStringList &paths) {
    const auto name = paths.size() == 1
                          ? QFileInfo(paths.first()).fileName()
                          : QFileInfo(QFileInfo(paths.first()).absolutePath()).fileName();
    return name.isEmpty() ? QStringLiteral("archive") : name;
}
} // namespace
ShellBatchController::ShellBatchController(QObject *parent) : QObject(parent), m_reader(this) {
    m_reader.shellOperation = true;
    connect(&m_reader, &BrowserController::changed, this, &ShellBatchController::schedule);
    connect(&m_reader, &BrowserController::extractionChanged, this,
            &ShellBatchController::schedule);
    connect(&m_reader, &BrowserController::tasksChanged, this, &ShellBatchController::schedule);
    // A queue ticket can present the waiting view but cannot complete a batch item.
    connect(&m_reader, &BrowserController::taskQueued, this, &ShellBatchController::showTask);
    connect(&m_reader, &BrowserController::creationStarted, this, &ShellBatchController::accepted);
    connect(&m_reader, &BrowserController::extractionStarted, this,
            &ShellBatchController::accepted);
}
bool ShellBatchController::active() const {
    return m_stage != Choosing && m_stage != Configuring && m_stage != Finished;
}
QVariantList ShellBatchController::actions() const {
    QVariantList result;
    std::vector<xdzip_shell::fs::path> paths;
    paths.reserve(m_request.paths.size());
    for (const auto &path : m_request.paths)
        paths.push_back(xdzip_shell::fs::u8path(path.toStdString()));
    const auto language = QCoreApplication::instance()->property("xdzipUiLanguage").toString();
    for (const auto &entry :
         xdzip_shell::menu(paths, language.toStdString(), m_request.archiveCandidates,
                           m_unavailable ? std::string{} : m_menuConfig.toStdString()))
        result.append(QVariantMap{{"action", QString::fromStdString(entry.action)},
                                  {"label", QString::fromStdString(entry.label)}});
    return result;
}
QString ShellBatchController::summary() const {
    if (m_unavailable && choosing())
        return qtTrId("shortcut.unavailable");
    int succeeded = 0, failed = 0, omitted = 0;
    for (const auto &item : m_results) {
        const auto state = item.toMap().value("status").toString();
        succeeded += state == "succeeded";
        failed += state == "failed";
        omitted += state == "not-run" || state == "cancelled";
    }
    return finished()   ? qtTrId("shell.summary").arg(succeeded).arg(failed).arg(omitted)
           : choosing() ? qtTrId("shell.selection").arg(archiveCount())
                        : qtTrId("shell.processing").arg(m_index + 1).arg(m_jobs.size());
}
void ShellBatchController::begin(const ShellActionRequest &request, const QString &config,
                                 const QVariantList &items) {
    m_request = request;
    m_menuConfig = config;
    m_menuItems = items;
    if (request.action != "choose")
        choose(request.action);
    if (choosing() && (request.action != "choose" || actions().isEmpty()))
        m_unavailable = true;
    emit changed();
}
void ShellBatchController::choose(const QString &action) {
    if (m_stage != Choosing)
        return;
    const auto available = actions();
    if (std::none_of(available.begin(), available.end(),
                     [&](const QVariant &v) { return v.toMap().value("action") == action; }))
        return;
    if (xdzip_shell::presetAction(action.toStdString())) {
        for (const auto &item : m_menuItems) {
            const auto row = item.toMap();
            if (row.value("action") == action && row.value("shown").toBool()) {
                m_presetName = row.value("preset").toString();
                break;
            }
        }
        if (m_presetName.isEmpty()) {
            m_unavailable = true;
            emit changed();
            return;
        }
        m_request.action = action.startsWith("xp-") ? "extract-to" : "create";
    } else {
        m_request.action = action;
    }
    startAction(m_request.action);
}
void ShellBatchController::startAction(const QString &action) {
    const bool creating = action == "zip" || action == "7z" || action == "create";
    if (creating) {
        m_jobs.append(m_request.paths);
        const auto target = QFileInfo(m_request.paths.first()).absolutePath();
        const bool sameParent =
            std::all_of(m_request.paths.begin(), m_request.paths.end(),
                        [&](const QString &p) { return QFileInfo(p).absolutePath() == target; });
        if (action == "create" || !sameParent) {
            m_configuredCreation = true;
            m_stage = Configuring;
            QVariantList inputs;
            for (const auto &path : m_request.paths)
                inputs.append(QVariantMap{{"path", path},
                                          {"name", QFileInfo(path).fileName()},
                                          {"directory", QFileInfo(path).isDir()}});
            emit configureCreate(inputs, target,
                                 base(m_request.paths) + (action == "7z" ? ".7z" : ".zip"),
                                 action == "7z");
            emit changed();
            return;
        }
    } else {
        for (const auto &path : m_request.paths)
            m_jobs.append(QStringList{path});
    }
    m_chooseTarget = action == "extract-to";
    m_layout = action == "extract-here" ? 0 : action == "extract-smart" ? 1 : 2;
    next();
}
void ShellBatchController::configuringCreation() {
    if (m_stage == Configuring) {
        m_stage = Submitting;
        emit changed();
    }
}
void ShellBatchController::configureExtraction(const QString &target, int layout, int conflict,
                                               bool highRatio, bool openAfter,
                                               const QString &identity, const QVariantMap &rules) {
    if (m_stage != Configuring || layout < 0 || layout > 2)
        return;
    m_target = target;
    m_targetIdentity = identity;
    m_layout = layout;
    m_conflict = conflict;
    m_highRatio = highRatio;
    m_openAfter = openAfter;
    m_rules = rules;
    m_rules.remove("preview");
    m_rules.remove("closeTab");
    m_chooseTarget = false;
    m_stage = Target;
    m_reader.checkTarget(target, m_targetIdentity);
    emit changed();
    schedule();
}
int ShellBatchController::retryCount() const {
    if (!finished() || creating())
        return 0;
    int count = 0;
    for (const auto &result : m_results)
        count += result.toMap().value("retryable").toBool();
    return count;
}
void ShellBatchController::retryFailed(const QString &target) {
    if (!retryCount())
        return;
    QList<QStringList> jobs;
    m_retryJobs.clear();
    for (int i = 0; i < m_results.size(); ++i) {
        if (m_results.at(i).toMap().value("retryable").toBool()) {
            jobs.append(m_jobs.at(i));
            m_retryJobs.append(m_results.at(i));
        }
    }
    m_retryTargetChanged = !target.isEmpty();
    if (m_retryTargetChanged) {
        m_target = target;
        m_targetIdentity.clear();
    }
    m_index = 0;
    m_cancelled = false;
    m_groups.clear();
    m_completedOutput.clear();
    m_incomplete = false;
    m_results.clear();
    m_jobs = std::move(jobs);
    next();
}
void ShellBatchController::next() {
    if (m_cancelled || m_index >= m_jobs.size()) {
        while (m_index < m_jobs.size()) {
            record("not-run");
            ++m_index;
        }
        m_stage = Finished;
        if (!m_cancelled && !m_incomplete && !creating() && !m_completedOutput.isEmpty())
            m_reader.finishExtraction(m_completedOutput,
                                      BrowserController::completionActions(m_openAfter, m_rules));
        emit changed();
        emit showSummary();
        return;
    }
    m_task.clear();
    const auto &inputs = m_jobs.at(m_index);
    if (m_request.action == "zip" || m_request.action == "7z" ||
        m_request.action == "separate-zip") {
        m_stage = Submitting;
        m_reader.startCreation(inputs, QFileInfo(inputs.first()).absolutePath(),
                               base(inputs) + (m_request.action == "7z" ? ".7z" : ".zip"),
                               m_request.action == "7z" ? 32 : 8, 6);
    } else {
        m_stage = Opening;
        m_reader.openPath(inputs.first());
    }
    emit changed();
    schedule();
}
void ShellBatchController::accepted(const QString &id) {
    m_task = id;
    m_stage = Running;
    if (m_cancelled)
        m_reader.cancelTask(id);
    emit changed();
    emit showTask(id);
    schedule();
}
void ShellBatchController::record(const QString &status, const QString &error,
                                  const QString &target, bool cleanupWarning, bool outcomeUncertain,
                                  const QVariantMap &resultTask) {
    // Defer all success actions until every distinct source has completed.
    if (!creating() && status != "duplicate") {
        if (!BrowserController::completedOutput(resultTask))
            m_incomplete = true;
        else if (m_completedOutput.isEmpty())
            m_completedOutput = resultTask;
        else {
            m_completedOutput.remove("details");
            if (!m_target.isEmpty())
                m_completedOutput.insert("target", m_target);
        }
    }
    const auto destination =
        target.isEmpty()
            ? (m_target.isEmpty() ? QFileInfo(m_jobs.at(m_index).first()).absolutePath() : m_target)
            : target;
    // Keep the original task identity through a rejected retry. Never fall back
    // to a whole-archive extraction after a partial commit.
    const auto previous = m_retryJobs.value(m_index).toMap();
    auto task = previous.value("retryTask").toString();
    auto group = previous.value("group").toString();
    bool canRetry = !creating() && !outcomeUncertain &&
                    (status == "failed" || (m_request.paths.size() == 1 && status == "cancelled"));
    if (!resultTask.isEmpty()) {
        task = m_task;
        canRetry = canRetry && resultTask.value("retryCount").toInt() > 0;
    }
    if (m_stage != Opening && group.isEmpty())
        group = m_reader.sourceGroup();
    m_results.append(QVariantMap{{"name", base(m_jobs.at(m_index))},
                                 {"taskId", resultTask.value("id")},
                                 {"declaredBytes", resultTask.value("declaredBytes")},
                                 {"writtenBytes", resultTask.value("writtenBytes")},
                                 {"elapsedMs", resultTask.value("elapsedMs")},
                                 {"retryable", canRetry},
                                 {"retryTask", task},
                                 {"group", group},
                                 {"status", status},
                                 {"error", error},
                                 {"target", destination},
                                 {"cleanupWarning", cleanupWarning},
                                 {"outcomeUncertain", outcomeUncertain}});
}
void ShellBatchController::schedule() {
    if (m_scheduled)
        return;
    m_scheduled = true;
    QTimer::singleShot(0, this, [this] {
        m_scheduled = false;
        step();
    });
}
void ShellBatchController::step() {
    if (!active() || m_reader.busy())
        return;
    if (m_stage == Running) {
        const auto tasks = m_reader.tasks();
        for (const auto &value : tasks) {
            const auto task = value.toMap();
            if (task.value("id") != m_task || !task.value("terminal").toBool())
                continue;
            record(task.value("status").toString(), task.value("error").toString(),
                   task.value("target").toString(), task.value("cleanupWarning").toBool(),
                   task.value("outcomeUncertain").toBool(), task);
            ++m_index;
            next();
            return;
        }
        return;
    }
    if (m_cancelled) {
        record("cancelled");
        ++m_index;
        next();
        return;
    }
    if (m_stage == Opening) {
        if (!m_reader.passwordPrompt().isEmpty())
            return;
        if (!m_reader.ready()) {
            record("failed", m_reader.message());
            ++m_index;
            next();
            return;
        }
        const auto expected = m_retryJobs.value(m_index).toMap().value("group").toString();
        if (!expected.isEmpty() && expected != m_reader.sourceGroup()) {
            record("failed", qtTrId("retry.changed"));
            auto result = m_results.last().toMap();
            result.insert("retryable", false);
            m_results.last() = result;
            ++m_index;
            next();
            return;
        }
        if (m_groups.contains(m_reader.sourceGroup())) {
            record("duplicate");
            ++m_index;
            next();
            return;
        }
        m_groups.insert(m_reader.sourceGroup());
        m_reader.prepareExtraction(true);
        if (m_chooseTarget) {
            m_stage = Configuring;
            emit changed();
            emit configureExtract();
            return;
        }
        m_stage = Target;
        m_reader.checkTarget(
            m_target.isEmpty() ? QFileInfo(m_jobs.at(m_index).first()).absolutePath() : m_target,
            m_targetIdentity);
        schedule();
        return;
    }
    if (m_stage == Target) {
        const auto target =
            m_target.isEmpty() ? QFileInfo(m_jobs.at(m_index).first()).absolutePath() : m_target;
        if (!m_reader.targetMatches(target)) {
            record("failed", m_reader.targetCheck().value("error").toString());
            ++m_index;
            next();
            return;
        }
        m_stage = Submitting;
        const auto retry = m_retryJobs.value(m_index).toMap().value("retryTask").toULongLong();
        if (retry)
            m_reader.submitExtractionRetry(retry, m_retryTargetChanged ? target : QString{},
                                           m_retryTargetChanged
                                               ? m_reader.targetCheck().value("identity").toString()
                                               : QString{});
        else {
            // A custom folder rule follows interactive extraction semantics.
            // Smart wrapping depends on an unfiltered archive and is unavailable here.
            const bool custom = m_rules.value("mode").toInt() || m_rules.value("flat").toBool() ||
                                m_rules.value("strip").toInt() ||
                                !m_rules.value("types").toString().trimmed().isEmpty();
            auto rules = m_rules;
            rules.remove("sound");
            rules.remove("locate");
            m_reader.startExtraction(target, true, custom && m_layout == 2, m_conflict, m_highRatio,
                                     false, custom && m_layout == 2 ? 0 : m_layout, rules);
        }
        schedule();
        return;
    }
    if (m_stage == Submitting) {
        if (m_configuredCreation) {
            m_stage = Configuring;
            emit changed();
            emit creationRejected();
            return;
        }
        // A rejected submission has no task receipt; never fabricate completion.
        record("failed",
               m_reader.creationError().isEmpty() ? m_reader.message() : m_reader.creationError());
        ++m_index;
        next();
    }
}
void ShellBatchController::cancel() {
    if (finished())
        return;
    m_cancelled = true;
    if (m_stage == Choosing || m_stage == Configuring) {
        m_stage = Finished;
        emit changed();
        emit showSummary();
        return;
    }
    if (!m_task.isEmpty())
        m_reader.cancelTask(m_task);
    else if (!m_reader.passwordPrompt().isEmpty())
        m_reader.cancelTask("open");
    else
        m_reader.cancel();
    schedule();
}

void ShellBatchController::openTarget(int index) {
    if (index < 0 || index >= m_results.size())
        return;
    const auto item = m_results.at(index).toMap();
    const auto target = item.value("target").toString();
    if (item.value("status") != "succeeded" || target.isEmpty())
        return;
    const auto folder = QFileInfo(target).isDir() ? target : QFileInfo(target).absolutePath();
    if (m_directoryOpener)
        m_directoryOpener(folder);
    else
        openOutputDirectory(folder);
}
