#pragma once
#include <QCache>
#include <QFutureWatcher>
#include <QImage>
#include <QObject>
#include <QStringList>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <functional>

class QSettings;

class UiPreferences : public QObject {
    Q_OBJECT
    QML_NAMED_ELEMENT(AppSettings)
    QML_SINGLETON
    Q_PROPERTY(QString theme READ theme NOTIFY appearanceChanged)
    Q_PROPERTY(double textScale READ textScale NOTIFY appearanceChanged)
    Q_PROPERTY(bool dark READ dark NOTIFY appearanceChanged)
    Q_PROPERTY(QString savedTheme READ savedTheme NOTIFY savedChanged)
    Q_PROPERTY(QString accentPreset READ accentPreset NOTIFY accentPresetChanged)
    Q_PROPERTY(QImage wallpaper READ wallpaper NOTIFY wallpaperChanged)
    Q_PROPERTY(bool hasWallpaper READ hasWallpaper NOTIFY wallpaperChanged)
    Q_PROPERTY(QString wallpaperName READ wallpaperName NOTIFY wallpaperChanged)
    Q_PROPERTY(bool wallpaperDrawing READ wallpaperDrawing NOTIFY wallpaperDrawingChanged)
    Q_PROPERTY(bool wallpaperPending READ wallpaperPending NOTIFY wallpaperChanged)
    Q_PROPERTY(QString wallpaperSource READ wallpaperSource NOTIFY wallpaperChanged)
    Q_PROPERTY(QImage customThumbnail READ customThumbnail NOTIFY wallpaperChanged)
    Q_PROPERTY(bool hasCustomWallpaper READ hasCustomWallpaper NOTIFY wallpaperChanged)
    Q_PROPERTY(bool wallpaperFit READ wallpaperFit NOTIFY wallpaperOptionsChanged)
    Q_PROPERTY(int wallpaperVisibility READ wallpaperVisibility NOTIFY wallpaperOptionsChanged)
    Q_PROPERTY(double savedTextScale READ savedTextScale NOTIFY savedChanged)
    Q_PROPERTY(QString language READ language NOTIFY savedChanged)
    Q_PROPERTY(QString activeLanguage READ activeLanguage NOTIFY savedChanged)
    Q_PROPERTY(QStringList languageIds READ languageIds CONSTANT)
    Q_PROPERTY(QStringList languageNames READ languageNames NOTIFY savedChanged)
    Q_PROPERTY(QStringList languageFonts READ languageFonts NOTIFY savedChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(QString density READ density NOTIFY appearanceChanged)
    Q_PROPERTY(QString savedDensity READ savedDensity NOTIFY savedChanged)
    Q_PROPERTY(
        QVariantList extractionPresets READ extractionPresets NOTIFY extractionPresetsChanged)
    Q_PROPERTY(QVariantList shellItems READ shellItems NOTIFY shellItemsChanged)
    Q_PROPERTY(QString shellMenu READ shellMenu NOTIFY shellItemsChanged)
    Q_PROPERTY(QVariantList creationPresets READ creationPresets NOTIFY creationPresetsChanged)
    Q_PROPERTY(QStringList savedSearches READ savedSearches NOTIFY savedSearchesChanged)
    Q_PROPERTY(bool restoreRecentFolder READ restoreRecentFolder NOTIFY savedChanged)
    Q_PROPERTY(QVariantList bookmarks READ bookmarks NOTIFY workspaceChanged)
    Q_PROPERTY(QVariantMap columns READ columns NOTIFY workspaceChanged)
    Q_PROPERTY(bool restoreSession READ restoreSession NOTIFY workspaceChanged)
    Q_PROPERTY(bool privateMode READ privateMode NOTIFY privacyChanged)
    Q_PROPERTY(QVariantList credentials READ credentials NOTIFY privacyChanged)
    Q_PROPERTY(bool recentEnabled READ recentEnabled NOTIFY savedChanged)
    Q_PROPERTY(bool shellEnabled READ shellEnabled NOTIFY savedChanged)
    Q_PROPERTY(bool trayEnabled READ trayEnabled NOTIFY savedChanged)
    Q_PROPERTY(QString openMode READ openMode NOTIFY savedChanged)
    Q_PROPERTY(bool builtinText READ builtinText NOTIFY savedChanged)
    Q_PROPERTY(bool builtinPdf READ builtinPdf NOTIFY savedChanged)
    Q_PROPERTY(QString archiveOpenMode READ archiveOpenMode NOTIFY savedChanged)
    Q_PROPERTY(bool builtinImages READ builtinImages NOTIFY savedChanged)
    Q_PROPERTY(QString proxyMode READ proxyMode NOTIFY savedChanged)
    Q_PROPERTY(QString proxyAddress READ proxyAddress NOTIFY savedChanged)
    Q_PROPERTY(QString mirrorAddress READ mirrorAddress NOTIFY savedChanged)
    QString m_openMode = QStringLiteral("tabs");
    bool m_builtinText = true;
    bool m_builtinPdf = true;
    QString m_archiveOpenMode = QStringLiteral("browse");
    bool m_builtinImages = true;
    bool m_trayEnabled = true;
    bool m_shellEnabled = true;
    QString m_density = QStringLiteral("standard");
    QString m_savedDensity = QStringLiteral("standard");
    QVariantList m_creationPresets, m_extractionPresets;
    QString m_creationDefault;
    bool persistPresets(bool extract, const QVariantList &presets, const QString &defaultName,
                        const QString &menu);
    QString m_shellMenu;
    bool setPreset(bool extract, const QString &label, const QVariantMap &options);
    QStringList m_savedSearches;
    bool m_recentEnabled = true;
    bool m_restoreSession = false;
    QVariantList m_bookmarks, m_tabs;
    QVariantMap m_columns;
    bool m_restoreRecentFolder = false;
    enum class RecentAction { Open, Visit, Pin, Favorite };
    bool updateRecent(const QString &path, RecentAction action, bool value, QString &folder);
    QString m_theme = QStringLiteral("system");
    QString m_savedTheme = QStringLiteral("system");
    QString m_accentPreset;
    QImage m_wallpaper;
    QString m_wallpaperName;
    QString m_wallpaperSource = QStringLiteral("none");
    QImage m_customThumbnail;
    QFutureWatcher<QImage> *m_renderJob = nullptr;
    bool m_wallpaperDrawing = false;
    void setWallpaperDrawing(bool drawing);
    struct Landscape {
        QImage image;
        int targetWidth;
    };
    // Enough for all four typical desktop images or one 4K landscape.
    QCache<QString, Landscape> m_landscapes{40 * 1024 * 1024};
    int m_cachedWidth = 0;
    void activateWallpaper(const QString &source, const QImage &image);
    quint64 m_wallpaperRequest = 0;
    enum class PictureRequest { Import, Select, Restore, Thumbnail };
    void loadCustomWallpaper(const QString &path, PictureRequest mode);
    bool storeCustomWallpaper(const QByteArray &bytes);
    bool storeWallpaperSource(const QString &source);
    void releaseWallpaperRender();
    bool m_wallpaperFit = false;
    int m_wallpaperVisibility = 35;
    double m_scale = 1;
    double m_savedScale = 1;
    QString m_language = QStringLiteral("auto");
    QString m_error;
    QString m_proxyMode = QStringLiteral("system");
    QString m_proxyAddress;
    QString m_mirrorAddress;
    void applyColorScheme();
    bool writeProfile(const std::function<void(QSettings &)> &update);

  public:
    explicit UiPreferences(QObject *parent = nullptr);
    QString theme() const {
        return m_theme;
    }
    double textScale() const {
        return m_scale;
    }
    bool dark() const;
    QString accentPreset() const {
        return m_accentPreset;
    }
    Q_INVOKABLE bool applyAccentPreset(const QString &preset);
    QImage wallpaper() const {
        return m_wallpaper;
    }
    bool hasWallpaper() const {
        return !m_wallpaper.isNull();
    }
    QString wallpaperName() const {
        return m_wallpaperName;
    }
    QString wallpaperSource() const {
        return m_wallpaperSource;
    }
    QImage customThumbnail() const {
        return m_customThumbnail;
    }
    bool hasCustomWallpaper() const {
        return !m_customThumbnail.isNull();
    }
    Q_INVOKABLE bool selectWallpaper(const QString &source);
    Q_INVOKABLE void requestWallpaper(int width);
    bool wallpaperDrawing() const {
        return m_wallpaperDrawing;
    }
    bool wallpaperPending() const {
        return m_wallpaperSource.startsWith("builtin:") && !m_cachedWidth;
    }
    bool wallpaperFit() const {
        return m_wallpaperFit;
    }
    int wallpaperVisibility() const {
        return m_wallpaperVisibility;
    }
    Q_INVOKABLE bool applyWallpaper(const QString &localPath);
    Q_INVOKABLE bool removeWallpaper();
    Q_INVOKABLE bool applyWallpaperOptions(bool fit, int visibility);
    QString density() const {
        return m_density;
    }
    QString savedDensity() const {
        return m_savedDensity;
    }
    QVariantList bookmarks() const {
        return m_bookmarks;
    }
    QVariantList tabs() const {
        return restoreSession() ? m_tabs : QVariantList{};
    }
    QVariantMap columns() const {
        return m_columns;
    }
    bool restoreSession() const {
        return m_recentEnabled && m_restoreSession && !privateMode();
    }
    bool saveTabs(const QVariantList &tabs);
    Q_INVOKABLE bool setRestoreSession(bool enabled);
    Q_INVOKABLE bool storeColumns(const QVariantMap &value);
    Q_INVOKABLE bool editBookmark(int index, const QString &name, const QVariantMap &place);
    Q_INVOKABLE void copyPath(const QString &path);
    Q_INVOKABLE QStringList extractionLocations(bool recent) const;
    Q_INVOKABLE bool rememberExtractionLocation(const QString &path, bool remove);
    Q_INVOKABLE bool revealPath(const QString &path, bool launch);
    bool privateMode() const;
    QVariantList credentials() const;
    Q_INVOKABLE bool setPrivateMode(bool value);
    Q_INVOKABLE bool setCredentialLinked(const QString &key, bool linked);
    Q_INVOKABLE bool forgetCredential(const QString &key);
    Q_INVOKABLE bool clearSearches();
    bool recentEnabled() const {
        return m_recentEnabled;
    }
    bool shellEnabled() const {
        return m_shellEnabled;
    }
    bool setShellEnabled(bool value);
    bool trayEnabled() const {
        return m_trayEnabled;
    }
    QString openMode() const {
        return m_openMode;
    }
    bool builtinText() const {
        return m_builtinText;
    }
    QString archiveOpenMode() const {
        return m_archiveOpenMode;
    }
    Q_INVOKABLE bool applyArchiveOpenMode(const QString &mode);
    bool builtinImages() const {
        return m_builtinImages;
    }
    bool builtinPdf() const {
        return m_builtinPdf;
    }
    Q_INVOKABLE bool applyEntryOpenMode(const QString &kind, bool builtin);
    QString proxyMode() const {
        return m_proxyMode;
    }
    QString proxyAddress() const {
        return m_proxyAddress;
    }
    QString mirrorAddress() const {
        return m_mirrorAddress;
    }
    Q_INVOKABLE bool applyDetails(const QString &theme, double textScale, const QString &language,
                                  const QString &density, bool recentEnabled, bool trayEnabled,
                                  const QString &openMode);
    Q_INVOKABLE bool applyNetwork(const QString &mode, const QString &proxy, const QString &mirror);
    Q_INVOKABLE bool clearRecentArchives();
    Q_INVOKABLE bool saveDetails(const QString &theme, double textScale, const QString &language,
                                 const QString &density, bool recentEnabled, bool clearRecent,
                                 bool trayEnabled, const QString &openMode);
    QVariantList creationPresets() const {
        return m_creationPresets;
    }
    QVariantList extractionPresets() const {
        return m_extractionPresets;
    }
    Q_INVOKABLE bool setExtractionPreset(const QString &label, const QVariantMap &options);
    QVariantList shellItems() const;
    QString shellMenu() const {
        return m_shellMenu;
    }
    Q_INVOKABLE bool setShellItems(const QStringList &actions);
    Q_PROPERTY(QString creationDefault READ creationDefault NOTIFY creationPresetsChanged)
    QString creationDefault() const {
        return m_creationDefault;
    }
    Q_INVOKABLE bool manageCreationPreset(const QString &action, const QString &label,
                                          const QString &destination);
    Q_INVOKABLE bool setCreationPreset(const QString &label, const QVariantMap &options);
    QStringList savedSearches() const {
        return privateMode() ? QStringList{} : m_savedSearches;
    }
    Q_INVOKABLE bool setSearchSaved(const QString &text, bool saved);
    Q_INVOKABLE QStringList recentArchives() const;
    Q_INVOKABLE void previewDensity(const QString &density);
    bool restoreRecentFolder() const {
        return m_restoreRecentFolder;
    }
    Q_INVOKABLE bool applyRestoreRecentFolder(bool value);
    Q_INVOKABLE QVariantList recentItems() const;
    Q_INVOKABLE bool renameRecent(const QString &oldPath, const QString &path);
    Q_INVOKABLE QString rememberArchive(const QString &path);
    Q_INVOKABLE void rememberFolder(const QString &path, const QString &folder);
    Q_INVOKABLE bool setRecentPinned(const QString &path, bool value);
    Q_INVOKABLE bool setRecentFavorite(const QString &path, bool value);
    Q_INVOKABLE bool saveDetails(const QString &theme, double textScale, const QString &language,
                                 const QString &density, bool recentEnabled, bool clearRecent);
    Q_INVOKABLE bool saveDetails(const QString &theme, double textScale, const QString &language,
                                 const QString &density, bool recentEnabled, bool clearRecent,
                                 bool trayEnabled);
    QString savedTheme() const {
        return m_savedTheme;
    }
    double savedTextScale() const {
        return m_savedScale;
    }
    QString language() const {
        return m_language;
    }
    QString activeLanguage() const;
    QStringList languageIds() const;
    QStringList languageNames() const;
    QStringList languageFonts() const;
    QString error() const {
        return m_error;
    }
    void syncViewerAccent(const QString &preset);
    Q_INVOKABLE void preview(const QString &theme, double textScale);
    Q_INVOKABLE void cancelPreview();
    Q_INVOKABLE bool save(const QString &theme, double textScale, const QString &language);
  signals:
    void privacyChanged();
    void recentChanged();
    void appearanceChanged();
    void accentPresetChanged();
    void wallpaperChanged();
    void wallpaperRenderRequested();
    void wallpaperDrawingChanged();
    void wallpaperOptionsChanged();
    void savedChanged();
    void workspaceChanged();
    void creationPresetsChanged();
    void extractionPresetsChanged();
    void shellItemsChanged();
    void savedSearchesChanged();
    void errorChanged();
};
