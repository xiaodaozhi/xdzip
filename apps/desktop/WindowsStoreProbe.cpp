#include "WindowsStoreRegistration.h"
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Services.Store.h>

#include "WindowsStoreUpdate.h"
#include <QCoreApplication>
#include <QFile>
#include <QScopeGuard>
#include <atomic>
#include <mutex>
#include <type_traits>
#include <vector>

namespace {
using namespace winrt::Windows::Services::Store;
using namespace winrt::Windows::ApplicationModel;
using winrt::Windows::Foundation::AsyncStatus;

constexpr bool ownUpdate(std::wstring_view family, std::wstring_view target,
                         StoreQueueItemKind kind) {
    return !family.empty() && family == target && kind == StoreQueueItemKind::Update;
}
constexpr bool pausedForUse(StoreQueueItemState state, StoreQueueItemExtendedState reason) {
    return state == StoreQueueItemState::Paused &&
           reason == StoreQueueItemExtendedState::PausedPackagesInUse;
}
static_assert(ownUpdate(L"app", L"app", StoreQueueItemKind::Update));
static_assert(!ownUpdate(L"app", L"addon", StoreQueueItemKind::Update));
static_assert(!ownUpdate(L"app", L"app", StoreQueueItemKind::Repair));
static_assert(!ownUpdate(L"app", L"app", StoreQueueItemKind::Install));
static_assert(pausedForUse(StoreQueueItemState::Paused,
                           StoreQueueItemExtendedState::PausedPackagesInUse));
static_assert(!pausedForUse(StoreQueueItemState::Canceled,
                            StoreQueueItemExtendedState::PausedPackagesInUse));
static_assert(!pausedForUse(StoreQueueItemState::Paused,
                            StoreQueueItemExtendedState::PausedReadyToInstall));
static_assert(!pausedForUse(StoreQueueItemState::Paused,
                            StoreQueueItemExtendedState::PausedLowBattery));

class StoreProbe final : public StoreUpdateSource, public std::enable_shared_from_this<StoreProbe> {
    struct Subscription {
        StoreQueueItem item;
        StoreQueueItem::StatusChanged_revoker revoke;
    };
    std::vector<Subscription> subscriptions;
    std::mutex stagedMutex;
    winrt::hstring staged;
    bool updating = false;
    PackageCatalog catalog{nullptr};
    PackageCatalog::PackageStaging_revoker staging;
    PackageCatalog::PackageUpdating_revoker update;

    static winrt::fire_and_forget read(std::shared_ptr<StoreProbe> self) {
        try {
            co_await winrt::resume_background();
            winrt::init_apartment();
            const auto cleanup = qScopeGuard([] { winrt::uninit_apartment(); });
            const auto package = Package::Current();
            if (package.SignatureKind() != PackageSignatureKind::Store) {
                emit self->unavailable();
                co_return;
            }
            const auto id = package.Id();
            winrt::hstring candidate;
            {
                const std::lock_guard lock(self->stagedMutex);
                candidate = self->staged;
            }
            const bool pending = store_registration::pending(id.FullName()) ||
                                 (!candidate.empty() && store_registration::pending(candidate));
            emit self->checked(pending ? State::Blocked : self->queueState(id.FamilyName()));
        } catch (...) {
            // Offline Store, unavailable WinRT and revoked identities never authorize exit.
            emit self->checked(State::Inactive);
        }
    }

    static State itemState(const StoreQueueItem &item) {
        const auto status = item.GetCurrentStatus();
        const auto state = status.PackageInstallState();
        if (pausedForUse(state, status.PackageInstallExtendedState()))
            return State::Blocked;
        return state == StoreQueueItemState::Active ? State::Active : State::Inactive;
    }

    State queueState(const winrt::hstring &family) {
        const auto operation = StoreContext::GetDefault().GetAssociatedStoreQueueItemsAsync();
        if (operation.wait_for(std::chrono::seconds(10)) != AsyncStatus::Completed) {
            operation.Cancel();
            return State::Inactive;
        }
        std::vector<Subscription> next;
        State result = State::Missing;
        for (const auto &item : operation.GetResults()) {
            if (!ownUpdate(family, item.PackageFamilyName(), item.InstallKind()))
                continue;
            // Ignore progress within the same state. Subscribe before taking the
            // snapshot so a transition during the read can invalidate it.
            auto last = std::make_shared<std::atomic<State>>(State::Missing);
            try {
                const auto notify = [weak = weak_from_this(), last](const StoreQueueItem &sender,
                                                                    auto const &) {
                    auto source = weak.lock();
                    if (!source)
                        return;
                    try {
                        const auto state = itemState(sender);
                        const auto previous = last->exchange(state);
                        if (previous == State::Missing || previous == state)
                            return;
                    } catch (...) {
                        // Invalidate any pending confirmation if the item disappeared.
                    }
                    emit source->changed();
                };
                next.push_back({item, item.StatusChanged(winrt::auto_revoke, notify)});
            } catch (const winrt::hresult_error &) {
                // Some providers lack weak event references. Poll their live status.
            }
            const auto state = itemState(item);
            const auto duringRead = last->exchange(state);
            if (duringRead != State::Missing && duringRead != state)
                emit changed();
            if (result == State::Missing || state == State::Blocked ||
                (state == State::Active && result != State::Blocked))
                result = state;
        }
        subscriptions.swap(next);
        return result;
    }

    void deployment(const winrt::hstring &name, bool isUpdate, bool complete, bool failed) {
        // A completed stage may precede deferred registration. Catalog events
        // only request a fresh check, never authorize closing the application.
        const bool active = !failed && !(isUpdate && complete);
        {
            const std::lock_guard lock(stagedMutex);
            if (staged == name && updating == isUpdate && !complete && !failed)
                return; // Progress for an operation already being monitored.
            if (!active && staged != name && !staged.empty())
                return;
            staged = active ? name : winrt::hstring{};
            updating = isUpdate;
        }
        emit deploymentChanged(active);
    }

  public:
    void watchDeployment(const PackageId &id) {
        try {
            catalog = PackageCatalog::OpenForCurrentPackage();
        } catch (const winrt::hresult_error &) {
            return; // The Store queue remains usable without catalog events.
        }
        const auto handler = [weak = weak_from_this(), family = id.FamilyName(),
                              current = id.FullName()](auto const &, auto const &event) {
            try {
                auto self = weak.lock();
                if (!self)
                    return;
                constexpr bool isUpdate =
                    std::is_same_v<std::decay_t<decltype(event)>, PackageUpdatingEventArgs>;
                Package target{nullptr};
                if constexpr (isUpdate) {
                    const auto source = event.SourcePackage();
                    if (!source || source.Id().FullName() != current)
                        return;
                    target = event.TargetPackage();
                } else {
                    target = event.Package();
                }
                if (!target)
                    return;
                const auto next = target.Id();
                if (next.FamilyName() != family || next.FullName() == current ||
                    !next.ResourceId().empty())
                    return;
                const bool complete = event.IsComplete();
                self->deployment(next.FullName(), isUpdate, complete,
                                 complete && event.ErrorCode().value != 0);
            } catch (...) {
                // Deployment can be withdrawn while inspecting the event.
            }
        };
        try {
            staging = catalog.PackageStaging(winrt::auto_revoke, handler);
        } catch (const winrt::hresult_error &) {
            // The two event sources are optional and independent.
        }
        try {
            update = catalog.PackageUpdating(winrt::auto_revoke, handler);
        } catch (const winrt::hresult_error &) {
            // Continue with staging and queue polling.
        }
    }

    void query() override {
        read(shared_from_this());
    }
};
} // namespace

void watchWindowsStoreUpdates(ApplicationSessions *sessions) {
    QFile marker(QCoreApplication::applicationDirPath() + "/xdzip-msix-channel.txt");
    if (!marker.open(QIODevice::ReadOnly) || marker.read(64) != "xdzip-msix-v1\nstore\n")
        return;
    // Delivery to the monitor is queued. A query may outlive the session.
    auto source = std::shared_ptr<StoreProbe>(new StoreProbe,
                                              [](StoreProbe *probe) { probe->deleteLater(); });
    try {
        const auto current = Package::Current();
        if (current.SignatureKind() != PackageSignatureKind::Store)
            return;
        source->watchDeployment(current.Id());
    } catch (...) {
        return;
    }
    new WindowsStoreUpdate(sessions, std::move(source));
}
