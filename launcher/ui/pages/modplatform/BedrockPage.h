// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QWidget>

#include "bedrock/BedrockVersionList.h"
#include "ui/pages/BasePage.h"

class NewInstanceDialog;
class QCheckBox;
class QComboBox;
class QLabel;
class QPushButton;
class VersionSelectWidget;

class BedrockPage : public QWidget, public BasePage {
    Q_OBJECT

   public:
    explicit BedrockPage(NewInstanceDialog* dialog, QWidget* parent = nullptr);
    ~BedrockPage() override = default;

    QString displayName() const override { return tr("Minecraft Bedrock"); }
    QIcon icon() const override { return QIcon::fromTheme(QStringLiteral("bedrock"), QIcon::fromTheme(QStringLiteral("minecraft"))); }
    QString id() const override { return QStringLiteral("bedrock"); }
    QString helpPage() const override { return {}; }
    bool shouldDisplay() const override { return true; }

    void openedImpl() override;
    void retranslate() override;

   private slots:
    void setSelectedVersion(BaseVersion::Ptr version);
    void refresh();
    void applyFilters();

   private:
    void suggestCurrent();

    NewInstanceDialog* m_dialog = nullptr;
    BedrockVersionList m_versions;
    BedrockVersionPtr m_selectedVersion;
    bool m_initialized = false;

    QLabel* m_infoLabel = nullptr;
    QLabel* m_channelFilterLabel = nullptr;
    QComboBox* m_channelFilterCombo = nullptr;
    QLabel* m_statusFilterLabel = nullptr;
    QComboBox* m_statusFilterCombo = nullptr;
    QLabel* m_packageFilterLabel = nullptr;
    QComboBox* m_packageFilterCombo = nullptr;
    QLabel* m_selectionHintLabel = nullptr;
    QLabel* m_familyLabel = nullptr;
    QLabel* m_modeLabel = nullptr;
    VersionSelectWidget* m_versionList = nullptr;
    QComboBox* m_familyCombo = nullptr;
    QCheckBox* m_uwpCheck = nullptr;
    QCheckBox* m_gdkCheck = nullptr;
    QPushButton* m_refreshBtn = nullptr;
};
