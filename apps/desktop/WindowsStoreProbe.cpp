#include "WindowsStoreRegistration.h"
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Services.Store.h>

#include "WindowsStoreUpdate.h"
#include <QCoreApplication>
#include <QFile>
#include <QScopeGuard>
#include <mutex>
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
    PackageCatalog catalog{nullptr};
    PackageCatalog::PackageStaging_revoker staging;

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
            bool blocked = store_registration::pending(id.FullName()) ||
                           (!candidate.empty() && store_registration::pending(candidate));
            if (!blocked)
                blocked = self->queueBlocked(id.FamilyName());
            emit self->checked(blocked);
        } catch (...) {
            // Offline Store, unavailable WinRT and revoked identities never authorize exit.
            emit self->checked(false);
        }
    }

    bool queueBlocked(const winrt::hstring &family) {
        const auto operation = StoreContext::GetDefault().GetAssociatedStoreQueueItemsAsync();
        if (operation.wait_for(std::chrono::seconds(10)) != AsyncStatus::Completed) {
            operation.Cancel();
            return false;
        }
        std::vector<Subscription> next;
        bool blocked = false;
        for (const auto &item : operation.GetResults()) {
            if (!ownUpdate(family, item.PackageFamilyName(), item.InstallKind()))
                continue;
            // Subscribe before taking the snapshot. Changes only invalidate it,
            // and a late callback cannot keep the monitor or a session alive.
            try {
                next.push_back(
                    {item, item.StatusChanged(winrt::auto_revoke, [weak = weak_from_this()](
                                                                      auto const &, auto const &) {
                         if (auto source = weak.lock())
                             emit source->changed();
                     })});
            } catch (const winrt::hresult_error &) {
                // Some providers lack weak event references. Poll their live status.
            }
            const auto status = item.GetCurrentStatus();
            if (pausedForUse(status.PackageInstallState(), status.PackageInstallExtendedState()))
                blocked = true;
        }
        subscriptions.swap(next);
        return blocked;
    }

  public:
    void watchStaging(const PackageId &id) {
        // A deferred registration can refer to the new package's full name.
        // Staging alone is never evidence that the application should quit.
        try {
            catalog = PackageCatalog::OpenForCurrentPackage();
            staging = catalog.PackageStaging(
                winrt::auto_revoke,
                [weak = weak_from_this(), family = id.FamilyName(),
                 current = id.FullName()](auto const &, PackageStagingEventArgs const &event) {
                    try {
                        auto self = weak.lock();
                        if (!self || !event.IsComplete() || event.ErrorCode().value != 0)
                            return;
                        const auto next = event.Package().Id();
                        if (next.FamilyName() != family || next.FullName() == current ||
                            !next.ResourceId().empty())
                            return;
                        {
                            const std::lock_guard lock(self->stagedMutex);
                            self->staged = next.FullName();
                        }
                        emit self->changed();
                    } catch (...) {
                        // Deployment can be withdrawn while inspecting the event.
                    }
                });
        } catch (...) {
            // Queue polling works independently of the optional catalog event.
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
        source->watchStaging(current.Id());
    } catch (...) {
        return;
    }
    new WindowsStoreUpdate(sessions, std::move(source));
}
