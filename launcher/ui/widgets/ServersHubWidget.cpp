// SPDX-License-Identifier: GPL-3.0-only

#include "ServersHubWidget.h"

#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDateTime>
#include <QDialog>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QFutureWatcher>
#include <QHBoxLayout>
#include <QHostAddress>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QNetworkInterface>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSpinBox>
#include <QSplitter>
#include <QTabWidget>
#include <QTimer>
#include <QVBoxLayout>
#include <QtConcurrent>

#include "Application.h"
#include "BaseInstance.h"
#include "FileSystem.h"
#include "InstanceList.h"
#include "archive/ExportToZipTask.h"
#include "minecraft/launch/MinecraftTarget.h"
#include "ui/dialogs/ProgressDialog.h"

QString ServersHubWidget::sanitizeServerId(const QString& raw)
{
    QString id = raw.trimmed().toLower();
    static const QRegularExpression nonAlnum(QStringLiteral("[^a-z0-9_-]+"));
    id.replace(nonAlnum, QStringLiteral("-"));
    static const QRegularExpression trimDashes(QStringLiteral("^-+|-+$"));
    id.remove(trimDashes);
    if (id.size() > 64)
        id.truncate(64);
    id.remove(trimDashes);
    if (id.isEmpty() || id == QLatin1String(".") || id == QLatin1String(".."))
        id = QStringLiteral("server");
    return id;
}

bool ServersHubWidget::isSafeSingleSegmentName(const QString& name)
{
    if (name.isEmpty() || name.size() > 128 || name == QLatin1String(".") || name == QLatin1String(".."))
        return false;
    if (name.endsWith(QLatin1Char(' ')) || name.endsWith(QLatin1Char('.')))
        return false;
    for (const QChar ch : name) {
        const ushort code = ch.unicode();
        if (code < 0x20 || ch == QLatin1Char('/') || ch == QLatin1Char('\\') || ch == QLatin1Char(':'))
            return false;
    }
    return true;
}

bool ServersHubWidget::isPathStrictlyInsideDir(const QString& rootDir, const QString& candidatePath)
{
    const QString rootCanon = QDir::cleanPath(QFileInfo(rootDir).canonicalFilePath());
    if (rootCanon.isEmpty())
        return false;
    QFileInfo candInfo(candidatePath);
    QString candCanon = candInfo.canonicalFilePath();
    if (candCanon.isEmpty()) {
        const QString parentCanon = QFileInfo(candInfo.dir().absolutePath()).canonicalFilePath();
        if (parentCanon.isEmpty())
            return false;
        candCanon = QDir(parentCanon).filePath(candInfo.fileName());
    }
    candCanon = QDir::cleanPath(candCanon);
#ifdef Q_OS_WIN
    const Qt::CaseSensitivity cs = Qt::CaseInsensitive;
#else
    const Qt::CaseSensitivity cs = Qt::CaseSensitive;
#endif
    const QString prefix = rootCanon.endsWith(QLatin1Char('/')) ? rootCanon : (rootCanon + QLatin1Char('/'));
    return candCanon.startsWith(prefix, cs);
}

bool ServersHubWidget::isAllowedJavaExecutable(const QString& javaPath)
{
    const QString trimmed = javaPath.trimmed();
    if (trimmed.isEmpty() || trimmed == QLatin1String("java") || trimmed == QLatin1String("javaw") ||
        trimmed.compare(QLatin1String("java.exe"), Qt::CaseInsensitive) == 0 ||
        trimmed.compare(QLatin1String("javaw.exe"), Qt::CaseInsensitive) == 0) {
        return true;
    }
    const QFileInfo fi(trimmed);
    if (!fi.exists() || !fi.isFile() || !fi.isExecutable())
        return false;
    static const QRegularExpression javaBinRe(QStringLiteral("^java(w)?(\\.exe)?$"), QRegularExpression::CaseInsensitiveOption);
    return javaBinRe.match(fi.fileName()).hasMatch();
}

QString ServersHubWidget::sanitizePropertyValue(const QString& value)
{
    QString out = value;
    out.remove(QLatin1Char('\r'));
    out.remove(QLatin1Char('\n'));
    out.remove(QLatin1Char('\0'));
    return out;
}

QByteArray ServersHubWidget::mergeServerProperties(const QByteArray& existingBytes, const QMap<QString, QString>& updates)
{
    QMap<QString, QString> remaining;
    for (auto it = updates.cbegin(); it != updates.cend(); ++it) {
        remaining.insert(it.key(), sanitizePropertyValue(it.value()));
    }

    QStringList outLines;
    const QString existingText = QString::fromUtf8(existingBytes);
    if (!existingText.isEmpty()) {
        QStringList lines = existingText.split(QLatin1Char('\n'));
        if (!lines.isEmpty() && lines.last().isEmpty())
            lines.removeLast();
        for (QString line : lines) {
            if (line.endsWith(QLatin1Char('\r')))
                line.chop(1);
            const QString trimmed = line.trimmed();
            if (!trimmed.isEmpty() && !trimmed.startsWith(QLatin1Char('#'))) {
                const int eq = trimmed.indexOf(QLatin1Char('='));
                if (eq > 0) {
                    const QString key = trimmed.left(eq).trimmed();
                    if (remaining.contains(key)) {
                        outLines.append(key + QLatin1Char('=') + remaining.take(key));
                        continue;
                    }
                }
            }
            outLines.append(line);
        }
    }

    for (auto it = remaining.cbegin(); it != remaining.cend(); ++it) {
        outLines.append(it.key() + QLatin1Char('=') + it.value());
    }
    return (outLines.join(QLatin1Char('\n')) + QLatin1Char('\n')).toUtf8();
}

ServersHubWidget::ServersHubWidget(QWidget* parent) : QWidget(parent)
{
    auto* root = new QVBoxLayout(this);
    root->setContentsMargins(12, 12, 12, 10);
    root->setSpacing(8);

    auto* splitter = new QSplitter(Qt::Horizontal, this);

    auto* leftPanel = new QWidget(splitter);
    auto* leftLayout = new QVBoxLayout(leftPanel);
    leftLayout->setContentsMargins(0, 0, 0, 0);
    auto* leftBtnRow = new QHBoxLayout();
    auto* createBtn = new QPushButton(tr("+ New Server"), leftPanel);
    auto* refreshBtn = new QPushButton(tr("Refresh"), leftPanel);
    leftBtnRow->addWidget(createBtn, 1);
    leftBtnRow->addWidget(refreshBtn);
    leftLayout->addLayout(leftBtnRow);
    m_serverList = new QListWidget(leftPanel);
    m_serverList->setAlternatingRowColors(true);
    leftLayout->addWidget(m_serverList, 1);
    splitter->addWidget(leftPanel);

    auto* rightPanel = new QWidget(splitter);
    auto* rightLayout = new QVBoxLayout(rightPanel);
    rightLayout->setContentsMargins(8, 0, 0, 0);

    auto* topBar = new QHBoxLayout();
    m_headerLabel = new QLabel(tr("Select or create a local server"), rightPanel);
    m_headerLabel->setObjectName(QStringLiteral("pfHeroTitle"));
    m_stateLabel = new QLabel(tr("Stopped"), rightPanel);
    m_stateLabel->setObjectName(QStringLiteral("pfHeroStatusChip"));
    topBar->addWidget(m_headerLabel, 1);
    topBar->addWidget(m_stateLabel);
    rightLayout->addLayout(topBar);

    auto* ctrlRow = new QHBoxLayout();
    m_startBtn = new QPushButton(tr("Start"), rightPanel);
    m_stopBtn = new QPushButton(tr("Stop"), rightPanel);
    m_killBtn = new QPushButton(tr("Force Kill"), rightPanel);
    m_backupBtn = new QPushButton(tr("Backup World"), rightPanel);
    ctrlRow->addWidget(m_startBtn);
    ctrlRow->addWidget(m_stopBtn);
    ctrlRow->addWidget(m_killBtn);
    ctrlRow->addWidget(m_backupBtn);
    ctrlRow->addStretch(1);
    rightLayout->addLayout(ctrlRow);

    auto* joinRow = new QHBoxLayout();
    m_joinInstanceCombo = new QComboBox(rightPanel);
    m_joinBtn = new QPushButton(tr("Join 127.0.0.1"), rightPanel);
    m_copyLanBtn = new QPushButton(tr("Copy LAN Address"), rightPanel);
    joinRow->addWidget(new QLabel(tr("Join with:"), rightPanel));
    joinRow->addWidget(m_joinInstanceCombo, 1);
    joinRow->addWidget(m_joinBtn);
    joinRow->addWidget(m_copyLanBtn);
    rightLayout->addLayout(joinRow);

    m_tabs = new QTabWidget(rightPanel);

    auto* consoleTab = new QWidget(m_tabs);
    auto* consoleLayout = new QVBoxLayout(consoleTab);
    m_consoleView = new QPlainTextEdit(consoleTab);
    m_consoleView->setReadOnly(true);
    m_consoleView->setMaximumBlockCount(3000);
    m_commandInput = new QLineEdit(consoleTab);
    m_commandInput->setPlaceholderText(tr("Type server command and press Enter (e.g. whitelist add Steve)..."));
    consoleLayout->addWidget(m_consoleView, 1);
    consoleLayout->addWidget(m_commandInput);
    m_tabs->addTab(consoleTab, tr("Console"));

    auto* propTab = new QWidget(m_tabs);
    auto* propForm = new QFormLayout(propTab);
    m_propMotd = new QLineEdit(propTab);
    m_propPort = new QSpinBox(propTab);
    m_propPort->setRange(1, 65535);
    m_propPort->setValue(25565);
    m_propMaxPlayers = new QSpinBox(propTab);
    m_propMaxPlayers->setRange(1, 1000);
    m_propMaxPlayers->setValue(20);
    m_propGamemode = new QComboBox(propTab);
    m_propGamemode->addItems({ QStringLiteral("survival"), QStringLiteral("creative"), QStringLiteral("adventure"), QStringLiteral("spectator") });
    m_propDifficulty = new QComboBox(propTab);
    m_propDifficulty->addItems({ QStringLiteral("peaceful"), QStringLiteral("easy"), QStringLiteral("normal"), QStringLiteral("hard") });
    m_propOnlineMode = new QCheckBox(tr("Verify Mojang accounts (online-mode)"), propTab);
    m_propOnlineMode->setChecked(true);
    m_onlineWarnLabel = new QLabel(tr("Warning: Disabling online-mode turns off Mojang authentication."), propTab);
    m_onlineWarnLabel->setVisible(false);
    m_propPvp = new QCheckBox(tr("Enable PvP"), propTab);
    m_propWhitelist = new QCheckBox(tr("Enable Whitelist"), propTab);
    m_propAllowFlight = new QCheckBox(tr("Allow Flight"), propTab);
    m_propViewDistance = new QSpinBox(propTab);
    m_propViewDistance->setRange(2, 32);
    m_propViewDistance->setValue(10);
    m_propLevelName = new QLineEdit(propTab);
    auto* savePropsBtn = new QPushButton(tr("Save server.properties"), propTab);

    propForm->addRow(tr("MOTD:"), m_propMotd);
    propForm->addRow(tr("Port:"), m_propPort);
    propForm->addRow(tr("Max Players:"), m_propMaxPlayers);
    propForm->addRow(tr("Gamemode:"), m_propGamemode);
    propForm->addRow(tr("Difficulty:"), m_propDifficulty);
    propForm->addRow(m_propOnlineMode);
    propForm->addRow(m_onlineWarnLabel);
    propForm->addRow(m_propPvp);
    propForm->addRow(m_propWhitelist);
    propForm->addRow(m_propAllowFlight);
    propForm->addRow(tr("View Distance:"), m_propViewDistance);
    propForm->addRow(tr("Level Name:"), m_propLevelName);
    propForm->addRow(savePropsBtn);
    m_tabs->addTab(propTab, tr("server.properties"));

    rightLayout->addWidget(m_tabs, 1);
    splitter->addWidget(rightPanel);
    splitter->setStretchFactor(1, 1);
    root->addWidget(splitter, 1);

    m_stopTimer = new QTimer(this);
    m_stopTimer->setSingleShot(true);
    connect(m_stopTimer, &QTimer::timeout, this, [this]() {
        if (m_process && m_process->state() != QProcess::NotRunning) {
            m_consoleView->appendPlainText(tr("[PrismFork] Stop timed out after 15s; terminating..."));
            m_process->terminate();
        }
    });

    connect(createBtn, &QPushButton::clicked, this, &ServersHubWidget::createServerDialog);
    connect(refreshBtn, &QPushButton::clicked, this, &ServersHubWidget::reloadServers);
    connect(m_serverList, &QListWidget::currentItemChanged, this, [this](QListWidgetItem* cur, QListWidgetItem*) {
        selectServer(cur ? cur->data(Qt::UserRole).toString() : QString());
    });
    connect(m_startBtn, &QPushButton::clicked, this, &ServersHubWidget::startSelected);
    connect(m_stopBtn, &QPushButton::clicked, this, &ServersHubWidget::stopSelected);
    connect(m_killBtn, &QPushButton::clicked, this, &ServersHubWidget::killSelected);
    connect(m_backupBtn, &QPushButton::clicked, this, &ServersHubWidget::backupSelected);
    connect(m_joinBtn, &QPushButton::clicked, this, &ServersHubWidget::joinLocalServer);
    connect(m_copyLanBtn, &QPushButton::clicked, this, &ServersHubWidget::copyLanAddress);
    connect(savePropsBtn, &QPushButton::clicked, this, &ServersHubWidget::saveProperties);
    connect(m_propOnlineMode, &QCheckBox::toggled, m_onlineWarnLabel, [this](bool checked) {
        m_onlineWarnLabel->setVisible(!checked);
    });
    connect(m_commandInput, &QLineEdit::returnPressed, this, [this]() {
        const QString cmd = sanitizePropertyValue(m_commandInput->text()).trimmed();
        if (cmd.isEmpty() || !m_process || m_process->state() != QProcess::Running)
            return;
        m_process->write((cmd + QLatin1Char('\n')).toUtf8());
        m_consoleView->appendPlainText(QStringLiteral("> ") + cmd);
        m_commandInput->clear();
    });

    updateControls();
}

ServersHubWidget::~ServersHubWidget()
{
    stopAllServers();
}

bool ServersHubWidget::hasRunningServer() const
{
    return m_process && m_process->state() != QProcess::NotRunning;
}

QString ServersHubWidget::runningServerName() const
{
    if (!hasRunningServer())
        return {};
    if (m_entries.contains(m_runningServerId))
        return m_entries[m_runningServerId].name;
    return m_runningServerId;
}

void ServersHubWidget::stopAllServers()
{
    if (m_process && m_process->state() != QProcess::NotRunning) {
        m_process->write("stop\n");
        if (!m_process->waitForFinished(10000)) {
            m_process->terminate();
            if (!m_process->waitForFinished(3000)) {
                m_process->kill();
                m_process->waitForFinished(2000);
            }
        }
    }
}

void ServersHubWidget::reloadServersIfNeeded()
{
    if (!m_loadedOnce) {
        m_loadedOnce = true;
        reloadServers();
    }
}

QString ServersHubWidget::serversRoot() const
{
    const QString root = APPLICATION ? APPLICATION->dataRoot() : QDir::currentPath();
    return QDir(root).filePath(QStringLiteral("servers"));
}

QString ServersHubWidget::serverDir(const QString& id) const
{
    return QDir(serversRoot()).filePath(sanitizeServerId(id));
}

void ServersHubWidget::reloadServers()
{
    const QString prevSelected = m_selectedId;
    m_entries.clear();
    m_serverList->blockSignals(true);
    m_serverList->clear();
    m_joinInstanceCombo->clear();

    if (auto* insts = APPLICATION->instances()) {
        for (int i = 0; i < insts->count(); ++i) {
            auto inst = insts->at(i);
            if (!inst || inst->typeName() == QLatin1String("Bedrock"))
                continue;
            m_joinInstanceCombo->addItem(inst->name(), inst->id());
        }
    }

    const QString rootPath = serversRoot();
    const QDir root(rootPath);
    if (!root.exists()) {
        m_serverList->blockSignals(false);
        updateControls();
        return;
    }

    QListWidgetItem* restoreItem = nullptr;
    for (const QFileInfo& fi : root.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot | QDir::NoSymLinks, QDir::Name)) {
        const QString dirPath = fi.absoluteFilePath();
        if (!isPathStrictlyInsideDir(rootPath, dirPath))
            continue;
        const QString metaPath = QDir(dirPath).filePath(QStringLiteral("server.json"));
        if (!isPathStrictlyInsideDir(dirPath, metaPath))
            continue;
        QFile f(metaPath);
        if (!f.open(QIODevice::ReadOnly))
            continue;
        const QJsonObject obj = QJsonDocument::fromJson(f.readAll()).object();
        LocalServerEntry e;
        e.id = fi.fileName();
        e.name = obj.value(QStringLiteral("name")).toString(e.id);
        e.software = obj.value(QStringLiteral("software")).toString(QStringLiteral("vanilla"));
        e.mcVersion = obj.value(QStringLiteral("mcVersion")).toString();
        const QString jarFile = obj.value(QStringLiteral("jarFile")).toString(QStringLiteral("server.jar"));
        e.jarFile = (isSafeSingleSegmentName(jarFile) && jarFile.endsWith(QLatin1String(".jar"), Qt::CaseInsensitive))
                        ? jarFile
                        : QStringLiteral("server.jar");
        const QString javaPath = obj.value(QStringLiteral("javaPath")).toString();
        e.javaPath = isAllowedJavaExecutable(javaPath) ? javaPath.trimmed() : QString();
        e.ramMb = qBound(512, obj.value(QStringLiteral("ramMb")).toInt(2048), 65536);
        e.port = qBound(1, obj.value(QStringLiteral("port")).toInt(25565), 65535);
        m_entries.insert(e.id, e);

        auto* item = new QListWidgetItem(QStringLiteral("%1 (%2 %3 :%4)").arg(e.name, e.software, e.mcVersion).arg(e.port), m_serverList);
        item->setData(Qt::UserRole, e.id);
        if (e.id == prevSelected)
            restoreItem = item;
    }

    m_serverList->blockSignals(false);
    if (restoreItem) {
        m_serverList->setCurrentItem(restoreItem);
        selectServer(prevSelected);
    } else if (!prevSelected.isEmpty()) {
        selectServer(QString());
    } else {
        updateControls();
    }
}

void ServersHubWidget::selectServer(const QString& id)
{
    m_selectedId = id;
    if (!m_entries.contains(id)) {
        m_headerLabel->setText(tr("Select or create a local server"));
        m_stateLabel->setText(hasRunningServer() ? tr("Another server running") : tr("Stopped"));
        updateControls();
        return;
    }
    const auto& e = m_entries[id];
    m_headerLabel->setText(QStringLiteral("%1  (%2 %3)").arg(e.name, e.software, e.mcVersion));
    if (hasRunningServer() && m_runningServerId == id) {
        m_stateLabel->setText(m_stateText);
    } else if (hasRunningServer()) {
        m_stateLabel->setText(tr("Stopped (another running)"));
    } else {
        m_stateLabel->setText(tr("Stopped"));
    }
    loadProperties(id);
    updateControls();
}

void ServersHubWidget::createServerDialog()
{
    QDialog dlg(this);
    dlg.setWindowTitle(tr("Create Local Server"));
    dlg.resize(440, 340);
    auto* form = new QFormLayout(&dlg);
    auto* nameEdit = new QLineEdit(tr("My Server"), &dlg);
    auto* softwareCombo = new QComboBox(&dlg);
    softwareCombo->addItems({ QStringLiteral("vanilla"), QStringLiteral("paper"), QStringLiteral("fabric") });
    auto* mcEdit = new QLineEdit(QStringLiteral("1.21.4"), &dlg);
    auto* portSpin = new QSpinBox(&dlg);
    portSpin->setRange(1, 65535);
    portSpin->setValue(25565);
    auto* ramSpin = new QSpinBox(&dlg);
    ramSpin->setRange(512, 32768);
    ramSpin->setSingleStep(512);
    ramSpin->setValue(2048);
    ramSpin->setSuffix(QStringLiteral(" MB"));
    auto* jarEdit = new QLineEdit(&dlg);
    jarEdit->setPlaceholderText(tr("Optional local server.jar path"));
    auto* eulaCheck = new QCheckBox(tr("I accept the Minecraft EULA (https://aka.ms/MinecraftEULA)"), &dlg);
    auto* createBtn = new QPushButton(tr("Create Server"), &dlg);

    form->addRow(tr("Name:"), nameEdit);
    form->addRow(tr("Software:"), softwareCombo);
    form->addRow(tr("MC Version:"), mcEdit);
    form->addRow(tr("Port:"), portSpin);
    form->addRow(tr("Memory:"), ramSpin);
    form->addRow(tr("Server JAR:"), jarEdit);
    form->addRow(eulaCheck);
    form->addRow(createBtn);

    connect(createBtn, &QPushButton::clicked, &dlg, [&]() {
        if (!eulaCheck->isChecked()) {
            QMessageBox::warning(&dlg, tr("EULA Required"), tr("You must accept the Minecraft EULA before creating a server."));
            return;
        }
        const QString displayName = nameEdit->text().trimmed();
        if (displayName.isEmpty()) {
            QMessageBox::warning(&dlg, tr("Invalid Name"), tr("Please enter a server name."));
            return;
        }
        const QString id = sanitizeServerId(displayName);
        const QString rootPath = serversRoot();
        if (!QDir().mkpath(rootPath)) {
            QMessageBox::warning(&dlg, tr("Create Failed"), tr("Could not create servers directory:\n%1").arg(rootPath));
            return;
        }
        const QString dirPath = serverDir(id);
        if (QDir(dirPath).exists()) {
            QMessageBox::warning(&dlg, tr("Server Already Exists"),
                                 tr("A server folder with id '%1' already exists. Choose a different name.").arg(id));
            return;
        }
        const QString jarSrc = jarEdit->text().trimmed();
        if (!jarSrc.isEmpty()) {
            const QFileInfo srcInfo(jarSrc);
            if (!srcInfo.exists() || !srcInfo.isFile() || !srcInfo.fileName().endsWith(QLatin1String(".jar"), Qt::CaseInsensitive)) {
                QMessageBox::warning(&dlg, tr("Invalid Server JAR"), tr("Please select an existing .jar file."));
                return;
            }
        }
        if (!QDir().mkpath(dirPath) || !isPathStrictlyInsideDir(rootPath, dirPath)) {
            QMessageBox::warning(&dlg, tr("Create Failed"), tr("Could not create server directory:\n%1").arg(dirPath));
            return;
        }

        QJsonObject obj;
        obj.insert(QStringLiteral("id"), id);
        obj.insert(QStringLiteral("name"), displayName);
        obj.insert(QStringLiteral("software"), softwareCombo->currentText());
        obj.insert(QStringLiteral("mcVersion"), mcEdit->text().trimmed());
        obj.insert(QStringLiteral("jarFile"), QStringLiteral("server.jar"));
        obj.insert(QStringLiteral("ramMb"), qBound(512, ramSpin->value(), 65536));
        obj.insert(QStringLiteral("port"), qBound(1, portSpin->value(), 65535));

        QSaveFile meta(QDir(dirPath).filePath(QStringLiteral("server.json")));
        if (!meta.open(QIODevice::WriteOnly) ||
            meta.write(QJsonDocument(obj).toJson(QJsonDocument::Indented)) < 0 || !meta.commit()) {
            QMessageBox::warning(&dlg, tr("Create Failed"), tr("Failed to save server.json."));
            return;
        }
        QSaveFile eula(QDir(dirPath).filePath(QStringLiteral("eula.txt")));
        if (!eula.open(QIODevice::WriteOnly) || eula.write("eula=true\n") < 0 || !eula.commit()) {
            QMessageBox::warning(&dlg, tr("Create Failed"), tr("Failed to save eula.txt."));
            return;
        }
        if (!jarSrc.isEmpty()) {
            const QString jarDst = QDir(dirPath).filePath(QStringLiteral("server.jar"));
            createBtn->setEnabled(false);
            createBtn->setText(tr("Copying JAR..."));
            auto* watcher = new QFutureWatcher<bool>(&dlg);
            connect(watcher, &QFutureWatcher<bool>::finished, &dlg, [&dlg, createBtn, dirPath, watcher]() {
                const bool ok = watcher->result();
                watcher->deleteLater();
                createBtn->setEnabled(true);
                createBtn->setText(tr("Create Server"));
                if (!ok) {
                    QMessageBox::warning(&dlg, tr("JAR Copy Failed"), tr("Failed to copy server.jar into:\n%1").arg(dirPath));
                    return;
                }
                dlg.accept();
            });
            watcher->setFuture(QtConcurrent::run([jarSrc, jarDst]() { return QFile::copy(jarSrc, jarDst); }));
            return;
        }
        dlg.accept();
    });

    if (dlg.exec() == QDialog::Accepted) {
        reloadServers();
    }
}

void ServersHubWidget::startSelected()
{
    if (!m_entries.contains(m_selectedId) || hasRunningServer())
        return;
    const auto& e = m_entries[m_selectedId];
    const QString dirPath = serverDir(e.id);
    if (!isSafeSingleSegmentName(e.jarFile) || !e.jarFile.endsWith(QLatin1String(".jar"), Qt::CaseInsensitive)) {
        QMessageBox::warning(this, tr("Invalid server.jar"), tr("Configured jarFile '%1' is not safe.").arg(e.jarFile));
        return;
    }
    const QString jarPath = QDir(dirPath).filePath(e.jarFile);
    if (!QFileInfo::exists(jarPath) || !isPathStrictlyInsideDir(dirPath, jarPath)) {
        QMessageBox::warning(this, tr("Missing server.jar"),
                             tr("Place '%1' inside:\n%2").arg(e.jarFile, dirPath));
        return;
    }

    const QString java = e.javaPath.isEmpty() ? QStringLiteral("java") : e.javaPath;
    if (!isAllowedJavaExecutable(java)) {
        QMessageBox::warning(this, tr("Invalid Java Executable"),
                             tr("Configured javaPath is not an allowed Java executable:\n%1").arg(java));
        return;
    }

    const int ramMb = qBound(512, e.ramMb, 65536);
    const int xmsMb = qMin(512, ramMb);
    auto* proc = new QProcess(this);
    m_process = proc;
    m_runningServerId = e.id;
    m_consoleLineBuffer.clear();
    proc->setWorkingDirectory(dirPath);
    proc->setProcessChannelMode(QProcess::MergedChannels);
    setState(tr("Starting"));
    m_consoleView->clear();

    connect(proc, &QProcess::readyReadStandardOutput, this, [this, proc]() {
        appendConsoleChunk(QString::fromUtf8(proc->readAllStandardOutput()), false);
    });
    connect(proc, &QProcess::errorOccurred, this, [this, proc](QProcess::ProcessError err) {
        if (err == QProcess::FailedToStart) {
            m_stopTimer->stop();
            m_consoleView->appendPlainText(tr("[PrismFork] Failed to start server process: %1").arg(proc->errorString()));
            if (m_process == proc) {
                m_process = nullptr;
                m_runningServerId.clear();
            }
            setState(tr("Error"));
            proc->deleteLater();
            updateControls();
        }
    });
    connect(proc, &QProcess::finished, this, [this, proc](int exitCode, QProcess::ExitStatus status) {
        m_stopTimer->stop();
        appendConsoleChunk(QString::fromUtf8(proc->readAllStandardOutput()), true);
        if (m_process == proc) {
            m_process = nullptr;
            m_runningServerId.clear();
        }
        setState((status == QProcess::NormalExit && exitCode == 0) ? tr("Stopped") : tr("Crashed"));
        proc->deleteLater();
        updateControls();
    });

    proc->start(java, { QStringLiteral("-Xms%1M").arg(xmsMb), QStringLiteral("-Xmx%1M").arg(ramMb),
                        QStringLiteral("-jar"), e.jarFile, QStringLiteral("nogui") });
    updateControls();
}

void ServersHubWidget::appendConsoleChunk(const QString& chunk, bool flushRemainder)
{
    m_consoleLineBuffer += chunk;
    QStringList lines = m_consoleLineBuffer.split(QLatin1Char('\n'));
    if (!flushRemainder) {
        m_consoleLineBuffer = lines.takeLast();
    } else {
        m_consoleLineBuffer.clear();
    }
    QStringList cleaned;
    cleaned.reserve(lines.size());
    bool sawOnline = false;
    for (QString line : lines) {
        if (line.endsWith(QLatin1Char('\r')))
            line.chop(1);
        if (flushRemainder && line.isEmpty())
            continue;
        if (line.contains(QLatin1String("Done (")))
            sawOnline = true;
        cleaned.append(line);
    }
    if (!cleaned.isEmpty())
        m_consoleView->appendPlainText(cleaned.join(QLatin1Char('\n')));
    if (sawOnline)
        setState(tr("Online"));
}

void ServersHubWidget::stopSelected()
{
    if (!m_process || m_process->state() != QProcess::Running)
        return;
    setState(tr("Stopping"));
    m_consoleView->appendPlainText(tr("[PrismFork] Sending stop command..."));
    m_process->write("stop\n");
    m_stopTimer->start(15000);
}

void ServersHubWidget::killSelected()
{
    if (!m_process || m_process->state() == QProcess::NotRunning)
        return;
    m_stopTimer->stop();
    m_process->kill();
}

void ServersHubWidget::backupSelected()
{
    if (m_backupInProgress || !m_entries.contains(m_selectedId))
        return;
    const QString dirPath = serverDir(m_selectedId);
    const QString worldName = m_propLevelName->text().trimmed().isEmpty() ? QStringLiteral("world") : m_propLevelName->text().trimmed();
    if (!isSafeSingleSegmentName(worldName)) {
        QMessageBox::warning(this, tr("Invalid World Name"), tr("level-name must be a single folder name without path separators."));
        return;
    }
    const QString worldDir = QDir(dirPath).filePath(worldName);
    if (!QDir(worldDir).exists() || !isPathStrictlyInsideDir(dirPath, worldDir)) {
        QMessageBox::warning(this, tr("Backup Failed"), tr("World folder not found inside server directory: %1").arg(worldDir));
        return;
    }
    const QString backupsDir = QDir(dirPath).filePath(QStringLiteral("backups"));
    if (!QDir().mkpath(backupsDir) || !isPathStrictlyInsideDir(dirPath, backupsDir)) {
        QMessageBox::warning(this, tr("Backup Failed"), tr("Could not create backups directory."));
        return;
    }
    const QString zipPath = QDir(backupsDir).filePath(QStringLiteral("%1-%2.zip").arg(worldName).arg(QDateTime::currentSecsSinceEpoch()));
    if (!isPathStrictlyInsideDir(backupsDir, zipPath)) {
        QMessageBox::warning(this, tr("Backup Failed"), tr("Invalid backup output path."));
        return;
    }

    m_backupInProgress = true;
    updateControls();
    auto* watcher = new QFutureWatcher<QFileInfoList>(this);
    connect(watcher, &QFutureWatcher<QFileInfoList>::finished, this, [this, watcher, worldDir, zipPath]() {
        const QFileInfoList files = watcher->result();
        watcher->deleteLater();
        m_backupInProgress = false;
        updateControls();
        if (files.isEmpty()) {
            QMessageBox::warning(this, tr("Backup Failed"), tr("No files found to back up in:\n%1").arg(worldDir));
            return;
        }
        MMCZip::ExportToZipTask task(zipPath, QDir(worldDir), files);
        ProgressDialog dlg(this);
        if (dlg.execWithTask(&task) == QDialog::Accepted) {
            QMessageBox::information(this, tr("Backup Complete"), tr("Saved world backup to:\n%1").arg(zipPath));
        }
    });
    watcher->setFuture(QtConcurrent::run([worldDir]() {
        QFileInfoList files;
        QDirIterator it(worldDir, QDir::Files | QDir::NoSymLinks, QDirIterator::Subdirectories);
        while (it.hasNext()) {
            it.next();
            files.append(it.fileInfo());
        }
        return files;
    }));
}

void ServersHubWidget::joinLocalServer()
{
    if (!m_entries.contains(m_selectedId))
        return;
    const int port = qBound(1, m_entries[m_selectedId].port, 65535);
    const QString instId = m_joinInstanceCombo->currentData().toString();
    auto* insts = APPLICATION->instances();
    if (!insts || instId.isEmpty())
        return;
    if (BaseInstance* inst = insts->getInstanceById(instId)) {
        const auto target = std::make_shared<MinecraftTarget>(
            MinecraftTarget::parse(QStringLiteral("127.0.0.1:%1").arg(port), false));
        APPLICATION->launch(inst, LaunchMode::Normal, target);
    }
}

void ServersHubWidget::copyLanAddress()
{
    if (!m_entries.contains(m_selectedId))
        return;
    QString ip = QStringLiteral("127.0.0.1");
    for (const QHostAddress& addr : QNetworkInterface::allAddresses()) {
        if (addr.protocol() == QAbstractSocket::IPv4Protocol && !addr.isLoopback()) {
            ip = addr.toString();
            break;
        }
    }
    const QString full = QStringLiteral("%1:%2").arg(ip).arg(m_entries[m_selectedId].port);
    QApplication::clipboard()->setText(full);
    QMessageBox::information(this, tr("LAN Address Copied"), full);
}

void ServersHubWidget::loadProperties(const QString& id)
{
    const QString path = QDir(serverDir(id)).filePath(QStringLiteral("server.properties"));
    QFile f(path);
    QMap<QString, QString> props;
    if (f.open(QIODevice::ReadOnly)) {
        while (!f.atEnd()) {
            const QString line = QString::fromUtf8(f.readLine()).trimmed();
            if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
                continue;
            const int eq = line.indexOf(QLatin1Char('='));
            if (eq > 0)
                props.insert(line.left(eq).trimmed(), line.mid(eq + 1).trimmed());
        }
    }
    m_propMotd->setText(props.value(QStringLiteral("motd"), QStringLiteral("A Minecraft Server")));
    m_propPort->setValue(qBound(1, props.value(QStringLiteral("server-port"), QString::number(m_entries[id].port)).toInt(), 65535));
    m_propMaxPlayers->setValue(qBound(1, props.value(QStringLiteral("max-players"), QStringLiteral("20")).toInt(), 1000));
    m_propGamemode->setCurrentText(props.value(QStringLiteral("gamemode"), QStringLiteral("survival")));
    m_propDifficulty->setCurrentText(props.value(QStringLiteral("difficulty"), QStringLiteral("easy")));
    m_propOnlineMode->setChecked(props.value(QStringLiteral("online-mode"), QStringLiteral("true")) != QLatin1String("false"));
    m_onlineWarnLabel->setVisible(!m_propOnlineMode->isChecked());
    m_propPvp->setChecked(props.value(QStringLiteral("pvp"), QStringLiteral("true")) != QLatin1String("false"));
    m_propWhitelist->setChecked(props.value(QStringLiteral("white-list"), QStringLiteral("false")) == QLatin1String("true"));
    m_propAllowFlight->setChecked(props.value(QStringLiteral("allow-flight"), QStringLiteral("false")) == QLatin1String("true"));
    m_propViewDistance->setValue(qBound(2, props.value(QStringLiteral("view-distance"), QStringLiteral("10")).toInt(), 32));
    m_propLevelName->setText(props.value(QStringLiteral("level-name"), QStringLiteral("world")));
}

void ServersHubWidget::saveProperties()
{
    if (!m_entries.contains(m_selectedId))
        return;
    const QString levelName = sanitizePropertyValue(m_propLevelName->text()).trimmed();
    if (!isSafeSingleSegmentName(levelName)) {
        QMessageBox::warning(this, tr("Invalid World Name"), tr("level-name must be a single folder name without path separators."));
        return;
    }
    const QString path = QDir(serverDir(m_selectedId)).filePath(QStringLiteral("server.properties"));
    QByteArray existing;
    QFile readFile(path);
    if (readFile.open(QIODevice::ReadOnly))
        existing = readFile.readAll();
    readFile.close();

    QMap<QString, QString> updates;
    updates.insert(QStringLiteral("motd"), m_propMotd->text());
    updates.insert(QStringLiteral("server-port"), QString::number(m_propPort->value()));
    updates.insert(QStringLiteral("max-players"), QString::number(m_propMaxPlayers->value()));
    updates.insert(QStringLiteral("gamemode"), m_propGamemode->currentText());
    updates.insert(QStringLiteral("difficulty"), m_propDifficulty->currentText());
    updates.insert(QStringLiteral("online-mode"), m_propOnlineMode->isChecked() ? QStringLiteral("true") : QStringLiteral("false"));
    updates.insert(QStringLiteral("pvp"), m_propPvp->isChecked() ? QStringLiteral("true") : QStringLiteral("false"));
    updates.insert(QStringLiteral("white-list"), m_propWhitelist->isChecked() ? QStringLiteral("true") : QStringLiteral("false"));
    updates.insert(QStringLiteral("allow-flight"), m_propAllowFlight->isChecked() ? QStringLiteral("true") : QStringLiteral("false"));
    updates.insert(QStringLiteral("view-distance"), QString::number(m_propViewDistance->value()));
    updates.insert(QStringLiteral("level-name"), levelName);

    const QByteArray merged = mergeServerProperties(existing, updates);
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Text) || f.write(merged) != merged.size() || !f.commit()) {
        QMessageBox::warning(this, tr("Save Failed"), tr("Failed to save server.properties:\n%1").arg(f.errorString()));
        return;
    }
    m_entries[m_selectedId].port = m_propPort->value();
}

void ServersHubWidget::setState(const QString& stateText)
{
    m_stateText = stateText;
    if (m_stateLabel && (!hasRunningServer() || m_selectedId == m_runningServerId))
        m_stateLabel->setText(stateText);
}

void ServersHubWidget::updateControls()
{
    const bool hasSel = m_entries.contains(m_selectedId);
    const bool running = hasRunningServer();
    m_startBtn->setEnabled(hasSel && !running);
    m_stopBtn->setEnabled(running);
    m_killBtn->setEnabled(running);
    m_backupBtn->setEnabled(hasSel && !running && !m_backupInProgress);
    m_joinBtn->setEnabled(hasSel && m_joinInstanceCombo->count() > 0);
    m_copyLanBtn->setEnabled(hasSel);
    m_commandInput->setEnabled(running);
}
