// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockPage.h"

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QPushButton>
#include <QSignalBlocker>
#include <QVBoxLayout>

#include "Application.h"
#include "Filter.h"
#include "bedrock/BedrockInstanceCreationTask.h"
#ifdef Q_OS_LINUX
#include "bedrock/LinuxBedrockRuntime.h"
#endif
#include "ui/dialogs/NewInstanceDialog.h"
#include "ui/widgets/VersionListView.h"
#include "ui/widgets/VersionSelectWidget.h"

BedrockPage::BedrockPage(NewInstanceDialog* dialog, QWidget* parent)
    : QWidget(parent), m_dialog(dialog)
{
    auto* rootLayout = new QVBoxLayout(this);

    auto* headerLayout = new QHBoxLayout();
    m_infoLabel = new QLabel(this);
    m_infoLabel->setWordWrap(true);
    m_refreshBtn = new QPushButton(this);
    headerLayout->addWidget(m_infoLabel, 1);
    headerLayout->addWidget(m_refreshBtn);
    rootLayout->addLayout(headerLayout);

    auto* filterLayout = new QHBoxLayout();
    m_channelFilterLabel = new QLabel(this);
    m_channelFilterCombo = new QComboBox(this);
    m_channelFilterCombo->addItem(QString(), QString());
    m_channelFilterCombo->addItem(QString(), QStringLiteral("Release"));
    m_channelFilterCombo->addItem(QString(), QStringLiteral("Preview"));
    m_channelFilterCombo->addItem(QString(), QStringLiteral("Beta"));

    m_statusFilterLabel = new QLabel(this);
    m_statusFilterCombo = new QComboBox(this);
    m_statusFilterCombo->addItem(QString(), QString());
    m_statusFilterCombo->addItem(QString(), QStringLiteral("installed"));
    m_statusFilterCombo->addItem(QString(), QStringLiteral("not_installed"));
#ifndef Q_OS_WIN
    m_statusFilterCombo->setCurrentIndex(1);
#endif

    m_packageFilterLabel = new QLabel(this);
    m_packageFilterCombo = new QComboBox(this);
    m_packageFilterCombo->addItem(QString(), QString());
    m_packageFilterCombo->addItem(QString(), QStringLiteral("(GDK)"));
    m_packageFilterCombo->addItem(QString(), QStringLiteral("(UWP)"));

    filterLayout->addWidget(m_channelFilterLabel);
    filterLayout->addWidget(m_channelFilterCombo);
    filterLayout->addSpacing(8);
    filterLayout->addWidget(m_statusFilterLabel);
    filterLayout->addWidget(m_statusFilterCombo);
    filterLayout->addSpacing(8);
    filterLayout->addWidget(m_packageFilterLabel);
    filterLayout->addWidget(m_packageFilterCombo);
    filterLayout->addStretch(1);
    rootLayout->addLayout(filterLayout);

    m_versionList = new VersionSelectWidget(this);
    m_versionList->setEmptyMode(VersionListView::String);
    rootLayout->addWidget(m_versionList, 1);

    m_selectionHintLabel = new QLabel(this);
    m_selectionHintLabel->setWordWrap(true);
    rootLayout->addWidget(m_selectionHintLabel);

#ifdef Q_OS_LINUX
    {
        auto* rtRow = new QHBoxLayout();
        auto* rtLabel = new QLabel(this);
        auto* rtBtn = new QPushButton(tr("Install / Repair Runtime"), this);
        auto updateRtStatus = [rtLabel]() {
            const bool ready = !LinuxBedrockRuntime::findProtonDir(APPLICATION->dataRoot()).isEmpty();
            rtLabel->setText(ready ? tr("Linux Bedrock Runtime (GDK-Proton): Ready")
                                   : tr("Linux Bedrock Runtime (GDK-Proton): Missing"));
        };
        updateRtStatus();
        connect(rtBtn, &QPushButton::clicked, this, [this, rtBtn, rtLabel, updateRtStatus]() {
            rtBtn->setEnabled(false);
            rtLabel->setText(tr("Installing Linux Bedrock Runtime..."));
            auto task = LinuxBedrockRuntime::createSetupTask(APPLICATION->network().get(), APPLICATION->dataRoot());
            connect(task.get(), &Task::finished, this, [rtBtn, updateRtStatus]() {
                rtBtn->setEnabled(true);
                updateRtStatus();
            });
            task->start();
        });
        rtRow->addWidget(rtLabel, 1);
        rtRow->addWidget(rtBtn);
        rootLayout->addLayout(rtRow);
    }
#endif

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
    connect(m_channelFilterCombo, &QComboBox::currentIndexChanged, this, &BedrockPage::applyFilters);
    connect(m_statusFilterCombo, &QComboBox::currentIndexChanged, this, &BedrockPage::applyFilters);
    connect(m_packageFilterCombo, &QComboBox::currentIndexChanged, this, &BedrockPage::applyFilters);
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
        m_versionList->initialize(APPLICATION->bedrockVersions());
        // Hide raw PackageFamilyName column and present Version | Type | Status | Path cleanly
        if (auto* view = m_versionList->view()) {
            view->setColumnHidden(2, true);
            if (auto* header = view->header(); header && header->count() >= 5) {
                header->moveSection(header->visualIndex(3), 1);
                header->moveSection(header->visualIndex(4), 2);
            }
            m_versionList->setResizeOn(1);
        }
        applyFilters();
        m_initialized = true;
    }
    suggestCurrent();
}

void BedrockPage::retranslate()
{
    m_infoLabel->setText(tr("Create a Minecraft: Bedrock Edition instance from an installed package or download a release/preview build."));
    m_refreshBtn->setText(tr("Refresh"));
    m_channelFilterLabel->setText(tr("Channel:"));
    m_channelFilterCombo->setItemText(0, tr("All"));
    m_channelFilterCombo->setItemText(1, tr("Release"));
    m_channelFilterCombo->setItemText(2, tr("Preview"));
    m_channelFilterCombo->setItemText(3, tr("Beta"));
    m_statusFilterLabel->setText(tr("Status:"));
    m_statusFilterCombo->setItemText(0, tr("All"));
    m_statusFilterCombo->setItemText(1, tr("Installed"));
    m_statusFilterCombo->setItemText(2, tr("Not installed"));
    m_packageFilterLabel->setText(tr("Package:"));
    m_packageFilterCombo->setItemText(0, tr("All"));
    m_packageFilterCombo->setItemText(1, tr("GDK"));
    m_packageFilterCombo->setItemText(2, tr("UWP"));
    m_versionList->setEmptyString(tr("No matching Minecraft Bedrock versions found. You can clear filters or enter a Package Family below."));
    m_familyLabel->setText(tr("Package Family:"));
    m_modeLabel->setText(tr("Launch Mode:"));
    m_uwpCheck->setText(tr("UWP (AppsFolder)"));
    m_gdkCheck->setText(tr("GDK"));
    suggestCurrent();
}

void BedrockPage::applyFilters()
{
    const QString wantedChannel = m_channelFilterCombo->currentData().toString();
    if (wantedChannel.isEmpty()) {
        m_versionList->setFilter(BaseVersionList::TypeRole, [](const QString&) { return true; });
    } else {
        m_versionList->setFilter(BaseVersionList::TypeRole, Filters::equals(wantedChannel));
    }

    const QString wantedStatus = m_statusFilterCombo->currentData().toString();
    const QString wantedPkg = m_packageFilterCombo->currentData().toString();
    m_versionList->setFilter(BaseVersionList::StatusRole, [wantedStatus, wantedPkg](const QString& statusText) {
        if (wantedStatus == QLatin1String("installed") &&
            !statusText.startsWith(tr("Installed"), Qt::CaseInsensitive) &&
            !statusText.startsWith(QLatin1String("Installed"), Qt::CaseInsensitive)) {
            return false;
        }
        if (wantedStatus == QLatin1String("not_installed") &&
            !statusText.startsWith(tr("Not installed"), Qt::CaseInsensitive) &&
            !statusText.startsWith(QLatin1String("Not installed"), Qt::CaseInsensitive)) {
            return false;
        }
        if (!wantedPkg.isEmpty() && !statusText.contains(wantedPkg, Qt::CaseInsensitive)) {
            return false;
        }
        return true;
    });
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
        m_selectionHintLabel->clear();
        m_dialog->setSuggestedPack();
        return;
    }

    QString suggestedName;
    QString installPath;
    BedrockVersionPtr toInstall;
    if (m_selectedVersion && family.compare(m_selectedVersion->packageFamilyName, Qt::CaseInsensitive) == 0) {
        suggestedName = QStringLiteral("Minecraft Bedrock %1").arg(m_selectedVersion->name());
        installPath = m_selectedVersion->installLocation;
        if (!m_selectedVersion->isInstalled)
            toInstall = m_selectedVersion;
    } else if (family.compare(BedrockVersionList::previewFamilyName(), Qt::CaseInsensitive) == 0) {
        suggestedName = tr("Minecraft Bedrock Preview");
    } else {
        suggestedName = tr("Minecraft Bedrock");
    }

    if (toInstall) {
#ifdef Q_OS_WIN
        if (toInstall->isUWP) {
            m_selectionHintLabel->setText(
                tr("Selected %1 (%2, UWP) is not installed. Clicking OK will download and register it (requires Windows Developer Mode).")
                    .arg(toInstall->name(), toInstall->channel));
        } else {
            m_selectionHintLabel->setText(
                tr("Selected %1 (%2, GDK) is not installed. Clicking OK will download the .msixvc installer and install it via Windows AppX.")
                    .arg(toInstall->name(), toInstall->channel));
        }
#else
        m_selectionHintLabel->setText(
            tr("Selected %1 (%2) is not installed. Automatic download/install requires Windows "
               "(Linux: install mcpelauncher-client or Flatpak io.mrarm.mcpelauncher; "
               "macOS: place a pre-extracted GDK folder in bedrock/versions with Wine/MetalSharp).")
                .arg(toInstall->name(), toInstall->channel));
        m_dialog->setSuggestedPack();
        return;
#endif
    } else if (!installPath.isEmpty()) {
        m_selectionHintLabel->setText(tr("Using installed Bedrock folder: %1").arg(installPath));
    } else {
        m_selectionHintLabel->clear();
    }

    auto* task = new BedrockInstanceCreationTask(family, m_uwpCheck->isChecked(), m_gdkCheck->isChecked(), installPath);
    if (toInstall) {
        task->setPackageToInstall(toInstall);
        task->setNetwork(APPLICATION->network());
        task->setDataRoot(APPLICATION->dataRoot());
    }

    m_dialog->setSuggestedPack(suggestedName, task);
    m_dialog->setSuggestedIcon(QStringLiteral("bedrock"));
}
