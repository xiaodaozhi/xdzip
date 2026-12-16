#pragma once

#include <windows.h>

#include <appmodel.h>
#include <roapi.h>
#include <winrt/base.h>

namespace store_registration {
// Public WinRT ABI from Microsoft.Windows.Management.Deployment.winmd (Windows
// App SDK 1.8 and 2). Preserve the method order of this immutable IID. Using
// the ABI keeps ordinary builds independent of the App SDK NuGet toolchain.
struct __declspec(uuid("F41717D8-5AB2-57AC-83CD-D0C48CC784CD")) Manager : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE IsPackageReady(HSTRING, boolean *) = 0;
    virtual HRESULT STDMETHODCALLTYPE IsPackageReadyByUri(IInspectable *, boolean *) = 0;
    virtual HRESULT STDMETHODCALLTYPE IsPackageSetReady(IInspectable *, boolean *) = 0;
    virtual HRESULT STDMETHODCALLTYPE EnsurePackageReadyAsync(HSTRING, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE EnsurePackageReadyByUriAsync(IInspectable *,
                                                                   IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE EnsurePackageSetReadyAsync(IInspectable *,
                                                                 IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE AddPackageAsync(HSTRING, IInspectable *, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE AddPackageByUriAsync(IInspectable *, IInspectable *,
                                                           IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE AddPackageSetAsync(IInspectable *, IInspectable *,
                                                         IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE StagePackageAsync(HSTRING, IInspectable *,
                                                        IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE StagePackageByUriAsync(IInspectable *, IInspectable *,
                                                             IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE StagePackageSetAsync(IInspectable *, IInspectable *,
                                                           IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RegisterPackageAsync(HSTRING, IInspectable *,
                                                           IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RegisterPackageByUriAsync(IInspectable *, IInspectable *,
                                                                IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RegisterPackageSetAsync(IInspectable *, IInspectable *,
                                                              IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemovePackageAsync(HSTRING, IInspectable *,
                                                         IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemovePackageByFullNameAsync(HSTRING, IInspectable *,
                                                                   IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemovePackageByFamilyNameAsync(HSTRING, IInspectable *,
                                                                     IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemovePackageByUriAsync(IInspectable *, IInspectable *,
                                                              IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RemovePackageSetAsync(IInspectable *, IInspectable *,
                                                            IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ResetPackageAsync(HSTRING, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ResetPackageByUriAsync(IInspectable *, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ResetPackageSetAsync(IInspectable *, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RepairPackageAsync(HSTRING, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RepairPackageByUriAsync(IInspectable *, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE RepairPackageSetAsync(IInspectable *, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ProvisionPackageAsync(HSTRING, IInspectable *,
                                                            IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ProvisionPackageByUriAsync(IInspectable *, IInspectable *,
                                                                 IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE ProvisionPackageSetAsync(IInspectable *, IInspectable *,
                                                               IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE DeprovisionPackageAsync(HSTRING, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE DeprovisionPackageByUriAsync(IInspectable *,
                                                                   IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE DeprovisionPackageSetAsync(IInspectable *,
                                                                 IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE IsPackageRegistrationPending(HSTRING, boolean *) = 0;
    virtual HRESULT STDMETHODCALLTYPE IsPackageRegistrationPendingForUser(HSTRING, HSTRING,
                                                                          boolean *) = 0;
};
struct __declspec(uuid("DBDA4AC6-CA28-59B8-9FC6-DBFB5765F1C2")) Statics : IInspectable {
    virtual HRESULT STDMETHODCALLTYPE GetDefault(Manager **) = 0;
};

// Only use an already installed Microsoft framework. Resolve the Windows 11
// functions at runtime so older systems can still load the ordinary executable.
inline bool attachRuntime() {
    const auto api = LoadLibraryExW(L"api-ms-win-appmodel-runtime-l1-1-5.dll", nullptr,
                                    LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!api)
        return false;
    const auto create = reinterpret_cast<decltype(&TryCreatePackageDependency)>(
        GetProcAddress(api, "TryCreatePackageDependency"));
    const auto add = reinterpret_cast<decltype(&AddPackageDependency)>(
        GetProcAddress(api, "AddPackageDependency"));
    bool attached = false;
    if (create && add) {
        for (const auto *name : {L"Microsoft.WindowsAppRuntime.2_8wekyb3d8bbwe",
                                 L"Microsoft.WindowsAppRuntime.1.8_8wekyb3d8bbwe"}) {
            PWSTR id = nullptr;
            if (FAILED(create(nullptr, name, {}, PackageDependencyProcessorArchitectures_X64,
                              PackageDependencyLifetimeKind_Process, nullptr,
                              CreatePackageDependencyOptions_None, &id)))
                continue;
            // Both the dependency and its graph reference expire with the process.
            PACKAGEDEPENDENCY_CONTEXT context{};
            attached = SUCCEEDED(add(id, 0, AddPackageDependencyOptions_None, &context, nullptr));
            HeapFree(GetProcessHeap(), 0, id);
            if (attached)
                break;
        }
    }
    FreeLibrary(api);
    return attached;
}

inline bool pending(const winrt::hstring &fullName) {
    static const bool attached = attachRuntime();
    if (!attached)
        return false;
    winrt::com_ptr<Statics> factory;
    winrt::com_ptr<Manager> manager;
    const winrt::hstring type(L"Microsoft.Windows.Management.Deployment.PackageDeploymentManager");
    boolean waiting = false;
    // The runtime validates a package full name, not just its family (E_INVALIDARG).
    return SUCCEEDED(RoGetActivationFactory(reinterpret_cast<HSTRING>(winrt::get_abi(type)),
                                            __uuidof(Statics), factory.put_void())) &&
           factory && SUCCEEDED(factory->GetDefault(manager.put())) && manager &&
           SUCCEEDED(manager->IsPackageRegistrationPending(
               reinterpret_cast<HSTRING>(winrt::get_abi(fullName)), &waiting)) &&
           waiting;
}
} // namespace store_registration
