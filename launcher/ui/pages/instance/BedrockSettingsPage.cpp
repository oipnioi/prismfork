// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockSettingsPage.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QVBoxLayout>

#include "bedrock/BedrockInstance.h"
#include "bedrock/BedrockVersionList.h"

BedrockSettingsPage::BedrockSettingsPage(BedrockInstance* instance, QWidget* parent)
    : QWidget(parent), m_instance(instance)
{
    auto* rootLayout = new QVBoxLayout(this);
    auto* formLayout = new QFormLayout();

    m_familyCombo = new QComboBox(this);
    m_familyCombo->setEditable(true);
    m_familyCombo->addItem(BedrockVersionList::releaseFamilyName());
    m_familyCombo->addItem(BedrockVersionList::previewFamilyName());

    m_scanButton = new QPushButton(this);

    auto* familyRow = new QHBoxLayout();
    familyRow->addWidget(m_familyCombo, 1);
    familyRow->addWidget(m_scanButton);

    m_familyLabel = new QLabel(this);
    formLayout->addRow(m_familyLabel, familyRow);

    auto* modeRow = new QVBoxLayout();
    m_uwpCheck = new QCheckBox(this);
    m_gdkCheck = new QCheckBox(this);
    modeRow->addWidget(m_uwpCheck);
    modeRow->addWidget(m_gdkCheck);

    m_modeLabel = new QLabel(this);
    formLayout->addRow(m_modeLabel, modeRow);

    m_pathTitleLabel = new QLabel(this);
    m_installPathLabel = new QLabel(this);
    m_installPathLabel->setWordWrap(true);
    m_installPathLabel->setTextInteractionFlags(Qt::TextSelectableByMouse);
    formLayout->addRow(m_pathTitleLabel, m_installPathLabel);

    rootLayout->addLayout(formLayout);
    rootLayout->addStretch(1);

    connect(m_scanButton, &QPushButton::clicked, this, &BedrockSettingsPage::scanInstalled);
    connect(m_familyCombo, &QComboBox::editTextChanged, this, &BedrockSettingsPage::updateDetectedPath);

    retranslate();
}

void BedrockSettingsPage::openedImpl()
{
    if (!m_instance)
        return;

    scanInstalled();
    m_familyCombo->setCurrentText(m_instance->packageFamilyName());
    m_uwpCheck->setChecked(m_instance->isUWP());
    m_gdkCheck->setChecked(m_instance->isGDK());
    updateDetectedPath();
}

bool BedrockSettingsPage::apply()
{
    if (!m_instance)
        return true;

    m_instance->setPackageFamilyName(m_familyCombo->currentText().trimmed());
    m_instance->setIsUWP(m_uwpCheck->isChecked());
    m_instance->setIsGDK(m_gdkCheck->isChecked());
    m_instance->saveNow();
    return true;
}

void BedrockSettingsPage::retranslate()
{
    m_familyLabel->setText(tr("Package Family:"));
    m_scanButton->setText(tr("Scan Installed"));
    m_modeLabel->setText(tr("Launch Mode:"));
    m_uwpCheck->setText(tr("UWP package (AppsFolder)"));
    m_gdkCheck->setText(tr("GDK package"));
    m_pathTitleLabel->setText(tr("Install Path:"));
    updateDetectedPath();
}

void BedrockSettingsPage::scanInstalled()
{
    const QString currentText = m_familyCombo->currentText();
    m_detectedPaths.clear();

    const auto packages = BedrockVersionList::scanInstalledPackages();
    const QString preferredPath = m_instance ? m_instance->installPath() : QString();
    const bool preferGDK = m_gdkCheck->isChecked() && !m_uwpCheck->isChecked();
    const bool preferUWP = m_uwpCheck->isChecked() && !m_gdkCheck->isChecked();

    for (const auto& pkg : packages) {
        if (!pkg || pkg->packageFamilyName.isEmpty())
            continue;
        const QString key = pkg->packageFamilyName.toLower();
        if (!m_detectedPaths.contains(key)) {
            auto best = BedrockVersionList::selectBestPackage(packages, pkg->packageFamilyName, preferredPath, preferGDK, preferUWP);
            if (best)
                m_detectedPaths.insert(key, best->installLocation);
        }
        if (m_familyCombo->findText(pkg->packageFamilyName, Qt::MatchFixedString) < 0)
            m_familyCombo->addItem(pkg->packageFamilyName);
    }

    m_familyCombo->setCurrentText(currentText);
    updateDetectedPath();
}

void BedrockSettingsPage::updateDetectedPath()
{
    const QString configuredPath = m_instance ? m_instance->installPath().trimmed() : QString();
    const QString familyKey = m_familyCombo->currentText().trimmed().toLower();
    const QString path = !configuredPath.isEmpty() ? configuredPath : m_detectedPaths.value(familyKey);
    if (familyKey.isEmpty() && configuredPath.isEmpty()) {
        m_installPathLabel->setText(tr("No package family configured"));
    } else if (path.isEmpty()) {
        m_installPathLabel->setText(tr("Not detected locally"));
    } else {
        m_installPathLabel->setText(path);
    }
}
