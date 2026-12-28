#include "NativeRequest.h"
#include "PackageMenu.h"
#include <cwchar>
#include <iostream>
#include <set>
#include <shlobj.h>
#include <string_view>

// Redirect this process to an empty, volatile key so the fixture does not
// depend on or modify the user's Explorer menu preference.
class MenuRegistryFixture {
    HKEY key = nullptr;
    std::wstring path;
    bool created = false;
    bool overridden = false;

  public:
    bool initialize() {
        const auto token = xdzip_shell::randomHex();
        if (token.empty())
            return false;
        path = L"Software\\xdzip-menu-test-" + std::wstring(token.begin(), token.end());
        DWORD disposition = 0;
        if (RegCreateKeyExW(HKEY_CURRENT_USER, path.c_str(), 0, nullptr, REG_OPTION_VOLATILE,
                            KEY_ALL_ACCESS, nullptr, &key, &disposition) != ERROR_SUCCESS)
            return false;
        if (disposition != REG_CREATED_NEW_KEY) {
            RegCloseKey(key);
            key = nullptr;
            path.clear();
            return false;
        }
        created = true;
        overridden = RegOverridePredefKey(HKEY_CURRENT_USER, key) == ERROR_SUCCESS;
        return overridden;
    }
    bool legacyHandler(bool enabled) {
        constexpr auto registryPath =
            L"Software\\Classes\\AllFilesystemObjects\\shellex\\ContextMenuHandlers\\xdzip";
        if (!enabled)
            return RegDeleteKeyW(HKEY_CURRENT_USER, registryPath) == ERROR_SUCCESS;
        HKEY handler = nullptr;
        if (RegCreateKeyExW(HKEY_CURRENT_USER, registryPath, 0, nullptr, REG_OPTION_VOLATILE,
                            KEY_SET_VALUE, nullptr, &handler, nullptr) != ERROR_SUCCESS)
            return false;
        constexpr wchar_t id[] = L"{731D9A38-549E-4CDE-B35B-6EB3A2C88B71}";
        const auto result = RegSetValueExW(handler, nullptr, 0, REG_SZ,
                                           reinterpret_cast<const BYTE *>(id), sizeof(id));
        RegCloseKey(handler);
        return result == ERROR_SUCCESS;
    }
    bool language(const wchar_t *legacy, const wchar_t *extended, const wchar_t *menu = L"") {
        HKEY shell = nullptr;
        if (RegCreateKeyExW(key, L"Software\\xdzip\\Shell", 0, nullptr, REG_OPTION_VOLATILE,
                            KEY_SET_VALUE, nullptr, &shell, nullptr) != ERROR_SUCCESS)
            return false;
        const auto write = [&](const wchar_t *name, const wchar_t *value) {
            const auto length = DWORD((std::wcslen(value) + 1) * sizeof(wchar_t));
            return RegSetValueExW(shell, name, 0, REG_SZ, reinterpret_cast<const BYTE *>(value),
                                  length) == ERROR_SUCCESS;
        };
        const bool saved = write(L"Language", legacy) && write(L"ExtendedLanguage", extended) &&
                           write(L"Menu", menu);
        RegCloseKey(shell);
        return saved;
    }
    ~MenuRegistryFixture() {
        if (overridden)
            RegOverridePredefKey(HKEY_CURRENT_USER, nullptr);
        if (key && created)
            RegDeleteTreeW(key, nullptr);
        if (key)
            RegCloseKey(key);
        if (created)
            RegDeleteKeyW(HKEY_CURRENT_USER, path.c_str());
    }
};

int wmain(int argc, wchar_t **argv) {
    for (int bits = 0; bits < 16; ++bits) {
        const bool registered = (bits & 1) != 0, store = (bits & 2) != 0,
                   signedStore = (bits & 4) != 0, win11 = (bits & 8) != 0;
        if (xdzip_shell::packageMenuAllowed(registered, store, signedStore, true, win11) !=
                (bits == 15) ||
            xdzip_shell::packageMenuAllowed(registered, store, signedStore, false, win11) !=
                registered)
            return 1;
    }
    if (argc == 3 && std::wstring(argv[1]) == L"--registered-target")
        return xdzip_shell::registeredTargetMatches(argv[2]) &&
                       xdzip_shell::supportsShellProtocol(argv[2])
                   ? 0
                   : 1;
    if (argc != 2 && argc != 5)
        return 2;
    const auto *expectedTitle = argc == 5 ? argv[4] : nullptr;
    const auto initialized = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    if (FAILED(initialized))
        return 1;
    const auto library = LoadLibraryW(argv[1]);
    if (!library)
        return 1;
    // The built DLL is a trusted test input; the symbol has the documented COM
    // class-factory ABI. Every acquired COM reference and PIDL is released below.
    using GetClass = HRESULT(WINAPI *)(REFCLSID, REFIID, void **);
    const auto getClass = reinterpret_cast<GetClass>(GetProcAddress(library, "DllGetClassObject"));
    const CLSID id{0x731d9a38, 0x549e, 0x4cde, {0xb3, 0x5b, 0x6e, 0xb3, 0xa2, 0xc8, 0x8b, 0x71}};
    IClassFactory *factory = nullptr;
    if (!getClass || FAILED(getClass(id, IID_PPV_ARGS(&factory))))
        return 1;
    for (const auto value : {xdzip_shell::PackageClassicStoreId,
                             xdzip_shell::PackageClassicSideloadId, xdzip_shell::PackageModernId}) {
        CLSID packagedId{};
        if (FAILED(CLSIDFromString(value, &packagedId)))
            return 1;
        IClassFactory *packagedFactory = nullptr;
        if (FAILED(getClass(packagedId, IID_PPV_ARGS(&packagedFactory))))
            return 1;
        const bool modern = std::wstring(value) == xdzip_shell::PackageModernId;
        IUnknown *object = nullptr;
        if (FAILED(packagedFactory->CreateInstance(nullptr, IID_PPV_ARGS(&object))))
            return 1;
        packagedFactory->Release();
        IContextMenu *classic = nullptr;
        IExplorerCommand *command = nullptr;
        if (SUCCEEDED(object->QueryInterface(IID_PPV_ARGS(&classic))) == modern ||
            SUCCEEDED(object->QueryInterface(IID_PPV_ARGS(&command))) != modern)
            return 1;
        if (classic)
            classic->Release();
        if (command) {
            EXPCMDSTATE state = ECS_ENABLED;
            if (FAILED(command->GetState(nullptr, FALSE, &state)) || state != ECS_HIDDEN)
                return 1;
            command->Release();
        }
        object->Release();
    }
    const CLSID commandId{
        0x54b70170, 0x1072, 0x49b5, {0x9b, 0xd2, 0x6d, 0xfb, 0x5e, 0xcb, 0xf1, 0xb1}};
    IClassFactory *commandFactory = nullptr;
    if (FAILED(getClass(commandId, IID_PPV_ARGS(&commandFactory))))
        return 1;
    const auto marker =
        xdzip_shell::requestFile("choose", {xdzip_shell::fs::temp_directory_path()});
    if (marker.empty())
        return 1;
    const auto root = marker.parent_path();
    const auto one = root / L"中文 & one.zip", two = root / L"two.7z", text = root / L"notes.txt";
    const auto folder = root / L"folder.zip";
    if (!xdzip_shell::fs::create_directory(folder))
        return 1;
    for (const auto &path : {one, two, text}) {
        std::ofstream file(path);
        file << "fixture";
    }
    MenuRegistryFixture registry;
    if (!registry.initialize()) {
        std::cerr << "Could not isolate the menu test registry\n";
        return 1;
    }
    if (expectedTitle && !registry.language(argv[2], argv[3]))
        return 1;
    int checks = 0;
    const auto validIcon = [](IExplorerCommand *command) {
        PWSTR location = nullptr;
        if (FAILED(command->GetIcon(nullptr, &location)) || !location)
            return false;
        std::wstring value(location);
        CoTaskMemFree(location);
        const auto comma = value.rfind(L',');
        if (comma == std::wstring::npos)
            return false;
        HICON icon = nullptr;
        const auto count = ExtractIconExW(value.substr(0, comma).c_str(),
                                          std::stoi(value.substr(comma + 1)), nullptr, &icon, 1);
        const bool ok = count == 1 && icon;
        if (icon)
            DestroyIcon(icon);
        return ok;
    };
    const auto check = [&](const std::vector<xdzip_shell::fs::path> &paths,
                           const std::vector<std::string> &actions, bool withOpenWith = false) {
        const auto expected = UINT(actions.size());
        std::vector<std::wstring> captions;
        std::vector<PIDLIST_ABSOLUTE> ids;
        for (const auto &path : paths)
            ids.push_back(ILCreateFromPathW(path.c_str()));
        std::vector<PCIDLIST_ABSOLUTE> views(ids.begin(), ids.end());
        IShellItemArray *selection = nullptr;
        IDataObject *data = nullptr;
        IContextMenu *menu = nullptr;
        IShellExtInit *init = nullptr;
        bool ok = SUCCEEDED(
            SHCreateShellItemArrayFromIDLists(UINT(ids.size()), views.data(), &selection));
        if (ok)
            ok = SUCCEEDED(selection->BindToHandler(nullptr, BHID_DataObject, IID_PPV_ARGS(&data)));
        if (ok)
            ok = SUCCEEDED(factory->CreateInstance(nullptr, IID_PPV_ARGS(&menu)));
        if (ok)
            ok = SUCCEEDED(menu->QueryInterface(IID_PPV_ARGS(&init)));
        if (ok)
            ok = SUCCEEDED(init->Initialize(nullptr, data, nullptr));
        const auto popup = CreatePopupMenu();
        if (ok) {
            if (withOpenWith)
                ok = AppendMenuW(popup, MF_STRING, 99, L"Open wit&h") != FALSE;
            const auto result = menu->QueryContextMenu(popup, withOpenWith ? 1 : 0, 1000, 2000, 0);
            ok = SUCCEEDED(result) && UINT(HRESULT_CODE(result)) == expected &&
                 GetMenuItemCount(popup) == (withOpenWith ? 2 : 1);
            MENUITEMINFOW rootItem{};
            rootItem.cbSize = sizeof(rootItem);
            rootItem.fMask = MIIM_SUBMENU | MIIM_BITMAP;
            ok = ok && GetMenuItemInfoW(popup, 0, TRUE, &rootItem) && rootItem.hSubMenu &&
                 rootItem.hbmpItem && GetObjectType(rootItem.hbmpItem) == OBJ_BITMAP &&
                 GetMenuItemCount(rootItem.hSubMenu) == int(expected);
            if (ok && expectedTitle) {
                wchar_t caption[128]{};
                ok = GetMenuStringW(popup, 0, caption, int(std::size(caption)), MF_BYPOSITION) &&
                     std::wstring_view(caption) == expectedTitle;
            }
            for (UINT i = 0; ok && i < expected; ++i) {
                MENUITEMINFOW child{};
                child.cbSize = sizeof(child);
                child.fMask = MIIM_BITMAP;
                char verb[64]{};
                wchar_t caption[512]{};
                ok = GetMenuItemInfoW(rootItem.hSubMenu, i, TRUE, &child) && child.hbmpItem &&
                     GetObjectType(child.hbmpItem) == OBJ_BITMAP &&
                     SUCCEEDED(menu->GetCommandString(i, GCS_VERBA, nullptr, verb, sizeof(verb))) &&
                     verb == "xdzip." + actions[i] &&
                     GetMenuStringW(rootItem.hSubMenu, i, caption, int(std::size(caption)),
                                    MF_BYPOSITION);
                auto &label = captions.emplace_back(caption);
                for (size_t at = 0; (at = label.find(L"&&", at)) != std::wstring::npos; ++at)
                    label.erase(at, 1);
            }
            if (withOpenWith)
                ok = ok && GetMenuItemID(popup, 1) == 99;
            wchar_t verb[64]{};
            ok = ok &&
                 SUCCEEDED(menu->GetCommandString(0, GCS_VERBW, nullptr,
                                                  reinterpret_cast<LPSTR>(verb), 64)) &&
                 std::wstring(verb) ==
                     L"xdzip." + std::wstring(actions.front().begin(), actions.front().end());
        }
        IExplorerCommand *command = nullptr;
        IEnumExplorerCommand *commands = nullptr;
        EXPCMDSTATE state = ECS_HIDDEN;
        EXPCMDFLAGS flags = ECF_DEFAULT;
        PWSTR title = nullptr;
        if (ok)
            ok = SUCCEEDED(commandFactory->CreateInstance(nullptr, IID_PPV_ARGS(&command))) &&
                 SUCCEEDED(command->GetState(selection, FALSE, &state)) && state == ECS_ENABLED &&
                 SUCCEEDED(command->GetTitle(nullptr, &title)) && title && *title &&
                 SUCCEEDED(command->GetFlags(&flags)) && flags == ECF_HASSUBCOMMANDS &&
                 validIcon(command) && SUCCEEDED(command->EnumSubCommands(&commands));
        if (ok && expectedTitle)
            ok = std::wstring_view(title) == expectedTitle;
        if (ok)
            ok = registry.legacyHandler(true) &&
                 SUCCEEDED(command->GetState(selection, FALSE, &state)) && state == ECS_HIDDEN &&
                 registry.legacyHandler(false) &&
                 SUCCEEDED(command->GetState(selection, FALSE, &state)) && state == ECS_ENABLED;
        CoTaskMemFree(title);
        // Enumerated commands keep their selection alive after the root releases.
        if (command)
            command->Release();
        IShellItemArray *firstOnly = nullptr;
        if (ok && paths.size() > 1)
            ok = SUCCEEDED(SHCreateShellItemArrayFromIDLists(1, views.data(), &firstOnly));
        std::set<DWORD> names;
        for (UINT i = 0; ok && i < expected; ++i) {
            IExplorerCommand *child = nullptr;
            ULONG fetched = 0;
            title = nullptr;
            GUID name{};
            ok = commands->Next(1, &child, &fetched) == S_OK && fetched == 1;
            if (ok)
                ok = SUCCEEDED(child->GetTitle(nullptr, &title)) && title && captions[i] == title &&
                     SUCCEEDED(child->GetCanonicalName(&name)) && names.insert(name.Data1).second &&
                     SUCCEEDED(child->GetFlags(&flags)) && flags == ECF_DEFAULT && validIcon(child);
            CoTaskMemFree(title);
            // Explorer may query a retained command with a different selection. Never
            // let a newly visible command inherit the old command's slot.
            if (ok && firstOnly) {
                const bool batchOnly =
                    actions[i] == "separate-zip" || actions[i] == "extract-separate";
                GUID refreshed{};
                ok = SUCCEEDED(child->GetState(firstOnly, FALSE, &state)) &&
                     state == (batchOnly ? ECS_HIDDEN : ECS_ENABLED) &&
                     SUCCEEDED(child->GetCanonicalName(&refreshed)) && IsEqualGUID(name, refreshed);
                if (ok && batchOnly)
                    ok = child->Invoke(firstOnly, nullptr) == E_INVALIDARG;
                if (ok && !batchOnly && actions[i].rfind("extract-", 0) == 0) {
                    title = nullptr;
                    ok = SUCCEEDED(child->GetTitle(firstOnly, &title)) && title &&
                         captions[i] == title;
                    CoTaskMemFree(title);
                }
                ok = ok && SUCCEEDED(child->GetState(selection, FALSE, &state)) &&
                     state == ECS_ENABLED;
            }
            if (child)
                child->Release();
        }
        if (firstOnly)
            firstOnly->Release();
        if (ok) {
            IExplorerCommand *child = nullptr;
            ULONG fetched = 42;
            IEnumExplorerCommand *copy = nullptr;
            ok = commands->Next(1, &child, &fetched) == S_FALSE && fetched == 0 &&
                 SUCCEEDED(commands->Reset()) && commands->Skip(1) == S_OK &&
                 SUCCEEDED(commands->Clone(&copy)) && copy->Skip(expected - 1) == S_OK &&
                 copy->Next(1, &child, &fetched) == S_FALSE && fetched == 0 &&
                 commands->Next(1, &child, &fetched) == S_OK && fetched == 1;
            if (child)
                child->Release();
            if (copy)
                copy->Release();
        }
        if (commands)
            commands->Release();
        if (!ok)
            std::cerr << "Windows COM menu case " << (checks + 1) << " failed\n";
        DestroyMenu(popup);
        if (init)
            init->Release();
        if (menu)
            menu->Release();
        if (data)
            data->Release();
        if (selection)
            selection->Release();
        for (auto *pidl : ids)
            CoTaskMemFree(pidl);
        ++checks;
        return ok;
    };
    const std::vector<std::string> single{"zip", "7z", "create"};
    const std::vector<std::string> multiple{"zip", "7z", "create", "separate-zip"};
    const std::vector<std::string> archive{"zip",           "7z",        "create", "extract-here",
                                           "extract-smart", "extract-to"};
    const std::vector<std::string> archives{"zip",
                                            "7z",
                                            "create",
                                            "separate-zip",
                                            "extract-here",
                                            "extract-smart",
                                            "extract-separate",
                                            "extract-to"};
    const std::string extractPreset = "xp-0123456789abcdef0123456789abcdef";
    const std::string createPreset = "cp-0123456789abcdef0123456789abcdef";
    const auto configure = [&](const wchar_t *menu) {
        return registry.language(expectedTitle ? argv[2] : L"en-US", expectedTitle ? argv[3] : L"",
                                 menu);
    };
    const bool passed =
        check({text}, single) && check({one}, archive) && check({one, two}, archives) &&
        check({one, text}, multiple) && check({text, one}, multiple) && check({folder}, single) &&
        check({text, folder}, multiple) && check({one, folder, two}, multiple) &&
        check({one}, archive, true) &&
        configure(L"v1.xp-0123456789abcdef0123456789abcdef_412642.7z."
                  L"cp-0123456789abcdef0123456789abcdef_54657374.zip") &&
        check({one}, {extractPreset, "7z", createPreset, "zip"}) &&
        check({one, text}, {"7z", createPreset, "zip"}) && configure(L"") && check({one}, archive);
    for (const auto &path : {one, two, text, folder, marker})
        xdzip_shell::fs::remove(path);
    xdzip_shell::fs::remove(root);
    factory->Release();
    commandFactory->Release();
    FreeLibrary(library);
    CoUninitialize();
    if (passed)
        std::cout << "Windows native COM menu: " << checks << " cases passed\n";
    return passed ? 0 : 1;
}
