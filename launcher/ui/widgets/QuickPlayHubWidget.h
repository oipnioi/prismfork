// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QFutureWatcher>
#include <QList>
#include <QWidget>

class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QListWidgetItem;

struct QuickPlayEntry {
    QString instanceId;
    QString instanceName;
    QString worldFolder;
    QString displayName;
    qint64 lastModifiedSecs = 0;
};

class QuickPlayHubWidget : public QWidget {
    Q_OBJECT

   public:
    explicit QuickPlayHubWidget(QWidget* parent = nullptr);
    ~QuickPlayHubWidget() override = default;

    void refreshIfNeeded();
    void refresh();

   private:
    void applyFilter();
    void launchEntry(QListWidgetItem* item);

    bool m_loadedOnce = false;
    QLineEdit* m_searchEdit = nullptr;
    QComboBox* m_filterCombo = nullptr;
    QLabel* m_statusLabel = nullptr;
    QListWidget* m_listWidget = nullptr;
    QList<QuickPlayEntry> m_entries;
    QFutureWatcher<QList<QuickPlayEntry>> m_scanWatcher;
};
