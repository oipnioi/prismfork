// SPDX-License-Identifier: GPL-3.0-only

#include "QuickPlayHubWidget.h"

#include <algorithm>
#include <QComboBox>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QPushButton>
#include <QVBoxLayout>
#include <QtConcurrent>

#include "Application.h"
#include "BaseInstance.h"
#include "InstanceList.h"
#include "minecraft/MinecraftInstance.h"

QuickPlayHubWidget::QuickPlayHubWidget(QWidget* parent) : QWidget(parent)
{
    auto* root = new QVBoxLayout(this);
    root->setContentsMargins(16, 14, 16, 10);
    root->setSpacing(10);

    auto* headerRow = new QHBoxLayout();
    auto* title = new QLabel(tr("Play Hub — Jump Back In"), this);
    title->setObjectName(QStringLiteral("pfHeroTitle"));
    headerRow->addWidget(title);
    headerRow->addStretch(1);

    m_filterCombo = new QComboBox(this);
    m_filterCombo->addItem(tr("All Worlds"), QStringLiteral("all"));
    m_filterCombo->addItem(tr("Recent (7 days)"), QStringLiteral("recent7d"));
    headerRow->addWidget(m_filterCombo);

    m_searchEdit = new QLineEdit(this);
    m_searchEdit->setPlaceholderText(tr("Search worlds..."));
    m_searchEdit->setClearButtonEnabled(true);
    m_searchEdit->setMaximumWidth(260);
    headerRow->addWidget(m_searchEdit);

    auto* refreshBtn = new QPushButton(tr("Refresh"), this);
    headerRow->addWidget(refreshBtn);
    root->addLayout(headerRow);

    m_statusLabel = new QLabel(tr("Open Play Hub to scan your Java instances."), this);
    root->addWidget(m_statusLabel);

    m_listWidget = new QListWidget(this);
    m_listWidget->setAlternatingRowColors(true);
    root->addWidget(m_listWidget, 1);

    connect(refreshBtn, &QPushButton::clicked, this, &QuickPlayHubWidget::refresh);
    connect(m_searchEdit, &QLineEdit::textChanged, this, [this](const QString&) { applyFilter(); });
    connect(m_filterCombo, &QComboBox::currentIndexChanged, this, [this](int) { applyFilter(); });
    connect(m_listWidget, &QListWidget::itemActivated, this, &QuickPlayHubWidget::launchEntry);
    connect(m_listWidget, &QListWidget::itemDoubleClicked, this, &QuickPlayHubWidget::launchEntry);

    connect(&m_scanWatcher, &QFutureWatcher<QList<QuickPlayEntry>>::finished, this, [this]() {
        m_entries = m_scanWatcher.result();
        applyFilter();
    });
}

void QuickPlayHubWidget::refreshIfNeeded()
{
    if (!m_loadedOnce) {
        m_loadedOnce = true;
        refresh();
    }
}

void QuickPlayHubWidget::refresh()
{
    if (m_scanWatcher.isRunning())
        return;

    struct ScanTarget {
        QString id;
        QString name;
        QString gameRoot;
    };
    QList<ScanTarget> targets;
    auto* instances = APPLICATION->instances();
    if (!instances)
        return;
    for (int i = 0; i < instances->count(); ++i) {
        auto inst = instances->at(i);
        if (!inst || inst->typeName() == QLatin1String("Bedrock"))
            continue;
        targets.append({ inst->id(), inst->name(), inst->gameRoot() });
    }

    m_statusLabel->setText(tr("Scanning worlds..."));
    auto future = QtConcurrent::run([targets]() {
        QList<QuickPlayEntry> found;
        for (const auto& t : targets) {
            const QDir savesDir(QDir(t.gameRoot).filePath(QStringLiteral("saves")));
            if (!savesDir.exists())
                continue;
            for (const QFileInfo& fi : savesDir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
                const QFileInfo levelDat(QDir(fi.absoluteFilePath()).filePath(QStringLiteral("level.dat")));
                if (!levelDat.exists())
                    continue;
                found.append(QuickPlayEntry{
                    t.id,
                    t.name,
                    fi.fileName(),
                    fi.fileName(),
                    levelDat.lastModified().toSecsSinceEpoch(),
                });
            }
        }
        std::sort(found.begin(), found.end(), [](const QuickPlayEntry& a, const QuickPlayEntry& b) {
            return a.lastModifiedSecs > b.lastModifiedSecs;
        });
        return found;
    });
    m_scanWatcher.setFuture(future);
}

void QuickPlayHubWidget::applyFilter()
{
    m_listWidget->clear();
    const QString query = m_searchEdit->text().trimmed().toLower();
    const bool recentOnly = (m_filterCombo->currentData().toString() == QLatin1String("recent7d"));
    const qint64 cutoffSecs = QDateTime::currentSecsSinceEpoch() - (7LL * 24 * 60 * 60);
    int shown = 0;
    for (int i = 0; i < m_entries.size(); ++i) {
        const auto& e = m_entries[i];
        if (recentOnly && e.lastModifiedSecs < cutoffSecs)
            continue;
        if (!query.isEmpty() && !e.displayName.toLower().contains(query) && !e.instanceName.toLower().contains(query))
            continue;
        auto* item = new QListWidgetItem(QStringLiteral("%1  —  %2").arg(e.displayName, e.instanceName), m_listWidget);
        item->setData(Qt::UserRole, e.instanceId);
        item->setData(Qt::UserRole + 1, e.worldFolder);
        item->setToolTip(tr("Double-click to launch '%1' directly into world '%2'").arg(e.instanceName, e.worldFolder));
        ++shown;
    }
    if (shown == 0) {
        m_statusLabel->setText(m_entries.isEmpty()
                                   ? tr("No singleplayer Java worlds found yet. Launch a Java instance or create a world.")
                                   : tr("No worlds match your search."));
    } else {
        m_statusLabel->setText(tr("Showing %1 world(s). Double-click to launch.").arg(shown));
    }
}

void QuickPlayHubWidget::launchEntry(QListWidgetItem* item)
{
    if (!item)
        return;
    const QString instId = item->data(Qt::UserRole).toString();
    const QString worldFolder = item->data(Qt::UserRole + 1).toString();
    if (worldFolder.isEmpty() || worldFolder == QLatin1String(".") || worldFolder == QLatin1String("..") ||
        worldFolder.contains(QLatin1Char('/')) || worldFolder.contains(QLatin1Char('\\'))) {
        QMessageBox::warning(this, tr("Invalid World"), tr("The selected world folder name is invalid."));
        return;
    }
    auto* instances = APPLICATION->instances();
    if (!instances)
        return;
    BaseInstance* inst = instances->getInstanceById(instId);
    if (!inst)
        return;
    auto target = std::make_shared<MinecraftTarget>();
    target->world = worldFolder;
    APPLICATION->launch(inst, LaunchMode::Normal, target);
}
