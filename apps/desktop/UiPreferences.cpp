#include "UiPreferences.h"
#include "ArchiveCredentials.h"
#include "LandscapeCache.h"
#include "UiAccentPresets.h"
#include "UiBackground.h"
#include "UiFileWrite.h"
#include "UiText.h"
#include "UpdateNetwork.h"
#include <QBuffer>
#include <QClipboard>
#include <QColorSpace>
#include <QCryptographicHash>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImageReader>
#include <QImageWriter>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLockFile>
#include <QQmlEngine>
#include <QSet>
#include <QStandardPaths>
#include <QStyleHints>
#include <QTemporaryDir>
#include <QUuid>
#include <QtQml/qqml.h>
#include <algorithm>

namespace {
constexpr qsizetype RecentHistoryByteLimit = 64 * 1024;
constexpr qint64 wallpaperByteLimit = 32 * 1024 * 1024;
constexpr qint64 wallpaperPixelLimit = 24 * 1024 * 1024;
constexpr int wallpaperMaximumSide = 2560;
constexpr auto wallpaperNameKey = "XDZipOriginalName";

// Keep the profile independent of the creation command. Reject unknown fields
// (including paths and secrets) on both read and write.
constexpr int maximumPresets = 24;
bool validExtractionPreset(const QJsonObject &p) {
    const auto label = p.value("label").toString();
    const auto types = p.value("types").toString();
    const auto inRange = [&](const char *key, int max) {
        const int n = p.value(key).toInt(-1);
        return n >= 0 && n <= max;
    };
    return p.size() == 11 && !label.isEmpty() && label.size() <= 48 && label == label.trimmed() &&
           std::none_of(label.cbegin(), label.cend(),
                        [](QChar c) { return c.category() == QChar::Other_Control; }) &&
           inRange("layout", 2) && inRange("mode", 2) && inRange("conflict", 3) &&
           inRange("strip", 63) && p.value("flat").isBool() &&
           !(p.value("flat").toBool() && p.value("strip").toInt()) && p.value("types").isString() &&
           types.size() <= 1024 && !types.contains(QChar::Null) &&
           p.value("includeOnly").isBool() &&
           (!p.value("includeOnly").toBool() || !types.trimmed().isEmpty()) &&
           inRange("after", 2) && p.value("closeTab").isBool() && p.value("sound").isBool();
}

QString shortcutId(bool extract, const QString &name) {
    return (extract ? "xp-" : "cp-") +
           QString::fromLatin1(QCryptographicHash::hash(name.toUtf8(), QCryptographicHash::Sha256)
                                   .left(16)
                                   .toHex());
}

bool validCreationPreset(const QJsonObject &p) {
    const auto label = p.value("label").toString();
    const auto format = p.value("formatId").toString();
    const auto naming = p.value("naming").toString();
    const auto level = p.value("level").toInt(-1);
    const auto volume = p.value("volumeBytes").toInteger(-1);
    const auto rules = p.value("exclusions");
    const auto pattern = p.value("template").toString();
    const bool custom = naming == "template";
    return p.size() == (custom ? 10 : 9) + int(p.contains("smart")) &&
           (!p.contains("smart") || p.value("smart").isBool()) &&
           (custom ? (!pattern.isEmpty() && pattern.size() <= 160 && !pattern.contains('/') &&
                      !pattern.contains('\\'))
                   : !p.contains("template")) &&
           !label.isEmpty() && label.size() <= 48 && label == label.trimmed() &&
           std::none_of(label.cbegin(), label.cend(),
                        [](QChar c) { return c.category() == QChar::Other_Control; }) &&
           !format.isEmpty() && format.size() <= 32 && !format.contains('/') &&
           !format.contains('\\') &&
           (naming == "manual" || naming == "source" || naming == "dated" || custom) &&
           (level == 0 || level == 1 || level == 6 || level == 9) && volume >= 0 &&
           volume <= 24LL * 1024 * 1024 * 1024 && p.value("encrypt").isBool() &&
           p.value("solid").isBool() && p.value("encryptHeaders").isBool() &&
           (!p.value("encryptHeaders").toBool() || p.value("encrypt").toBool()) &&
           rules.isString() && rules.toString().toUtf8().size() <= 4096;
}

QString wallpaperPath() {
    return QFileInfo(uiSettingsPath()).dir().filePath(QStringLiteral("wallpaper.png"));
}

QImage readWallpaper(const QString &path, bool managed, int limit = wallpaperMaximumSide) {
    const QFileInfo info(path);
    if (!info.isFile() || (managed && info.isSymLink()) || info.size() > wallpaperByteLimit)
        return {};
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return {};
    const auto bytes = file.read(wallpaperByteLimit + 1);
    if (bytes.size() > wallpaperByteLimit || file.error() != QFileDevice::NoError)
        return {};
    QBuffer source;
    source.setData(bytes);
    source.open(QIODevice::ReadOnly);
    QImageReader reader(&source);
    reader.setDecideFormatFromContent(true);
    const auto format = reader.format();
    if (format != "png" && (managed || (format != "jpeg" && format != "bmp" && format != "webp")))
        return {};
    const auto size = reader.size();
    if (!size.isValid() || qint64(size.width()) * size.height() > wallpaperPixelLimit ||
        size.width() > 8192 || size.height() > 8192)
        return {};
    reader.setAutoTransform(true);
    if (std::max(size.width(), size.height()) > limit)
        reader.setScaledSize(size.scaled(limit, limit, Qt::KeepAspectRatio));
    auto image = reader.read();
    if (image.colorSpace().isValid() && image.colorSpace() != QColorSpace::SRgb)
        image.convertToColorSpace(QColorSpace::SRgb);
    return image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

QString recentPath(const QString &path) {
    return QDir::cleanPath(QDir::fromNativeSeparators(QFileInfo(path).absoluteFilePath()));
}

QString recentPathKey(const QString &normalizedPath) {
#ifdef Q_OS_WIN
    return normalizedPath.toCaseFolded();
#else
    return normalizedPath;
#endif
}

bool validTheme(const QString &theme) {
    return theme == "system" || theme == "light" || theme == "dark";
}
bool validAccentPreset(const QString &preset) {
    return std::any_of(xdzip::accentPresetIds.begin(), xdzip::accentPresetIds.end(),
                       [&preset](const char *id) { return preset == QLatin1String(id); });
}
QStringList readSavedSearches(const QSettings &settings) {
    QStringList filters;
    for (const auto &filter : settings.value("search/saved").toStringList()) {
        if (!filter.trimmed().isEmpty() && filter.size() <= 256 && !filter.contains(QChar::Null) &&
            !filters.contains(filter))
            filters.append(filter);
        if (filters.size() == 12)
            break;
    }
    return filters;
}
bool validScale(double scale) {
    return scale == 1 || scale == 1.25 || scale == 1.5;
}
} // namespace
UiPreferences::UiPreferences(QObject *parent)
    : QObject(parent), m_accentPreset(QLatin1String(xdzip::accentPresetIds.front())) {
    connect(&ArchiveCredentials::instance(), &ArchiveCredentials::changed, this, [this] {
        QSettings profile(uiSettingsPath(), QSettings::IniFormat);
        profile.sync();
        m_savedSearches = readSavedSearches(profile);
        if (!profile.contains("navigation/tabs"))
            m_tabs.clear();
        emit privacyChanged();
        emit recentChanged();
        emit savedSearchesChanged();
        emit workspaceChanged();
    });
    QSettings settings(uiSettingsPath(), QSettings::IniFormat);
    const auto schema = settings.value("schemaVersion", 1).toInt();
    const auto theme = settings.value("appearance/theme", "system").toString();
    const auto storedScale = settings.value("appearance/textScale", 1).toDouble();
    const auto scale = storedScale == 2 ? 1.5 : storedScale;
    const auto language = readUiLanguageSelection(settings);
    if (settings.status() == QSettings::NoError && schema == 1 && validTheme(theme) &&
        validScale(scale) && validUiLanguageSelection(language)) {
        m_savedTheme = m_theme = theme;
        m_savedScale = m_scale = scale;
        m_language = language;
        const auto accent = settings.value("appearance/accentPreset").toString();
        if (validAccentPreset(accent))
            m_accentPreset = accent;
        m_wallpaperFit = settings.value("appearance/wallpaperFit", false).toBool();
        const int visibility = settings.value("appearance/wallpaperVisibility", 35).toInt();
        if (visibility >= 10 && visibility <= 35)
            m_wallpaperVisibility = visibility;
        // Before the source selector, the presence of wallpaper.png meant "custom".
        const auto source = settings.value("appearance/wallpaperSource", "custom").toString();
        if (LandscapeCache::isPreset(source))
            m_wallpaperSource = source;
        if (QFileInfo::exists(wallpaperPath()))
            loadCustomWallpaper(wallpaperPath(), source == "custom" ? PictureRequest::Restore
                                                                    : PictureRequest::Thumbnail);
        const auto density = settings.value("appearance/density", "standard").toString();
        m_savedDensity = m_density = density == "compact" ? density : QStringLiteral("standard");
        m_openMode =
            settings.value("desktop/openMode").toString() == "windows" ? "windows" : "tabs";
        m_builtinText = settings.value("desktop/textOpenMode").toString() != "system";
        // Before PDF had its own setting it followed the text editor preference.
        m_builtinPdf = settings.contains("desktop/pdfOpenMode")
                           ? settings.value("desktop/pdfOpenMode").toString() != "system"
                           : m_builtinText;
        const auto archiveMode = settings.value("desktop/archiveOpenMode").toString();
        if (archiveMode == "xdzip" || archiveMode == "system")
            m_archiveOpenMode = archiveMode;
        m_builtinImages = settings.value("desktop/imageOpenMode").toString() != "system";
        m_shellEnabled = settings.value("desktop/shellEnabled", true).toBool();
        m_trayEnabled = settings.value("desktop/trayEnabled", true).toBool();
        const auto loadPresets = [&](const QString &key, auto valid, QVariantList &dest) {
            const auto presets =
                QJsonDocument::fromJson(settings.value(key).toString().toUtf8()).array();
            QSet<QString> labels;
            for (const auto &value : presets) {
                const auto preset = value.toObject();
                const auto label = preset.value("label").toString();
                if (!valid(preset) || labels.contains(label))
                    continue;
                labels.insert(label);
                dest.append(preset.toVariantMap());
                if (dest.size() == maximumPresets)
                    break;
            }
        };
        loadPresets("creation/presets", validCreationPreset, m_creationPresets);
        const auto preferred = settings.value("creation/default").toString();
        for (const auto &item : std::as_const(m_creationPresets))
            if (item.toMap().value("label").toString() == preferred)
                m_creationDefault = preferred;
        loadPresets("extraction/presets", validExtractionPreset, m_extractionPresets);
        m_shellMenu = settings.value("desktop/shellMenu").toString();
        if (m_shellMenu.size() > 24576 || !m_shellMenu.startsWith("v1."))
            m_shellMenu.clear();
        m_savedSearches = readSavedSearches(settings);
        m_restoreRecentFolder = settings.value("privacy/restoreRecentFolder", false).toBool();
        m_recentEnabled = settings.value("privacy/recentEnabled", true).toBool();
        m_restoreSession = m_recentEnabled && settings.value("navigation/restore", false).toBool();
        const auto list = [&](const QString &key, int limit) {
            const auto encoded = settings.value(key).toByteArray();
            QVariantList result;
            if (encoded.size() <= 1024 * 1024)
                for (const auto &item : QJsonDocument::fromJson(encoded).array()) {
                    const auto entry = item.toObject().toVariantMap();
                    const auto source = entry.value("source").toString();
                    if (QDir::isAbsolutePath(source) && !source.contains(QChar::Null) &&
                        entry.value("layers").toList().size() <= 8)
                        result.append(entry);
                    if (result.size() >= limit)
                        break;
                }
            return result;
        };
        m_bookmarks = list("navigation/bookmarks", 64);
        if (restoreSession())
            m_tabs = list("navigation/tabs", 32);
        m_columns = QJsonDocument::fromJson(settings.value("navigation/columns").toByteArray())
                        .object()
                        .toVariantMap();
        const auto proxyMode = settings.value("network/proxyMode", "system").toString();
        const auto proxyAddress = settings.value("network/proxyAddress").toString();
        const auto mirrorAddress = settings.value("network/mirrorAddress").toString();
        if ((proxyMode == "none" || proxyMode == "system" || proxyMode == "custom") &&
            (proxyAddress.isEmpty() || UpdateNetwork::validProxy(proxyAddress)) &&
            (proxyMode != "custom" || UpdateNetwork::validProxy(proxyAddress)) &&
            UpdateNetwork::validMirror(mirrorAddress)) {
            m_proxyMode = proxyMode;
            m_proxyAddress = proxyAddress;
            m_mirrorAddress = mirrorAddress;
        }
    } else {
        m_error = qtTrId("ui.056945d3a4fa");
    }
    applyColorScheme();
    connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this, [this] {
        if (m_theme == "system")
            emit appearanceChanged();
    });
}
void UiPreferences::applyColorScheme() {
    auto *hints = QGuiApplication::styleHints();
    if (m_theme == "system")
        hints->unsetColorScheme();
    else
        hints->setColorScheme(m_theme == "dark" ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);
}
bool UiPreferences::dark() const {
    return m_theme == "dark" ||
           (m_theme == "system" &&
            QGuiApplication::styleHints()->colorScheme() == Qt::ColorScheme::Dark);
}
QString UiPreferences::activeLanguage() const {
    return QCoreApplication::instance()->property("xdzipUiLanguage").toString();
}
QStringList UiPreferences::languageIds() const {
    return QStringList{QStringLiteral("auto")} + supportedUiLanguages();
}
QStringList UiPreferences::languageNames() const {
    QStringList result;
    const auto available = supportedUiLanguages();
    for (const auto &entry : xdzip_i18n::languages) {
        if (!available.contains(uiLanguageString(entry.id)))
            continue;
        if (entry.id == "zh-CN")
            result.append(qtTrId("language.zhCN"));
        else if (entry.id == "en-US")
            result.append(qtTrId("language.enUS"));
        else
            result.append(uiLanguageString(entry.name));
    }
    return result;
}
QStringList UiPreferences::languageFonts() const {
    QStringList result{uiFontFamilyForLanguage(activeLanguage())};
    for (const auto &language : supportedUiLanguages())
        result.append(uiFontFamilyForLanguage(language));
    return result;
}
void UiPreferences::preview(const QString &theme, double scale) {
    if (!validTheme(theme) || !validScale(scale))
        return;
    if (m_theme == theme && m_scale == scale)
        return;
    m_theme = theme;
    m_scale = scale;
    applyColorScheme();
    emit appearanceChanged();
}
void UiPreferences::cancelPreview() {
    preview(m_savedTheme, m_savedScale);
    previewDensity(m_savedDensity);
}
bool UiPreferences::save(const QString &theme, double scale, const QString &language) {
    if (!validTheme(theme) || !validScale(scale) || !validUiLanguageSelection(language))
        return false;
    if (!writeProfile([&](QSettings &settings) {
            settings.setValue("appearance/theme", theme);
            settings.setValue("appearance/textScale", scale);
            writeUiLanguageSelection(settings, language);
            settings.setValue("appearance/density", m_savedDensity);
            settings.setValue("privacy/recentEnabled", m_recentEnabled);
            if (!m_recentEnabled) {
                settings.remove("navigation/tabs");
                settings.remove("navigation/restore");
                settings.remove("extraction/recent");
            }
            settings.setValue("desktop/shellEnabled", m_shellEnabled);
            settings.setValue("desktop/trayEnabled", m_trayEnabled);
            settings.setValue("desktop/openMode", m_openMode);
            settings.setValue("network/proxyMode", m_proxyMode);
            settings.setValue("network/proxyAddress", m_proxyAddress);
            settings.setValue("network/mirrorAddress", m_mirrorAddress);
        }))
        return false;
    m_savedTheme = theme;
    m_savedScale = scale;
    m_language = language;
    m_error.clear();
    preview(theme, scale);
    emit savedChanged();
    emit errorChanged();
    return true;
}

void UiPreferences::syncViewerAccent(const QString &preset) {
    if (preset != m_accentPreset && validAccentPreset(preset)) {
        m_accentPreset = preset;
        emit accentPresetChanged();
    }
}
bool UiPreferences::applyAccentPreset(const QString &preset) {
    if (!validAccentPreset(preset))
        return false;
    if (preset == m_accentPreset)
        return true;
    if (!writeProfile([&preset](QSettings &settings) {
            settings.setValue("appearance/accentPreset", preset);
        }))
        return false;
    m_accentPreset = preset;
    m_error.clear();
    emit accentPresetChanged();
    emit savedChanged();
    emit errorChanged();
    return true;
}

void UiPreferences::setWallpaperDrawing(bool drawing) {
    if (drawing == m_wallpaperDrawing)
        return;
    m_wallpaperDrawing = drawing;
    emit wallpaperDrawingChanged();
}

void UiPreferences::releaseWallpaperRender() {
    if (m_renderJob) {
        m_renderJob->cancel();
        m_renderJob->deleteLater();
        m_renderJob = nullptr;
    }
    setWallpaperDrawing(false);
}

void UiPreferences::requestWallpaper(int width) {
    if (!LandscapeCache::isPreset(m_wallpaperSource) || m_renderJob || width <= m_cachedWidth ||
        width < 1536 || width > 4096)
        return;

    // All windows share this job. Only the current watcher may publish pixels,
    // even when a canceled request already queued a completion event.
    auto *job = new QFutureWatcher<QImage>(this);
    m_renderJob = job;
    connect(job, &QFutureWatcher<QImage>::progressValueChanged, this, [this, job](int value) {
        if (job == m_renderJob && value == 1)
            setWallpaperDrawing(true);
    });
    connect(job, &QFutureWatcher<QImage>::finished, this, [this, job] {
        job->deleteLater();
        if (job != m_renderJob)
            return;
        m_renderJob = nullptr;
        setWallpaperDrawing(false);
        if (job->isCanceled() || job->future().resultCount() == 0 || job->result().isNull()) {
            m_error = qtTrId("wallpaper.renderError");
            emit errorChanged();
            return;
        }
        if (m_error == qtTrId("wallpaper.renderError")) {
            m_error.clear();
            emit errorChanged();
        }
        m_wallpaper = job->result();
        m_cachedWidth = m_wallpaper.width();
        m_landscapes.insert(m_wallpaperSource, new Landscape{m_wallpaper, m_cachedWidth},
                            m_wallpaper.sizeInBytes());
        emit wallpaperChanged();
    });
    job->setFuture(LandscapeCache::request(m_wallpaperSource, width));
}

bool UiPreferences::storeWallpaperSource(const QString &source) {
    return writeProfile(
        [&](QSettings &settings) { settings.setValue("appearance/wallpaperSource", source); });
}

void UiPreferences::activateWallpaper(const QString &source, const QImage &image) {
    releaseWallpaperRender();
    m_cachedWidth = 0;
    m_wallpaperSource = source;
    // Keep the previous projection until the new landscape is ready. Otherwise
    // every glass panel flashes back to the plain theme between selections.
    if (!LandscapeCache::isPreset(source)) {
        m_wallpaper = image;
        m_landscapes.clear();
    } else if (const auto *cached = m_landscapes.object(source)) {
        m_wallpaper = cached->image;
        m_cachedWidth = cached->targetWidth;
    }
    m_wallpaperName = image.text(QLatin1String(wallpaperNameKey));
    m_error.clear();
    emit wallpaperChanged();
    emit errorChanged();
}

bool UiPreferences::selectWallpaper(const QString &source) {
    if (source != "none" && source != "custom" && !LandscapeCache::isPreset(source))
        return false;
    ++m_wallpaperRequest;
    if (source == m_wallpaperSource) {
        emit wallpaperRenderRequested();
        return true;
    }
    if (source == "custom") {
        loadCustomWallpaper(wallpaperPath(), PictureRequest::Select);
        return true;
    }
    if (!storeWallpaperSource(source))
        return false;
    activateWallpaper(source, {});
    return true;
}

bool UiPreferences::applyWallpaper(const QString &localPath) {
    if (localPath.isEmpty())
        return false;
    ++m_wallpaperRequest;
    loadCustomWallpaper(localPath, PictureRequest::Import);
    return true;
}

void UiPreferences::loadCustomWallpaper(const QString &path, PictureRequest mode) {
    const bool importing = mode == PictureRequest::Import;
    const bool thumbnailOnly = mode == PictureRequest::Thumbnail;
    const bool restore = thumbnailOnly || mode == PictureRequest::Restore;
    struct Picture {
        QImage image, thumbnail;
        QByteArray png;
    };
    const auto request = m_wallpaperRequest;
    xdzip::runForUi(
        this,
        [path, importing, thumbnailOnly] {
            Picture result;
            auto &image = result.image;
            image = readWallpaper(path, !importing, thumbnailOnly ? 320 : wallpaperMaximumSide);
            if (image.isNull())
                return result;
            result.thumbnail =
                image.scaled(320, 180, Qt::KeepAspectRatio, Qt::SmoothTransformation);
            if (importing) {
                // Persist only pixels and the display name, never the original path or metadata.
                for (const auto &key : image.textKeys())
                    image.setText(key, QString());
                image.setText(QLatin1String(wallpaperNameKey), QFileInfo(path).fileName());
                QBuffer target(&result.png);
                target.open(QIODevice::WriteOnly);
                QImageWriter writer(&target, "png");
                if (!writer.write(image))
                    result.png.clear();
            }
            return result;
        },
        [this, request, importing, restore, thumbnailOnly](Picture result) {
            if (restore) {
                if (result.image.isNull() || !m_customThumbnail.isNull() ||
                    (request != m_wallpaperRequest && !QFileInfo::exists(wallpaperPath())))
                    return;
                m_customThumbnail = result.thumbnail;
                if (request == m_wallpaperRequest && !thumbnailOnly)
                    activateWallpaper("custom", result.image);
                else
                    emit wallpaperChanged();
                return;
            }
            // A superseded import must never replace the retained picture on disk.
            if (request != m_wallpaperRequest)
                return;
            if (result.image.isNull()) {
                m_error = qtTrId("wallpaper.readError");
                emit errorChanged();
                return;
            }
            if (importing ? !storeCustomWallpaper(result.png) : !storeWallpaperSource("custom"))
                return;
            m_customThumbnail = result.thumbnail;
            activateWallpaper("custom", result.image);
        });
}

bool UiPreferences::storeCustomWallpaper(const QByteArray &bytes) {
    const auto path = wallpaperPath();
    QLockFile lock(path + QStringLiteral(".lock"));
    if (bytes.isEmpty() || !QDir().mkpath(QFileInfo(path).absolutePath()) || !lock.tryLock(0) ||
        QFileInfo(path).isSymLink()) {
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    // Never replace a retained picture if the profile is locked. A missing
    // custom file on an interrupted first import falls back to the theme.
    const bool switching = m_wallpaperSource != "custom";
    if (switching && !storeWallpaperSource("custom"))
        return false;
    if (!xdzip::atomicWrite(path, bytes)) {
        if (switching)
            storeWallpaperSource(m_wallpaperSource);
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    return true;
}

bool UiPreferences::removeWallpaper() {
    if (m_wallpaperSource != "custom")
        return false;
    const auto path = wallpaperPath();
    QLockFile lock(path + QStringLiteral(".lock"));
    if (!lock.tryLock(0) || QFileInfo(path).isSymLink()) {
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    if (!storeWallpaperSource("none"))
        return false;
    if (QFile::exists(path) && !QFile::remove(path)) {
        storeWallpaperSource(m_wallpaperSource);
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    lock.unlock();
    ++m_wallpaperRequest;
    m_customThumbnail = {};
    activateWallpaper("none", {});
    return true;
}

bool UiPreferences::applyWallpaperOptions(bool fit, int visibility) {
    if (visibility < 10 || visibility > 35)
        return false;
    if (fit == m_wallpaperFit && visibility == m_wallpaperVisibility)
        return true;
    if (!writeProfile([&](QSettings &settings) {
            settings.setValue("appearance/wallpaperFit", fit);
            settings.setValue("appearance/wallpaperVisibility", visibility);
        }))
        return false;
    m_wallpaperFit = fit;
    m_wallpaperVisibility = visibility;
    m_error.clear();
    emit wallpaperOptionsChanged();
    emit errorChanged();
    return true;
}

bool UiPreferences::writeProfile(const std::function<void(QSettings &)> &update) {
    const auto path = uiSettingsPath();
    // Keep the previous profile recoverable. Failure preserves the draft and the
    // existing file; no archive or task policy is changed by preferences.
    if (!QDir().mkpath(QFileInfo(path).absolutePath())) {
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    auto failed = [this] {
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    };
    QLockFile lock(path + QStringLiteral(".xdzip-lock"));
    if (!lock.tryLock(0) || QFileInfo(path).isSymLink() ||
        QFileInfo(path + QStringLiteral(".bak")).isSymLink())
        return failed();
    // Stage the whole profile before touching the original. Keep unrecognized
    // schema-1 keys for same-schema rollback; never downgrade an unknown schema.
    QTemporaryDir stage(QFileInfo(path).dir().filePath(".xdzip-settings-XXXXXX"));
    if (!stage.isValid())
        return failed();
    const auto stagedPath = stage.filePath("settings.ini");
    QSettings settings(stagedPath, QSettings::IniFormat);
    QByteArray previous;
    const bool existed = QFile::exists(path);
    if (existed) {
        QFile input(path);
        if (!input.open(QIODevice::ReadOnly) || input.size() > 1024 * 1024)
            return failed();
        previous = input.readAll();
        if (input.error() != QFileDevice::NoError)
            return failed();
        // Parse an immutable snapshot and serialize into a different, new file.
        // Updating a just-written staging file makes QSettings perform another
        // atomic replacement, exposed to the same Windows reader contention.
        const auto snapshotPath = stage.filePath("original.ini");
        {
            QFile snapshot(snapshotPath);
            if (!snapshot.open(QIODevice::WriteOnly | QIODevice::NewOnly) ||
                snapshot.write(previous) != previous.size() || !snapshot.flush())
                return failed();
        }
        QSettings source(snapshotPath, QSettings::IniFormat);
        if (source.value("schemaVersion", 1).toInt() != 1)
            return failed();
        for (const auto &key : source.allKeys())
            settings.setValue(key, source.value(key));
        if (source.status() != QSettings::NoError)
            return failed();
    }
    if (settings.status() != QSettings::NoError || settings.value("schemaVersion", 1).toInt() != 1)
        return failed();
    settings.setValue("schemaVersion", 1);
    const bool hadSearches = settings.contains("search/saved");
    const bool hadTabs = settings.contains("navigation/tabs");
    update(settings);
    // Explicit history clearing must also remove those records from the fallback profile.
    const bool cleared = (hadSearches && !settings.contains("search/saved")) ||
                         (hadTabs && !settings.contains("navigation/tabs"));
    settings.sync();
    if (settings.status() != QSettings::NoError)
        return failed();
    QFile staged(stagedPath);
    if (!staged.open(QIODevice::ReadOnly))
        return failed();
    const auto replacement = staged.readAll();
    if (staged.error() != QFileDevice::NoError)
        return failed();
    // A failed backup or atomic replacement leaves the original intact. An
    // interrupted process may leave an ignored staging directory, never half INI.
    if (existed &&
        !xdzip::atomicWrite(path + QStringLiteral(".bak"), cleared ? replacement : previous)) {
        m_error = qtTrId("ui.f9274c70af84");
        emit errorChanged();
        return false;
    }
    if (!xdzip::atomicWrite(path, replacement))
        return failed();
    return true;
}

void UiPreferences::previewDensity(const QString &density) {
    if ((density != "standard" && density != "compact") || m_density == density)
        return;
    m_density = density;
    emit appearanceChanged();
}
bool UiPreferences::setCreationPreset(const QString &label, const QVariantMap &options) {
    return setPreset(false, label, options);
}
bool UiPreferences::setExtractionPreset(const QString &label, const QVariantMap &options) {
    return setPreset(true, label, options);
}
bool UiPreferences::setPreset(bool extract, const QString &label, const QVariantMap &options) {
    auto &saved = extract ? m_extractionPresets : m_creationPresets;
    auto presets = saved;
    const auto position = std::find_if(saved.cbegin(), saved.cend(),
                                       [&](const QVariant &item) {
                                           return item.toMap().value("label").toString() == label;
                                       }) -
                          saved.cbegin();
    const auto removed = presets.removeIf(
        [&](const QVariant &item) { return item.toMap().value("label").toString() == label; });
    if (options.isEmpty()) {
        if (!removed)
            return false;
    } else {
        auto preset = QJsonObject::fromVariantMap(options);
        preset.insert("label", label);
        if (!(extract ? validExtractionPreset(preset) : validCreationPreset(preset)) ||
            presets.size() >= maximumPresets)
            return false;
        presets.insert(!extract && removed ? position : 0, preset.toVariantMap());
    }
    auto menu = m_shellMenu;
    if (options.isEmpty() && !menu.isEmpty()) {
        auto fields = menu.split('.');
        const auto id = shortcutId(extract, label);
        fields.removeIf([&](const QString &entry) { return entry.section('_', 0, 0) == id; });
        menu = fields.size() > 1 ? fields.join('.') : QString{};
    }
    return persistPresets(
        extract, presets,
        !extract && options.isEmpty() && label == m_creationDefault ? QString{} : m_creationDefault,
        menu);
}

bool UiPreferences::manageCreationPreset(const QString &action, const QString &label,
                                         const QString &destination) {
    auto presets = m_creationPresets;
    auto preferred = m_creationDefault;
    auto menu = m_shellMenu;
    const auto find = [&](const QString &name) {
        return std::find_if(presets.cbegin(), presets.cend(),
                            [&](const QVariant &entry) {
                                return entry.toMap().value("label").toString() == name;
                            }) -
               presets.cbegin();
    };
    const auto index = find(label);
    if (action == "default" && label.isEmpty())
        return persistPresets(false, presets, {}, menu);
    if (index == presets.size())
        return false;
    if (action == "default") {
        preferred = label;
    } else if (action == "up" || action == "down") {
        const auto to = index + (action == "up" ? -1 : 1);
        if (to < 0 || to >= presets.size())
            return false;
        presets.move(index, to);
    } else if (action == "rename" || action == "copy") {
        auto preset = QJsonObject::fromVariantMap(presets.at(index).toMap());
        preset.insert("label", destination);
        if (find(destination) != presets.size() || !validCreationPreset(preset))
            return false;
        if (action == "copy") {
            if (presets.size() >= maximumPresets)
                return false;
            presets.insert(index + 1, preset.toVariantMap());
        } else {
            presets[index] = preset.toVariantMap();
            if (preferred == label)
                preferred = destination;
            auto fields = menu.split('.');
            const auto id = shortcutId(false, label);
            for (auto &field : fields)
                if (field.section('_', 0, 0) == id)
                    field.replace(0, id.size(), shortcutId(false, destination));
            menu = fields.join('.');
        }
    } else {
        return false;
    }
    return persistPresets(false, presets, preferred, menu);
}

bool UiPreferences::persistPresets(bool extract, const QVariantList &presets,
                                   const QString &defaultName, const QString &menu) {
    const auto json =
        QJsonDocument(QJsonArray::fromVariantList(presets)).toJson(QJsonDocument::Compact);
    if (!writeProfile([&](QSettings &settings) {
            if (!extract)
                settings.setValue("creation/default", defaultName);
            settings.setValue(extract ? "extraction/presets" : "creation/presets",
                              QString::fromUtf8(json));
            if (menu != m_shellMenu)
                settings.setValue("desktop/shellMenu", menu);
        }))
        return false;
    (extract ? m_extractionPresets : m_creationPresets) = presets;
    if (!extract)
        m_creationDefault = defaultName;
    const bool menuChanged = menu != m_shellMenu;
    m_shellMenu = menu;
    if (extract)
        emit extractionPresetsChanged();
    else
        emit creationPresetsChanged();
    emit shellItemsChanged();
    if (menuChanged)
        emit savedChanged();
    return true;
}

QVariantList UiPreferences::shellItems() const {
    QVariantList available;
    const auto add = [&](QString action, QString title, QString preset = {}) {
        available.append(QVariantMap{{"action", action}, {"title", title}, {"preset", preset}});
    };
    add("zip", qtTrId("shell.addNamed").arg("*.zip"));
    add("7z", qtTrId("shell.addNamed").arg("*.7z"));
    add("create", qtTrId("shell.create"));
    add("separate-zip", qtTrId("shell.separateZip"));
    add("extract-here", qtTrId("shell.extractHere"));
    add("extract-smart", qtTrId("shell.extractSmart"));
    add("extract-separate", qtTrId("shell.extractSeparate"));
    add("extract-to", qtTrId("shell.extractTo"));
    for (bool extract : {false, true}) {
        for (const auto &item : (extract ? m_extractionPresets : m_creationPresets)) {
            const auto name = item.toMap().value("label").toString();
            const auto title =
                extract ? qtTrId("desktop.extractTask") : qtTrId("desktop.createTask");
            add(shortcutId(extract, name), title + " / " + name, name);
        }
    }
    QVariantList sorted;
    for (const auto &entry : m_shellMenu.split('.')) {
        const auto id = entry.section('_', 0, 0);
        for (int i = 0; i < available.size(); ++i) {
            if (available[i].toMap().value("action") != id)
                continue;
            auto row = available.takeAt(i).toMap();
            row.insert("shown", true);
            sorted.append(row);
            break;
        }
    }
    for (const auto &entry : available) {
        auto row = entry.toMap();
        row.insert("shown", m_shellMenu.isEmpty() && row.value("preset").toString().isEmpty());
        sorted.append(row);
    }
    return sorted;
}

bool UiPreferences::setShellItems(const QStringList &actions) {
    const auto available = shellItems();
    QStringList fields{"v1"};
    QSet<QString> seen;
    for (const auto &id : actions) {
        const auto found =
            std::find_if(available.cbegin(), available.cend(),
                         [&](const QVariant &item) { return item.toMap().value("action") == id; });
        if (found == available.cend() || seen.contains(id))
            return false;
        seen.insert(id);
        const auto name = found->toMap().value("preset").toString();
        fields.append(name.isEmpty() ? id : id + "_" + QString::fromLatin1(name.toUtf8().toHex()));
    }
    const auto menu = actions.isEmpty() ? QString{} : fields.join('.');
    if (menu.size() > 24576 ||
        !writeProfile([&](QSettings &s) { s.setValue("desktop/shellMenu", menu); }))
        return false;
    m_shellMenu = menu;
    emit shellItemsChanged();
    emit savedChanged();
    return true;
}

bool UiPreferences::privateMode() const {
    return ArchiveCredentials::privateMode();
}
QVariantList UiPreferences::credentials() const {
    return ArchiveCredentials::entries();
}
bool UiPreferences::setPrivateMode(bool value) {
    if (!writeProfile([value](QSettings &s) { s.setValue("privacy/enabled", value); }))
        return false;
    emit ArchiveCredentials::instance().changed();
    return true;
}
bool UiPreferences::setCredentialLinked(const QString &key, bool linked) {
    if (ArchiveCredentials::setLinked(key, linked))
        return true;
    m_error = qtTrId("ui.c43b29d7cbdf");
    emit errorChanged();
    return false;
}
bool UiPreferences::forgetCredential(const QString &key) {
    if (ArchiveCredentials::forget(key))
        return true;
    m_error = qtTrId("vault.unavailable");
    emit errorChanged();
    return false;
}
bool UiPreferences::clearSearches() {
    if (!writeProfile([](QSettings &s) { s.remove("search/saved"); }))
        return false;
    emit ArchiveCredentials::instance().changed();
    return true;
}
bool UiPreferences::setSearchSaved(const QString &text, bool saved) {
    if (privateMode())
        return false;
    if (text.trimmed().isEmpty() || text.size() > 256 || text.contains(QChar::Null))
        return false;
    auto filters = m_savedSearches;
    filters.removeAll(text);
    if (saved) {
        if (filters.size() >= 12)
            return false;
        filters.prepend(text);
    }
    if (!writeProfile(
            [&filters](QSettings &settings) { settings.setValue("search/saved", filters); }))
        return false;
    emit ArchiveCredentials::instance().changed();
    return true;
}

namespace {
struct RecentItem {
    QString path;
    QString folder;
    bool pinned = false;
    bool favorite = false;
    int priority() const {
        return pinned ? 2 : favorite ? 1 : 0;
    }
    QJsonValue json() const {
        if (!pinned && !favorite && folder.isEmpty())
            return path; // Preserve the path-only form for ordinary entries.
        QJsonObject result{{"path", path}};
        if (pinned)
            result.insert("pinned", true);
        if (favorite)
            result.insert("favorite", true);
        if (!folder.isEmpty())
            result.insert("folder", folder);
        return result;
    }
};

QString recentFile() {
    return QFileInfo(uiSettingsPath()).dir().filePath("recent.json");
}

bool privateCopy(const QString &path) {
    static const auto cache =
        recentPathKey(QStandardPaths::writableLocation(QStandardPaths::CacheLocation));
    const auto key = recentPathKey(path);
    return key.startsWith(cache + "/opened-files/") || key.startsWith(cache + "/exported-files/");
}

bool validRecentFolder(const QString &folder) {
    if (folder.isEmpty())
        return true;
    if (!folder.endsWith('/') || folder.size() > 4096 || folder.contains('\\') ||
        folder.contains(':') || folder.contains(QChar::Null))
        return false;
    const auto parts = folder.chopped(1).split('/');
    return std::none_of(parts.cbegin(), parts.cend(), [](const auto &part) {
        return part.isEmpty() || part == "." || part == "..";
    });
}

QList<RecentItem> readRecent() {
    QFile file(recentFile());
    if (!file.open(QIODevice::ReadOnly) || file.size() > RecentHistoryByteLimit)
        return {};
    const auto bytes = file.read(RecentHistoryByteLimit + 1);
    if (bytes.size() > RecentHistoryByteLimit)
        return {};
    QList<RecentItem> result;
    QSet<QString> seen;
    for (const auto &entry : QJsonDocument::fromJson(bytes).array()) {
        const auto object = entry.toObject();
        const auto path = entry.isString() ? entry.toString() : object.value("path").toString();
        if (path.isEmpty() || path.contains(QChar::Null) || !QDir::isAbsolutePath(path))
            continue;
        const auto normalized = recentPath(path);
        const auto key = recentPathKey(normalized);
        if (seen.contains(key) || privateCopy(normalized))
            continue;
        seen.insert(key);
        auto folder = object.value("folder").toString();
        if (!validRecentFolder(folder))
            folder.clear();
        result.append({normalized, folder, object.value("pinned").toBool(),
                       object.value("favorite").toBool()});
    }
    return result;
}

QList<RecentItem> orderedRecent() {
    auto items = readRecent();
    std::stable_sort(items.begin(), items.end(), [](const RecentItem &a, const RecentItem &b) {
        return a.priority() > b.priority();
    });
    return items;
}

bool writeRecent(const QList<RecentItem> &items, const QString &changed) {
    // Preserve chronological order on disk so removing a mark restores the original position.
    // Reserve room for all explicit marks before discarding the oldest ordinary records.
    QJsonArray entries;
    qsizetype bytes = 1;
    QList<qsizetype> sizes;
    for (const auto &item : items) {
        const auto value = item.json();
        const auto size =
            QJsonDocument(QJsonArray{value}).toJson(QJsonDocument::Compact).size() - 1;
        sizes.append(size);
        bytes += size;
        entries.append(value);
    }
    for (auto i = entries.size(); bytes > RecentHistoryByteLimit && i > 0;) {
        --i;
        if (items[i].priority() || items[i].path == changed)
            continue;
        bytes -= sizes[i];
        entries.removeAt(i);
    }
    return bytes <= RecentHistoryByteLimit &&
           xdzip::atomicWrite(recentFile(), QJsonDocument(entries).toJson(QJsonDocument::Compact));
}
} // namespace

bool UiPreferences::applyRestoreRecentFolder(bool value) {
    if (value == m_restoreRecentFolder)
        return true;
    if (!writeProfile([value](QSettings &settings) {
            settings.setValue("privacy/restoreRecentFolder", value);
        }))
        return false;
    m_restoreRecentFolder = value;
    emit savedChanged();
    return true;
}

bool UiPreferences::updateRecent(const QString &path, RecentAction action, bool value,
                                 QString &folder) {
    if (privateMode() || !m_recentEnabled || path.isEmpty() || path.contains(QChar::Null))
        return false;
    const auto normalized = recentPath(path);
    // A shell association can return an exported or opened private copy, even through an alias.
    if (privateCopy(normalized) ||
        (action == RecentAction::Open && privateCopy(QFileInfo(normalized).canonicalFilePath())))
        return false;
    const auto filePath = recentFile();
    if (!QDir().mkpath(QFileInfo(filePath).absolutePath()))
        return false;
    QLockFile lock(filePath + ".lock");
    if (!lock.tryLock(0))
        return false;
    const auto key = recentPathKey(normalized);
    auto items = readRecent();
    auto it = std::find_if(items.begin(), items.end(),
                           [&](const RecentItem &item) { return recentPathKey(item.path) == key; });
    if (action == RecentAction::Open) {
        RecentItem item;
        if (it != items.end()) {
            item = *it;
            items.erase(it);
        }
        item.path = normalized;
        if (m_restoreRecentFolder)
            folder = item.folder;
        else
            item.folder.clear();
        items.prepend(item);
    } else {
        // A stale menu or a still-open tab must not recreate cleared history.
        if (it == items.end())
            return false;
        if (action == RecentAction::Visit) {
            if (it->folder == folder)
                return true;
            it->folder = folder;
        } else if (action == RecentAction::Pin) {
            it->pinned = value;
        } else {
            it->favorite = value;
        }
    }
    if (!writeRecent(items, normalized))
        return false;
    lock.unlock();
    if (action != RecentAction::Visit)
        emit recentChanged();
    return true;
}

bool UiPreferences::renameRecent(const QString &oldPath, const QString &path) {
    const auto normalized = recentPath(path);
    if (privateMode() || !m_recentEnabled || path.isEmpty() || privateCopy(normalized) ||
        privateCopy(QFileInfo(normalized).canonicalFilePath()))
        return false;
    QLockFile lock(recentFile() + ".lock");
    if (!lock.tryLock(0))
        return false;
    const auto key = recentPathKey(recentPath(oldPath));
    const auto next = recentPathKey(normalized);
    auto items = readRecent();
    if (key == next || std::none_of(items.cbegin(), items.cend(), [&](const auto &item) {
            return recentPathKey(item.path) == key;
        }))
        return false;
    items.removeIf([&](const auto &item) { return recentPathKey(item.path) == next; });
    for (auto &item : items)
        if (recentPathKey(item.path) == key)
            item.path = normalized;
    if (!writeRecent(items, normalized))
        return false;
    lock.unlock();
    emit recentChanged();
    return true;
}

QString UiPreferences::rememberArchive(const QString &path) {
    QString folder;
    updateRecent(path, RecentAction::Open, false, folder);
    return folder;
}

void UiPreferences::rememberFolder(const QString &path, const QString &folder) {
    if (privateMode() || !m_restoreRecentFolder || !validRecentFolder(folder))
        return;
    auto location = folder;
    updateRecent(path, RecentAction::Visit, false, location);
}

bool UiPreferences::setRecentPinned(const QString &path, bool value) {
    QString ignored;
    return updateRecent(path, RecentAction::Pin, value, ignored);
}

bool UiPreferences::setRecentFavorite(const QString &path, bool value) {
    QString ignored;
    return updateRecent(path, RecentAction::Favorite, value, ignored);
}

bool UiPreferences::saveDetails(const QString &theme, double scale, const QString &language,
                                const QString &density, bool recentEnabled, bool clearRecent) {
    return saveDetails(theme, scale, language, density, recentEnabled, clearRecent, m_trayEnabled);
}
bool UiPreferences::saveDetails(const QString &theme, double scale, const QString &language,
                                const QString &density, bool recentEnabled, bool clearRecent,
                                bool trayEnabled) {
    return saveDetails(theme, scale, language, density, recentEnabled, clearRecent, trayEnabled,
                       m_openMode);
}
bool UiPreferences::saveDetails(const QString &theme, double scale, const QString &language,
                                const QString &density, bool recentEnabled, bool clearRecent,
                                bool trayEnabled, const QString &openMode) {
    if (openMode != "tabs" && openMode != "windows")
        return false;
    const auto oldOpenMode = m_openMode;
    m_openMode = openMode;
    if (density != "standard" && density != "compact") {
        m_openMode = oldOpenMode;
        return false;
    }
    const auto oldDensity = m_savedDensity;
    const auto oldRecent = m_recentEnabled;
    const auto oldTray = m_trayEnabled;
    m_trayEnabled = trayEnabled;
    m_savedDensity = density;
    m_recentEnabled = recentEnabled;
    if (!save(theme, scale, language)) {
        m_openMode = oldOpenMode;
        m_savedDensity = oldDensity;
        m_recentEnabled = oldRecent;
        m_trayEnabled = oldTray;
        return false;
    }
    previewDensity(density);
    if (!m_recentEnabled) {
        m_tabs.clear();
        m_restoreSession = false;
        emit workspaceChanged();
    }
    return !clearRecent || clearRecentArchives();
}

QStringList UiPreferences::recentArchives() const {
    QStringList paths;
    if (m_recentEnabled && !privateMode()) {
        for (const auto &item : orderedRecent())
            paths.append(item.path);
    }
    return paths;
}

QVariantList UiPreferences::recentItems() const {
    QVariantList result;
    if (m_recentEnabled && !privateMode()) {
        for (const auto &item : orderedRecent())
            result.append(QVariantMap{
                {"path", item.path}, {"pinned", item.pinned}, {"favorite", item.favorite}});
    }
    return result;
}

bool UiPreferences::applyArchiveOpenMode(const QString &mode) {
    if (mode != "browse" && mode != "xdzip" && mode != "system")
        return false;
    if (mode == m_archiveOpenMode)
        return true;
    if (!writeProfile(
            [&](QSettings &settings) { settings.setValue("desktop/archiveOpenMode", mode); }))
        return false;
    m_archiveOpenMode = mode;
    emit savedChanged();
    return true;
}

bool UiPreferences::applyEntryOpenMode(const QString &kind, bool builtin) {
    if (kind != "image" && kind != "text" && kind != "pdf")
        return false;
    auto &current = kind == "image" ? m_builtinImages
                    : kind == "pdf" ? m_builtinPdf
                                    : m_builtinText;
    if (current == builtin)
        return true;
    if (!writeProfile([&](QSettings &settings) {
            // Freeze the previous PDF choice before the first change to text on legacy profiles.
            if (kind == "text" && !settings.contains("desktop/pdfOpenMode"))
                settings.setValue("desktop/pdfOpenMode", m_builtinPdf ? "builtin" : "system");
            settings.setValue("desktop/" + kind + "OpenMode", builtin ? "builtin" : "system");
        }))
        return false;
    current = builtin;
    emit savedChanged();
    return true;
}

bool UiPreferences::applyDetails(const QString &theme, double scale, const QString &language,
                                 const QString &density, bool recentEnabled, bool trayEnabled,
                                 const QString &openMode) {
    if (!validUiLanguageSelection(language))
        return false;
    const auto resolvedLanguage = resolveUiLanguage(language);
    const bool changeLanguage = resolvedLanguage != activeLanguage();
    const auto previousLanguage = activeLanguage();
    if (changeLanguage && !initializeUiText(resolvedLanguage)) {
        m_error = qtTrId("ui.c43b29d7cbdf");
        emit errorChanged();
        return false;
    }
    if (!saveDetails(theme, scale, language, density, recentEnabled, false, trayEnabled,
                     openMode)) {
        if (changeLanguage) {
            const bool backupFailed = m_error == qtTrId("ui.f9274c70af84");
            initializeUiText(previousLanguage);
            if (auto *engine = qmlEngine(this))
                engine->retranslate();
            if (!m_error.isEmpty()) {
                m_error = backupFailed ? qtTrId("ui.f9274c70af84") : qtTrId("ui.c43b29d7cbdf");
                emit errorChanged();
            }
        }
        return false;
    }
    if (changeLanguage) {
        if (auto *engine = qmlEngine(this))
            engine->retranslate();
        emit savedChanged();
    }
    return true;
}

bool UiPreferences::applyNetwork(const QString &mode, const QString &proxy, const QString &mirror) {
    const auto normalizedProxy = proxy.trimmed();
    const auto normalizedMirror = mirror.trimmed();
    if ((mode != "none" && mode != "system" && mode != "custom") ||
        (!normalizedProxy.isEmpty() && !UpdateNetwork::validProxy(normalizedProxy)) ||
        (mode == "custom" && !UpdateNetwork::validProxy(normalizedProxy)) ||
        !UpdateNetwork::validMirror(normalizedMirror)) {
        m_error = qtTrId("settings.invalidNetwork");
        emit errorChanged();
        return false;
    }
    const auto oldMode = m_proxyMode;
    const auto oldProxy = m_proxyAddress;
    const auto oldMirror = m_mirrorAddress;
    m_proxyMode = mode;
    m_proxyAddress = normalizedProxy;
    m_mirrorAddress = normalizedMirror;
    if (save(m_savedTheme, m_savedScale, m_language))
        return true;
    m_proxyMode = oldMode;
    m_proxyAddress = oldProxy;
    m_mirrorAddress = oldMirror;
    return false;
}

QStringList UiPreferences::extractionLocations(bool recent) const {
    QStringList paths;
    if (!recent) {
        for (auto location : {QStandardPaths::DownloadLocation, QStandardPaths::DesktopLocation,
                              QStandardPaths::DocumentsLocation, QStandardPaths::HomeLocation}) {
            const auto path = QStandardPaths::writableLocation(location);
            if (!path.isEmpty() && QFileInfo(path).isDir())
                paths << QDir::toNativeSeparators(path);
        }
    } else if (recentEnabled() && !privateMode()) {
        const QSettings settings(uiSettingsPath(), QSettings::IniFormat);
        for (const auto &path : settings.value("extraction/recent").toStringList()) {
            if (paths.size() >= 8)
                break;
            if (path.size() <= 4096 && !path.contains(QChar::Null) && QDir::isAbsolutePath(path) &&
                !privateCopy(path))
                paths << QDir::toNativeSeparators(path);
        }
    }
    paths.removeDuplicates();
    return paths;
}
bool UiPreferences::rememberExtractionLocation(const QString &path, bool remove) {
    if (!recentEnabled() || privateMode() || path.isEmpty() || path.contains(QChar::Null) ||
        path.size() > 4096 || !QDir::isAbsolutePath(path))
        return false;
    const auto dir = QDir::cleanPath(QDir::fromNativeSeparators(path));
    if (!remove && (privateCopy(dir) || !QFileInfo(dir).isDir() ||
                    privateCopy(QFileInfo(dir).canonicalFilePath())))
        return false;
    return writeProfile([&](QSettings &settings) {
        auto list = settings.value("extraction/recent").toStringList();
        list.removeIf(
            [&](const QString &item) { return recentPathKey(item) == recentPathKey(dir); });
        if (!remove)
            list.prepend(dir);
        settings.setValue("extraction/recent", list.mid(0, 8));
    });
}

bool UiPreferences::clearRecentArchives() {
    if (!writeProfile([](QSettings &s) {
            s.remove("navigation/tabs");
            s.remove("extraction/recent");
        }))
        return false;
    m_tabs.clear();
    emit ArchiveCredentials::instance().changed();
    const auto directory = QFileInfo(uiSettingsPath()).dir();
    if (directory.exists()) {
        const auto reading = directory.filePath("reading.ini");
        QLockFile gate(reading + ".gate");
        if (!gate.tryLock(0) || QFileInfo(reading).isSymLink())
            return false;
        if (QFile::exists(reading)) {
            QSettings records(reading, QSettings::IniFormat);
            records.remove("books");
            records.remove("texts");
            records.setValue("textEpoch", QUuid::createUuid().toString());
            records.sync();
            if (records.status() != QSettings::NoError)
                return false;
        }
        const auto path = directory.filePath("recent.json");
        QLockFile lock(path + ".lock");
        if (!lock.tryLock(0) || (QFile::exists(path) && !QFile::remove(path))) {
            m_error = qtTrId("ui.c43b29d7cbdf");
            emit errorChanged();
            return false;
        }
    }
    m_error.clear();
    emit errorChanged();
    emit recentChanged();
    return true;
}

bool UiPreferences::setShellEnabled(bool value) {
    const auto old = m_shellEnabled;
    m_shellEnabled = value;
    if (save(m_savedTheme, m_savedScale, m_language))
        return true;
    m_shellEnabled = old;
    return false;
}

bool UiPreferences::storeColumns(const QVariantMap &value) {
    const auto json = QJsonDocument::fromVariant(value).toJson(QJsonDocument::Compact);
    if (json.size() > 4096 ||
        !writeProfile([&](QSettings &s) { s.setValue("navigation/columns", json); }))
        return false;
    m_columns = value;
    emit workspaceChanged();
    return true;
}
bool UiPreferences::editBookmark(int index, const QString &name, const QVariantMap &place) {
    auto next = m_bookmarks;
    if (index < -1 || index >= next.size() || name.size() > 160)
        return false;
    if (index >= 0 && name.isEmpty())
        next.removeAt(index);
    else {
        if (name.trimmed().isEmpty() || name.contains(QChar::Null))
            return false;
        auto entry = index < 0 ? place : next[index].toMap();
        if (!QDir::isAbsolutePath(entry.value("source").toString()))
            return false;
        entry.remove("selection");
        entry.remove("search");
        entry.remove("scroll");
        entry.insert("name", name.trimmed());
        if (index < 0) {
            if (next.size() >= 64)
                return false;
            next.append(entry);
        } else
            next[index] = entry;
    }
    const auto data = QJsonDocument::fromVariant(next).toJson(QJsonDocument::Compact);
    if (data.size() > 1024 * 1024 ||
        !writeProfile([&](QSettings &s) { s.setValue("navigation/bookmarks", data); }))
        return false;
    m_bookmarks = next;
    emit workspaceChanged();
    return true;
}
bool UiPreferences::setRestoreSession(bool enabled) {
    if (enabled && (!m_recentEnabled || privateMode()))
        return false;
    if (!writeProfile([&](QSettings &s) {
            s.setValue("navigation/restore", enabled);
            if (!enabled)
                s.remove("navigation/tabs");
        }))
        return false;
    m_restoreSession = enabled;
    if (!enabled)
        m_tabs.clear();
    emit workspaceChanged();
    return true;
}
bool UiPreferences::saveTabs(const QVariantList &tabs) {
    if (tabs == m_tabs)
        return true;
    if (!restoreSession() || tabs.size() > 32)
        return false;
    const auto data = QJsonDocument::fromVariant(tabs).toJson(QJsonDocument::Compact);
    if (data.size() > 1024 * 1024 ||
        !writeProfile([&](QSettings &s) { s.setValue("navigation/tabs", data); }))
        return false;
    m_tabs = tabs;
    return true;
}
void UiPreferences::copyPath(const QString &path) {
    if (!path.isEmpty())
        QGuiApplication::clipboard()->setText(path);
}
bool UiPreferences::revealPath(const QString &path, bool launch) {
    const QFileInfo f(QDir::fromNativeSeparators(path));
    if (!f.isAbsolute() || path.contains(QChar::Null) || !f.exists() || (!f.isDir() && !f.isFile()))
        return false;
    return !launch || QDesktopServices::openUrl(
                          QUrl::fromLocalFile(f.isDir() ? f.absoluteFilePath() : f.absolutePath()));
}
