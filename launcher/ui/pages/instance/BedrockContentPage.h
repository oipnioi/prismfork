// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QWidget>
#include "ui/pages/BasePage.h"

class BedrockInstance;
class QListWidget;
class QTabWidget;

class BedrockContentPage : public QWidget, public BasePage {
    Q_OBJECT

   public:
    explicit BedrockContentPage(BedrockInstance* instance, QWidget* parent = nullptr);
    ~BedrockContentPage() override = default;

    QString id() const override { return QStringLiteral("bedrock_content"); }
    QString displayName() const override { return tr("Worlds & Packs"); }
    QIcon icon() const override { return QIcon::fromTheme(QStringLiteral("folder")); }
    QString helpPage() const override { return {}; }

    void openedImpl() override;

   protected:
    void dragEnterEvent(QDragEnterEvent* event) override;
    void dropEvent(QDropEvent* event) override;

   private:
    void reloadLists();
    QString currentSubdir() const;
    QListWidget* currentList() const;

    BedrockInstance* m_instance = nullptr;
    QTabWidget* m_tabs = nullptr;
    QListWidget* m_worldsList = nullptr;
    QListWidget* m_resourceList = nullptr;
    QListWidget* m_behaviorList = nullptr;
};
