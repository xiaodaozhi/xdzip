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
inline std::vector<MenuEntry> menu(const std::vector<fs::path> &paths, std::string_view language,
                                   bool archiveCandidates = false) {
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
    return result;
}
} // namespace xdzip_shell
