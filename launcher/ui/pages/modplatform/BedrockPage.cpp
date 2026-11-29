// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockPage.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QSignalBlocker>
#include <QVBoxLayout>

#include "bedrock/BedrockInstanceCreationTask.h"
#include "ui/dialogs/NewInstanceDialog.h"
#include "ui/widgets/VersionListView.h"
#include "ui/widgets/VersionSelectWidget.h"

BedrockPage::BedrockPage(NewInstanceDialog* dialog, QWidget* parent)
    : QWidget(parent), m_dialog(dialog), m_versions(this)
{
    auto* rootLayout = new QVBoxLayout(this);

    auto* headerLayout = new QHBoxLayout();
    m_infoLabel = new QLabel(this);
    m_infoLabel->setWordWrap(true);
    m_refreshBtn = new QPushButton(this);
    headerLayout->addWidget(m_infoLabel, 1);
    headerLayout->addWidget(m_refreshBtn);
    rootLayout->addLayout(headerLayout);

    m_versionList = new VersionSelectWidget(this);
    m_versionList->setEmptyMode(VersionListView::String);
    rootLayout->addWidget(m_versionList, 1);

    auto* formLayout = new QFormLayout();
    m_familyCombo = new QComboBox(this);
    m_familyCombo->setEditable(true);
    m_familyCombo->addItem(BedrockVersionList::releaseFamilyName());
    m_familyCombo->addItem(BedrockVersionList::previewFamilyName());

    m_familyLabel = new QLabel(this);
    formLayout->addRow(m_familyLabel, m_familyCombo);

    auto* modeRow = new QHBoxLayout();
    m_uwpCheck = new QCheckBox(this);
    m_uwpCheck->setChecked(true);
    m_gdkCheck = new QCheckBox(this);
    modeRow->addWidget(m_uwpCheck);
    modeRow->addWidget(m_gdkCheck);
    modeRow->addStretch(1);

    m_modeLabel = new QLabel(this);
    formLayout->addRow(m_modeLabel, modeRow);
    rootLayout->addLayout(formLayout);

    connect(m_versionList, &VersionSelectWidget::selectedVersionChanged, this, &BedrockPage::setSelectedVersion);
    connect(m_refreshBtn, &QPushButton::clicked, this, &BedrockPage::refresh);
    connect(m_familyCombo, &QComboBox::editTextChanged, this, [this](const QString& text) {
        if (m_selectedVersion && text.trimmed().compare(m_selectedVersion->packageFamilyName, Qt::CaseInsensitive) != 0)
            m_selectedVersion.reset();
        suggestCurrent();
    });
    connect(m_uwpCheck, &QCheckBox::toggled, this, [this](bool) { suggestCurrent(); });
    connect(m_gdkCheck, &QCheckBox::toggled, this, [this](bool) { suggestCurrent(); });

    retranslate();
}

void BedrockPage::openedImpl()
{
    if (!m_initialized) {
        m_versionList->initialize(&m_versions);
        m_initialized = true;
    }
    suggestCurrent();
}

void BedrockPage::retranslate()
{
    m_infoLabel->setText(tr("Create a Minecraft: Bedrock Edition instance from an installed Windows package or package family."));
    m_refreshBtn->setText(tr("Refresh"));
    m_versionList->setEmptyString(tr("No installed Minecraft Bedrock packages detected. You can still select or enter a Package Family below."));
    m_familyLabel->setText(tr("Package Family:"));
    m_modeLabel->setText(tr("Launch Mode:"));
    m_uwpCheck->setText(tr("UWP (AppsFolder)"));
    m_gdkCheck->setText(tr("GDK"));
}

void BedrockPage::setSelectedVersion(BaseVersion::Ptr version)
{
    m_selectedVersion = std::dynamic_pointer_cast<BedrockVersion>(version);
    if (m_selectedVersion) {
        const QSignalBlocker familyBlocker(m_familyCombo);
        const QSignalBlocker uwpBlocker(m_uwpCheck);
        const QSignalBlocker gdkBlocker(m_gdkCheck);
        if (!m_selectedVersion->packageFamilyName.isEmpty())
            m_familyCombo->setCurrentText(m_selectedVersion->packageFamilyName);
        m_gdkCheck->setChecked(m_selectedVersion->isGDK);
        m_uwpCheck->setChecked(m_selectedVersion->isUWP || !m_selectedVersion->isGDK);
    }
    suggestCurrent();
}

void BedrockPage::refresh()
{
    m_versionList->loadList(true);
}

void BedrockPage::suggestCurrent()
{
    if (!isOpened || !m_dialog)
        return;

    const QString family = m_familyCombo->currentText().trimmed();
    if (family.isEmpty()) {
        m_dialog->setSuggestedPack();
        return;
    }

    QString suggestedName;
    QString installPath;
    if (m_selectedVersion && family.compare(m_selectedVersion->packageFamilyName, Qt::CaseInsensitive) == 0) {
        suggestedName = QStringLiteral("Minecraft Bedrock %1").arg(m_selectedVersion->name());
        installPath = m_selectedVersion->installLocation;
    } else if (family.compare(BedrockVersionList::previewFamilyName(), Qt::CaseInsensitive) == 0) {
        suggestedName = tr("Minecraft Bedrock Preview");
    } else {
        suggestedName = tr("Minecraft Bedrock");
    }

    m_dialog->setSuggestedPack(
        suggestedName, new BedrockInstanceCreationTask(family, m_uwpCheck->isChecked(), m_gdkCheck->isChecked(), installPath));
    m_dialog->setSuggestedIcon(QStringLiteral("bedrock"));
}
