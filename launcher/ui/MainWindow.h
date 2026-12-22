// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2022 Sefa Eyeoglu <contact@scrumplex.net>
 *  Copyright (C) 2023 TheKodeToad <TheKodeToad@proton.me>
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, version 3.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * This file incorporates work covered by the following copyright and
 * permission notice:
 *
 *      Copyright 2013-2021 MultiMC Contributors
 *
 *      Authors: Andrew Okin
 *               Peterix
 *               Orochimarufan <orochimarufan.x3@gmail.com>
 *
 *      Licensed under the Apache License, Version 2.0 (the "License");
 *      you may not use this file except in compliance with the License.
 *      You may obtain a copy of the License at
 *
 *          http://www.apache.org/licenses/LICENSE-2.0
 *
 *      Unless required by applicable law or agreed to in writing, software
 *      distributed under the License is distributed on an "AS IS" BASIS,
 *      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 *      See the License for the specific language governing permissions and
 *      limitations under the License.
 */

#pragma once

#include <memory>

#include <QMainWindow>
#include <QProcess>
#include <QTimer>

#include "BaseInstance.h"
#include "minecraft/auth/MinecraftAccount.h"

class LaunchController;
class NewsChecker;
class ExternalUpdater;
class QToolButton;
class InstanceProxyModel;
class LabeledToolButton;
class QLabel;
class MinecraftLauncher;
class BaseProfilerFactory;
class InstanceView;
class KonamiCode;
class InstanceTask;
class LabeledToolButton;
class QFrame;
class QLineEdit;
class QStackedWidget;
class QComboBox;
class QProgressBar;
class QTabBar;
class QuickPlayHubWidget;
class ServersHubWidget;
class QVBoxLayout;
class PageContainer;
class NewInstanceDialog;

namespace Ui {
class MainWindow;
}
class MainWindow : public QMainWindow {
    Q_OBJECT

   public:
    explicit MainWindow(QWidget* parent = 0);
    ~MainWindow();

    bool eventFilter(QObject* obj, QEvent* ev) override;
    void closeEvent(QCloseEvent* event) override;
    void changeEvent(QEvent* event) override;

    void checkInstancePathForProblems();

    void updatesAllowedChanged(bool allowed);

    void processURLs(QList<QUrl> urls);
    void attachUpdater(ExternalUpdater* updater);
   signals:
    void isClosing();

   protected:
    QMenu* createPopupMenu() override;

   private slots:
    void onCatToggled(bool);

    void onCatChanged(int);

    void updateCatState();

    void on_actionAbout_triggered();

    void on_actionAddInstance_triggered();

    void on_actionREDDIT_triggered();

    void on_actionMATRIX_triggered();

    void on_actionDISCORD_triggered();

    void on_actionCopyInstance_triggered();

    void on_actionChangeInstGroup_triggered();

    void on_actionChangeInstIcon_triggered();

    void on_actionViewLauncherRootFolder_triggered();

    void on_actionViewInstanceFolder_triggered();
    void on_actionViewCentralModsFolder_triggered();

    void on_actionViewIconThemeFolder_triggered();
    void on_actionViewWidgetThemeFolder_triggered();
    void on_actionViewCatPackFolder_triggered();
    void on_actionViewIconsFolder_triggered();
    void on_actionViewLogsFolder_triggered();
    void on_actionViewJavaFolder_triggered();

    void on_actionViewTemplateFolder_triggered();

    void on_actionViewSkinsFolder_triggered();

    void on_actionViewSelectedInstFolder_triggered();

    void refreshInstances();

    void checkForUpdates();

    void on_actionSettings_triggered();

    void on_actionManageSkins_triggered();

    void on_actionManageAccounts_triggered();

    void on_actionReportBug_triggered();

    void on_actionClearMetadata_triggered();

#ifdef Q_OS_MAC
    void on_actionAddToPATH_triggered();
#endif

    void on_actionOpenWiki_triggered();


    void on_actionLaunchInstance_triggered();

    void on_actionKillInstance_triggered();

    void on_actionDeleteInstance_triggered();

    void deleteGroup(QString group);
    void setGroupIcon(QString group);
    void removeGroupIcon(QString group);
    void renameGroup(QString group);
    void undoTrashInstance();

    inline void on_actionExportInstance_triggered() { on_actionExportInstanceZip_triggered(); }
    void on_actionExportInstanceZip_triggered();
    void on_actionExportInstanceMrPack_triggered();
    void on_actionExportInstanceFlamePack_triggered();

    void on_actionRenameInstance_triggered();

    void on_actionEditInstance_triggered();

    void on_actionCreateInstanceShortcut_triggered();

    void taskEnd();

    /**
     * called when an icon is changed in the icon model.
     */
    void iconUpdated(QString);

    void showInstanceContextMenu(const QPoint&);

    void updateMainToolBar();

    void updateLaunchButton();

    void updateThemeMenu();

    void instanceActivated(QModelIndex);

    void instanceChanged(const QModelIndex& current, const QModelIndex& previous);

    void instanceSelectRequest(QString id);

    void instanceDataChanged(const QModelIndex& topLeft, const QModelIndex& bottomRight);

    void selectionBad();

    void startTask(Task* task);

    void defaultAccountChanged();

    void changeActiveAccount();

    void repopulateAccountsMenu();


    void konamiTriggered();

    void globalSettingsClosed();

    void setStatusBarVisibility(bool);

    void lockToolbars(bool);

#ifndef Q_OS_MAC
    void keyReleaseEvent(QKeyEvent* event) override;
#endif

    void refreshCurrentInstance();

   private:
    void retranslateUi();

    void addInstance(const QString& url = QString(), const QMap<QString, QString>& extra_info = {});
    void activateInstance(BaseInstance* instance);
    void setCatBackground(bool enabled);
    void updateInstanceToolIcon(QString new_icon);
    void setSelectedInstanceById(const QString& id);
    void updateStatusCenter();
    void setInstanceActionsEnabled(bool enabled);
    void updateHeroCard();
    void switchMainTab(int tabIndex);
    void openDownloadTab(const QString& url = QString(), const QMap<QString, QString>& extra_info = {});
    void ensureSettingsTab();

    void runModalTask(Task* task);
    void instanceFromInstanceTask(InstanceTask* task);

   private:
    Ui::MainWindow* ui;
    // these are managed by Qt's memory management model!
    InstanceView* view = nullptr;
    InstanceProxyModel* proxymodel = nullptr;
    QWidget* m_navRail = nullptr;
    QToolButton* m_navInstancesBtn = nullptr;
    QToolButton* m_navPlayHubBtn = nullptr;
    QToolButton* m_navServersBtn = nullptr;
    QToolButton* m_navDownloadBtn = nullptr;
    QToolButton* m_navSettingsBtn = nullptr;
    QToolButton* m_navAccountsBtn = nullptr;
    QStackedWidget* m_mainStack = nullptr;
    QWidget* m_downloadTab = nullptr;
    QVBoxLayout* m_downloadLayout = nullptr;
    NewInstanceDialog* m_embeddedNewInst = nullptr;
    bool m_openingDownloadTab = false;
    bool m_creatingEmbeddedNewInst = false;
    bool m_hasPendingDownloadTarget = false;
    QString m_pendingDownloadGroup;
    QString m_pendingDownloadUrl;
    QMap<QString, QString> m_pendingDownloadExtra;
    QWidget* m_settingsTab = nullptr;
    QWidget* m_playHubTab = nullptr;
    QVBoxLayout* m_playHubLayout = nullptr;
    QWidget* m_serversTab = nullptr;
    QVBoxLayout* m_serversLayout = nullptr;
    QuickPlayHubWidget* m_playHubWidget = nullptr;
    ServersHubWidget* m_serversHubWidget = nullptr;
    PageContainer* m_settingsContainer = nullptr;
    QFrame* m_heroCard = nullptr;
    QString m_lastHeroStyleSheet;
    QLabel* m_heroIconLabel = nullptr;
    QLabel* m_heroTitleLabel = nullptr;
    QLabel* m_heroMetaLabel = nullptr;
    QLabel* m_heroEditionChip = nullptr;
    QLabel* m_heroStatusChip = nullptr;
    QToolButton* m_heroLaunchBtn = nullptr;
    QToolButton* m_heroMenuBtn = nullptr;
    QToolButton* m_heroFixBtn = nullptr;
    QToolButton* m_heroFriendsBtn = nullptr;
    QProgressBar* m_heroProgressBar = nullptr;
    QMetaObject::Connection m_heroTaskProgressConn;
    QMetaObject::Connection m_heroTaskFinishedConn;
    QTabBar* m_editionTabs = nullptr;
    QLineEdit* m_instanceSearchEdit = nullptr;
    QComboBox* m_sortModeCombo = nullptr;
    QLabel* m_brandTitle = nullptr;
    QLabel* m_brandBadge = nullptr;
    QToolButton* m_updateAvailableBtn = nullptr;
    QFrame* m_rightInstCard = nullptr;
    QToolButton* m_rightIconBtn = nullptr;
    QLabel* m_rightInstName = nullptr;
    QLabel* m_rightInstSub = nullptr;
    QLabel* m_rightSectionLabel = nullptr;
    QLabel* m_rightPlaytimeLabel = nullptr;
    QLabel* m_rightPlaytimeValue = nullptr;
    QLabel* m_statusLeft = nullptr;
    QLabel* m_statusCenter = nullptr;
    LabeledToolButton* changeIconButton = nullptr;
    LabeledToolButton* renameButton = nullptr;
    QToolButton* helpMenuButton = nullptr;
    KonamiCode* secretEventFilter = nullptr;

    std::shared_ptr<Setting> instanceToolbarSetting = nullptr;

    BaseInstance* m_selectedInstance = nullptr;
    QString m_currentInstIcon;

    // managed by the application object
    Task* m_versionLoadTask = nullptr;
};
