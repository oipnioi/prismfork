// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QMap>
#include <QWidget>

#include "ui/pages/BasePage.h"

class BedrockInstance;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QPushButton;
class QSpinBox;

class BedrockSettingsPage : public QWidget, public BasePage {
    Q_OBJECT

   public:
    explicit BedrockSettingsPage(BedrockInstance* instance, QWidget* parent = nullptr);
    ~BedrockSettingsPage() override = default;

    QString id() const override { return QStringLiteral("bedrock_settings"); }
    QString displayName() const override { return tr("Bedrock Settings"); }
    QIcon icon() const override { return QIcon::fromTheme(QStringLiteral("instance-settings")); }
    QString helpPage() const override { return {}; }

    bool apply() override;
    void openedImpl() override;
    void retranslate() override;

   private slots:
    void scanInstalled();
    void updateDetectedPath();
    void importBedrockContent();
    void openComMojangFolder();
    void installLeviLoader();
    void browseInjectorDll();
    void injectNow();

   private:
    BedrockInstance* m_instance = nullptr;
    QComboBox* m_familyCombo = nullptr;
    QCheckBox* m_uwpCheck = nullptr;
    QCheckBox* m_gdkCheck = nullptr;
    QCheckBox* m_editorCheck = nullptr;
    QCheckBox* m_consoleCheck = nullptr;
    QLineEdit* m_launchArgsEdit = nullptr;
    QPlainTextEdit* m_envVarsEdit = nullptr;
    QLineEdit* m_injectorDllEdit = nullptr;
    QCheckBox* m_injectorCustomTargetCheck = nullptr;
    QLineEdit* m_injectorTargetEdit = nullptr;
    QCheckBox* m_injectorAutoCheck = nullptr;
    QSpinBox* m_injectorDelaySpin = nullptr;
    QPushButton* m_injectorBrowseBtn = nullptr;
    QPushButton* m_injectorNowBtn = nullptr;
    QLabel* m_injectorStatusLabel = nullptr;
    QLabel* m_familyLabel = nullptr;
    QLabel* m_modeLabel = nullptr;
    QLabel* m_pathTitleLabel = nullptr;
    QLabel* m_installPathLabel = nullptr;
    QPushButton* m_scanButton = nullptr;
    QPushButton* m_importContentBtn = nullptr;
    QPushButton* m_openDataBtn = nullptr;
    QPushButton* m_installLoaderBtn = nullptr;
    QMap<QString, QString> m_detectedPaths;
};
