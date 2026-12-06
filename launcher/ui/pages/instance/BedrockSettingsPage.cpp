// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockSettingsPage.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QVBoxLayout>

#include "DesktopServices.h"
#include "MMCZip.h"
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

    m_launchArgsEdit = new QLineEdit(this);
    m_launchArgsEdit->setPlaceholderText(tr("Optional arguments (e.g. -Editor true)"));
    formLayout->addRow(tr("Launch Args:"), m_launchArgsEdit);

    m_envVarsEdit = new QPlainTextEdit(this);
    m_envVarsEdit->setPlaceholderText(QStringLiteral("KEY=VALUE"));
    m_envVarsEdit->setMaximumHeight(90);
    formLayout->addRow(tr("Environment:"), m_envVarsEdit);

    auto* optsRow = new QHBoxLayout();
    m_editorCheck = new QCheckBox(tr("Enable Editor Mode"), this);
    m_consoleCheck = new QCheckBox(tr("Enable Console"), this);
    optsRow->addWidget(m_editorCheck);
    optsRow->addWidget(m_consoleCheck);
    optsRow->addStretch(1);
    formLayout->addRow(tr("Options:"), optsRow);

    auto* toolsRow = new QHBoxLayout();
    m_importContentBtn = new QPushButton(tr("Import .mcpack/.mcworld..."), this);
    m_openDataBtn = new QPushButton(tr("Open com.mojang"), this);
    m_installLoaderBtn = new QPushButton(tr("Install LeviLauncher.dll..."), this);
    toolsRow->addWidget(m_importContentBtn);
    toolsRow->addWidget(m_openDataBtn);
    toolsRow->addWidget(m_installLoaderBtn);
    toolsRow->addStretch(1);
    formLayout->addRow(tr("Content & Tools:"), toolsRow);

    rootLayout->addLayout(formLayout);
    rootLayout->addStretch(1);

    connect(m_scanButton, &QPushButton::clicked, this, &BedrockSettingsPage::scanInstalled);
    connect(m_familyCombo, &QComboBox::editTextChanged, this, &BedrockSettingsPage::updateDetectedPath);
    connect(m_importContentBtn, &QPushButton::clicked, this, &BedrockSettingsPage::importBedrockContent);
    connect(m_openDataBtn, &QPushButton::clicked, this, &BedrockSettingsPage::openComMojangFolder);
    connect(m_installLoaderBtn, &QPushButton::clicked, this, &BedrockSettingsPage::installLeviLoader);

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
    m_launchArgsEdit->setText(m_instance->launchArgs());
    m_envVarsEdit->setPlainText(m_instance->envVars());
    m_editorCheck->setChecked(m_instance->enableEditorMode());
    m_consoleCheck->setChecked(m_instance->enableConsole());
    updateDetectedPath();
}

bool BedrockSettingsPage::apply()
{
    if (!m_instance)
        return true;

    m_instance->setPackageFamilyName(m_familyCombo->currentText().trimmed());
    m_instance->setIsUWP(m_uwpCheck->isChecked());
    m_instance->setIsGDK(m_gdkCheck->isChecked());
    m_instance->setLaunchArgs(m_launchArgsEdit->text().trimmed());
    m_instance->setEnvVars(m_envVarsEdit->toPlainText());
    m_instance->setEnableEditorMode(m_editorCheck->isChecked());
    m_instance->setEnableConsole(m_consoleCheck->isChecked());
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

void BedrockSettingsPage::importBedrockContent()
{
    if (!m_instance)
        return;
    const QString file = QFileDialog::getOpenFileName(
        this, tr("Import Bedrock Content"), QString(),
        tr("Bedrock Packages (*.mcpack *.mcaddon *.mcworld *.mctemplate);;All Files (*)"));
    if (file.isEmpty())
        return;

    const QFileInfo fi(file);
    const QString ext = fi.suffix().toLower();
    const QString root = m_instance->comMojangPath();
    QString subFolder = QStringLiteral("resource_packs");
    if (ext == QLatin1String("mcworld") || ext == QLatin1String("mctemplate"))
        subFolder = QStringLiteral("minecraftWorlds");
    else if (ext == QLatin1String("mcaddon"))
        subFolder = QStringLiteral("behavior_packs");

    const QString targetDir = QDir(root).filePath(QStringLiteral("%1/%2").arg(subFolder, fi.completeBaseName()));
    QDir().mkpath(targetDir);
    if (!MMCZip::extractDir(file, targetDir).has_value()) {
        QMessageBox::warning(this, tr("Import Failed"), tr("Could not extract %1.").arg(fi.fileName()));
        return;
    }
    QMessageBox::information(this, tr("Imported"), tr("Imported %1 into:\n%2").arg(fi.fileName(), targetDir));
}

void BedrockSettingsPage::openComMojangFolder()
{
    if (!m_instance)
        return;
    const QString path = m_instance->comMojangPath();
    QDir().mkpath(path);
    DesktopServices::openPath(path);
}

void BedrockSettingsPage::installLeviLoader()
{
    if (!m_instance || m_instance->installPath().isEmpty()) {
        QMessageBox::warning(this, tr("No Install Path"), tr("Set or scan a valid Bedrock install folder first."));
        return;
    }
    const QString src = QFileDialog::getOpenFileName(this, tr("Select LeviLauncher.dll"), QString(), tr("DLL Files (*.dll)"));
    if (src.isEmpty())
        return;
    const QString dst = QDir(m_instance->installPath()).filePath(QStringLiteral("LeviLauncher.dll"));
    QFile::remove(dst);
    if (!QFile::copy(src, dst)) {
        QMessageBox::warning(this, tr("Install Failed"), tr("Could not copy LeviLauncher.dll to %1.").arg(dst));
        return;
    }
    QMessageBox::information(this, tr("Installed"), tr("Installed LeviLauncher.dll to:\n%1").arg(dst));
}
