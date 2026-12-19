// SPDX-License-Identifier: GPL-3.0-only
#include "BedrockContentPage.h"

#include <QDir>
#include <QDirIterator>
#include <QDragEnterEvent>
#include <QDropEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QListWidget>
#include <QMessageBox>
#include <QMimeData>
#include <QPushButton>
#include <QTabWidget>
#include <QVBoxLayout>

#include "archive/ExportToZipTask.h"
#include "DesktopServices.h"
#include "FileSystem.h"
#include "MMCZip.h"
#include "bedrock/BedrockInstance.h"
#include "ui/dialogs/ProgressDialog.h"

BedrockContentPage::BedrockContentPage(BedrockInstance* instance, QWidget* parent)
    : QWidget(parent), m_instance(instance)
{
    setAcceptDrops(true);
    auto* root = new QVBoxLayout(this);

    m_tabs = new QTabWidget(this);
    m_worldsList = new QListWidget(this);
    m_resourceList = new QListWidget(this);
    m_behaviorList = new QListWidget(this);
    m_tabs->addTab(m_worldsList, tr("Worlds"));
    m_tabs->addTab(m_resourceList, tr("Resource Packs"));
    m_tabs->addTab(m_behaviorList, tr("Behavior Packs"));
    root->addWidget(m_tabs, 1);

    auto* btnRow = new QHBoxLayout();
    auto* importBtn = new QPushButton(tr("Import .mcworld/.mcpack/.mcaddon..."), this);
    auto* backupBtn = new QPushButton(tr("Backup Selected (.zip)"), this);
    auto* deleteBtn = new QPushButton(tr("Delete Selected"), this);
    auto* refreshBtn = new QPushButton(tr("Refresh"), this);
    auto* openBtn = new QPushButton(tr("Open Folder"), this);
    btnRow->addWidget(importBtn);
    btnRow->addWidget(backupBtn);
    btnRow->addWidget(deleteBtn);
    btnRow->addWidget(refreshBtn);
    btnRow->addStretch(1);
    btnRow->addWidget(openBtn);
    root->addLayout(btnRow);

    connect(refreshBtn, &QPushButton::clicked, this, [this]() { reloadLists(); });

    connect(importBtn, &QPushButton::clicked, this, [this]() {
        if (!m_instance)
            return;
        const QStringList files = QFileDialog::getOpenFileNames(
            this, tr("Import Bedrock Content"), QString(),
            tr("Bedrock Packages (*.mcworld *.mcpack *.mcaddon *.mctemplate);;All Files (*)"));
        const QString base = m_instance->comMojangPath();
        for (const QString& file : files) {
            const QFileInfo fi(file);
            const QString ext = fi.suffix().toLower();
            QString sub = QStringLiteral("resource_packs");
            if (ext == QLatin1String("mcworld") || ext == QLatin1String("mctemplate"))
                sub = QStringLiteral("minecraftWorlds");
            else if (ext == QLatin1String("mcaddon"))
                sub = QStringLiteral("behavior_packs");
            const QString fileName = fi.fileName();
            const QString folderName = ext.isEmpty() ? fileName : fileName.left(fileName.size() - ext.size() - 1);
            const QString dest = QDir(base).filePath(sub + QLatin1Char('/') + folderName);
            QDir().mkpath(dest);
            if (!MMCZip::extractDir(file, dest)) {
                QDir(dest).removeRecursively();
                QMessageBox::warning(this, tr("Import Failed"), tr("Failed to extract '%1'.").arg(fi.fileName()));
            }
        }
        reloadLists();
    });

    connect(backupBtn, &QPushButton::clicked, this, [this]() {
        auto* list = currentList();
        if (!m_instance || !list || !list->currentItem())
            return;
        const QString name = list->currentItem()->text();
        const QString src = QDir(m_instance->comMojangPath()).filePath(currentSubdir() + QLatin1Char('/') + name);
        const QString dst = QFileDialog::getSaveFileName(this, tr("Backup Bedrock Content"), name + QStringLiteral(".zip"),
                                                         tr("Zip Archives (*.zip)"));
        if (!dst.isEmpty()) {
            if (!QDir(src).exists()) {
                QMessageBox::warning(this, tr("Backup Failed"), tr("Source folder does not exist: '%1'.").arg(src));
                return;
            }
            QFileInfoList files;
            QDirIterator it(src, QDir::Files | QDir::NoSymLinks, QDirIterator::Subdirectories);
            while (it.hasNext()) {
                it.next();
                files.append(it.fileInfo());
            }
            if (files.isEmpty()) {
                QMessageBox::warning(this, tr("Backup Failed"), tr("No files found to backup in '%1'.").arg(src));
                return;
            }
            MMCZip::ExportToZipTask zipTask(dst, QDir(src), files);
            ProgressDialog dlg(this);
            if (dlg.execWithTask(&zipTask) != QDialog::Accepted) {
                QMessageBox::warning(this, tr("Backup Failed"), tr("Failed to create zip backup at '%1'.").arg(dst));
            }
        }
    });

    connect(deleteBtn, &QPushButton::clicked, this, [this]() {
        auto* list = currentList();
        if (!m_instance || !list || !list->currentItem())
            return;
        const QString name = list->currentItem()->text();
        if (QMessageBox::question(this, tr("Delete Content"), tr("Delete '%1'?").arg(name)) != QMessageBox::Yes)
            return;
        const QString target = QDir(m_instance->comMojangPath()).filePath(currentSubdir() + QLatin1Char('/') + name);
        QDir(target).removeRecursively();
        reloadLists();
    });

    connect(openBtn, &QPushButton::clicked, this, [this]() {
        if (!m_instance)
            return;
        const QString target = QDir(m_instance->comMojangPath()).filePath(currentSubdir());
        QDir().mkpath(target);
        DesktopServices::openPath(target, true);
    });
}

void BedrockContentPage::openedImpl()
{
    reloadLists();
}

void BedrockContentPage::dragEnterEvent(QDragEnterEvent* event)
{
    if (event->mimeData()->hasUrls())
        event->acceptProposedAction();
}

void BedrockContentPage::dropEvent(QDropEvent* event)
{
    if (!m_instance)
        return;
    const QString base = m_instance->comMojangPath();
    for (const QUrl& url : event->mimeData()->urls()) {
        const QString file = url.toLocalFile();
        const QFileInfo fi(file);
        const QString ext = fi.suffix().toLower();
        if (ext != QLatin1String("mcworld") && ext != QLatin1String("mcpack") && ext != QLatin1String("mcaddon")
            && ext != QLatin1String("mctemplate"))
            continue;
        const QString sub = (ext == QLatin1String("mcworld") || ext == QLatin1String("mctemplate"))
                                ? QStringLiteral("minecraftWorlds")
                                : (ext == QLatin1String("mcaddon") ? QStringLiteral("behavior_packs")
                                                                   : QStringLiteral("resource_packs"));
        const QString fileName = fi.fileName();
        const QString folderName = ext.isEmpty() ? fileName : fileName.left(fileName.size() - ext.size() - 1);
        const QString dest = QDir(base).filePath(sub + QLatin1Char('/') + folderName);
        QDir().mkpath(dest);
        if (!MMCZip::extractDir(file, dest)) {
            QDir(dest).removeRecursively();
            QMessageBox::warning(this, tr("Import Failed"), tr("Failed to extract '%1'.").arg(fi.fileName()));
        }
    }
    reloadLists();
}

void BedrockContentPage::reloadLists()
{
    if (!m_instance)
        return;
    const QString base = m_instance->comMojangPath();
    auto populate = [&base](QListWidget* list, const QString& sub) {
        list->clear();
        const QDir dir(QDir(base).filePath(sub));
        if (!dir.exists())
            return;
        for (const QString& entry : dir.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
            list->addItem(entry);
        }
    };
    populate(m_worldsList, QStringLiteral("minecraftWorlds"));
    populate(m_resourceList, QStringLiteral("resource_packs"));
    populate(m_behaviorList, QStringLiteral("behavior_packs"));
}

QString BedrockContentPage::currentSubdir() const
{
    switch (m_tabs ? m_tabs->currentIndex() : 0) {
        case 1:
            return QStringLiteral("resource_packs");
        case 2:
            return QStringLiteral("behavior_packs");
        default:
            return QStringLiteral("minecraftWorlds");
    }
}

QListWidget* BedrockContentPage::currentList() const
{
    switch (m_tabs ? m_tabs->currentIndex() : 0) {
        case 1:
            return m_resourceList;
        case 2:
            return m_behaviorList;
        default:
            return m_worldsList;
    }
}
