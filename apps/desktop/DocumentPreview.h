#pragma once
#include "EntryViewDocument.h"
#include <QAbstractTableModel>
#include <QJsonArray>
#include <QJsonObject>

// Runs before application or viewer startup. Accepts only a format and a page
// or delimiter number. No file name, URI, archive handle or credentials cross.
int runDocumentWorker(int argc, char **argv);

class DocumentPreview : public QAbstractTableModel {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool pending READ pending NOTIFY changed)
    Q_PROPERTY(QVariantMap result READ result NOTIFY changed)
    Q_PROPERTY(int count READ count NOTIFY filtered)
    Q_PROPERTY(int total READ total NOTIFY changed)
  public:
    using QAbstractTableModel::QAbstractTableModel;
    ~DocumentPreview() override;
    Q_INVOKABLE void open(EntryViewDocument *doc, const QString &source, int option);
    Q_INVOKABLE void cancel();
    Q_INVOKABLE void filter(const QString &query);
    Q_INVOKABLE void copyPath(int index);
    Q_INVOKABLE void toggle(int index);
    Q_INVOKABLE QVariantMap node(int index) const;
    Q_INVOKABLE QString section(int index) const;
    Q_INVOKABLE int sourcePosition(int byteOffset) const;
    QVariantMap result() const {
        return m_result;
    }
    bool pending() const {
        return bool(m_active);
    }
    int count() const {
        return int(m_rows.size());
    }
    int total() const {
        return int(m_records.size());
    }
    int rowCount(const QModelIndex &parent = {}) const override;
    int columnCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
  signals:
    void changed();
    void filtered();
    void imagesChanged();

  private:
    void complete(QJsonObject result);
    void nextImage();
    QPointer<EntryViewDocument> m_doc;
    std::shared_ptr<std::atomic_bool> m_active;
    QByteArray m_input;
    QVariantMap m_result;
    QJsonArray m_records;
    QStringList m_images;
    QHash<int, QString> m_data;
    QSet<int> m_collapsed;
    QList<int> m_rows;
    QString m_query;
    int m_next = 0, m_columns = 0;
    bool m_tree = false;
};

class PdfPageSurface : public QQuickPaintedItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool failed READ failed NOTIFY changed)
  public:
    ~PdfPageSurface() override;
    bool failed() const {
        return m_failed;
    }
    Q_INVOKABLE void request(EntryViewDocument *document, int page);
    void paint(QPainter *painter) override;
  signals:
    void changed();

  private:
    QImage m_image;
    bool m_failed = false;
    std::shared_ptr<std::atomic_bool> m_active;
};
