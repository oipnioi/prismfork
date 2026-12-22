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
    id = id.remove(QRegularExpression(QStringLiteral("^-+|-+$")));
    if (id.isEmpty() || id == QLatin1String(".") || id == QLatin1String(".."))
        id = QStringLiteral("server");
    return id;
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
    auto* createBtn = new QPushButton(tr("+ New Server"), leftPanel);
    leftLayout->addWidget(createBtn);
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
        const QString cmd = m_commandInput->text().trimmed();
        if (cmd.isEmpty() || !m_process || m_process->state() != QProcess::Running)
            return;
        m_process->write((cmd + QLatin1Char('\n')).toUtf8());
        m_consoleView->appendPlainText(QStringLiteral("> ") + cmd);
        m_commandInput->clear();
    });

    reloadServers();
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

void ServersHubWidget::stopAllServers()
{
    if (m_process && m_process->state() != QProcess::NotRunning) {
        m_process->write("stop\n");
        if (!m_process->waitForFinished(3000)) {
            m_process->kill();
            m_process->waitForFinished(2000);
        }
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
    m_entries.clear();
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

    const QDir root(serversRoot());
    if (!root.exists())
        return;

    for (const QFileInfo& fi : root.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
        QFile f(QDir(fi.absoluteFilePath()).filePath(QStringLiteral("server.json")));
        if (!f.open(QIODevice::ReadOnly))
            continue;
        const QJsonObject obj = QJsonDocument::fromJson(f.readAll()).object();
        LocalServerEntry e;
        e.id = fi.fileName();
        e.name = obj.value(QStringLiteral("name")).toString(e.id);
        e.software = obj.value(QStringLiteral("software")).toString(QStringLiteral("vanilla"));
        e.mcVersion = obj.value(QStringLiteral("mcVersion")).toString();
        e.jarFile = obj.value(QStringLiteral("jarFile")).toString(QStringLiteral("server.jar"));
        e.javaPath = obj.value(QStringLiteral("javaPath")).toString();
        e.ramMb = obj.value(QStringLiteral("ramMb")).toInt(2048);
        e.port = obj.value(QStringLiteral("port")).toInt(25565);
        m_entries.insert(e.id, e);

        auto* item = new QListWidgetItem(QStringLiteral("%1 (%2 %3 :%4)").arg(e.name, e.software, e.mcVersion).arg(e.port), m_serverList);
        item->setData(Qt::UserRole, e.id);
    }
}

void ServersHubWidget::selectServer(const QString& id)
{
    m_selectedId = id;
    if (!m_entries.contains(id)) {
        m_headerLabel->setText(tr("Select or create a local server"));
        updateControls();
        return;
    }
    const auto& e = m_entries[id];
    m_headerLabel->setText(QStringLiteral("%1  (%2 %3)").arg(e.name, e.software, e.mcVersion));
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
        const QString id = sanitizeServerId(nameEdit->text());
        const QString dirPath = serverDir(id);
        QDir().mkpath(dirPath);

        QJsonObject obj;
        obj.insert(QStringLiteral("id"), id);
        obj.insert(QStringLiteral("name"), nameEdit->text().trimmed());
        obj.insert(QStringLiteral("software"), softwareCombo->currentText());
        obj.insert(QStringLiteral("mcVersion"), mcEdit->text().trimmed());
        obj.insert(QStringLiteral("jarFile"), QStringLiteral("server.jar"));
        obj.insert(QStringLiteral("ramMb"), ramSpin->value());
        obj.insert(QStringLiteral("port"), portSpin->value());

        QSaveFile meta(QDir(dirPath).filePath(QStringLiteral("server.json")));
        if (meta.open(QIODevice::WriteOnly)) {
            meta.write(QJsonDocument(obj).toJson(QJsonDocument::Indented));
            meta.commit();
        }
        QSaveFile eula(QDir(dirPath).filePath(QStringLiteral("eula.txt")));
        if (eula.open(QIODevice::WriteOnly)) {
            eula.write("eula=true\n");
            eula.commit();
        }
        const QString jarSrc = jarEdit->text().trimmed();
        if (!jarSrc.isEmpty() && QFileInfo::exists(jarSrc)) {
            QFile::copy(jarSrc, QDir(dirPath).filePath(QStringLiteral("server.jar")));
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
    const QString jarPath = QDir(dirPath).filePath(e.jarFile);
    if (!QFileInfo::exists(jarPath)) {
        QMessageBox::warning(this, tr("Missing server.jar"),
                             tr("Place '%1' inside:\n%2").arg(e.jarFile, dirPath));
        return;
    }

    const QString java = e.javaPath.isEmpty() ? QStringLiteral("java") : e.javaPath;
    auto* proc = new QProcess(this);
    m_process = proc;
    proc->setWorkingDirectory(dirPath);
    proc->setProcessChannelMode(QProcess::MergedChannels);
    setState(tr("Starting"));
    m_consoleView->clear();

    connect(proc, &QProcess::readyReadStandardOutput, this, [this, proc]() {
        const QString text = QString::fromUtf8(proc->readAllStandardOutput());
        m_consoleView->appendPlainText(text.trimmed());
        if (text.contains(QLatin1String("Done (")))
            setState(tr("Online"));
    });
    connect(proc, &QProcess::finished, this, [this, proc](int exitCode, QProcess::ExitStatus status) {
        m_stopTimer->stop();
        setState((status == QProcess::NormalExit && exitCode == 0) ? tr("Stopped") : tr("Crashed"));
        proc->deleteLater();
        updateControls();
    });

    proc->start(java, { QStringLiteral("-Xms512M"), QStringLiteral("-Xmx%1M").arg(e.ramMb),
                        QStringLiteral("-jar"), e.jarFile, QStringLiteral("nogui") });
    updateControls();
}

void ServersHubWidget::stopSelected()
{
    if (!m_process || m_process->state() != QProcess::Running)
        return;
    setState(tr("Stopping"));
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
    if (!m_entries.contains(m_selectedId))
        return;
    const QString dirPath = serverDir(m_selectedId);
    const QString worldName = m_propLevelName->text().trimmed().isEmpty() ? QStringLiteral("world") : m_propLevelName->text().trimmed();
    const QString worldDir = QDir(dirPath).filePath(worldName);
    if (!QDir(worldDir).exists()) {
        QMessageBox::warning(this, tr("Backup Failed"), tr("World folder not found: %1").arg(worldDir));
        return;
    }
    const QString backupsDir = QDir(dirPath).filePath(QStringLiteral("backups"));
    QDir().mkpath(backupsDir);
    const QString zipPath = QDir(backupsDir).filePath(QStringLiteral("%1-%2.zip").arg(worldName).arg(QDateTime::currentSecsSinceEpoch()));
    QFileInfoList files;
    QDirIterator it(worldDir, QDir::Files | QDir::NoSymLinks, QDirIterator::Subdirectories);
    while (it.hasNext()) {
        it.next();
        files.append(it.fileInfo());
    }
    MMCZip::ExportToZipTask task(zipPath, QDir(worldDir), files);
    ProgressDialog dlg(this);
    if (dlg.execWithTask(&task) == QDialog::Accepted) {
        QMessageBox::information(this, tr("Backup Complete"), tr("Saved world backup to:\n%1").arg(zipPath));
    }
}

void ServersHubWidget::joinLocalServer()
{
    if (!m_entries.contains(m_selectedId))
        return;
    const QString instId = m_joinInstanceCombo->currentData().toString();
    auto* insts = APPLICATION->instances();
    if (!insts || instId.isEmpty())
        return;
    if (BaseInstance* inst = insts->getInstanceById(instId)) {
        const auto target = std::make_shared<MinecraftTarget>(
            MinecraftTarget::parse(QStringLiteral("127.0.0.1:%1").arg(m_entries[m_selectedId].port), false));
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
    m_propPort->setValue(props.value(QStringLiteral("server-port"), QString::number(m_entries[id].port)).toInt());
    m_propMaxPlayers->setValue(props.value(QStringLiteral("max-players"), QStringLiteral("20")).toInt());
    m_propGamemode->setCurrentText(props.value(QStringLiteral("gamemode"), QStringLiteral("survival")));
    m_propDifficulty->setCurrentText(props.value(QStringLiteral("difficulty"), QStringLiteral("easy")));
    m_propOnlineMode->setChecked(props.value(QStringLiteral("online-mode"), QStringLiteral("true")) != QLatin1String("false"));
    m_propPvp->setChecked(props.value(QStringLiteral("pvp"), QStringLiteral("true")) != QLatin1String("false"));
    m_propWhitelist->setChecked(props.value(QStringLiteral("white-list"), QStringLiteral("false")) == QLatin1String("true"));
    m_propAllowFlight->setChecked(props.value(QStringLiteral("allow-flight"), QStringLiteral("false")) == QLatin1String("true"));
    m_propViewDistance->setValue(props.value(QStringLiteral("view-distance"), QStringLiteral("10")).toInt());
    m_propLevelName->setText(props.value(QStringLiteral("level-name"), QStringLiteral("world")));
}

void ServersHubWidget::saveProperties()
{
    if (!m_entries.contains(m_selectedId))
        return;
    const QString path = QDir(serverDir(m_selectedId)).filePath(QStringLiteral("server.properties"));
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Text))
        return;
    const QString out = QStringLiteral(
        "motd=%1\nserver-port=%2\nmax-players=%3\ngamemode=%4\ndifficulty=%5\n"
        "online-mode=%6\npvp=%7\nwhite-list=%8\nallow-flight=%9\nview-distance=%10\nlevel-name=%11\n")
                            .arg(m_propMotd->text())
                            .arg(m_propPort->value())
                            .arg(m_propMaxPlayers->value())
                            .arg(m_propGamemode->currentText(), m_propDifficulty->currentText())
                            .arg(m_propOnlineMode->isChecked() ? QStringLiteral("true") : QStringLiteral("false"))
                            .arg(m_propPvp->isChecked() ? QStringLiteral("true") : QStringLiteral("false"))
                            .arg(m_propWhitelist->isChecked() ? QStringLiteral("true") : QStringLiteral("false"))
                            .arg(m_propAllowFlight->isChecked() ? QStringLiteral("true") : QStringLiteral("false"))
                            .arg(m_propViewDistance->value())
                            .arg(m_propLevelName->text().trimmed());
    f.write(out.toUtf8());
    f.commit();
}

void ServersHubWidget::setState(const QString& stateText)
{
    m_stateText = stateText;
    if (m_stateLabel)
        m_stateLabel->setText(stateText);
}

void ServersHubWidget::updateControls()
{
    const bool hasSel = m_entries.contains(m_selectedId);
    const bool running = hasRunningServer();
    m_startBtn->setEnabled(hasSel && !running);
    m_stopBtn->setEnabled(running);
    m_killBtn->setEnabled(running);
    m_backupBtn->setEnabled(hasSel && !running);
    m_joinBtn->setEnabled(hasSel && m_joinInstanceCombo->count() > 0);
    m_copyLanBtn->setEnabled(hasSel);
    m_commandInput->setEnabled(running);
}
