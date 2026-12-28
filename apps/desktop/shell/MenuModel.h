#pragma once
#include "../ArchiveFormats.h"
#include "NativeMessages.h"
#include "NativeRequest.h"
#include <algorithm>
#include <cctype>
#include <regex>

namespace xdzip_shell {
struct MenuEntry {
    std::string action, label;
};
inline bool archiveCandidate(const fs::path &path) {
    static const std::regex splitSuffix(R"(\.(z[0-9]{2,}|[r-z][0-9]{2}|(zip|7z)\.[0-9]{3,})$)",
                                        std::regex::icase);
    std::error_code error;
    const auto name = path.filename().u8string();
    return !fs::is_directory(path, error) &&
           (xdzip_formats::hasSuffix(name, xdzip_formats::ShellSuffixes) ||
            std::regex_search(name, splitSuffix));
}
inline bool archiveMime(const std::string &mime) {
    const auto &types = xdzip_formats::ShellMimeTypes;
    return std::any_of(types.begin(), types.end(),
                       [&](std::string_view type) { return mime == type; });
}
inline bool presetAction(std::string_view id) {
    return id.size() == 35 && (id.substr(0, 3) == "xp-" || id.substr(0, 3) == "cp-") &&
           id.find_first_not_of("0123456789abcdef", 3) == std::string_view::npos;
}

// The shared settings payload contains ordered verbs and hex-encoded display
// names. Only the opaque verb travels back through the native request.
inline std::vector<MenuEntry> orderedMenu(const std::vector<MenuEntry> &available,
                                          std::string_view config, std::string_view language) {
    if (config.substr(0, 3) != "v1." || config.size() > 24576)
        return available;
    const auto find = [&](std::string_view id) {
        return std::find_if(available.begin(), available.end(),
                            [&](const MenuEntry &entry) { return entry.action == id; });
    };
    std::vector<MenuEntry> result;
    config.remove_prefix(3);
    for (int i = 0; !config.empty() && i < 56; ++i) {
        const auto field = config.substr(0, config.find('.'));
        config.remove_prefix(std::min(config.size(), field.size() + 1));
        const auto id = field.substr(0, field.find('_'));
        if (std::any_of(result.begin(), result.end(),
                        [&](const auto &e) { return e.action == id; }))
            continue;
        if (auto it = find(id); it != available.end() && id == field) {
            result.push_back(*it);
            continue;
        }
        if (!presetAction(id) || field.size() <= id.size() + 1)
            continue;
        const bool extract = id.front() == 'x';
        if (find(extract ? "extract-to" : "create") == available.end())
            continue;
        const auto hex = field.substr(id.size() + 1);
        constexpr std::string_view digits = "0123456789abcdef";
        if (hex.size() % 2 || hex.size() > 288 || hex.find_first_not_of(digits) != hex.npos)
            continue;
        std::string name;
        for (size_t j = 0; j < hex.size(); j += 2)
            name += char(16 * digits.find(hex[j]) + digits.find(hex[j + 1]));
        if (std::any_of(name.begin(), name.end(),
                        [](unsigned char c) { return c < 32 || c == 127; }))
            continue;
        const auto label =
            xdzip_shell::text(language, extract ? "desktop.extractTask" : "desktop.createTask");
        result.push_back({std::string(id), label + " / " + name});
    }
    return result;
}

inline std::vector<MenuEntry> menu(const std::vector<fs::path> &paths, std::string_view language,
                                   bool archiveCandidates = false, std::string_view config = {}) {
    if (paths.empty() || paths.size() > 128)
        return {};
    auto base = paths.size() == 1 ? paths.front().filename().u8string()
                                  : paths.front().parent_path().filename().u8string();
    if (base.empty())
        base = "archive";
    const auto add = [&](const char *extension) {
        auto label = xdzip_shell::text(language, "shell.addNamed");
        label.replace(label.find("%1"), 2, base + extension);
        return label;
    };
    std::vector<MenuEntry> result{{"zip", add(".zip")},
                                  {"7z", add(".7z")},
                                  {"create", xdzip_shell::text(language, "shell.create")}};
    const bool multiple = paths.size() > 1;
    if (multiple)
        result.push_back({"separate-zip", xdzip_shell::text(language, "shell.separateZip")});
    if (archiveCandidates || std::all_of(paths.begin(), paths.end(), archiveCandidate)) {
        result.push_back({"extract-here", xdzip_shell::text(language, "shell.extractHere")});
        result.push_back({"extract-smart", xdzip_shell::text(language, "shell.extractSmart")});
        if (multiple)
            result.push_back(
                {"extract-separate", xdzip_shell::text(language, "shell.extractSeparate")});
        result.push_back({"extract-to", xdzip_shell::text(language, "shell.extractTo")});
    }
    return orderedMenu(result, config, language);
}
} // namespace xdzip_shell
