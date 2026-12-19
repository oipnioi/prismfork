// SPDX-License-Identifier: GPL-3.0-only

#include "BedrockSettingsPage.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QFutureWatcher>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSpinBox>
#include <QToolButton>
#include <QtConcurrent>
#include <QVBoxLayout>
#ifdef Q_OS_LINUX
#include "Application.h"
#include "bedrock/LinuxBedrockRuntime.h"
#include "ui/dialogs/ProgressDialog.h"
#elif defined(Q_OS_MACOS)
#include <QDir>
#include <QStandardPaths>
#endif

#include "DesktopServices.h"
#include "MMCZip.h"
#include "bedrock/BedrockInjector.h"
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

    m_envVarsEdit = new QPlainTextEdit(this);
    m_envVarsEdit->setPlaceholderText(QStringLiteral("KEY=VALUE"));
    m_envVarsEdit->setMaximumHeight(90);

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
#ifndef Q_OS_WIN
    m_installLoaderBtn->setVisible(false);
#endif
    toolsRow->addStretch(1);
    formLayout->addRow(tr("Content & Tools:"), toolsRow);

    rootLayout->addLayout(formLayout);

    auto* advToggle = new QToolButton(this);
    advToggle->setText(tr("Advanced Args & Environment"));
    advToggle->setCheckable(true);
    advToggle->setChecked(false);
    advToggle->setArrowType(Qt::RightArrow);
    advToggle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    advToggle->setAutoRaise(true);
    rootLayout->addWidget(advToggle);

    auto* advContainer = new QWidget(this);
    auto* advLayout = new QFormLayout(advContainer);
    advLayout->setContentsMargins(16, 0, 0, 0);
    advLayout->addRow(tr("Launch Args:"), m_launchArgsEdit);
    advLayout->addRow(tr("Environment:"), m_envVarsEdit);
    advContainer->setVisible(false);
    rootLayout->addWidget(advContainer);
    connect(advToggle, &QToolButton::toggled, this, [advToggle, advContainer](bool checked) {
        advToggle->setArrowType(checked ? Qt::DownArrow : Qt::RightArrow);
        advContainer->setVisible(checked);
    });

#ifdef Q_OS_LINUX
    {
        auto* rtBox = new QGroupBox(tr("Linux Bedrock Runtime (GDK-Proton / umu / xodus)"), this);
        auto* rtLayout = new QHBoxLayout(rtBox);
        auto* rtStatus = new QLabel(this);
        auto* rtBtn = new QPushButton(tr("Install / Repair"), this);
        auto updateRt = [rtStatus]() {
            const bool ready = !LinuxBedrockRuntime::findProtonDir(APPLICATION->dataRoot()).isEmpty();
            rtStatus->setText(ready ? tr("Status: Ready") : tr("Status: Missing"));
        };
        updateRt();
        connect(rtBtn, &QPushButton::clicked, this, [this, rtBtn, rtStatus, updateRt]() {
            rtBtn->setEnabled(false);
            rtStatus->setText(tr("Status: Installing..."));
            auto task = LinuxBedrockRuntime::createSetupTask(APPLICATION->network(), APPLICATION->dataRoot());
            ProgressDialog dlg(this);
            dlg.execWithTask(task.get());
            rtBtn->setEnabled(true);
            updateRt();
        });
        rtLayout->addWidget(rtStatus, 1);
        rtLayout->addWidget(rtBtn);
        rootLayout->addWidget(rtBox);
    }
#elif defined(Q_OS_MACOS)
    {
        auto* rtBox = new QGroupBox(tr("macOS Bedrock Runtime (MetalSharp / Wine)"), this);
        auto* rtLayout = new QHBoxLayout(rtBox);
        const QString appSupport = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation);
        const QString metalSharpDir = QDir(appSupport).filePath(QStringLiteral("LeviLauncher/Runtimes/MetalSharp"));
        const bool hasMetalSharp = QDir(metalSharpDir).exists();
        auto* rtStatus = new QLabel(hasMetalSharp ? tr("Status: MetalSharp runtime directory found (%1)").arg(metalSharpDir)
                                                  : tr("Status: MetalSharp not found in %1 (Wine/CrossOver fallback may still work)").arg(metalSharpDir),
                                    this);
        rtStatus->setWordWrap(true);
        rtLayout->addWidget(rtStatus, 1);
        rootLayout->addWidget(rtBox);
    }
#endif

    auto* injectorBox = new QGroupBox(tr("Windows DLL Injector"), this);
    auto* injLayout = new QFormLayout(injectorBox);

    auto* dllRow = new QHBoxLayout();
    m_injectorDllEdit = new QLineEdit(this);
    m_injectorDllEdit->setPlaceholderText(tr("Path to .dll"));
    m_injectorBrowseBtn = new QPushButton(tr("Browse..."), this);
    dllRow->addWidget(m_injectorDllEdit, 1);
    dllRow->addWidget(m_injectorBrowseBtn);
    injLayout->addRow(tr("DLL Path:"), dllRow);

    auto* targetRow = new QHBoxLayout();
    m_injectorCustomTargetCheck = new QCheckBox(tr("Custom target process"), this);
    m_injectorTargetEdit = new QLineEdit(this);
    m_injectorTargetEdit->setPlaceholderText(QStringLiteral("Minecraft.Windows.exe"));
    m_injectorTargetEdit->setEnabled(false);
    targetRow->addWidget(m_injectorCustomTargetCheck);
    targetRow->addWidget(m_injectorTargetEdit, 1);
    injLayout->addRow(tr("Target:"), targetRow);

    auto* autoRow = new QHBoxLayout();
    m_injectorAutoCheck = new QCheckBox(tr("Auto-inject on launch"), this);
    m_injectorDelaySpin = new QSpinBox(this);
    m_injectorDelaySpin->setRange(0, 60);
    m_injectorDelaySpin->setSuffix(tr(" s"));
    m_injectorNowBtn = new QPushButton(tr("Inject Now"), this);
    autoRow->addWidget(m_injectorAutoCheck);
    autoRow->addWidget(new QLabel(tr("Delay:"), this));
    autoRow->addWidget(m_injectorDelaySpin);
    autoRow->addStretch(1);
    autoRow->addWidget(m_injectorNowBtn);
    injLayout->addRow(tr("Action:"), autoRow);

    m_injectorStatusLabel = new QLabel(this);
    m_injectorStatusLabel->setWordWrap(true);
    injLayout->addRow(tr("Status:"), m_injectorStatusLabel);

#ifndef Q_OS_WIN
    injectorBox->setVisible(false);
#endif

    rootLayout->addWidget(injectorBox);
    rootLayout->addStretch(1);

    connect(m_scanButton, &QPushButton::clicked, this, &BedrockSettingsPage::scanInstalled);
    connect(m_familyCombo, &QComboBox::editTextChanged, this, &BedrockSettingsPage::updateDetectedPath);
    connect(m_importContentBtn, &QPushButton::clicked, this, &BedrockSettingsPage::importBedrockContent);
    connect(m_openDataBtn, &QPushButton::clicked, this, &BedrockSettingsPage::openComMojangFolder);
    connect(m_installLoaderBtn, &QPushButton::clicked, this, &BedrockSettingsPage::installLeviLoader);
    connect(m_injectorCustomTargetCheck, &QCheckBox::toggled, m_injectorTargetEdit, &QLineEdit::setEnabled);
    connect(m_injectorBrowseBtn, &QPushButton::clicked, this, &BedrockSettingsPage::browseInjectorDll);
    connect(m_injectorNowBtn, &QPushButton::clicked, this, &BedrockSettingsPage::injectNow);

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
    m_injectorDllEdit->setText(m_instance->injectorDllPath());
    m_injectorCustomTargetCheck->setChecked(m_instance->injectorCustomTarget());
    m_injectorTargetEdit->setText(m_instance->injectorTargetProcess());
    m_injectorTargetEdit->setEnabled(m_instance->injectorCustomTarget());
    m_injectorAutoCheck->setChecked(m_instance->injectorAutoEnable());
    m_injectorDelaySpin->setValue(m_instance->injectorDelaySec());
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
    m_instance->setInjectorDllPath(m_injectorDllEdit->text().trimmed());
    m_instance->setInjectorCustomTarget(m_injectorCustomTargetCheck->isChecked());
    m_instance->setInjectorTargetProcess(m_injectorTargetEdit->text().trimmed());
    m_instance->setInjectorAutoEnable(m_injectorAutoCheck->isChecked());
    m_instance->setInjectorDelaySec(m_injectorDelaySpin->value());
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
    const QString configuredFamily = m_instance ? m_instance->packageFamilyName().trimmed().toLower() : QString();
    const QString familyKey = m_familyCombo->currentText().trimmed().toLower();
    const QString path = (!familyKey.isEmpty() && familyKey != configuredFamily)
                             ? m_detectedPaths.value(familyKey)
                             : (!configuredPath.isEmpty() ? configuredPath : m_detectedPaths.value(familyKey));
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
    const QFileInfo srcInfo(src);
    const QFileInfo dstInfo(dst);
    if (srcInfo.exists() && dstInfo.exists()
        && QString::compare(srcInfo.canonicalFilePath(), dstInfo.canonicalFilePath(),
#ifdef Q_OS_WIN
                            Qt::CaseInsensitive
#else
                            Qt::CaseSensitive
#endif
                            ) == 0) {
        QMessageBox::information(this, tr("Already Installed"), tr("LeviLauncher.dll is already installed at:\n%1").arg(dst));
        return;
    }
    const QString tmp = dst + QStringLiteral(".tmp");
    QFile::remove(tmp);
    if (!QFile::copy(src, tmp)) {
        QMessageBox::warning(this, tr("Install Failed"), tr("Could not copy LeviLauncher.dll to %1.").arg(tmp));
        return;
    }
    const QString bak = dst + QStringLiteral(".bak");
    QFile::remove(bak);
    if (dstInfo.exists() && !QFile::rename(dst, bak)) {
        QFile::remove(tmp);
        QMessageBox::warning(this, tr("Install Failed"), tr("Could not replace existing LeviLauncher.dll at %1.").arg(dst));
        return;
    }
    if (!QFile::rename(tmp, dst)) {
        if (QFileInfo::exists(bak))
            QFile::rename(bak, dst);
        QFile::remove(tmp);
        QMessageBox::warning(this, tr("Install Failed"), tr("Could not finalize LeviLauncher.dll at %1.").arg(dst));
        return;
    }
    QFile::remove(bak);
    QMessageBox::information(this, tr("Installed"), tr("Installed LeviLauncher.dll to:\n%1").arg(dst));
}

void BedrockSettingsPage::browseInjectorDll()
{
    const QString path = QFileDialog::getOpenFileName(this, tr("Select DLL to Inject"), QString(), tr("DLL Files (*.dll)"));
    if (!path.isEmpty())
        m_injectorDllEdit->setText(path);
}

void BedrockSettingsPage::injectNow()
{
    const QString dllPath = m_injectorDllEdit->text().trimmed();
    if (dllPath.isEmpty()) {
        m_injectorStatusLabel->setText(tr("Select a DLL file first."));
        return;
    }
    const QString target = m_injectorCustomTargetCheck->isChecked() ? m_injectorTargetEdit->text().trimmed()
                                                                    : QStringLiteral("Minecraft.Windows.exe");
    m_injectorNowBtn->setEnabled(false);
    m_injectorStatusLabel->setText(tr("Granting UWP access and injecting..."));

    struct InjectResult {
        bool ok = false;
        quint32 pid = 0;
        QString error;
    };
    auto* watcher = new QFutureWatcher<InjectResult>(this);
    connect(watcher, &QFutureWatcher<InjectResult>::finished, this, [this, watcher]() {
        watcher->deleteLater();
        m_injectorNowBtn->setEnabled(true);
        const InjectResult res = watcher->result();
        if (res.ok) {
            m_injectorStatusLabel->setText(tr("Injected into PID %1.").arg(res.pid));
        } else {
            m_injectorStatusLabel->setText(res.error);
        }
    });
    const bool isUwpTarget = m_instance && m_instance->isUWP() && !m_injectorCustomTargetCheck->isChecked();
    watcher->setFuture(QtConcurrent::run([dllPath, target, isUwpTarget]() {
        InjectResult res;
        QString aclWarn;
        if (isUwpTarget) {
            QString aclErr;
            if (!BedrockInjector::grantUwpDllAccess(dllPath, &aclErr))
                aclWarn = aclErr;
        }
        res.ok = BedrockInjector::injectDll(target, 0, dllPath, &res.pid, &res.error);
        if (!res.ok && !aclWarn.isEmpty())
            res.error += QStringLiteral(" (UWP ACL warning: %1)").arg(aclWarn);
        return res;
    }));
}
