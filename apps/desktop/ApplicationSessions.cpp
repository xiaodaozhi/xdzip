// apps/desktop/ApplicationSessions.cpp

#include "ApplicationSessions.h"
#include "BuildInfo.h"
#include "DesktopIntegration.h"
#include "ShellBatchController.h"
#include "UiBackground.h"
#include "UiPreferences.h"
#include "WindowActivation.h"
#include <QApplication>
#include <QClipboard>
#include <QDateTime>
#include <QDialog>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLoggingCategory>
#include <QMessageBox>
#include <QMimeData>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QTimer>
#include <QUuid>
#include <algorithm>
#include <limits>
#include <utility>
#ifdef Q_OS_WIN
#include <qt_windows.h>
#endif
#ifdef Q_OS_MACOS
void integrateMacTitlebar(QQuickWindow *window);
#endif
namespace {
Q_LOGGING_CATEGORY(tabTiming, "xdzip.tabs.timing", QtWarningMsg)
const QString copyMime = QStringLiteral("application/x-xdzip-selection");
const QString gnomeFiles = QStringLiteral("x-special/gnome-copied-files");

bool hasExternalFiles(const QMimeData *data) {
    // Never reinterpret an expired private selection or arbitrary path text.
    return data && !data->hasFormat(copyMime) && (data->hasUrls() || data->hasFormat(gnomeFiles));
}
QList<QUrl> clipboardUrls(const QMimeData *data) {
    if (!hasExternalFiles(data))
        return {};
    if (data->hasUrls())
        return data->urls();
    const auto payload = data->data(gnomeFiles);
    if (payload.size() > 12 * 1024 * 1024 || payload.count('\n') > 100001)
        return {};
    auto lines = payload.split('\n');
    if (lines.isEmpty() || (lines.first() != "copy" && lines.first() != "cut"))
        return {};
    lines.removeFirst();
    if (!lines.isEmpty() && lines.last().isEmpty())
        lines.removeLast();
    if (lines.size() > 100000)
        return {};
    QList<QUrl> urls;
    for (const auto &line : lines)
        urls.append(QUrl::fromEncoded(line, QUrl::StrictMode));
    return urls;
}

QQuickWindow *settingsWindow(QQuickWindow *owner) {
    return owner ? owner->property("settingsWindow").value<QQuickWindow *>() : nullptr;
}

void closeWindowSettings(QQuickWindow *owner) {
    if (auto *settings = settingsWindow(owner); settings && settings->isVisible()) {
        settings->close();
        settings->destroy();
    }
}

struct CopyHit {
    QString tab;
    QString directory;
    bool folder = false;
    bool area = false;
};
bool findCopyHit(QQuickItem *item, const QPointF &scene, CopyHit &hit) {
    if (!item || !item->isVisible() || !item->isEnabled())
        return false;
    // Flickable content items can have zero size. Only clipped ancestors
    // constrain the visible part of their delegates.
    if (item->contains(item->mapFromScene(scene))) {
        hit.tab = item->property("copyTargetTab").toString();
        if (!hit.tab.isEmpty())
            return true;
        const auto directory = item->property("copyTargetDirectory");
        if (directory.isValid()) {
            hit.directory = directory.toString();
            hit.folder = true;
            return true;
        }
        hit.area |= item->property("copyTargetArea").toBool();
    } else if (item->clip()) {
        return false;
    }
    for (auto *child : item->childItems())
        if (findCopyHit(child, scene, hit))
            return true;
    return false;
}

QString key(const QString &path) {
    const QFileInfo file(path);
    auto value = file.canonicalFilePath();
    if (value.isEmpty())
        value = file.absoluteFilePath();
#ifdef Q_OS_WIN
    value = value.toCaseFolded();
#endif
    return QDir::cleanPath(value);
}
} // namespace
ApplicationSessions::ApplicationSessions(QQmlEngine *engine, UiPreferences *settings,
                                         QObject *parent)
    : QObject(parent), m_engine(engine), m_settings(settings) {
    QQmlEngine::setObjectOwnership(this, QQmlEngine::CppOwnership);
    connect(QGuiApplication::clipboard(), &QClipboard::dataChanged, this, [this] {
        if (!m_copyToken.isEmpty() && (m_localCopySequence || !clipboardMatchesCopy()))
            clearCopy();
        else
            emit sessionsChanged();
    });
}
ApplicationSessions::~ApplicationSessions() {
    m_quitting = true;
    for (const auto &connection : m_modalConnections)
        disconnect(connection);
    delete m_limitDialog.data();
    for (const auto &session : m_sessions) {
        if (session->controller) {
            disconnect(session->controller, nullptr, this, nullptr);
            session->controller->openIntent = {};
        }
    }
    for (const auto &window : m_windows)
        if (window && window->property("sessionsOwned").toBool())
            delete window.data();
}
void ApplicationSessions::adopt(QQuickWindow *window) {
    if (BuildInfo::linuxX11() && !window->isVisible())
        BuildInfo().centerOnScreen(window);
    window->setProperty("sessionManager", QVariant::fromValue(static_cast<QObject *>(this)));
    window->setProperty("managedWindow", true);
    m_windows.append(window);
    m_presentationReady |= window->isVisible();
    if (auto *settings = settingsWindow(window))
        connect(settings, &QWindow::visibleChanged, this,
                [this] { QTimer::singleShot(0, this, &ApplicationSessions::checkShellWindows); });
    connect(window, &QWindow::visibleChanged, this, [this](bool visible) {
        emit sessionsChanged();
        QTimer::singleShot(0, this, &ApplicationSessions::checkShellWindows);
        if (!visible || m_presentationReady)
            return;
        m_presentationReady = true;
        for (auto *candidate : windows())
            if (!candidate->property("retiredWindow").toBool())
                WindowActivation::reveal(candidate);
        WindowActivation::reveal(m_active);
    });
    connect(window, &QWindow::activeChanged, this, [this, window] {
        if (window->isActive())
            focusWindow(window);
    });
    auto *page = window->property("activePage").value<QObject *>();
    auto *session = add(window, page);
    activate(session, false);
    if (!m_offeredRecovery && (m_book.recovery() || m_book.failed())) {
        m_offeredRecovery = true;
        window->setProperty("taskCenterOpen", true);
    }
}
ApplicationSessions::Session *ApplicationSessions::add(QQuickWindow *window, QObject *page) {
    if (!page)
        return nullptr;
    auto value = std::make_unique<Session>();
    auto *session = value.get();
    session->id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    session->window = window;
    for (const auto &existing : m_sessions)
        if (existing->window == window && !existing->closed)
            session->tabOrder = std::max(session->tabOrder, existing->tabOrder + 1);
    session->page = page;
    session->controller = page->findChild<BrowserController *>();
    if (!session->controller)
        return nullptr;
    session->controller->setTaskBook(&m_book);
    page->setProperty("sessionIdentity", session->id);
    if (window)
        connect(page, SIGNAL(dialogVisibilityChanged()), this, SLOT(checkShellWindows()),
                Qt::QueuedConnection);
    connect(session->controller, &BrowserController::placeChanged, this,
            &ApplicationSessions::saveWorkspace, Qt::QueuedConnection);
    connect(session->controller, &BrowserController::archiveContentsCommitted, this,
            [this, session](const QString &source) {
                for (const auto &other : m_sessions) {
                    if (other.get() != session && !other->closed && !other->retiring &&
                        other->controller)
                        other->controller->refreshAfterPeerUpdate(source);
                }
            });
    session->controller->openIntent = [this](const QString &path) { openPath(path); };
    for (auto *popup : page->findChildren<QQuickWindow *>())
        connect(popup, &QWindow::visibleChanged, this, [this, id = session->id] {
            for (const auto &candidate : m_sessions)
                if (candidate->id == id && candidate->closed)
                    reap(candidate.get());
            QTimer::singleShot(0, this, &ApplicationSessions::checkShellWindows);
        });
    connect(session->controller, &BrowserController::clipboardFilesReady, this,
            &ApplicationSessions::publishClipboardFiles, Qt::QueuedConnection);
    connect(session->controller, &BrowserController::changed, this, [this, session] {
        if (session->page && !session->controller->browsingBusy())
            session->page->setProperty("externalFileOpening", false);
        refresh();
        schedulePendingOpens();
    });
    connect(
        session->controller, &BrowserController::closeExtractedSource, this,
        [this, id = session->id](const QString &source) {
            if (source.isEmpty() || m_quitting || m_quitDecisionPending || m_afterEntryClose)
                return;
            for (const auto &tab : m_sessions) {
                if (tab->id != id || tab->closed || tab->retiring || tab->operationOnly)
                    continue;
                const auto *reader = tab->controller.data();
                if (!reader || reader->sessionId() != source || reader->busy() ||
                    reader->activeTaskCount() || reader->taskStarting() ||
                    archiveMutationPending(tab.get()))
                    return;
                for (const auto *doc : reader->entryDocuments())
                    if (doc->dirty() || doc->busy())
                        return;
                closeSession(id);
                return;
            }
        },
        Qt::QueuedConnection);
    connect(session->controller, &BrowserController::tasksChanged, this, [this] {
        refresh();
        checkQuit();
        schedulePendingOpens();
    });
    connect(session->controller, &BrowserController::readyToClose, this, [this, session] {
        if (m_quitting) {
            checkQuit();
            return;
        }
        if (!session->closed)
            return;
        QTimer::singleShot(0, this, [this, session] {
            const QPointer<QQuickWindow> owner = session->window;
            if (session->controller) {
                disconnect(session->controller, nullptr, this, nullptr);
                session->controller->openIntent = {};
            }
            if (session->page && !session->page->property("retainShellPage").toBool())
                session->page->deleteLater();
            m_sessions.erase(
                std::remove_if(m_sessions.begin(), m_sessions.end(),
                               [session](const auto &value) { return value.get() == session; }),
                m_sessions.end());
            for (auto *candidate : windows())
                ensureWelcome(candidate);
            if (owner && owner->property("retiredWindow").toBool() &&
                std::none_of(m_sessions.cbegin(), m_sessions.cend(),
                             [&](const auto &other) { return other->window == owner; }))
                owner->deleteLater();
            refresh();
        });
    });
    m_sessions.push_back(std::move(value));
    return session;
}
void ApplicationSessions::setDesktop(DesktopIntegration *desktop) {
    m_desktop = desktop;
    desktop->setSessions(this);
    focusWindow(m_active);
}
QList<QQuickWindow *> ApplicationSessions::windows() const {
    QList<QQuickWindow *> result;
    for (const auto &window : m_windows)
        if (window)
            result.append(window);
    return result;
}
ApplicationSessions::Session *ApplicationSessions::current() const {
    if (!m_active)
        return nullptr;
    const auto page = m_active->property("activePage").value<QObject *>();
    for (const auto &session : m_sessions)
        if (session->page == page && !session->closed)
            return session.get();
    return nullptr;
}
ApplicationSessions::Session *ApplicationSessions::create(bool newWindow, QQuickWindow *target) {
    if (m_quitting)
        return nullptr;
    if (m_sessions.size() >= 32) {
        if (!m_limitDialog) {
            m_limitDialog = new QMessageBox(QMessageBox::Information, QStringLiteral("xdzip"),
                                            qtTrId("sessions.limit"), QMessageBox::Ok);
            m_limitDialog->setWindowModality(Qt::ApplicationModal);
            m_limitDialog->winId();
        }
        m_limitDialog->setText(qtTrId("sessions.limit"));
        m_limitDialog->windowHandle()->setTransientParent(m_active);
        if (!m_limitDialog->isVisible())
            m_limitDialog->show();
        m_limitDialog->raise();
        m_limitDialog->activateWindow();
        return nullptr;
    }
    if (newWindow || (!target && !m_active)) {
        QQmlComponent component(m_engine, QUrl("qrc:/xdzip/ui/Browser.qml"));
        auto *window = qobject_cast<QQuickWindow *>(
            component.createWithInitialProperties({{"visible", false}}));
        if (!window)
            return nullptr;
        QQmlEngine::setObjectOwnership(window, QQmlEngine::CppOwnership);
        window->setProperty("sessionsOwned", true);
#ifdef Q_OS_MACOS
        integrateMacTitlebar(window);
#endif
        adopt(window);
        return current();
    }
    auto *owner = target ? target : m_active.data();
    QElapsedTimer elapsed;
    elapsed.start();
    QQmlComponent component(m_engine, QUrl("qrc:/xdzip/ui/SessionPage.qml"));
    const auto loaded = elapsed.elapsed();
    auto *page = qobject_cast<QQuickItem *>(component.createWithInitialProperties(
        {{"windowHost", QVariant::fromValue(owner)}, {"visible", false}}));
    if (!page)
        return nullptr;
    page->setParent(owner);
    page->setParentItem(owner->property("sessionContent").value<QQuickItem *>());
    const auto created = elapsed.elapsed();
    auto *session = add(owner, page);
    qCDebug(tabTiming) << "load component, create page, register (ms)" << loaded << created - loaded
                       << elapsed.elapsed() - created;
    return session;
}
void ApplicationSessions::ensureWelcome(QQuickWindow *window) {
    if (m_quitting || !window || !window->property("needsWelcome").toBool() ||
        m_sessions.size() >= 32)
        return;
    auto *oldPage = window->property("activePage").value<QObject *>();
    auto *blank = create(false, window);
    if (!blank)
        return;
    window->setProperty("needsWelcome", false);
    if (oldPage)
        oldPage->setProperty("visible", false);
    blank->page->setProperty("visible", true);
    window->setProperty("activePage", QVariant::fromValue(blank->page.data()));
    if (m_active == window)
        focusWindow(window);
    for (const auto &session : m_sessions)
        if (session->page == oldPage && session->closed)
            reap(session.get());
    refresh();
}
// A pane owns its runtime snapshot and dialogs. Keep it in the task lifecycle,
// but never advertise it as a tab, a startup location or an external drop target.
QObject *ApplicationSessions::panePage(const QString &owner, bool right) {
    const auto *host = copySession(owner);
    if (!host || !host->paneOwner.isEmpty() || !host->window)
        return nullptr;
    for (auto &s : m_sessions)
        if (!s->closed && !s->retiring && s->paneOwner == owner && s->rightPane == right)
            return s->page;
    auto *pane = create(false, host->window);
    if (!pane)
        return nullptr;
    pane->paneOwner = owner;
    pane->rightPane = right;
    pane->page->setProperty("visible", false);
    pane->page->setProperty("paneOnly", true);
    refresh();
    return pane->page;
}
void ApplicationSessions::releasePanes(const QString &owner) {
    if (owner.isEmpty() || m_quitting)
        return;
    for (auto &pane : m_sessions) {
        if (pane->closed || pane->paneOwner != owner)
            continue;
        pane->closed = true;
        pane->page->setProperty("sessionClosed", true);
        QMetaObject::invokeMethod(pane->page, "hideSessionWindows");
        pane->controller->discardBrowsing();
        reap(pane.get());
    }
}
QObject *ApplicationSessions::peer(const QString &id) const {
    const auto *s = copySession(id);
    return s && s->controller && s->controller->ready() ? s->controller.data() : nullptr;
}
void ApplicationSessions::saveWorkspace() {
    if (!m_settings->restoreSession() || m_quitting || m_restoringTabs)
        return;
    QVariantList places;
    for (auto *window : windows())
        for (const auto *s : visibleTabs(window)) {
            if (!s->controller || s->operationOnly || s->closed)
                continue;
            if (s->controller->busy() || s->controller->restoringPlace() ||
                !s->pendingPath.isEmpty() || !s->controller->passwordPrompt().isEmpty())
                return;
            if (s->controller->ready())
                places.append(s->controller->place());
        }
    m_settings->saveTabs(places);
}
QStringList ApplicationSessions::discoverySources(BrowserController *active) const {
    QStringList paths;
    for (const auto &s : m_sessions) {
        if (!s->closed && !s->retiring && s->controller && s->controller != active &&
            s->controller->ready() && !s->controller->sourcePath().isEmpty())
            paths.append(s->controller->sourcePath());
    }
    return paths;
}
bool ApplicationSessions::openPlace(const QVariantMap &place) {
    const auto path = place.value("source").toString();
    if (m_quitting || path.contains(QChar::Null) || !QFileInfo(path).isAbsolute() ||
        !QFileInfo(path).isFile())
        return false;
    return visitResolved(place, key(path));
}
bool ApplicationSessions::visitResolved(const QVariantMap &place, const QString &identity) {
    openResolved(place.value("source").toString(), identity);
    for (const auto &s : m_sessions)
        if (!s->closed && !s->retiring && s->controller && s->path == identity)
            return s->controller->visit(place);
    return false;
}
bool ApplicationSessions::reopenTab() {
    if (m_closedTabs.isEmpty())
        return false;
    auto p = m_closedTabs.takeLast();
    return openPlace(p);
}
void ApplicationSessions::restoreWorkspace() {
    if (!m_settings->restoreSession() || m_quitting || m_restoringTabs)
        return;
    const auto hasSource = [this] {
        return std::any_of(m_sessions.begin(), m_sessions.end(),
                           [](const auto &s) { return !s->path.isEmpty(); });
    };
    if (hasSource())
        return;
    m_restoringTabs = true;
    // A previous workspace may point to unavailable network drives. Resolve paths in
    // saved order without blocking the welcome window or stealing a new open request.
    xdzip::runForUi(
        this,
        [tabs = m_settings->tabs()] {
            QList<QPair<QVariantMap, QString>> resolved;
            for (const auto &tab : tabs) {
                const auto place = tab.toMap();
                const auto path = place.value("source").toString();
                const QFileInfo file(path);
                if (!path.contains(QChar::Null) && file.isAbsolute() && file.isFile())
                    resolved.append({place, key(path)});
            }
            return resolved;
        },
        [this, hasSource](const auto &resolved) {
            if (m_quitting || !m_settings->restoreSession() || hasSource()) {
                m_restoringTabs = false;
                saveWorkspace();
                return;
            }
            for (const auto &[place, identity] : resolved)
                visitResolved(place, identity);
            m_restoringTabs = false;
        });
}
bool ApplicationSessions::updateCompared(BrowserController *source, const QString &session,
                                         const QStringList &ids, const QString &path) {
    if (!source || !QFileInfo(path).isFile() || QFileInfo(path) == QFileInfo(source->sourcePath()))
        return false;
    const auto frozen = source->differenceSource(session, ids);
    if (frozen.isEmpty() || frozen.value("baseline").toString() != path)
        return false;
    const auto identity = key(path);
    for (auto &s : m_sessions) {
        if (!s->closed && !s->retiring && s->path == identity && s->controller)
            return source->updateDifferences(session, ids, s->controller, true);
    }
    const QFileInfo before(path);
    const auto size = before.size();
    const auto modified = before.lastModified();
    openResolved(path, identity);
    for (auto &s : m_sessions) {
        if (s->closed || s->retiring || s->path != identity || !s->controller)
            continue;
        auto *target = s->controller.data();
        if (target->ready())
            return source->updateDifferences(session, ids, target, true);
        if (!target->busy())
            return false;
        // Confirmation is offered only after the actual baseline has opened. Never
        // retarget an old comparison to an unrelated tab or a replaced file.
        connect(
            target, &BrowserController::archiveOpened, target,
            [target, weak = QPointer<BrowserController>(source), path, size, modified,
             frozen](const QString &opened) {
                const QFileInfo now(path);
                if (weak && opened == path && now.isFile() && now.size() == size &&
                    now.lastModified() == modified)
                    target->offerCopy(weak, frozen, {});
            },
            Qt::SingleShotConnection);
        return true;
    }
    return false;
}
void ApplicationSessions::newSession() {
    activate(create(m_settings->openMode() == "windows"));
}
void ApplicationSessions::open(const QStringList &paths) {
    if (paths.isEmpty()) {
        if (!m_active) {
            showMainWindow();
            return;
        }
        if (m_desktop)
            m_desktop->restore();
        return;
    }
    for (const auto &path : paths)
        openPath(path);
}
void ApplicationSessions::openPath(const QString &path) {
    if (m_quitting || path.isEmpty() || path.contains(QChar::Null))
        return;
    openResolved(path, key(path));
}
void ApplicationSessions::openResolved(const QString &path, const QString &identity) {
    for (const auto &session : m_sessions) {
        if (!session->closed && !session->retiring && session->controller &&
            session->path == identity &&
            (session->controller->ready() || session->controller->busy() ||
             !session->pendingPath.isEmpty() || !session->controller->passwordPrompt().isEmpty())) {
            if (session->controller->ready())
                m_settings->rememberArchive(path);
            activate(session.get());
            return;
        }
    }
    const auto availableWelcome = [](const Session *value) {
        return value && value->paneOwner.isEmpty() && !value->operationOnly && !value->closed &&
               !value->retiring && value->controller && value->pendingPath.isEmpty() &&
               value->controller->runtimeAvailable() && !value->controller->ready() &&
               !value->controller->busy() && !value->controller->activeTaskCount() &&
               value->controller->passwordPrompt().isEmpty();
    };
    auto *session = current();
    if (!availableWelcome(session)) {
        session = nullptr;
        for (const auto &candidate : m_sessions)
            if (availableWelcome(candidate.get())) {
                session = candidate.get();
                break;
            }
    }
    if (!session)
        session = create(m_settings->openMode() == "windows");
    if (!session)
        return;
    session->path = identity;
    session->pendingPath = QFileInfo(path).absoluteFilePath();
    session->page->setProperty("externalFileOpening", true);
    if (archiveMutationPending(session)) {
        session->page->setProperty("waitingArchiveName", QFileInfo(path).fileName());
        session->page->setProperty("waitingArchiveUpdate", true);
    } else {
        const auto requested = std::exchange(session->pendingPath, QString{});
        session->controller->openPath(requested);
    }
    activate(session);
}
bool ApplicationSessions::archiveMutationPending(const Session *session) const {
    return std::any_of(m_sessions.cbegin(), m_sessions.cend(), [&](const auto &other) {
        return other.get() != session && other->path == session->path && other->controller &&
               other->controller->archiveMutationPending();
    });
}
void ApplicationSessions::schedulePendingOpens() {
    if (m_quitting || m_pendingOpenDrainScheduled ||
        std::none_of(m_sessions.cbegin(), m_sessions.cend(),
                     [](const auto &session) { return !session->pendingPath.isEmpty(); }))
        return;
    m_pendingOpenDrainScheduled = true;
    QTimer::singleShot(0, this, [this] {
        m_pendingOpenDrainScheduled = false;
        if (m_quitting)
            return;
        for (const auto &session : m_sessions) {
            if (session->closed || session->retiring || session->pendingPath.isEmpty() ||
                !session->controller || !session->page || archiveMutationPending(session.get()))
                continue;
            const auto requested = std::exchange(session->pendingPath, QString{});
            session->page->setProperty("waitingArchiveUpdate", false);
            session->page->setProperty("waitingArchiveName", QString{});
            session->controller->openPath(requested);
        }
    });
}
void ApplicationSessions::cancelPendingOpen(const QString &id) {
    for (const auto &session : m_sessions) {
        if (session->id != id || session->closed || session->pendingPath.isEmpty() ||
            !session->page)
            continue;
        session->pendingPath.clear();
        session->path.clear();
        session->page->setProperty("waitingArchiveUpdate", false);
        session->page->setProperty("waitingArchiveName", QString{});
        session->page->setProperty("externalFileOpening", false);
        refresh();
        return;
    }
}
void ApplicationSessions::activate(Session *session, bool reveal) {
    if (!session || session->retiring || !session->window || !session->page)
        return;
    cancelPendingActivation();
    const auto generation = m_activationGeneration;
    session->closed = false;
    session->page->setProperty("sessionClosed", false);
    session->page->setProperty("closedPage", false);
    auto *window = session->window.data();
    window->setProperty("needsWelcome", false);
    window->setProperty("retiredWindow", false);
    for (const auto &other : m_sessions)
        if (other->window == window && other->page)
            other->page->setProperty("visible", other.get() == session);
    window->setProperty("activePage", QVariant::fromValue(session->page.data()));
    focusWindow(window);
    refresh();
    if (!reveal || !m_presentationReady)
        return;
    const auto wake = [this, id = session->id, generation] {
        QTimer::singleShot(0, this, [this, id, generation] {
            if (!m_quitting && generation == m_activationGeneration)
                activateId(id);
        });
    };
    if (auto *widget = QApplication::activeModalWidget()) {
        widget->raise();
        widget->activateWindow();
        if (auto *dialog = qobject_cast<QDialog *>(widget))
            m_modalConnections.append(
                connect(dialog, &QDialog::finished, this, [wake](int) { wake(); }));
        m_modalConnections.append(connect(widget, &QObject::destroyed, this, wake));
    } else if (auto *modal = QGuiApplication::modalWindow()) {
        WindowActivation::reveal(modal);
        m_modalConnections.append(
            connect(modal, &QWindow::visibleChanged, this, [wake](bool visible) {
                if (!visible)
                    wake();
            }));
        m_modalConnections.append(connect(modal, &QObject::destroyed, this, wake));
    } else if (!window->isActive() || !window->isExposed())
        WindowActivation::reveal(window);
}
void ApplicationSessions::cancelPendingActivation() {
    ++m_activationGeneration;
    for (const auto &connection : m_modalConnections)
        disconnect(connection);
    m_modalConnections.clear();
}
void ApplicationSessions::focusWindow(QQuickWindow *window) {
    if (!window || m_quitting)
        return;
    m_active = window;
    auto *session = current();
    if (m_desktop && session)
        m_desktop->bind(window, session->controller);
}
void ApplicationSessions::activateId(const QString &id) {
    for (const auto &session : m_sessions)
        if (session->id == id) {
            activate(session.get());
            return;
        }
}
void ApplicationSessions::togglePinned(const QString &id) {
    if (m_quitting)
        return;
    for (const auto &session : m_sessions) {
        if (!session->closed && session->id == id) {
            session->pinned = !session->pinned;
            refresh();
            saveWorkspace();
            return;
        }
    }
}
void ApplicationSessions::moveTab(const QString &id, int targetIndex) {
    if (m_quitting || targetIndex < 0)
        return;
    const auto found = std::find_if(m_sessions.begin(), m_sessions.end(), [&](const auto &value) {
        return value->id == id && !value->closed;
    });
    if (found == m_sessions.end())
        return;
    auto ordered = visibleTabs((*found)->window);
    const auto from = std::find(ordered.begin(), ordered.end(), found->get()) - ordered.begin();
    if (targetIndex >= int(ordered.size()) || targetIndex == from ||
        ordered[targetIndex]->pinned != (*found)->pinned)
        return;
    if (from < targetIndex)
        std::rotate(ordered.begin() + from, ordered.begin() + from + 1,
                    ordered.begin() + targetIndex + 1);
    else
        std::rotate(ordered.begin() + targetIndex, ordered.begin() + from,
                    ordered.begin() + from + 1);
    // Presentation order must not change controller ownership or admission order.
    for (size_t index = 0; index < ordered.size(); ++index)
        ordered[index]->tabOrder = index;
    refresh();
    saveWorkspace();
}
void ApplicationSessions::closeSession(const QString &id) {
    for (const auto &session : m_sessions) {
        if (session->id != id || session->closed)
            continue;
        closeTabSet(session.get(), {session.get()});
        return;
    }
}
void ApplicationSessions::closeOtherSessions(const QString &id) {
    closeAround(id, false);
}
void ApplicationSessions::closeSessionsToRight(const QString &id) {
    closeAround(id, true);
}
void ApplicationSessions::closeAround(const QString &id, bool rightOnly) {
    if (QApplication::activeModalWidget() || QGuiApplication::modalWindow())
        return;
    const auto found = std::find_if(m_sessions.begin(), m_sessions.end(), [&](const auto &value) {
        return value->id == id && !value->closed;
    });
    if (found == m_sessions.end())
        return;
    auto *anchor = found->get();
    const auto ordered = visibleTabs(anchor->window);
    std::vector<Session *> targets;
    bool afterAnchor = false;
    for (auto *candidate : ordered) {
        if (candidate == anchor) {
            afterAnchor = true;
            continue;
        }
        if (!candidate->pinned && (!rightOnly || afterAnchor))
            targets.push_back(candidate);
    }
    closeTabSet(anchor, targets);
}
void ApplicationSessions::closeTabSet(Session *anchor, const std::vector<Session *> &targets) {
    if (m_quitting || !anchor || !anchor->window || targets.empty())
        return;
    const auto anchorId = anchor->id;
    QStringList targetIds;
    for (const auto *session : targets)
        targetIds.append(session->id);
    if (deferEntryWindowClose(targets, [this, anchorId, targetIds] {
            Session *currentAnchor = nullptr;
            std::vector<Session *> currentTargets;
            for (const auto &session : m_sessions) {
                if (session->closed)
                    continue;
                if (session->id == anchorId)
                    currentAnchor = session.get();
                if (targetIds.contains(session->id) &&
                    (!session->pinned || session->id == anchorId))
                    currentTargets.push_back(session.get());
            }
            closeTabSet(currentAnchor, currentTargets);
        }))
        return;
    cancelPendingActivation();
    auto *owner = anchor->window.data();
    const auto ordered = visibleTabs(owner);
    const auto activePage = owner->property("activePage").value<QObject *>();
    const auto closing = [&](Session *candidate) {
        return std::find(targets.begin(), targets.end(), candidate) != targets.end();
    };
    Session *next = nullptr;
    for (auto *candidate : ordered)
        if (!closing(candidate) && candidate->page == activePage)
            next = candidate;
    if (!next && !closing(anchor))
        next = anchor;
    if (!next) {
        const auto position = std::find(ordered.begin(), ordered.end(), anchor);
        for (auto iterator = position; iterator != ordered.end(); ++iterator)
            if (!closing(*iterator)) {
                next = *iterator;
                break;
            }
        if (!next)
            for (auto iterator = position; iterator != ordered.begin();) {
                --iterator;
                if (!closing(*iterator)) {
                    next = *iterator;
                    break;
                }
            }
    }
    for (auto *value : targets) {
        if (value->controller && value->controller->ready()) {
            if (m_closedTabs.size() >= 32)
                m_closedTabs.removeFirst();
            m_closedTabs.append(value->controller->place(true));
        }
        releasePanes(value->id);
        value->closed = true;
        value->pendingPath.clear();
        value->page->setProperty("sessionClosed", true);
        value->page->setProperty("visible", false);
        QMetaObject::invokeMethod(value->page, "hideSessionWindows");
        QMetaObject::invokeMethod(value->page, "resetBrowsingState");
        value->controller->discardBrowsing();
    }
    saveWorkspace();
    if (!next && m_sessions.size() < 32)
        next = create(false, owner);
    if (next && next->page != activePage)
        activate(next);
    else if (!next) {
        owner->setProperty("needsWelcome", true);
        anchor->page->setProperty("closedPage", true);
        anchor->page->setProperty("visible", true);
        owner->setProperty("activePage", QVariant::fromValue(anchor->page.data()));
    }
    for (auto *value : targets)
        reap(value);
    refresh();
}
void ApplicationSessions::reap(Session *session) {
    if (session->retiring)
        return;
    // Completed results still belong to the global task entry. Keep their
    // controller until application exit so output/password/conflict routing
    // never falls back to another session's numerically equal task identity.
    if (!session->controller || !session->controller->tasks().isEmpty() ||
        session->controller->activeTaskCount() || session->controller->taskStarting())
        return;
    session->retiring = true;
    if (session->controller->requestClose())
        QTimer::singleShot(0, session->controller, &BrowserController::readyToClose);
    // Otherwise the receiver emits readyToClose after its asynchronous join.
}
void ApplicationSessions::closeWindow(QQuickWindow *window) {
    if (m_quitting || !window)
        return;
    if (QApplication::activeModalWidget() || QGuiApplication::modalWindow()) {
        if (m_desktop)
            m_desktop->restore();
        return;
    }
    std::vector<Session *> owned;
    for (const auto &session : m_sessions)
        if (session->window == window)
            owned.push_back(session.get());
    if (deferEntryWindowClose(owned, [this, owner = QPointer(window)] {
            if (owner)
                closeWindow(owner);
        }))
        return;
    cancelPendingActivation();
    int visibleWindows = 0;
    for (auto *candidate : windows())
        if (!candidate->property("retiredWindow").toBool())
            ++visibleWindows;
    if (visibleWindows <= 1) {
        if (m_desktop && m_desktop->trayAvailable()) {
            focusWindow(window);
            closeWindowSettings(window);
            // Retain only the presentation shell while connections with tasks
            // keep their identities. A fresh blank session replaces it as soon
            // as an asynchronous join frees a slot; never create a 33rd runtime.
            auto *shell = window->property("activePage").value<QObject *>();
            window->setProperty("needsWelcome", true);
            for (const auto &session : m_sessions)
                if (session->window == window) {
                    session->closed = true;
                    session->pendingPath.clear();
                    session->page->setProperty("sessionClosed", true);
                    session->page->setProperty("closedPage", true);
                    session->page->setProperty("visible", session->page == shell);
                    closeWindowDialogs(session.get());
                    QMetaObject::invokeMethod(session->page, "resetBrowsingState");
                    session->controller->discardBrowsing();
                    if (session->page != shell)
                        reap(session.get());
                }
            refresh();
            m_desktop->hideToTray();
            // The cleared page already provides a welcome view for an immediate restore.
            QTimer::singleShot(0, this, [this, owner = QPointer(window)] { ensureWelcome(owner); });
            return;
        }
        requestQuit();
        return;
    }
    closeWindowSettings(window);
    window->setProperty("retiredWindow", true);
    // Session decisions have accepted this close. Release the platform surface
    // as Qt does after an accepted close event, even inside that event's callback.
    window->destroy();
    for (const auto &session : m_sessions)
        if (session->window == window) {
            session->closed = true;
            session->pendingPath.clear();
            session->page->setProperty("sessionClosed", true);
            closeWindowDialogs(session.get());
            QMetaObject::invokeMethod(session->page, "resetBrowsingState");
            session->controller->discardBrowsing();
            reap(session.get());
        }
    for (auto *candidate : windows())
        if (!candidate->property("retiredWindow").toBool()) {
            focusWindow(candidate);
            break;
        }
    refresh();
}
void ApplicationSessions::closeWindowDialogs(Session *session) {
    if (!session->page)
        return;
    QMetaObject::invokeMethod(session->page, "closeWindowDialogs");
    // Keep task ownership and bindings, but release every native dialog surface.
    for (auto *popup : session->page->findChildren<QQuickWindow *>()) {
        popup->hide();
        popup->destroy();
    }
}
void ApplicationSessions::command(const QString &command) {
    if (command == "settings" || command == "about") {
        if (m_traySettings && m_traySettings->isVisible()) {
            if (command == "about")
                m_traySettings->setProperty("currentTab", 5);
            WindowActivation::reveal(m_traySettings);
            return;
        }
        for (auto *window : windows()) {
            if (auto *popup = settingsWindow(window); popup && popup->isVisible()) {
                if (command == "about")
                    popup->setProperty("currentTab", 5);
                WindowActivation::reveal(popup);
                return;
            }
        }
        if (!m_active || !m_active->isVisible() || m_active->visibility() == QWindow::Minimized) {
            if (!m_traySettings) {
                QQmlComponent component(m_engine, QUrl("qrc:/xdzip/ui/SettingsWindow.qml"));
                auto *settings = qobject_cast<QQuickWindow *>(component.create());
                if (!settings) {
                    qWarning() << component.errors();
                    return;
                }
                settings->QObject::setParent(this);
                m_traySettings = settings;
                connect(settings, &QWindow::visibleChanged, this, [this] {
                    QTimer::singleShot(0, this, &ApplicationSessions::checkShellWindows);
                });
            }
            QMetaObject::invokeMethod(m_traySettings, "configureTab",
                                      Q_ARG(QVariant, command == "about" ? 5 : 0));
            return;
        }
    }
    if (!m_active)
        showMainWindow();
    if (!m_active)
        return;
    if (command == "closeArchive") {
        if (auto *session = current())
            closeSession(session->id);
        return;
    }
    if (auto *session = current())
        QMetaObject::invokeMethod(session->page, "runDesktopCommand", Q_ARG(QVariant, command));
    else if (QStringList{"open", "new", "settings", "about"}.contains(command))
        QMetaObject::invokeMethod(m_active->property("activePage").value<QObject *>(),
                                  "runDesktopCommand", Q_ARG(QVariant, command));
}
QVariantList ApplicationSessions::tasks() const {
    QVariantList result;
    for (const auto &session : m_sessions)
        if (session->controller) {
            for (const auto &value : session->controller->tasks()) {
                auto task = value.toMap();
                task["backendId"] = task.value("id");
                task["id"] = session->id + '/' + task.value("id").toString();
                result.append(task);
            }
        }
    const auto rank = [](const QVariant &item) {
        const auto task = item.toMap();
        return task.value("terminal").toBool() ? std::numeric_limits<int>::max()
                                               : task.value("position").toInt();
    };
    std::stable_sort(result.begin(), result.end(),
                     [&](const auto &a, const auto &b) { return rank(a) < rank(b); });
    return result;
}
int ApplicationSessions::activeTaskCount() const {
    int count = 0;
    for (const auto &session : m_sessions)
        if (session->controller) {
            count += session->controller->activeTaskCount();
            if (session->operationOnly && !session->controller->activeTaskCount()) {
                auto *batch = session->page->findChild<ShellBatchController *>();
                if (batch && batch->active())
                    ++count;
            }
        }
    return count;
}
void ApplicationSessions::controlTask(const QString &identity, const QString &action) {
    if (m_quitting || m_quitDecisionPending)
        return;
    for (const auto &s : m_sessions) {
        if (!s->controller || s->retiring || !identity.startsWith(s->id + '/'))
            continue;
        auto *reader = s->controller.data();
        const auto id = identity.mid(s->id.size() + 1);
        for (const auto &item : reader->tasks()) {
            const auto task = item.toMap();
            if (task.value("id") != id || task.value("terminal").toBool())
                continue;
            if (action == "cancel")
                reader->cancelTask(id);
            else if (action == "up" || action == "down")
                reader->moveQueuedTask(id, action == "up" ? -1 : 1);
            else if (action == "pause" || action == "resume")
                reader->setTaskPaused(id, action == "pause");
            return;
        }
    }
}
bool ApplicationSessions::replayRecord(const QString &id, bool resume) {
    if (m_quitting || m_quitDecisionPending || !m_active)
        return false;
    const auto row = m_book.plan(id);
    const auto params = row.value("params").toMap();
    if (params.isEmpty() ||
        (resume && (!row.value("resumable").toBool() || row.value("status") != "interrupted")))
        return false;
    const auto source = params.value("source").toString();
    const auto target = params.value("target").toString();
    const auto inputs = params.value("inputs").toStringList();
    const auto versions = params.value("versions").toStringList();
    const auto name = row.value("archive").toString();
    const bool creating = row.value("kind") == "create";
    if (creating) {
        if (inputs.isEmpty() || inputs.size() != versions.size() || inputs.size() > 128 ||
            QFileInfo(name).fileName() != name || !QDir::isAbsolutePath(target) ||
            !QFileInfo(target).isDir() || QFileInfo::exists(QDir(target).filePath(name)))
            return false;
        for (int i = 0; i < inputs.size(); ++i)
            if (versions[i].isEmpty() || TaskBook::stamp(inputs[i]) != versions[i])
                return false;
    } else {
        if (!QDir::isAbsolutePath(source) || params.value("version").toString().isEmpty() ||
            TaskBook::stamp(source) != params.value("version").toString())
            return false;
        if (row.value("kind") == "extract" &&
            (!QDir::isAbsolutePath(target) || !QFileInfo(target).isDir()))
            return false;
        if (row.value("kind") != "extract" && row.value("kind") != "check")
            return false;
    }
    auto *s = create(false, m_active);
    if (!s)
        return false;
    auto *reader = s->controller.data();
    if (!creating) {
        s->path = key(source);
        if (archiveMutationPending(s)) {
            closeSession(s->id);
            return false;
        }
    }
    activate(s);
    if (creating) {
        reader->startCreation(inputs, target, name, params.value("method").toInt(),
                              params.value("level").toInt(), 0, {}, params.value("solid").toBool(),
                              false, params.value("exclusions").toString(), {},
                              params.value("manifest").toBool());
        return reader->busy();
    }
    connect(
        reader, &BrowserController::archiveOpened, reader,
        [reader, row, resume](const QString &) { reader->replayAfterOpen(row, resume); },
        Qt::SingleShotConnection);
    reader->openPathWithEncoding(source, row.value("encoding").toString());
    return true;
}
void ApplicationSessions::showTask(const QString &identity) {
    const auto slash = identity.indexOf('/');
    if (slash <= 0 || slash == identity.size() - 1 || m_quitting)
        return;
    const auto taskId = identity.mid(slash + 1);
    for (const auto &session : m_sessions)
        if (session->id == identity.left(slash) && !session->retiring && session->page &&
            session->controller) {
            const auto tasks = session->controller->tasks();
            if (std::none_of(tasks.begin(), tasks.end(), [&taskId](const QVariant &value) {
                    return value.toMap().value("id").toString() == taskId;
                }))
                return;
            // Retained controllers own task dialogs; accessing a task never
            // reopens its closed browsing page or changes the selected tab.
            QMetaObject::invokeMethod(session->page, "showTask", Q_ARG(QString, taskId));
            return;
        }
}
bool ApplicationSessions::hasFinishedTasks() const {
    return std::any_of(m_sessions.cbegin(), m_sessions.cend(), [](const auto &session) {
        return session->controller && session->controller->hasFinishedTasks();
    });
}
void ApplicationSessions::clearFinishedTasks() {
    m_book.clearHistory();
    for (const auto &session : m_sessions)
        if (session->controller)
            session->controller->clearFinishedTasks();
    for (const auto &session : m_sessions)
        if (session->closed)
            reap(session.get());
}
std::vector<ApplicationSessions::Session *>
ApplicationSessions::visibleTabs(QQuickWindow *window) const {
    std::vector<Session *> result;
    for (const auto &session : m_sessions)
        if (session->window == window && !session->closed && session->paneOwner.isEmpty())
            result.push_back(session.get());
    std::stable_sort(result.begin(), result.end(), [](const auto *left, const auto *right) {
        if (left->pinned != right->pinned)
            return left->pinned;
        return left->tabOrder < right->tabOrder;
    });
    return result;
}
ApplicationSessions::Session *ApplicationSessions::copySession(const QString &id) const {
    for (const auto &s : m_sessions)
        if (s->id == id && !s->closed && !s->retiring && s->controller && s->controller->ready())
            return s.get();
    return nullptr;
}
QString ApplicationSessions::copyOrigin() const {
    const auto *s = copySession(m_copyOrigin);
    return s && s->controller->sessionId() == m_copySelection.value("session").toString()
               ? s->id
               : QString{};
}
bool ApplicationSessions::canPaste(BrowserController *target) const {
    const auto *source = copySession(copyOrigin());
    return target && target->canUpdateArchive() && !target->busy() &&
           (source ? source->controller != target : hasFileClipboard());
}
bool ApplicationSessions::hasFileClipboard() const {
    return m_copyToken.isEmpty() && hasExternalFiles(QGuiApplication::clipboard()->mimeData());
}
void ApplicationSessions::clearCopy() {
    const auto files = std::exchange(m_copyFiles, {});
    // A retiring tab can still own an export waiting for its password.
    QPointer<BrowserController> reader;
    if (files)
        for (const auto &session : m_sessions)
            if (session->id == m_copyOrigin)
                reader = session->controller;
    m_copyToken.clear();
    m_copyOrigin.clear();
    m_copySelection.clear();
    m_localCopySequence = 0;
    if (files) {
        if (!files->done) {
            files->cancelled = true;
            files->changed.notify_all();
        }
        if (reader && reader->m_export == files) {
            if (files->done)
                reader->m_export.reset();
            else if (reader->m_exportTask)
                reader->cancelTask(QString::number(reader->m_exportTask));
            else if (!reader->m_busy ||
                     reader->m_result.kind != BrowserController::RequestKind::Export)
                files->finish({}, "cancelled");
        }
    }
    emit sessionsChanged();
}
bool ApplicationSessions::clipboardMatchesCopy() const {
#ifdef Q_OS_WIN
    // A local copy expires even if the clipboard notification is still queued.
    if (m_localCopySequence)
        return m_localCopySequence == GetClipboardSequenceNumber();
#endif
    auto *clipboard = QGuiApplication::clipboard();
#ifdef Q_OS_WIN
    if (QGuiApplication::platformName() == "windows" && !clipboard->ownsClipboard())
        return false;
#endif
    const auto *data = clipboard->mimeData();
    return data && !m_copyToken.isEmpty() && data->data(copyMime) == m_copyToken;
}
void ApplicationSessions::copyEntries(const QString &id) {
    const auto *s = copySession(id);
    if (!s)
        return;
    const auto selection = s->controller->conversionSource(false);
    if (selection.isEmpty())
        return;
    auto *data = new QMimeData;
    const auto names = s->controller->selectionText(false);
    if (!names.isEmpty())
        data->setText(names);
    // Make internal paste available immediately. Verified file URLs follow
    // only while the original nonce still belongs to this live selection.
    const auto token = QUuid::createUuid().toByteArray();
    data->setData(copyMime, token);
    auto *clipboard = QGuiApplication::clipboard();
#ifdef Q_OS_WIN
    const bool windows = QGuiApplication::platformName() == QStringLiteral("windows");
    const auto before = windows ? GetClipboardSequenceNumber() : 0;
#endif
    clipboard->setMimeData(data);
    if (!m_copyToken.isEmpty())
        clearCopy();
    m_localCopySequence = 0;
#ifdef Q_OS_WIN
    // Qt's setter has no return value. If OLE refused publication, keep the
    // frozen selection inside this instance only while the clipboard is unchanged.
    if (windows && !clipboard->ownsClipboard()) {
        if (!before || before != GetClipboardSequenceNumber()) {
            clearCopy();
            return;
        }
        m_localCopySequence = before;
    }
#endif
    m_copyOrigin = id;
    m_copyToken = token;
    m_copySelection = selection;
    emit sessionsChanged();
    if (m_localCopySequence || !clipboardMatchesCopy())
        return;
    const auto start = [this, token] {
        const auto *source = copySession(copyOrigin());
        if (!source || m_copyToken != token || m_quitting)
            return true;
        auto *reader = source->controller.data();
        const auto previous = reader->m_export;
        // A second Copy can arrive before cancellation of the previous task
        // settles. Keep the frozen selectors and never attach to its task ID.
        if (previous && previous->cancelled.load() && previous->requested && !previous->done)
            return false;
        if (reader->directoryId() == m_copySelection.value("directory").toString() &&
            clipboardMatchesCopy()) {
            reader->beginFileExport(m_copySelection.value("selectors").toStringList(), nullptr,
                                    token);
            if (reader->m_export && reader->m_export->clipboardToken == token)
                m_copyFiles = reader->m_export;
        }
        return true;
    };
    if (!start()) {
        auto *retry = new QTimer(this);
        connect(retry, &QTimer::timeout, this, [start, retry] {
            if (start())
                retry->deleteLater();
        });
        retry->start(50);
    }
}
void ApplicationSessions::publishClipboardFiles(const QByteArray &token) {
    if (token != m_copyToken || !m_copyFiles || copyOrigin().isEmpty() || m_quitting)
        return;
    const auto urls = m_copyFiles->localUrls();
    if (urls.isEmpty() || !clipboardMatchesCopy())
        return;
    auto *clipboard = QGuiApplication::clipboard();
    auto *data = new QMimeData;
    data->setText(clipboard->mimeData()->text());
    data->setData(copyMime, token);
    data->setUrls(urls);
#ifdef Q_OS_LINUX
    QByteArray files("copy");
    for (const auto &url : urls)
        files += '\n' + url.toEncoded();
    data->setData(gnomeFiles, files);
    data->setData("application/x-kde-cutselection", "0");
#endif
    clipboard->setMimeData(data);
}
bool ApplicationSessions::pasteEntries(const QString &id, const QString &directory) {
    auto *target = copySession(id);
    const auto *source = copySession(copyOrigin());
    if (!target || target->controller->busy() || !target->controller->canUpdateArchive())
        return false;
    if (m_copyToken.isEmpty()) {
        const auto urls = clipboardUrls(QGuiApplication::clipboard()->mimeData());
        return target->controller->offerLocalFiles(urls, directory);
    }
    if (!source || !clipboardMatchesCopy()) {
        clearCopy();
        return false;
    }
    return target->controller->offerCopy(source->controller, m_copySelection, directory);
}
QVariantMap ApplicationSessions::copyTargetAt(const QString &id, const QPointF &global) const {
    const auto *source = copySession(id);
    if (!source)
        return {};
    const QWindow *window = QGuiApplication::topLevelAt(global.toPoint());
    if (!window) {
        // Some platforms cannot resolve a native top-level while a mouse grab
        // is active. Prefer the focused client, otherwise require a unique hit.
        bool ambiguous = false;
        for (auto *candidate : windows()) {
            if (!candidate->isVisible() || candidate->visibility() == QWindow::Minimized ||
                !candidate->geometry().contains(global.toPoint()))
                continue;
            if (candidate == QGuiApplication::focusWindow()) {
                window = candidate;
                ambiguous = false;
                break;
            }
            ambiguous |= window && window != candidate;
            window = candidate;
        }
        if (ambiguous)
            return {{"multiple", true}};
    }
    QVariantMap state;
    for (const auto &s : m_sessions) {
        if (!s->paneOwner.isEmpty() || s->closed || s->retiring || !s->window ||
            !s->window->isVisible())
            continue;
        if (s->window != source->window)
            state.insert("multiple", true);
        if (s->window != window || !s->page || !s->page->property("visible").toBool())
            continue;
        state.insert("inside", true);
        CopyHit hit;
        findCopyHit(qobject_cast<QQuickItem *>(s->page.data()),
                    window->mapFromGlobal(global.toPoint()), hit);
        auto *target = hit.tab.isEmpty() ? s.get() : copySession(hit.tab);
        if (!target || target == source || !target->controller ||
            (!hit.area && !hit.folder && hit.tab.isEmpty()))
            continue;
        auto *reader = target->controller.data();
        state.insert("target", target->id);
        state.insert("receiver", s->page.data() == source->page.data()
                                     ? QVariant{}
                                     : QVariant::fromValue(s->page.data()));
        state.insert("tab", hit.tab);
        state.insert("folder", hit.folder);
        state.insert("session", reader->sessionId());
        state.insert("directory", hit.folder ? hit.directory : reader->directoryId());
        state.insert("title", reader->title());
        state.insert("permitted", reader->canUpdateArchive() && !reader->busy());
        state.insert("message", reader->addDropMessage());
    }
    return state;
}
bool ApplicationSessions::dropEntries(const QString &id, const QString &token,
                                      const QVariantMap &destination) {
    const auto *source = copySession(id);
    auto *target = copySession(destination.value("target").toString());
    if (!source || !target || source == target || !source->controller->internalDragCurrent(token) ||
        target->controller->sessionId() != destination.value("session").toString() ||
        !target->controller->canUpdateArchive() || target->controller->busy())
        return false;
    const auto selection = source->controller->conversionSource(false);
    const auto directory = destination.value("directory").toString();
    source->controller->cancelInternalDrag(token);
    activate(target);
    return target->controller->offerCopy(source->controller, selection, directory);
}
QVariantList ApplicationSessions::conversionControllers(QQuickWindow *window) const {
    QVariantList result;
    for (const auto *session : visibleTabs(window)) {
        if (session->controller && session->controller->ready() && !session->retiring)
            result.append(QVariant::fromValue(session->controller.data()));
    }
    return result;
}
void ApplicationSessions::refresh() {
    if (!m_copyToken.isEmpty() && copyOrigin().isEmpty())
        clearCopy();
    for (auto *window : windows()) {
        QVariantList tabs;
        const auto page = window->property("activePage").value<QObject *>();
        for (const auto *session : visibleTabs(window))
            tabs.append(QVariantMap{{"id", session->id},
                                    {"title", session->controller->title()},
                                    {"ready", session->controller->ready() && !session->retiring},
                                    {"pinned", session->pinned},
                                    {"selected", session->page == page}});
        if (window->property("sessionTabs").toList() != tabs)
            window->setProperty("sessionTabs", tabs);
    }
    m_tasks.sync(tasks());
    emit tasksChanged();
    emit sessionsChanged();
    if (m_wait && !activeTaskCount())
        confirmQuit(false);
}
void ApplicationSessions::requestQuit() {
    if (m_updatePending && m_quitEmitted) {
        for (auto *window : windows()) {
            window->setProperty("allowManagedClose", true);
            window->close();
        }
        emit readyToQuit();
        return;
    }
    if (m_quitting)
        return;
    std::vector<Session *> sessions;
    for (const auto &session : m_sessions)
        sessions.push_back(session.get());
    if (deferEntryWindowClose(sessions, [this] { requestQuit(); }))
        return;
    saveWorkspace();
    if (activeTaskCount()) {
        m_wait = false;
        setQuitDecisionPending(true);
        QObject *presenter =
            m_active && m_active->isVisible() && m_active->visibility() != QWindow::Minimized
                ? m_active.data()
                : nullptr;
        if (!presenter)
            for (const auto &session : m_sessions)
                if (session->operationOnly && session->page) {
                    presenter = session->page;
                    break;
                }
        if (!presenter)
            presenter = m_active.data();
        if (!presenter || !QMetaObject::invokeMethod(presenter, "presentQuit"))
            setQuitDecisionPending(false);
        return;
    }
    confirmQuit(false);
}
void ApplicationSessions::requestRestart() {
    m_restart = true;
    requestQuit();
}
bool ApplicationSessions::canPrepareForUpdate() const {
    if (m_quitting || activeTaskCount() || QApplication::activeModalWidget() ||
        QGuiApplication::modalWindow())
        return false;
    for (const auto &session : m_sessions)
        if (session->controller &&
            (session->controller->activeTaskCount() || session->controller->taskStarting()))
            return false;
    for (const auto &session : m_sessions)
        if (session->controller)
            for (const auto *document : session->controller->entryDocuments())
                if (document->remoteWindow() || document->dirty() || document->busy())
                    return false;
    return true;
}

#ifdef Q_OS_WIN
bool ApplicationSessions::idleForStoreUpdate() const {
    if (!shellTrayAvailable() || m_desktop->trayInteraction() || m_wait || m_restart ||
        m_quitDecisionPending || m_afterEntryClose || m_pendingOpenDrainScheduled ||
        QApplication::activePopupWidget() || !canPrepareForUpdate())
        return false;
    // Includes minimized windows, standalone tray settings and task dialogs.
    for (auto *window : QGuiApplication::topLevelWindows())
        if (window->isVisible())
            return false;
    for (const auto &session : m_sessions)
        if (!session->pendingPath.isEmpty() ||
            (session->controller &&
             (session->controller->busy() || session->controller->nativeDragActive())))
            return false;
    return true;
}

bool ApplicationSessions::quitForStoreUpdate() {
    if (!idleForStoreUpdate())
        return false;
    // The Store owns installation. Close IPC and join through normal quit, without
    // entering the standalone installer's readyForUpdate handoff.
    cancelPendingActivation();
    confirmQuit(false);
    return true;
}
#endif

bool ApplicationSessions::prepareForUpdate() {
    if (!canPrepareForUpdate())
        return false;
    m_updatePending = true;
    m_restart = false;
    m_quitting = true;
    setQuitDecisionPending(true);
    cancelPendingActivation();
    emit closing();
    for (const auto &session : m_sessions) {
        if (session->operationOnly && session->page)
            if (auto *batch = session->page->findChild<ShellBatchController *>())
                batch->cancel();
        if (session->controller)
            session->controller->requestClose();
    }
    checkQuit();
    return true;
}

bool ApplicationSessions::deferEntryWindowClose(const std::vector<Session *> &sessions,
                                                std::function<void()> retry) {
    if (m_afterEntryClose)
        return true;
    for (const auto *session : sessions)
        if (session->controller)
            for (auto *document : session->controller->entryDocuments())
                if (document->presented())
                    m_entryWindowsToClose.append(document);
    if (m_entryWindowsToClose.isEmpty())
        return false;
    m_entryCloseIndex = 0;
    m_afterEntryClose = std::move(retry);
    QTimer::singleShot(0, this, [this] { continueEntryWindowClose(true); });
    return true;
}

void ApplicationSessions::continueEntryWindowClose(bool accepted) {
    disconnect(m_entryDecision);
    if (!accepted) {
        for (const auto &doc : std::as_const(m_entryWindowsToClose))
            if (doc)
                doc->cancelCloseDecision();
        m_afterEntryClose = {};
        m_entryWindowsToClose.clear();
        m_restart = false;
        return;
    }
    for (; m_entryCloseIndex < m_entryWindowsToClose.size();) {
        auto document = m_entryWindowsToClose.at(m_entryCloseIndex++);
        if (!document || !document->presented() ||
            (!document->remoteWindow() && !document->dirty() && !document->busy()))
            continue;
        m_entryDecision =
            connect(document, &EntryViewDocument::closeDecided, this,
                    &ApplicationSessions::continueEntryWindowClose, Qt::QueuedConnection);
        if (!document->remoteWindow())
            document->raise();
        document->requestCloseDecision();
        return;
    }
    const auto documents = std::exchange(m_entryWindowsToClose, {});
    for (const auto &document : documents)
        if (document && document->presented())
            document->finalizeClose();
    auto retry = std::exchange(m_afterEntryClose, {});
    QTimer::singleShot(0, this, std::move(retry));
}
void ApplicationSessions::confirmQuit(bool wait) {
    if (m_quitting)
        return;
    m_wait = wait;
    if (wait && activeTaskCount()) {
        setQuitDecisionPending(false);
        return;
    }
    m_quitting = true;
    setQuitDecisionPending(true);
    emit closing();
    for (const auto &session : m_sessions) {
        if (session->operationOnly && session->page)
            if (auto *batch = session->page->findChild<ShellBatchController *>())
                batch->cancel();
        if (session->controller)
            session->controller->requestClose();
    }
    checkQuit();
}
void ApplicationSessions::checkQuit() {
    if (!m_quitting || m_quitEmitted)
        return;
    for (const auto &session : m_sessions)
        if (session->controller && !session->controller->shutdownComplete())
            return;
    m_quitEmitted = true;
    if (m_updatePending) {
        emit readyForUpdate();
        return;
    }
    for (auto *window : windows()) {
        window->setProperty("allowManagedClose", true);
        window->close();
    }
    emit readyToQuit();
}

bool ApplicationSessions::shellTrayAvailable() const {
    return m_desktop && m_desktop->trayAvailable();
}
bool ApplicationSessions::taskEntryAvailable() const {
    return shellTrayAvailable() ||
           std::any_of(m_windows.cbegin(), m_windows.cend(), [](const auto &window) {
               return window && window->isVisible() && !window->property("retiredWindow").toBool();
           });
}
void ApplicationSessions::showMainWindow() {
    if (m_quitting)
        return;
    m_presentationReady = true;
    if (!m_active)
        activate(create(true));
    else
        WindowActivation::reveal(m_active);
}
bool ApplicationSessions::ownsTaskPrompt(QQuickWindow *window) const {
    for (const auto &session : m_sessions)
        if (session->page && session->page->findChildren<QQuickWindow *>().contains(window))
            return true;
    return false;
}
bool ApplicationSessions::shellAction(const QJsonObject &value) {
    const auto request = ShellActionRequest::parse(value);
    if (!request.valid() || m_quitting || m_updatePending)
        return false;
    const auto bytes = QJsonDocument(request.json()).toJson(QJsonDocument::Compact);
    if (m_shellRequests.contains(request.id))
        return m_shellRequests.value(request.id) == bytes;
    if (m_sessions.size() >= 32)
        return false;
    QQmlComponent component(m_engine, QUrl("qrc:/xdzip/ui/ShellHost.qml"));
    auto *page =
        component.createWithInitialProperties({{"sessionManager", QVariant::fromValue(this)}});
    if (!page) {
        qWarning() << component.errors();
        return false;
    }
    page->setParent(this);
    auto *session = add(nullptr, page);
    if (!session) {
        page->deleteLater();
        return false;
    }
    session->operationOnly = true;
    auto *batch = page->findChild<ShellBatchController *>();
    if (!batch)
        return false;
    connect(batch, &ShellBatchController::changed, this, [this] {
        refresh();
        checkQuit();
    });
    connect(page, SIGNAL(dismissed()), this, SLOT(checkShellWindows()));
    if (m_shellRequests.size() >= 128)
        m_shellRequests.erase(m_shellRequests.begin());
    m_shellRequests.insert(request.id, bytes);
    // Connections and task ownership exist before any operation can submit.
    batch->begin(request, m_settings->shellMenu(), m_settings->shellItems());
    if (batch->choosing())
        QMetaObject::invokeMethod(page, "begin");
    return true;
}
void ApplicationSessions::shellAvailabilityChanged() {
    checkShellWindows();
}
void ApplicationSessions::checkShellWindows() {
    emit sessionsChanged();
    if (m_quitting || m_quitDecisionPending)
        return;
    const bool entryAvailable = taskEntryAvailable();
    bool anyVisible = entryAvailable || (m_traySettings && m_traySettings->isVisible());
    for (auto *owner : windows())
        if (auto *settings = settingsWindow(owner); settings && settings->isVisible())
            anyVisible = true;
    for (const auto &session : m_sessions) {
        if (!session->page || session->retiring)
            continue;
        const auto popups = session->page->findChildren<QQuickWindow *>();
        const bool popupVisible = std::any_of(popups.cbegin(), popups.cend(),
                                              [](auto *window) { return window->isVisible(); });
        anyVisible |= popupVisible;
        if (!session->operationOnly) {
            if (!entryAvailable && !popupVisible && session->controller) {
                for (const auto &value : session->controller->tasks()) {
                    const auto task = value.toMap();
                    if (!task.value("terminal").toBool()) {
                        QMetaObject::invokeMethod(session->page, "showTask",
                                                  Q_ARG(QString, task.value("id").toString()));
                        anyVisible = true;
                        break;
                    }
                }
            }
            continue;
        }
        bool visible = false;
        QMetaObject::invokeMethod(session->page, "visibleWindows", Q_RETURN_ARG(bool, visible));
        anyVisible |= visible;
        auto *batch = session->page->findChild<ShellBatchController *>();
        if (!visible && batch && !batch->active()) {
            session->closed = true;
            reap(session.get());
        } else if (!visible && batch && batch->active() && !entryAvailable) {
            QMetaObject::invokeMethod(session->page, "showCurrent");
            anyVisible = true;
        }
    }
    if (!shellTrayAvailable() && !activeTaskCount() && !anyVisible)
        requestQuit();
}
