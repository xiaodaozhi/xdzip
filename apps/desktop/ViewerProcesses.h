#pragma once

#include <QObject>
#include <QPointer>
#include <QVariantMap>
#include <functional>
#include <memory>

class EntryViewDocument;
class QQmlApplicationEngine;
class QQuickWindow;
class QProcess;
class UiPreferences;
class ViewerLink;
class ViewerClient;

// One optional idle process per role, shared by all archive tabs.
class ViewerProcesses final : public QObject {
    Q_OBJECT
  public:
    explicit ViewerProcesses(UiPreferences *settings, const QString &program = {},
                             int idleMs = 120000);
    ~ViewerProcesses() override;
    static ViewerProcesses *instance();
    void prepare();
    void open(EntryViewDocument *document);
    static bool childLaunch(const QStringList &arguments);
    using WindowObserver = std::function<void(EntryViewDocument *, QQuickWindow *)>;
    static int runChild(QQmlApplicationEngine &engine, const WindowObserver &observer = {});
    qint64 processId(bool image) const;
    bool prepared(bool image) const;

  signals:
    void framePresented(EntryViewDocument *document, qint64 pid, bool retained);

  private:
    friend class ViewerLink;
    UiPreferences *m_settings;
    const QString m_program;
    const int m_idleMs;
    ViewerLink *m_text;
    ViewerLink *m_image;
};

// The browser endpoint owns the archive session, private workspaces and all
// write transactions. Viewer requests address a document, never a reader.
class ViewerLink final : public QObject {
  public:
    ViewerLink(ViewerProcesses *manager, bool image);
    ~ViewerLink() override;
    void start(bool warm);
    void open(EntryViewDocument *document);
    void deliver(EntryViewDocument *document, const QString &error = {});
    void written(EntryViewDocument *document, bool save, bool success, const QString &error);
    void command(EntryViewDocument *document, const QString &op);

  private:
    friend class ViewerProcesses;
    struct State;
    std::unique_ptr<State> d;
    void send(const QVariantMap &message);
    void receive(const QVariantMap &message);
    void lost();
    void access(EntryViewDocument *document);
    void appearance();
    void remove(const QString &key);
    void requestPage(EntryViewDocument *document, const QVariantMap &message);
};

// The viewer endpoint owns real documents, editable text, decoded images and
// Qt Quick windows. File content and passwords never travel over this channel.
class ViewerClient final : public QObject {
    friend class EntryViewDocument;

  public:
    explicit ViewerClient(QQmlApplicationEngine &engine, ViewerProcesses::WindowObserver observer);
    ~ViewerClient() override;
    int run();
    void write(EntryViewDocument *document, const QString &target);
    void associated(EntryViewDocument *document);
    void requestPage(EntryViewDocument *document, EntryViewDocument *page, int index);
    void pageDisplayed(EntryViewDocument *document);
    void close(EntryViewDocument *document);

  private:
    struct State;
    std::unique_ptr<State> d;
    void send(const QVariantMap &message);
    void receive(const QVariantMap &message);
    void open(const QVariantMap &message);
};
