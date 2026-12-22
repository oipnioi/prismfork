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

#include "Application.h"
#include "BuildConfig.h"
#include "FileSystem.h"

#include "MainWindow.h"

#include <QClipboard>
#include <QComboBox>
#include <QPlainTextEdit>
#include <QProgressBar>
#include <QTextEdit>
#ifdef Q_OS_LINUX
#include "bedrock/LinuxBedrockRuntime.h"
#endif
#include "ui_MainWindow.h"

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QUrl>
#include <QUrlQuery>
#include <QVariant>

#include <QAction>
#include <QActionGroup>
#include <QApplication>
#include <QButtonGroup>
#include <QFileDialog>
#include <QFrame>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QInputDialog>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMainWindow>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QPainter>
#include <QPainterPath>
#include <QProgressDialog>
#include <QPushButton>
#include <QShortcut>
#include <QStackedWidget>
#include <QStatusBar>
#include <QStyle>
#include <QTabBar>
#include <QToolBar>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>
#include <QWidgetAction>
#include <memory>

#include <BaseInstance.h>
#include <BuildConfig.h>
#include <DesktopServices.h>
#include <InstanceList.h>
#include <MMCZip.h>
#include <icons/IconList.h>
#include <java/JavaInstallList.h>
#include <java/JavaUtils.h>
#include <launch/LaunchTask.h>
#include <minecraft/MinecraftInstance.h>
#include <minecraft/auth/AccountList.h>
#include <net/ApiDownload.h>
#include <net/NetJob.h>
#include <news/NewsChecker.h>
#include <tools/BaseProfiler.h>
#include <updater/ExternalUpdater.h>
#include <updater/PrismExternalUpdater.h>
#include "InstanceWindow.h"

#include "ui/GuiUtil.h"
#include "ui/ViewLogWindow.h"
#include "ui/dialogs/AboutDialog.h"
#include "ui/dialogs/CopyInstanceDialog.h"
#include "ui/dialogs/CreateShortcutDialog.h"
#include "ui/dialogs/CustomMessageBox.h"
#include "ui/dialogs/ExportInstanceDialog.h"
#include "ui/dialogs/ExportPackDialog.h"
#include "ui/dialogs/IconPickerDialog.h"
#include "ui/dialogs/ImportResourceDialog.h"
#include "ui/dialogs/NewInstanceDialog.h"
#include "ui/dialogs/NewsDialog.h"
#include "ui/dialogs/ProgressDialog.h"
#include "ui/dialogs/skins/SkinManageDialog.h"
#include "ui/instanceview/InstanceDelegate.h"
#include "ui/instanceview/InstanceProxyModel.h"
#include "ui/widgets/QuickPlayHubWidget.h"
#include "ui/widgets/ServersHubWidget.h"
#include "ui/instanceview/InstanceView.h"
#include "ui/pages/BasePage.h"
#include "ui/pages/BasePageProvider.h"
#include "ui/themes/ITheme.h"
#include "ui/themes/ThemeManager.h"
#include "ui/widgets/LabeledToolButton.h"
#include "ui/widgets/PageContainer.h"

#include "minecraft/PackProfile.h"
#include "minecraft/VersionFile.h"
#include "minecraft/WorldList.h"
#include "minecraft/mod/ModFolderModel.h"
#include "minecraft/mod/ResourcePackFolderModel.h"
#include "minecraft/mod/ShaderPackFolderModel.h"
#include "minecraft/mod/TexturePackFolderModel.h"
#include "minecraft/mod/tasks/LocalResourceParse.h"

#include "modplatform/ModIndex.h"
#include "modplatform/flame/FlameAPI.h"
#include "modplatform/flame/FlameModIndex.h"
#include "modplatform/modrinth/ModrinthAPI.h"

#include "KonamiCode.h"

namespace {
void repolishWidget(QWidget* widget)
{
    if (!widget || !widget->style())
        return;
    widget->style()->unpolish(widget);
    widget->style()->polish(widget);
}

enum class PfIcon {
    BrandLogo,
    Library,
    Add,
    Folder,
    Settings,
    Help,
    Update,
    Account,
    Play,
    Stop,
    ChevronDown,
    Edit,
    Group,
    Export,
    Copy,
    Shortcut,
    Trash
};

QIcon makePfIcon(PfIcon kind, const QColor& color = QColor(156, 163, 175))
{
    QPixmap pm(36, 36);
    pm.fill(Qt::transparent);
    pm.setDevicePixelRatio(2.0);
    QPainter p(&pm);
    p.setRenderHint(QPainter::Antialiasing, true);

    QPen pen(color, 1.7, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    p.setPen(pen);
    p.setBrush(Qt::NoBrush);

    switch (kind) {
        case PfIcon::BrandLogo: {
            p.setPen(QPen(QColor(39, 39, 52), 1.2));
            p.setBrush(QColor(16, 16, 22));
            p.drawRoundedRect(QRectF(1.2, 1.2, 15.6, 15.6), 4.0, 4.0);

            QPainterPath leftWing;
            leftWing.moveTo(8.7, 3.0);
            leftWing.lineTo(3.6, 13.5);
            leftWing.lineTo(7.9, 11.8);
            leftWing.lineTo(7.9, 6.4);
            leftWing.closeSubpath();
            p.setPen(Qt::NoPen);
            p.setBrush(QColor(56, 189, 248));
            p.drawPath(leftWing);

            QPainterPath rightWing;
            rightWing.moveTo(9.3, 3.0);
            rightWing.lineTo(14.4, 13.5);
            rightWing.lineTo(10.1, 11.8);
            rightWing.lineTo(10.1, 6.4);
            rightWing.closeSubpath();
            p.setBrush(QColor(16, 185, 129));
            p.drawPath(rightWing);

            QPainterPath core;
            core.moveTo(9.0, 7.6);
            core.lineTo(11.0, 12.6);
            core.lineTo(9.0, 11.5);
            core.lineTo(7.0, 12.6);
            core.closeSubpath();
            p.setBrush(QColor(250, 250, 250));
            p.drawPath(core);
            break;
        }
        case PfIcon::Library: {
            p.drawRoundedRect(QRectF(2.5, 2.5, 5.2, 5.2), 1.3, 1.3);
            p.drawRoundedRect(QRectF(10.3, 2.5, 5.2, 5.2), 1.3, 1.3);
            p.drawRoundedRect(QRectF(2.5, 10.3, 5.2, 5.2), 1.3, 1.3);
            p.drawRoundedRect(QRectF(10.3, 10.3, 5.2, 5.2), 1.3, 1.3);
            break;
        }
        case PfIcon::Add: {
            p.drawLine(QPointF(9, 3.5), QPointF(9, 14.5));
            p.drawLine(QPointF(3.5, 9), QPointF(14.5, 9));
            break;
        }
        case PfIcon::Folder: {
            QPainterPath path;
            path.moveTo(2.5, 5.0);
            path.lineTo(7.2, 5.0);
            path.lineTo(8.7, 6.8);
            path.lineTo(15.5, 6.8);
            path.lineTo(15.5, 14.2);
            path.lineTo(2.5, 14.2);
            path.closeSubpath();
            p.drawPath(path);
            break;
        }
        case PfIcon::Settings: {
            p.drawEllipse(QPointF(9, 9), 2.5, 2.5);
            p.drawEllipse(QPointF(9, 9), 5.6, 5.6);
            break;
        }
        case PfIcon::Help: {
            p.drawEllipse(QPointF(9, 9), 6.2, 6.2);
            p.drawArc(QRectF(7.0, 5.4, 4.0, 3.6), 0, 180 * 16);
            p.drawLine(QPointF(9, 9.0), QPointF(9, 10.4));
            p.drawPoint(QPointF(9, 12.6));
            break;
        }
        case PfIcon::Update: {
            p.drawArc(QRectF(3.0, 3.0, 12.0, 12.0), 30 * 16, 260 * 16);
            p.drawLine(QPointF(14.0, 3.8), QPointF(14.4, 6.8));
            p.drawLine(QPointF(14.4, 6.8), QPointF(11.4, 6.5));
            break;
        }
        case PfIcon::Account: {
            p.drawEllipse(QPointF(9, 6.2), 2.8, 2.8);
            p.drawArc(QRectF(3.8, 10.5, 10.4, 6.5), 0, 180 * 16);
            break;
        }
        case PfIcon::Play: {
            QPainterPath tri;
            tri.moveTo(5.0, 3.4);
            tri.lineTo(14.6, 9.0);
            tri.lineTo(5.0, 14.6);
            tri.closeSubpath();
            p.setPen(Qt::NoPen);
            p.setBrush(color);
            p.drawPath(tri);
            break;
        }
        case PfIcon::Stop: {
            p.setPen(Qt::NoPen);
            p.setBrush(color);
            p.drawRoundedRect(QRectF(4.2, 4.2, 9.6, 9.6), 2.0, 2.0);
            break;
        }
        case PfIcon::ChevronDown: {
            p.drawLine(QPointF(4.8, 7.0), QPointF(9.0, 11.4));
            p.drawLine(QPointF(9.0, 11.4), QPointF(13.2, 7.0));
            break;
        }
        case PfIcon::Edit: {
            p.drawLine(QPointF(3.2, 5.5), QPointF(14.8, 5.5));
            p.drawLine(QPointF(3.2, 12.5), QPointF(14.8, 12.5));
            p.drawEllipse(QPointF(6.5, 5.5), 1.8, 1.8);
            p.drawEllipse(QPointF(11.5, 12.5), 1.8, 1.8);
            break;
        }
        case PfIcon::Group: {
            QPainterPath path;
            path.moveTo(3.0, 9.0);
            path.lineTo(9.0, 3.2);
            path.lineTo(15.0, 9.0);
            path.lineTo(9.0, 14.8);
            path.closeSubpath();
            p.drawPath(path);
            break;
        }
        case PfIcon::Export: {
            p.drawLine(QPointF(9, 11.5), QPointF(9, 3.2));
            p.drawLine(QPointF(5.8, 6.2), QPointF(9, 3.0));
            p.drawLine(QPointF(12.2, 6.2), QPointF(9, 3.0));
            p.drawLine(QPointF(3.5, 11.5), QPointF(3.5, 14.5));
            p.drawLine(QPointF(3.5, 14.5), QPointF(14.5, 14.5));
            p.drawLine(QPointF(14.5, 14.5), QPointF(14.5, 11.5));
            break;
        }
        case PfIcon::Copy: {
            p.drawRoundedRect(QRectF(6.5, 6.5, 8.2, 8.2), 1.5, 1.5);
            p.drawLine(QPointF(4.2, 11.0), QPointF(3.3, 11.0));
            p.drawLine(QPointF(3.3, 11.0), QPointF(3.3, 3.3));
            p.drawLine(QPointF(3.3, 3.3), QPointF(11.0, 3.3));
            p.drawLine(QPointF(11.0, 3.3), QPointF(11.0, 4.2));
            break;
        }
        case PfIcon::Shortcut: {
            p.drawLine(QPointF(7.0, 11.0), QPointF(14.5, 3.5));
            p.drawLine(QPointF(10.0, 3.5), QPointF(14.5, 3.5));
            p.drawLine(QPointF(14.5, 3.5), QPointF(14.5, 8.0));
            p.drawLine(QPointF(13.0, 10.5), QPointF(13.0, 14.5));
            p.drawLine(QPointF(13.0, 14.5), QPointF(3.5, 14.5));
            p.drawLine(QPointF(3.5, 14.5), QPointF(3.5, 5.0));
            p.drawLine(QPointF(3.5, 5.0), QPointF(7.5, 5.0));
            break;
        }
        case PfIcon::Trash: {
            p.drawLine(QPointF(3.5, 5.0), QPointF(14.5, 5.0));
            p.drawLine(QPointF(6.8, 3.0), QPointF(11.2, 3.0));
            p.drawLine(QPointF(4.8, 5.0), QPointF(5.4, 14.5));
            p.drawLine(QPointF(5.4, 14.5), QPointF(12.6, 14.5));
            p.drawLine(QPointF(12.6, 14.5), QPointF(13.2, 5.0));
            break;
        }
    }

    return QIcon(pm);
}
}  // namespace

#include "InstanceCopyTask.h"
#include "InstanceDirUpdate.h"

#include "Json.h"

#include "MMCTime.h"

namespace {
QString profileInUseFilter(const QString& profile, bool used)
{
    if (used) {
        return QObject::tr("%1 (in use)").arg(profile);
    } else {
        return profile;
    }
}
}  // namespace

MainWindow::MainWindow(QWidget* parent) : QMainWindow(parent), ui(new Ui::MainWindow)
{
    ui->setupUi(this);

    setWindowIcon(APPLICATION->logo());
    setWindowTitle(APPLICATION->applicationDisplayName());
#ifndef QT_NO_ACCESSIBILITY
    setAccessibleName(BuildConfig.LAUNCHER_DISPLAYNAME);
#endif

    // instance toolbar stuff (Levi Right-Side Instance Dock)
    {
        connect(ui->instanceToolBar, &QToolBar::orientationChanged,
                [this](Qt::Orientation) { ui->instanceToolBar->setOrientation(Qt::Vertical); });

        ui->instanceToolBar->setMinimumWidth(212);
        ui->instanceToolBar->setMaximumWidth(212);
        ui->instanceToolBar->setMovable(false);
        ui->instanceToolBar->setFloatable(false);

        // Hero Card owns Launch/Kill; keep Launch/Kill in context menu and shortcuts, not duplicated in the right dock.
        ui->instanceToolBar->removeAction(ui->actionLaunchInstance);
        ui->instanceToolBar->removeAction(ui->actionKillInstance);
        if (!ui->instanceToolBar->actions().isEmpty() && ui->instanceToolBar->actions().first()->isSeparator())
            ui->instanceToolBar->removeAction(ui->instanceToolBar->actions().first());

        ui->actionEditInstance->setIcon(makePfIcon(PfIcon::Edit));
        ui->actionChangeInstGroup->setIcon(makePfIcon(PfIcon::Group));
        ui->actionViewSelectedInstFolder->setIcon(makePfIcon(PfIcon::Folder));
        ui->actionExportInstance->setIcon(makePfIcon(PfIcon::Export));
        ui->actionCopyInstance->setIcon(makePfIcon(PfIcon::Copy));
        ui->actionCreateInstanceShortcut->setIcon(makePfIcon(PfIcon::Shortcut));
        ui->actionDeleteInstance->setIcon(makePfIcon(PfIcon::Trash, QColor(248, 113, 113)));

        m_rightInstCard = new QFrame(this);
        m_rightInstCard->setObjectName(QStringLiteral("pfRightInstCard"));
        m_rightInstCard->setFrameShape(QFrame::NoFrame);
        auto* cardLayout = new QHBoxLayout(m_rightInstCard);
        cardLayout->setContentsMargins(8, 8, 8, 8);
        cardLayout->setSpacing(8);

        m_rightIconBtn = new QToolButton(m_rightInstCard);
        m_rightIconBtn->setObjectName(QStringLiteral("pfRightIconBtn"));
        m_rightIconBtn->setFixedSize(34, 34);
        m_rightIconBtn->setIconSize(QSize(26, 26));
        m_rightIconBtn->setToolTip(tr("Change icon"));
        connect(m_rightIconBtn, &QToolButton::clicked, this, &MainWindow::on_actionChangeInstIcon_triggered);
        cardLayout->addWidget(m_rightIconBtn);

        auto* cardTextCol = new QVBoxLayout();
        cardTextCol->setContentsMargins(0, 0, 0, 0);
        cardTextCol->setSpacing(1);

        m_rightInstName = new QLabel(tr("No instance"), m_rightInstCard);
        m_rightInstName->setObjectName(QStringLiteral("pfRightInstName"));
        m_rightInstName->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        cardTextCol->addWidget(m_rightInstName);

        m_rightInstSub = new QLabel(BuildConfig.LAUNCHER_DISPLAYNAME.toUpper(), m_rightInstCard);
        m_rightInstSub->setObjectName(QStringLiteral("pfRightInstSub"));
        m_rightInstSub->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        cardTextCol->addWidget(m_rightInstSub);

        cardLayout->addLayout(cardTextCol, 1);
        ui->instanceToolBar->insertWidgetBefore(ui->actionEditInstance, m_rightInstCard);

        m_rightSectionLabel = new QLabel(tr("INSTANCE ACTIONS"), this);
        m_rightSectionLabel->setObjectName(QStringLiteral("pfRightSectionLabel"));
        ui->instanceToolBar->insertWidgetBefore(ui->actionEditInstance, m_rightSectionLabel);

        // restore the instance toolbar settings
        auto const setting_name = QString("WideBarVisibility_%1").arg(ui->instanceToolBar->objectName());
        instanceToolbarSetting = APPLICATION->settings()->getOrRegisterSetting(setting_name);

        ui->instanceToolBar->setVisibilityState(QByteArray::fromBase64(instanceToolbarSetting->get().toString().toUtf8()));

        if (auto* deleteBtn = ui->instanceToolBar->widgetForAction(ui->actionDeleteInstance)) {
            deleteBtn->setProperty("danger", true);
            repolishWidget(deleteBtn);
        }

        auto* dockSpacer = new QWidget(this);
        dockSpacer->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding);
        ui->instanceToolBar->addWidget(dockSpacer);

        auto* footerWidget = new QWidget(this);
        footerWidget->setObjectName(QStringLiteral("pfRightFooter"));
        auto* footerLayout = new QHBoxLayout(footerWidget);
        footerLayout->setContentsMargins(4, 6, 4, 2);
        footerLayout->setSpacing(6);

        m_rightPlaytimeLabel = new QLabel(tr("Playtime"), footerWidget);
        m_rightPlaytimeLabel->setObjectName(QStringLiteral("pfRightFooterLabel"));
        footerLayout->addWidget(m_rightPlaytimeLabel);
        footerLayout->addStretch(1);

        m_rightPlaytimeValue = new QLabel(QStringLiteral("0s"), footerWidget);
        m_rightPlaytimeValue->setObjectName(QStringLiteral("pfRightFooterValue"));
        footerLayout->addWidget(m_rightPlaytimeValue);
        ui->instanceToolBar->addWidget(footerWidget);

        ui->instanceToolBar->addContextMenuAction(ui->instanceToolBar->toggleViewAction());
        ui->instanceToolBar->addContextMenuAction(ui->actionToggleStatusBar);
    }

    // set the menu for folders, help, accounts, and export; then rebuild minimal PrismFork top header
    {
        ui->actionFoldersButton->setMenu(ui->foldersMenu);

        ui->actionHelpButton->setMenu(new QMenu(this));
        ui->actionHelpButton->menu()->addActions(ui->helpMenu->actions());
        ui->actionHelpButton->menu()->removeAction(ui->actionMoreNews);
        helpMenuButton = nullptr;

        auto exportInstanceMenu = new QMenu(this);
        exportInstanceMenu->addAction(ui->actionExportInstanceZip);
        exportInstanceMenu->addAction(ui->actionExportInstanceMrPack);
        exportInstanceMenu->addAction(ui->actionExportInstanceFlamePack);
        ui->actionExportInstance->setMenu(exportInstanceMenu);

        ui->mainToolBar->clear();
        ui->mainToolBar->setMovable(false);
        ui->mainToolBar->setFloatable(false);
        ui->mainToolBar->setContextMenuPolicy(Qt::PreventContextMenu);

        auto* brandWidget = new QWidget(this);
        brandWidget->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Preferred);
        auto* brandLayout = new QHBoxLayout(brandWidget);
        brandLayout->setContentsMargins(0, 0, 6, 0);
        brandLayout->setSpacing(8);

        auto* brandIcon = new QLabel(brandWidget);
        brandIcon->setPixmap(makePfIcon(PfIcon::BrandLogo).pixmap(20, 20));
        brandLayout->addWidget(brandIcon);

        m_brandTitle = new QLabel(BuildConfig.LAUNCHER_DISPLAYNAME, brandWidget);
        m_brandTitle->setObjectName(QStringLiteral("pfBrandTitle"));
        brandLayout->addWidget(m_brandTitle);

        m_brandBadge = new QLabel(tr("UNIFIED EDITION"), brandWidget);
        m_brandBadge->setObjectName(QStringLiteral("pfBrandBadge"));
        brandLayout->addWidget(m_brandBadge);
        ui->mainToolBar->addWidget(brandWidget);

        auto* topSpacer = new QWidget(this);
        topSpacer->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
        ui->mainToolBar->addWidget(topSpacer);

        m_updateAvailableBtn = new QToolButton(this);
        m_updateAvailableBtn->setObjectName(QStringLiteral("pfUpdateBtn"));
        m_updateAvailableBtn->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
        m_updateAvailableBtn->setIcon(makePfIcon(PfIcon::Update, QColor(52, 211, 153)));
        m_updateAvailableBtn->setVisible(false);
        connect(m_updateAvailableBtn, &QToolButton::clicked, this, [this] {
            if (auto* prismUpdater = qobject_cast<PrismExternalUpdater*>(APPLICATION->updater())) {
                prismUpdater->showAvailableUpdateDialog();
            } else {
                checkForUpdates();
            }
        });
        ui->mainToolBar->addWidget(m_updateAvailableBtn);

        auto* topCreateBtn = new QToolButton(this);
        topCreateBtn->setObjectName(QStringLiteral("pfTopCreateBtn"));
        topCreateBtn->setText(tr("+ Create / Download"));
        topCreateBtn->setToolButtonStyle(Qt::ToolButtonTextOnly);
        connect(topCreateBtn, &QToolButton::clicked, ui->actionAddInstance, &QAction::trigger);
        ui->mainToolBar->addWidget(topCreateBtn);

        ui->mainToolBar->addAction(ui->actionAccountsButton);
        if (auto* accountMenuButton = dynamic_cast<QToolButton*>(ui->mainToolBar->widgetForAction(ui->actionAccountsButton))) {
            accountMenuButton->setPopupMode(QToolButton::InstantPopup);
            accountMenuButton->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
        }
    }

    // hide, disable and show stuff
    {
        ui->actionReportBug->setVisible(!BuildConfig.BUG_TRACKER_URL.isEmpty());
        ui->actionMATRIX->setVisible(!BuildConfig.MATRIX_URL.isEmpty());
        ui->actionDISCORD->setVisible(!BuildConfig.DISCORD_URL.isEmpty());
        ui->actionREDDIT->setVisible(!BuildConfig.SUBREDDIT_URL.isEmpty());

        ui->actionCheckUpdate->setVisible(APPLICATION->updaterEnabled());
        ui->actionCheckUpdate->setEnabled(APPLICATION->updaterEnabled());

#ifndef Q_OS_MAC
        ui->actionAddToPATH->setVisible(false);
#endif

        // disabled until we have an instance selected
        ui->instanceToolBar->setEnabled(false);
        setInstanceActionsEnabled(false);

        // add a close button at the end of the main toolbar when running on gamescope / steam deck
        // this is only needed on gamescope because it defaults to an X11/XWayland session and
        // does not implement decorations
        if (qgetenv("XDG_CURRENT_DESKTOP") == "gamescope") {
            ui->mainToolBar->addAction(ui->actionCloseWindow);
        }

        ui->actionViewJavaFolder->setEnabled(BuildConfig.JAVA_DOWNLOADER_ENABLED);
    }

    {  // logs viewing
        connect(ui->actionViewLog, &QAction::triggered, this, [] { APPLICATION->showLogWindow(); });
    }

    // add the toolbar toggles to the view menu (exclude legacy news toolbar)
    ui->viewMenu->addAction(ui->instanceToolBar->toggleViewAction());
    ui->actionMoreNews->setVisible(false);
    ui->newsToolBar->toggleViewAction()->setVisible(false);
    removeToolBar(ui->newsToolBar);
    ui->newsToolBar->hide();

    updateThemeMenu();
    updateMainToolBar();
    // Keep mainToolBar as a standard Qt toolbar on macOS so right-aligned actions and QSS render consistently.
    setUnifiedTitleAndToolBarOnMac(false);
    setMinimumSize(940, 620);

    // Global shortcuts
    {
        // you can't set QKeySequence::StandardKey shortcuts in qt designer >:(
        ui->actionAddInstance->setShortcut(QKeySequence::New);
        ui->actionSettings->setShortcut(QKeySequence::Preferences);
        ui->actionUndoTrashInstance->setShortcut(QKeySequence::Undo);
        ui->actionDeleteInstance->setShortcuts({ QKeySequence(tr("Backspace")), QKeySequence::Delete });
        ui->actionCloseWindow->setShortcut(QKeySequence::Close);
        connect(ui->actionCloseWindow, &QAction::triggered, APPLICATION, &Application::closeCurrentWindow);

        // FIXME: This is kinda weird. and bad. We need some kind of managed shutdown.
        auto q = new QShortcut(QKeySequence::Quit, this);
        connect(q, &QShortcut::activated, APPLICATION, &Application::quit);
    }

    // Konami Code
    {
        secretEventFilter = new KonamiCode(this);
        connect(secretEventFilter, &KonamiCode::triggered, this, &MainWindow::konamiTriggered);
    }


    // Create the instance list widget
    {
        view = new InstanceView(ui->centralWidget);

        view->setSelectionMode(QAbstractItemView::SingleSelection);
        // FIXME: leaks ListViewDelegate
        auto delegate = new ListViewDelegate(this);
        view->setItemDelegate(delegate);
        view->setFrameShape(QFrame::NoFrame);
        // do not show ugly blue border on the mac
        view->setAttribute(Qt::WA_MacShowFocusRect, false);
        connect(delegate, &ListViewDelegate::textChanged, this, [this](QString before, QString after) {
            if (auto newRoot = askToUpdateInstanceDirName(m_selectedInstance, before, after, this); !newRoot.isEmpty()) {
                auto oldID = m_selectedInstance->id();
                auto newID = QFileInfo(newRoot).fileName();
                QString origGroup(APPLICATION->instances()->getInstanceGroup(oldID));
                bool syncGroup = origGroup != GroupId() && oldID != newID;
                if (syncGroup)
                    APPLICATION->instances()->setInstanceGroup(oldID, GroupId());

                refreshInstances();
                setSelectedInstanceById(newID);

                if (syncGroup)
                    APPLICATION->instances()->setInstanceGroup(newID, origGroup);
            }
        });

        view->installEventFilter(this);
        view->setContextMenuPolicy(Qt::CustomContextMenu);
        connect(view, &QWidget::customContextMenuRequested, this, &MainWindow::showInstanceContextMenu);
        connect(view, &InstanceView::droppedURLs, this, &MainWindow::processURLs, Qt::QueuedConnection);

        proxymodel = new InstanceProxyModel(this);
        proxymodel->setSourceModel(APPLICATION->instances());
        proxymodel->sort(0);
        connect(proxymodel, &InstanceProxyModel::dataChanged, this, &MainWindow::instanceDataChanged);

        view->setModel(proxymodel);
        view->setSourceOfGroupCollapseStatus(
            [](const QString& groupName) -> bool { return APPLICATION->instances()->isGroupCollapsed(groupName); });
        connect(view, &InstanceView::groupStateChanged, APPLICATION->instances(), &InstanceList::on_GroupStateChanged);

        m_navRail = new QWidget(this);
        m_navRail->setObjectName(QStringLiteral("pfNavRail"));
        m_navRail->setFixedWidth(56);
        auto* railLayout = new QVBoxLayout(m_navRail);
        railLayout->setContentsMargins(7, 14, 7, 14);
        railLayout->setSpacing(10);

        auto makeRailButton = [this, railLayout](const QIcon& icon, const QString& tip, bool active = false) {
            auto* btn = new QToolButton(m_navRail);
            btn->setToolButtonStyle(Qt::ToolButtonIconOnly);
            btn->setIconSize(QSize(18, 18));
            btn->setFixedSize(40, 40);
            btn->setIcon(icon);
            btn->setToolTip(tip);
            if (active) {
                btn->setProperty("active", true);
                repolishWidget(btn);
            }
            railLayout->addWidget(btn);
            return btn;
        };

        m_navInstancesBtn = makeRailButton(makePfIcon(PfIcon::Library, QColor(52, 211, 153)), tr("Instances"), true);
        connect(m_navInstancesBtn, &QToolButton::clicked, this, [this] {
            switchMainTab(0);
            if (view)
                view->setFocus();
        });

        m_navPlayHubBtn = makeRailButton(makePfIcon(PfIcon::Play, QColor(52, 211, 153)), tr("Play Hub (Jump Back In)"));
        connect(m_navPlayHubBtn, &QToolButton::clicked, this, [this] {
            switchMainTab(3);
            if (!m_playHubWidget && m_playHubTab && m_playHubLayout) {
                m_playHubWidget = new QuickPlayHubWidget(m_playHubTab);
                m_playHubLayout->addWidget(m_playHubWidget, 1);
            }
            if (m_playHubWidget)
                m_playHubWidget->refreshIfNeeded();
        });

        m_navServersBtn = makeRailButton(makePfIcon(PfIcon::Folder, QColor(52, 211, 153)), tr("Servers Hub"));
        connect(m_navServersBtn, &QToolButton::clicked, this, [this] {
            switchMainTab(4);
            if (!m_serversHubWidget && m_serversTab && m_serversLayout) {
                m_serversHubWidget = new ServersHubWidget(m_serversTab);
                m_serversLayout->addWidget(m_serversHubWidget, 1);
            }
            if (m_serversHubWidget)
                m_serversHubWidget->reloadServersIfNeeded();
        });

        ui->actionAddInstance->setIcon(makePfIcon(PfIcon::Add));
        m_navDownloadBtn = makeRailButton(ui->actionAddInstance->icon(), tr("Download / Add Instance"));
        m_navDownloadBtn->setDefaultAction(ui->actionAddInstance);

        ui->actionFoldersButton->setIcon(makePfIcon(PfIcon::Folder));
        auto* navFoldersBtn = makeRailButton(ui->actionFoldersButton->icon(), tr("Folders"));
        navFoldersBtn->setDefaultAction(ui->actionFoldersButton);
        navFoldersBtn->setPopupMode(QToolButton::InstantPopup);

        ui->actionSettings->setIcon(makePfIcon(PfIcon::Settings));
        m_navSettingsBtn = makeRailButton(ui->actionSettings->icon(), tr("Settings"));
        m_navSettingsBtn->setDefaultAction(ui->actionSettings);

        railLayout->addStretch(1);

        ui->actionHelpButton->setIcon(makePfIcon(PfIcon::Help));
        auto* navHelpBtn = makeRailButton(ui->actionHelpButton->icon(), tr("Help"));
        navHelpBtn->setDefaultAction(ui->actionHelpButton);
        navHelpBtn->setPopupMode(QToolButton::InstantPopup);

        m_navAccountsBtn = makeRailButton(makePfIcon(PfIcon::Account, QColor(52, 211, 153)), tr("Accounts"));
        connect(m_navAccountsBtn, &QToolButton::clicked, this, &MainWindow::on_actionManageAccounts_triggered);

        auto* viewContainer = new QWidget(this);
        auto* viewLayout = new QVBoxLayout(viewContainer);
        viewLayout->setContentsMargins(16, 14, 16, 10);
        viewLayout->setSpacing(12);

        m_heroCard = new QFrame(viewContainer);
        m_heroCard->setObjectName(QStringLiteral("pfHeroCard"));
        m_heroCard->setFrameShape(QFrame::NoFrame);
        auto* heroOuterLayout = new QVBoxLayout(m_heroCard);
        heroOuterLayout->setContentsMargins(0, 0, 0, 0);
        heroOuterLayout->setSpacing(0);
        auto* heroLayout = new QHBoxLayout();
        heroOuterLayout->addLayout(heroLayout);
        heroLayout->setContentsMargins(20, 18, 20, 18);
        heroLayout->setSpacing(16);

        m_heroIconLabel = new QLabel(m_heroCard);
        m_heroIconLabel->setFixedSize(56, 56);
        m_heroIconLabel->setAlignment(Qt::AlignCenter);
        heroLayout->addWidget(m_heroIconLabel);

        auto* heroMetaCol = new QVBoxLayout();
        heroMetaCol->setContentsMargins(0, 0, 0, 0);
        heroMetaCol->setSpacing(5);

        auto* heroChipsRow = new QHBoxLayout();
        heroChipsRow->setContentsMargins(0, 0, 0, 0);
        heroChipsRow->setSpacing(6);

        m_heroEditionChip = new QLabel(m_heroCard);
        m_heroEditionChip->setObjectName(QStringLiteral("pfHeroEditionChip"));
        heroChipsRow->addWidget(m_heroEditionChip);

        m_heroStatusChip = new QLabel(m_heroCard);
        m_heroStatusChip->setObjectName(QStringLiteral("pfHeroStatusChip"));
        heroChipsRow->addWidget(m_heroStatusChip);

        auto* playtimeBtn = new QToolButton(m_heroCard);
        playtimeBtn->setObjectName(QStringLiteral("pfHeroPlaytimeBtn"));
        playtimeBtn->setText(tr("Stats"));
        playtimeBtn->setToolTip(tr("Open Playtime Dashboard"));
        playtimeBtn->setAutoRaise(true);
        connect(playtimeBtn, &QToolButton::clicked, this, [this] {
            const bool noDays = APPLICATION->settings()->get("ShowGameTimeWithoutDays").toBool();
            struct Row {
                QString name;
                QString edition;
                int64_t secs = 0;
            };
            QList<Row> rows;
            int64_t javaTotal = 0;
            int64_t bedrockTotal = 0;
            auto* list = APPLICATION->instances();
            if (list) {
                for (int i = 0; i < list->count(); ++i) {
                    auto inst = list->at(i);
                    if (!inst)
                        continue;
                    const int64_t secs = inst->totalTimePlayed();
                    const bool isBedrock = inst->typeName() == QLatin1String("Bedrock");
                    if (isBedrock)
                        bedrockTotal += secs;
                    else
                        javaTotal += secs;
                    rows.append({ inst->name(), isBedrock ? tr("Bedrock") : tr("Java"), secs });
                }
            }
            std::sort(rows.begin(), rows.end(), [](const Row& a, const Row& b) { return a.secs > b.secs; });
            const int64_t grandTotal = javaTotal + bedrockTotal;
            const int64_t maxSecs = rows.isEmpty() ? 1 : qMax<int64_t>(1, rows.first().secs);

            QDialog dlg(this);
            dlg.setWindowTitle(tr("Playtime Dashboard"));
            dlg.resize(440, 360);
            auto* layout = new QVBoxLayout(&dlg);
            auto* summary = new QLabel(
                tr("<b>Total:</b> %1  |  <b>Java:</b> %2  |  <b>Bedrock:</b> %3")
                    .arg(grandTotal > 0 ? Time::prettifyDuration(grandTotal, noDays) : QStringLiteral("0s"),
                         javaTotal > 0 ? Time::prettifyDuration(javaTotal, noDays) : QStringLiteral("0s"),
                         bedrockTotal > 0 ? Time::prettifyDuration(bedrockTotal, noDays) : QStringLiteral("0s")),
                &dlg);
            layout->addWidget(summary);
            const int limit = qMin(rows.size(), 8);
            for (int i = 0; i < limit; ++i) {
                const auto& r = rows[i];
                auto* lbl = new QLabel(
                    QStringLiteral("%1 (%2) — %3").arg(r.name, r.edition, r.secs > 0 ? Time::prettifyDuration(r.secs, noDays) : QStringLiteral("0s")),
                    &dlg);
                lbl->setTextFormat(Qt::PlainText);
                auto* bar = new QProgressBar(&dlg);
                bar->setTextVisible(false);
                bar->setFixedHeight(8);
                bar->setRange(0, 100);
                bar->setValue(static_cast<int>((r.secs * 100) / maxSecs));
                layout->addWidget(lbl);
                layout->addWidget(bar);
            }
            layout->addStretch(1);
            auto* closeBtn = new QPushButton(tr("Close"), &dlg);
            connect(closeBtn, &QPushButton::clicked, &dlg, &QDialog::accept);
            layout->addWidget(closeBtn, 0, Qt::AlignRight);
            dlg.exec();
        });
        heroChipsRow->addWidget(playtimeBtn);
        heroChipsRow->addStretch(1);
        heroMetaCol->addLayout(heroChipsRow);

        m_heroTitleLabel = new QLabel(m_heroCard);
        m_heroTitleLabel->setObjectName(QStringLiteral("pfHeroTitle"));
        m_heroTitleLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        heroMetaCol->addWidget(m_heroTitleLabel);

        m_heroMetaLabel = new QLabel(m_heroCard);
        m_heroMetaLabel->setObjectName(QStringLiteral("pfHeroMeta"));
        m_heroMetaLabel->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        m_heroMetaLabel->setWordWrap(true);
        heroMetaCol->addWidget(m_heroMetaLabel);

        heroLayout->addLayout(heroMetaCol, 1);

        auto* heroActionRow = new QHBoxLayout();
        heroActionRow->setContentsMargins(0, 0, 0, 0);
        heroActionRow->setSpacing(6);

        m_heroLaunchBtn = new QToolButton(m_heroCard);
        m_heroLaunchBtn->setObjectName(QStringLiteral("pfHeroLaunchBtn"));
        m_heroLaunchBtn->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
        m_heroLaunchBtn->setIconSize(QSize(16, 16));
        m_heroLaunchBtn->setMinimumHeight(42);
        connect(m_heroLaunchBtn, &QToolButton::clicked, this, [this] {
            if (m_selectedInstance && m_selectedInstance->isRunning())
                on_actionKillInstance_triggered();
            else
                on_actionLaunchInstance_triggered();
        });
        heroActionRow->addWidget(m_heroLaunchBtn);

        m_heroMenuBtn = new QToolButton(m_heroCard);
        m_heroMenuBtn->setObjectName(QStringLiteral("pfHeroMenuBtn"));
        m_heroMenuBtn->setToolButtonStyle(Qt::ToolButtonIconOnly);
        m_heroMenuBtn->setIcon(makePfIcon(PfIcon::ChevronDown, QColor(2, 44, 34)));
        m_heroMenuBtn->setIconSize(QSize(16, 16));
        m_heroMenuBtn->setMinimumHeight(42);
        m_heroMenuBtn->setFixedWidth(34);
        m_heroMenuBtn->setPopupMode(QToolButton::InstantPopup);
        m_heroMenuBtn->setToolTip(tr("Launch options"));
        heroActionRow->addWidget(m_heroMenuBtn);

        m_heroFixBtn = new QToolButton(m_heroCard);
        m_heroFixBtn->setObjectName(QStringLiteral("pfHeroFixBtn"));
        m_heroFixBtn->setText(tr("Fix"));
        m_heroFixBtn->setMinimumHeight(42);
        m_heroFixBtn->setVisible(false);

        m_heroFriendsBtn = new QToolButton(m_heroCard);
        m_heroFriendsBtn->setObjectName(QStringLiteral("pfHeroFriendsBtn"));
        m_heroFriendsBtn->setText(tr("Co-op"));
        m_heroFriendsBtn->setToolTip(tr("Play with Friends (LAN Share via e4mc)"));
        m_heroFriendsBtn->setMinimumHeight(42);
        m_heroFriendsBtn->setVisible(false);
        connect(m_heroFriendsBtn, &QToolButton::clicked, this, [this] {
            if (!m_selectedInstance || m_selectedInstance->typeName() == QLatin1String("Bedrock"))
                return;
            const QString modsPath = QDir(m_selectedInstance->gameRoot()).filePath(QStringLiteral("mods"));
            const QDir modsDir(modsPath);
            bool hasTunnelMod = false;
            if (modsDir.exists()) {
                for (const QString& f : modsDir.entryList({ QStringLiteral("*.jar") }, QDir::Files)) {
                    const QString lower = f.toLower();
                    if (lower.contains(QLatin1String("e4mc")) || lower.contains(QLatin1String("essential"))) {
                        hasTunnelMod = true;
                        break;
                    }
                }
            }
            QString detectedAddr;
            const QString logPath = QDir(m_selectedInstance->gameRoot()).filePath(QStringLiteral("logs/latest.log"));
            QFile logFile(logPath);
            if (logFile.open(QIODevice::ReadOnly)) {
                constexpr qint64 kTailBytes = 128 * 1024;
                if (logFile.size() > kTailBytes)
                    logFile.seek(logFile.size() - kTailBytes);
                const QString tail = QString::fromUtf8(logFile.read(kTailBytes));
                static const QRegularExpression re(
                    QStringLiteral(R"((?:assigned|domain|hosted)[^<\r\n]{0,40}\b([a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.e4mc\.link)\b)"),
                    QRegularExpression::CaseInsensitiveOption);
                static const QRegularExpression chatLineRe(QStringLiteral(R"(\[CHAT\]|^\s*<[^>]+>)"),
                                                           QRegularExpression::CaseInsensitiveOption);
                for (const QString& line : tail.split(QLatin1Char('\n'))) {
                    if (chatLineRe.match(line).hasMatch())
                        continue;
                    const auto m = re.match(line);
                    if (m.hasMatch())
                        detectedAddr = m.captured(1);
                }
            }

            QDialog dlg(this);
            dlg.setWindowTitle(tr("Play with Friends — Co-op LAN Share"));
            dlg.resize(440, 230);
            auto* layout = new QVBoxLayout(&dlg);
            auto* info = new QLabel(&dlg);
            info->setWordWrap(true);
            if (hasTunnelMod) {
                info->setText(detectedAddr.isEmpty()
                                  ? tr("LAN tunnel mod detected! Launch the game, click <b>Open to LAN</b>, then reopen this dialog to copy your <code>*.e4mc.link</code> address.")
                                  : tr("Share this join address with your friends:<br><b>%1</b>").arg(detectedAddr.toHtmlEscaped()));
            } else if (modsDir.exists()) {
                info->setText(tr("No LAN-tunnel mod (e.g. <b>e4mc</b>) was found in <code>mods/</code>.<br>Open the instance's Mods page to install <b>e4mc</b> from Modrinth (SHA-verified, explicit user action)."));
            } else {
                info->setText(tr("This looks like a Vanilla instance without a mod loader.<br>Install a mod loader (e.g. Fabric) on the Version page and add <b>e4mc</b>, or use manual port forwarding."));
            }
            layout->addWidget(info);
            layout->addStretch(1);

            auto* btnRow = new QHBoxLayout();
            if (!detectedAddr.isEmpty()) {
                auto* copyBtn = new QPushButton(tr("Copy Join Address"), &dlg);
                connect(copyBtn, &QPushButton::clicked, &dlg, [detectedAddr]() {
                    QApplication::clipboard()->setText(detectedAddr);
                });
                btnRow->addWidget(copyBtn);
            }
            if (!hasTunnelMod) {
                const QString targetPage = modsDir.exists() ? QStringLiteral("mods") : QStringLiteral("version");
                auto* openBtn = new QPushButton(modsDir.exists() ? tr("Open Mods Page") : tr("Open Version Page"), &dlg);
                connect(openBtn, &QPushButton::clicked, &dlg, [this, targetPage, &dlg]() {
                    if (m_selectedInstance)
                        APPLICATION->showInstanceWindow(m_selectedInstance, targetPage);
                    dlg.accept();
                });
                btnRow->addWidget(openBtn);
            }
            btnRow->addStretch(1);
            auto* closeBtn = new QPushButton(tr("Close"), &dlg);
            connect(closeBtn, &QPushButton::clicked, &dlg, &QDialog::accept);
            btnRow->addWidget(closeBtn);
            layout->addLayout(btnRow);
            dlg.exec();
        });
        heroActionRow->addWidget(m_heroFriendsBtn);
        connect(m_heroFixBtn, &QToolButton::clicked, this, [this] {
            if (!m_selectedInstance)
                return;
            const QString page = m_selectedInstance->typeName() == QLatin1String("Bedrock")
                                     ? QStringLiteral("bedrock_settings")
                                     : QStringLiteral("settings");
            APPLICATION->showInstanceWindow(m_selectedInstance, page);
        });
        heroActionRow->addWidget(m_heroFixBtn);

        heroLayout->addLayout(heroActionRow);

        m_heroProgressBar = new QProgressBar(m_heroCard);
        m_heroProgressBar->setTextVisible(false);
        m_heroProgressBar->setFixedHeight(4);
        m_heroProgressBar->setRange(0, 100);
        m_heroProgressBar->setVisible(false);
        m_heroProgressBar->setStyleSheet(QStringLiteral(
            "QProgressBar { background: transparent; border: none; border-bottom-left-radius: 16px; border-bottom-right-radius: 16px; }"
            "QProgressBar::chunk { background-color: #10B981; }"));
        heroOuterLayout->addWidget(m_heroProgressBar);

        auto* filterRow = new QHBoxLayout();
        filterRow->setContentsMargins(0, 0, 0, 0);
        filterRow->setSpacing(10);

        m_editionTabs = new QTabBar(viewContainer);
        m_editionTabs->setObjectName(QStringLiteral("pfEditionTabs"));
        m_editionTabs->setExpanding(false);
        m_editionTabs->setDocumentMode(true);
        m_editionTabs->setDrawBase(false);
        m_editionTabs->setUsesScrollButtons(false);
        m_editionTabs->setElideMode(Qt::ElideNone);
        m_editionTabs->addTab(tr("All Instances"));
        m_editionTabs->setTabData(0, static_cast<int>(InstanceProxyModel::EditionFilter::All));
        m_editionTabs->addTab(tr("Java Edition"));
        m_editionTabs->setTabData(1, static_cast<int>(InstanceProxyModel::EditionFilter::Java));
        m_editionTabs->addTab(tr("Bedrock Edition"));
        m_editionTabs->setTabData(2, static_cast<int>(InstanceProxyModel::EditionFilter::Bedrock));
        connect(m_editionTabs, &QTabBar::currentChanged, this, [this](int index) {
            if (!proxymodel || !m_editionTabs || index < 0)
                return;
            const int filterVal = m_editionTabs->tabData(index).toInt();
            proxymodel->setEditionFilter(static_cast<InstanceProxyModel::EditionFilter>(filterVal));
            APPLICATION->settings()->set("LastEditionFilter", filterVal);
        });
        const int savedEdition = qBound(0, APPLICATION->settings()->get("LastEditionFilter").toInt(), 2);
        m_editionTabs->setCurrentIndex(savedEdition);
        proxymodel->setEditionFilter(static_cast<InstanceProxyModel::EditionFilter>(savedEdition));
        filterRow->addWidget(m_editionTabs);
        filterRow->addStretch(1);

        m_sortModeCombo = new QComboBox(viewContainer);
        m_sortModeCombo->addItem(tr("Sort: Name"), QStringLiteral("Name"));
        m_sortModeCombo->addItem(tr("Sort: Last Played"), QStringLiteral("LastLaunch"));
        m_sortModeCombo->addItem(tr("Sort: Playtime"), QStringLiteral("Playtime"));
        const QString savedSort = APPLICATION->settings()->get("InstSortMode").toString();
        const int sortIdx = m_sortModeCombo->findData(savedSort);
        if (sortIdx >= 0)
            m_sortModeCombo->setCurrentIndex(sortIdx);
        connect(m_sortModeCombo, &QComboBox::currentIndexChanged, this, [this](int index) {
            if (!m_sortModeCombo || index < 0)
                return;
            APPLICATION->settings()->set("InstSortMode", m_sortModeCombo->itemData(index).toString());
            if (proxymodel)
                proxymodel->invalidate();
        });
        filterRow->addWidget(m_sortModeCombo);

        m_instanceSearchEdit = new QLineEdit(viewContainer);
        m_instanceSearchEdit->setPlaceholderText(tr("Search instances... (Ctrl+K)"));
        m_instanceSearchEdit->setClearButtonEnabled(true);
        m_instanceSearchEdit->setMinimumWidth(155);
        m_instanceSearchEdit->setMaximumWidth(260);
        connect(m_instanceSearchEdit, &QLineEdit::textChanged, this, [this](const QString& text) {
            if (proxymodel)
                proxymodel->setSearchFilter(text);
        });
        filterRow->addWidget(m_instanceSearchEdit);

        auto* searchShortcutK = new QShortcut(QKeySequence(QStringLiteral("Ctrl+K")), this);
        connect(searchShortcutK, &QShortcut::activated, this, [this] {
            if (m_instanceSearchEdit) {
                m_instanceSearchEdit->setFocus();
                m_instanceSearchEdit->selectAll();
            }
        });
        auto* searchShortcutSlash = new QShortcut(QKeySequence(QStringLiteral("/")), this);
        connect(searchShortcutSlash, &QShortcut::activated, this, [this] {
            if (!m_instanceSearchEdit || (m_mainStack && m_mainStack->currentIndex() != 0))
                return;
            QWidget* fw = focusWidget();
            if (qobject_cast<QLineEdit*>(fw) || qobject_cast<QTextEdit*>(fw) || qobject_cast<QPlainTextEdit*>(fw))
                return;
            if (auto* combo = qobject_cast<QComboBox*>(fw); combo && combo->isEditable())
                return;
            m_instanceSearchEdit->setFocus();
            m_instanceSearchEdit->selectAll();
        });

        viewLayout->addWidget(m_heroCard);
        viewLayout->addLayout(filterRow);
        viewLayout->addWidget(view, 1);

        m_mainStack = new QStackedWidget(this);
        m_mainStack->addWidget(viewContainer);

        m_downloadTab = new QWidget(m_mainStack);
        m_downloadLayout = new QVBoxLayout(m_downloadTab);
        m_downloadLayout->setContentsMargins(12, 12, 12, 12);
        m_downloadLayout->setSpacing(0);
        m_mainStack->addWidget(m_downloadTab);

        m_settingsTab = new QWidget(m_mainStack);
        m_mainStack->addWidget(m_settingsTab);

        m_playHubTab = new QWidget(m_mainStack);
        m_playHubLayout = new QVBoxLayout(m_playHubTab);
        m_playHubLayout->setContentsMargins(0, 0, 0, 0);
        m_playHubLayout->setSpacing(0);
        m_mainStack->addWidget(m_playHubTab);

        m_serversTab = new QWidget(m_mainStack);
        m_serversLayout = new QVBoxLayout(m_serversTab);
        m_serversLayout->setContentsMargins(0, 0, 0, 0);
        m_serversLayout->setSpacing(0);
        m_mainStack->addWidget(m_serversTab);

        ui->horizontalLayout->addWidget(m_navRail);
        ui->horizontalLayout->addWidget(m_mainStack, 1);
        updateHeroCard();
    }
    // Legacy cat action hidden in PrismFork clean layout
    ui->actionCAT->setVisible(false);
    connect(APPLICATION->settings()->getSetting("EnableCat").get(), &Setting::SettingChanged, this, [this] { updateCatState(); });
    updateCatState();

    // Togglable status bar
    {
        bool statusBarVisible = APPLICATION->settings()->get("StatusBarVisible").toBool();
        ui->actionToggleStatusBar->setChecked(statusBarVisible);
        connect(ui->actionToggleStatusBar, &QAction::toggled, this, &MainWindow::setStatusBarVisibility);
        setStatusBarVisibility(statusBarVisible);
    }

    // Lock toolbars
    {
        bool toolbarsLocked = APPLICATION->settings()->get("ToolbarsLocked").toBool();
        ui->actionLockToolbars->setChecked(toolbarsLocked);
        connect(ui->actionLockToolbars, &QAction::toggled, this, &MainWindow::lockToolbars);
        lockToolbars(toolbarsLocked);
    }
    // start instance when double-clicked
    connect(view, &InstanceView::activated, this, &MainWindow::instanceActivated);

    // track the selection -- update the instance toolbar
    connect(view->selectionModel(), &QItemSelectionModel::currentChanged, this, &MainWindow::instanceChanged);

    // track icon changes and update the toolbar!
    connect(APPLICATION->icons(), &IconList::iconUpdated, this, &MainWindow::iconUpdated);

    // model reset -> selection is invalid. All the instance pointers are wrong.
    connect(APPLICATION->instances(), &InstanceList::dataIsInvalid, this, &MainWindow::selectionBad);

    // handle newly added instances
    connect(APPLICATION->instances(), &InstanceList::instanceSelectRequest, this, &MainWindow::instanceSelectRequest);

    // When the global settings page closes, we want to know about it and update our state
    connect(APPLICATION, &Application::globalSettingsApplied, this, &MainWindow::globalSettingsClosed);

    m_statusLeft = new QLabel(tr("No instance selected"), this);
    m_statusCenter = new QLabel(tr("Total playtime: 0s"), this);
    statusBar()->addPermanentWidget(m_statusLeft, 1);
    statusBar()->addPermanentWidget(m_statusCenter, 0);

    // Use undocumented property... https://stackoverflow.com/questions/7121718/create-a-scrollbar-in-a-submenu-qt
    ui->accountsMenu->setStyleSheet("QMenu { menu-scrollable: 1; }");

    repopulateAccountsMenu();

    // Update the menu when the active account changes.
    // Shouldn't have to use lambdas here like this, but if I don't, the compiler throws a fit.
    // Template hell sucks...
    connect(APPLICATION->accounts(), &AccountList::defaultAccountChanged, [this] { defaultAccountChanged(); });
    connect(APPLICATION->accounts(), &AccountList::listChanged, [this] { defaultAccountChanged(); });

    // Show initial account
    defaultAccountChanged();

    if (APPLICATION->updaterEnabled()) {
        bool updatesAllowed = APPLICATION->updatesAreAllowed();
        updatesAllowedChanged(updatesAllowed);

        connect(ui->actionCheckUpdate, &QAction::triggered, this, &MainWindow::checkForUpdates);
        attachUpdater(APPLICATION->updater());
    }

    connect(ui->actionUndoTrashInstance, &QAction::triggered, this, &MainWindow::undoTrashInstance);

    setSelectedInstanceById(APPLICATION->settings()->get("SelectedInstance").toString());

    // removing this looks stupid
    view->setFocus();

    retranslateUi();
}

// macOS always has a native menu bar, so these fixes are not applicable
// Other systems may or may not have a native menu bar (most do not - it seems like only Ubuntu Unity does)
#ifndef Q_OS_MAC
void MainWindow::keyReleaseEvent(QKeyEvent* event)
{
    if (event->key() == Qt::Key_Alt && !APPLICATION->settings()->get("MenuBarInsteadOfToolBar").toBool())
        ui->menuBar->setVisible(!ui->menuBar->isVisible());
    else
        QMainWindow::keyReleaseEvent(event);
}
#endif

void MainWindow::retranslateUi()
{
    if (m_selectedInstance) {
        m_statusLeft->setText(m_selectedInstance->getStatusbarDescription());
    } else {
        m_statusLeft->setText(tr("No instance selected"));
    }

    ui->retranslateUi(this);
    setWindowTitle(APPLICATION->applicationDisplayName());
    if (m_brandBadge)
        m_brandBadge->setText(tr("UNIFIED EDITION"));
    if (m_rightSectionLabel)
        m_rightSectionLabel->setText(tr("INSTANCE ACTIONS"));
    if (m_rightPlaytimeLabel)
        m_rightPlaytimeLabel->setText(tr("Playtime"));
    if (m_instanceSearchEdit)
        m_instanceSearchEdit->setPlaceholderText(tr("Search instances..."));
    if (m_editionTabs && m_editionTabs->count() >= 3) {
        m_editionTabs->setTabText(0, tr("All Instances"));
        m_editionTabs->setTabText(1, tr("Java Edition"));
        m_editionTabs->setTabText(2, tr("Bedrock Edition"));
    }
    updateHeroCard();

    MinecraftAccountPtr defaultAccount = APPLICATION->accounts()->defaultAccount();
    if (defaultAccount) {
        auto profileLabel = profileInUseFilter(defaultAccount->displayName(), defaultAccount->isInUse());
        ui->actionAccountsButton->setText(profileLabel);
    }

    if (changeIconButton)
        changeIconButton->setToolTip(ui->actionChangeInstIcon->toolTip());
    if (renameButton)
        renameButton->setToolTip(ui->actionRenameInstance->toolTip());

    // replace the %1 with the launcher display name in some actions
    if (ui->actionHelpButton->toolTip().contains("%1"))
        ui->actionHelpButton->setToolTip(ui->actionHelpButton->toolTip().arg(BuildConfig.LAUNCHER_DISPLAYNAME));

    for (auto action : ui->helpMenu->actions()) {
        if (action->text().contains("%1"))
            action->setText(action->text().arg(BuildConfig.LAUNCHER_DISPLAYNAME));
        if (action->toolTip().contains("%1"))
            action->setToolTip(action->toolTip().arg(BuildConfig.LAUNCHER_DISPLAYNAME));
    }
}

MainWindow::~MainWindow() {}

QMenu* MainWindow::createPopupMenu()
{
    QMenu* filteredMenu = QMainWindow::createPopupMenu();
    filteredMenu->removeAction(ui->mainToolBar->toggleViewAction());

    filteredMenu->addAction(ui->actionToggleStatusBar);
    filteredMenu->addAction(ui->actionLockToolbars);

    return filteredMenu;
}
void MainWindow::setStatusBarVisibility(bool state)
{
    statusBar()->setVisible(state);
    APPLICATION->settings()->set("StatusBarVisible", state);
}
void MainWindow::lockToolbars(bool state)
{
    ui->mainToolBar->setMovable(!state);
    ui->instanceToolBar->setMovable(!state);
    ui->newsToolBar->setMovable(!state);
    APPLICATION->settings()->set("ToolbarsLocked", state);
}

void MainWindow::konamiTriggered()
{
    QString gradient =
        " stop:0 rgba(125, 0, 0, 255), stop:0.166 rgba(125, 125, 0, 255), stop:0.333 rgba(0, 125, 0, 255), stop:0.5 rgba(0, 125, 125, "
        "255), stop:0.666 rgba(0, 0, 125, 255), stop:0.833 rgba(125, 0, 125, 255), stop:1 rgba(125, 0, 0, 255));";
    QString stylesheet = "background-color: qlineargradient(spread:pad, x1:0, y1:0, x2:1, y2:0," + gradient;
    if (ui->mainToolBar->styleSheet() == stylesheet) {
        ui->mainToolBar->setStyleSheet("");
        ui->instanceToolBar->setStyleSheet("");
        ui->centralWidget->setStyleSheet("");
        ui->newsToolBar->setStyleSheet("");
        ui->statusBar->setStyleSheet("");
        qDebug() << "Super Secret Mode DEACTIVATED!";
    } else {
        ui->mainToolBar->setStyleSheet(stylesheet);
        ui->instanceToolBar->setStyleSheet("background-color: qlineargradient(spread:pad, x1:0, y1:0, x2:0, y2:1," + gradient);
        ui->centralWidget->setStyleSheet("background-color: qlineargradient(spread:pad, x1:0, y1:0, x2:1, y2:1," + gradient);
        ui->newsToolBar->setStyleSheet(stylesheet);
        ui->statusBar->setStyleSheet(stylesheet);
        qDebug() << "Super Secret Mode ACTIVATED!";
    }
}

void MainWindow::showInstanceContextMenu(const QPoint& pos)
{
    QList<QAction*> actions;

    QAction* actionSep = new QAction("", this);
    actionSep->setSeparator(true);

    bool onInstance = view->indexAt(pos).isValid();
    if (onInstance) {
        // reuse the file menu actions
        actions = ui->fileMenu->actions();

        // remove the add instance action, launcher settings action and close action
        actions.removeFirst();
        actions.removeLast();
        actions.removeLast();

        actions.prepend(ui->actionChangeInstIcon);
        actions.prepend(ui->actionRenameInstance);

        // add header
        actions.prepend(actionSep);
        QAction* actionVoid = new QAction(m_selectedInstance->name(), this);
        actionVoid->setEnabled(false);
        actions.prepend(actionVoid);
    } else {
        auto group = view->groupNameAt(pos);

        QAction* actionVoid = new QAction(group.isNull() ? BuildConfig.LAUNCHER_DISPLAYNAME : group, this);
        actionVoid->setEnabled(false);

        QAction* actionCreateInstance = new QAction(tr("&Create instance"), this);
        actionCreateInstance->setToolTip(ui->actionAddInstance->toolTip());
        if (!group.isNull()) {
            QVariantMap instance_action_data;
            instance_action_data["group"] = group;
            actionCreateInstance->setData(instance_action_data);
        }

        connect(actionCreateInstance, &QAction::triggered, this, &MainWindow::on_actionAddInstance_triggered);

        actions.prepend(actionSep);
        actions.prepend(actionVoid);
        actions.append(actionCreateInstance);
        if (!group.isNull()) {
            QAction* actionDeleteGroup = new QAction(tr("&Delete group"), this);
            connect(actionDeleteGroup, &QAction::triggered, this, [this, group] { deleteGroup(group); });
            actions.append(actionDeleteGroup);

            QAction* actionChangeGroupIcon = new QAction(tr("Change group &icon"), this);
            connect(actionChangeGroupIcon, &QAction::triggered, this, [this, group] { setGroupIcon(group); });
            actions.append(actionChangeGroupIcon);

            if (!APPLICATION->instances()->getGroupIconKey(group).isEmpty()) {
                QAction* actionRemoveGroupIcon = new QAction(tr("Delete &group icon"), this);
                connect(actionRemoveGroupIcon, &QAction::triggered, this, [this, group] { removeGroupIcon(group); });
                actions.append(actionRemoveGroupIcon);
            }

            QAction* actionRenameGroup = new QAction(tr("&Rename group"), this);
            connect(actionRenameGroup, &QAction::triggered, this, [this, group] { renameGroup(group); });
            actions.append(actionRenameGroup);
        }
    }
    QMenu myMenu;
    myMenu.addActions(actions);
    /*
    if (onInstance)
        myMenu.setEnabled(m_selectedInstance->canLaunch());
    */
    myMenu.exec(view->mapToGlobal(pos));
}

void MainWindow::updateMainToolBar()
{
    ui->menuBar->setVisible(APPLICATION->settings()->get("MenuBarInsteadOfToolBar").toBool());
    ui->mainToolBar->setVisible(ui->menuBar->isNativeMenuBar() || !APPLICATION->settings()->get("MenuBarInsteadOfToolBar").toBool());
}

void MainWindow::updateLaunchButton()
{
    QMenu* launchMenu = ui->actionLaunchInstance->menu();
    if (launchMenu)
        launchMenu->clear();
    else
        launchMenu = new QMenu(this);
    if (m_selectedInstance) {
        m_selectedInstance->populateLaunchMenu(launchMenu);
        if (m_selectedInstance->typeName() != QLatin1String("Bedrock")) {
            launchMenu->addSeparator();
            auto* quickJoinAct = launchMenu->addAction(tr("Quick Join Server..."));
            connect(quickJoinAct, &QAction::triggered, launchMenu, [this]() {
                if (!m_selectedInstance)
                    return;
                const QString saved = m_selectedInstance->settings()->get("QuickJoinServer").toString();
                bool ok = false;
                const QString addr = QInputDialog::getText(this, tr("Quick Join Server"),
                                                           tr("Server address (host[:port]):"), QLineEdit::Normal, saved, &ok)
                                         .trimmed();
                if (!ok || addr.isEmpty())
                    return;
                m_selectedInstance->settings()->set("QuickJoinServer", addr);
                APPLICATION->launch(m_selectedInstance, LaunchMode::Normal,
                                    std::make_shared<MinecraftTarget>(MinecraftTarget::parse(addr, false)));
            });

            auto* accMenu = launchMenu->addMenu(tr("Default Account"));
            auto accounts = APPLICATION->accounts();
            for (int i = 0; i < accounts->count(); ++i) {
                auto acc = accounts->at(i);
                if (!acc)
                    continue;
                auto* accAct = accMenu->addAction(acc->displayName().isEmpty() ? acc->profileName() : acc->displayName());
                accAct->setCheckable(true);
                accAct->setChecked(accounts->defaultAccount() == acc);
                connect(accAct, &QAction::triggered, launchMenu, [accounts, acc]() {
                    accounts->setDefaultAccount(acc);
                });
            }
        }
    }
    ui->actionLaunchInstance->setMenu(launchMenu);
    updateHeroCard();
}

void MainWindow::updateHeroCard()
{
    if (!m_heroCard)
        return;

    const bool noDays = APPLICATION->settings()->get("ShowGameTimeWithoutDays").toBool();
    if (!m_selectedInstance) {
        const QIcon fallbackIcon = APPLICATION->icons()->getIcon("grass");
        m_heroIconLabel->setPixmap(fallbackIcon.pixmap(52, 52));
        m_heroTitleLabel->setText(tr("No instance selected"));
        m_heroMetaLabel->setText(tr("Select an instance below or create a new Java or Bedrock profile."));
        m_heroEditionChip->setText(BuildConfig.LAUNCHER_DISPLAYNAME.toUpper());
        m_heroEditionChip->setProperty("edition", QStringLiteral("none"));
        m_heroStatusChip->setText(tr("Idle"));
        m_heroStatusChip->setProperty("running", false);
        m_heroLaunchBtn->setEnabled(false);
        m_heroLaunchBtn->setProperty("running", false);
        m_heroLaunchBtn->setText(tr("Launch"));
        m_heroLaunchBtn->setIcon(makePfIcon(PfIcon::Play, QColor(113, 113, 122)));
        if (m_heroMenuBtn) {
            m_heroMenuBtn->setEnabled(false);
            m_heroMenuBtn->setMenu(nullptr);
        }
        if (m_heroProgressBar) {
            m_heroProgressBar->setVisible(false);
        }
        if (m_heroFixBtn) {
            m_heroFixBtn->setVisible(false);
        }
        if (m_heroFriendsBtn) {
            m_heroFriendsBtn->setVisible(false);
        }
        if (m_heroCard) {
            m_heroCard->setStyleSheet(QString());
            m_lastHeroStyleSheet.clear();
        }
        if (m_rightIconBtn)
            m_rightIconBtn->setIcon(fallbackIcon);
        if (m_rightInstName)
            m_rightInstName->setText(tr("No instance"));
        if (m_rightInstSub)
            m_rightInstSub->setText(BuildConfig.LAUNCHER_DISPLAYNAME.toUpper());
        if (m_rightPlaytimeValue) {
            const int totalAll = APPLICATION->instances()->getTotalPlayTime();
            m_rightPlaytimeValue->setText(totalAll > 0 ? Time::prettifyDuration(totalAll, noDays) : QStringLiteral("0s"));
        }
    } else {
        const bool isBedrock = m_selectedInstance->typeName().compare(QStringLiteral("Bedrock"), Qt::CaseInsensitive) == 0;
        const bool isRunning = m_selectedInstance->isRunning();
        const QIcon instIcon = APPLICATION->icons()->getIcon(m_selectedInstance->iconKey());
        m_heroIconLabel->setPixmap(instIcon.pixmap(52, 52));
        m_heroTitleLabel->setText(m_selectedInstance->name());
        m_heroMetaLabel->setText(m_selectedInstance->getStatusbarDescription());
        if (m_heroFixBtn) {
            QString preflightWarning;
            if (m_selectedInstance->typeName() != QLatin1String("Bedrock")) {
                const QString instJava = m_selectedInstance->settings()->get("JavaPath").toString().trimmed();
                const QString globalJava = APPLICATION->settings()->get("JavaPath").toString().trimmed();
                const bool autoJava = APPLICATION->settings()->get("AutomaticJavaDownload").toBool()
                                      || APPLICATION->settings()->get("AutomaticJavaSwitch").toBool();
                const QString resolved = !instJava.isEmpty() ? FS::ResolveExecutable(instJava)
                                                             : FS::ResolveExecutable(globalJava);
                if (resolved.isEmpty() && !autoJava)
                    preflightWarning = tr("No Java runtime configured.");
            } else {
                const QString installPath = m_selectedInstance->settings()->get("BedrockInstallPath").toString().trimmed();
                if (installPath.isEmpty()) {
                    preflightWarning = tr("Bedrock install path is not configured.");
                }
#ifdef Q_OS_LINUX
                else if (!LinuxBedrockRuntime::isRuntimeReady(APPLICATION->dataRoot())
                         && FS::ResolveExecutable(QStringLiteral("mcpelauncher-client")).isEmpty()) {
                    preflightWarning = tr("Linux Bedrock runtime missing.");
                }
#endif
            }
            if (!preflightWarning.isEmpty()) {
                m_heroMetaLabel->setText(m_selectedInstance->getStatusbarDescription() + QStringLiteral("  |  ") + preflightWarning);
                m_heroFixBtn->setVisible(true);
            } else {
                m_heroFixBtn->setVisible(false);
            }
        }
        m_heroEditionChip->setText(isBedrock ? tr("BEDROCK EDITION") : tr("JAVA EDITION"));
        if (m_heroFriendsBtn)
            m_heroFriendsBtn->setVisible(!isBedrock);
        m_heroEditionChip->setProperty("edition", isBedrock ? QStringLiteral("bedrock") : QStringLiteral("java"));
        m_heroStatusChip->setText(isRunning ? tr("Running") : (m_selectedInstance->canLaunch() ? tr("Ready") : tr("Unavailable")));
        m_heroStatusChip->setProperty("running", isRunning);
        m_heroLaunchBtn->setProperty("running", isRunning);
        if (isRunning) {
            m_heroLaunchBtn->setEnabled(true);
            m_heroLaunchBtn->setText(tr("Kill"));
            m_heroLaunchBtn->setIcon(makePfIcon(PfIcon::Stop, QColor(255, 255, 255)));
            if (m_heroMenuBtn) {
                m_heroMenuBtn->setEnabled(false);
                m_heroMenuBtn->setMenu(nullptr);
            }
        } else {
            const bool canLaunch = m_selectedInstance->canLaunch();
            m_heroLaunchBtn->setEnabled(canLaunch);
            m_heroLaunchBtn->setText(tr("Launch"));
            m_heroLaunchBtn->setIcon(makePfIcon(PfIcon::Play, canLaunch ? QColor(2, 44, 34) : QColor(113, 113, 122)));
            if (m_heroMenuBtn) {
                QMenu* menu = ui->actionLaunchInstance->menu();
                m_heroMenuBtn->setMenu(menu);
                m_heroMenuBtn->setEnabled(canLaunch && menu && !menu->isEmpty());
            }
        }
        if (m_heroProgressBar) {
            QObject::disconnect(m_heroTaskProgressConn);
            QObject::disconnect(m_heroTaskFinishedConn);
            if (auto launchTask = m_selectedInstance->getLaunchTask(); launchTask && launchTask->isRunning()) {
                m_heroProgressBar->setVisible(true);
                auto updateBar = [this](qint64 current, qint64 total) {
                    if (!m_heroProgressBar)
                        return;
                    if (total > 0) {
                        m_heroProgressBar->setRange(0, 100);
                        m_heroProgressBar->setValue(qBound(0, static_cast<int>((current * 100) / total), 100));
                    } else {
                        m_heroProgressBar->setRange(0, 0);
                    }
                };
                updateBar(launchTask->getProgress(), launchTask->getTotalProgress());
                m_heroTaskProgressConn = connect(launchTask, &Task::progress, this, updateBar);
                m_heroTaskFinishedConn = connect(launchTask, &Task::finished, this, [this]() {
                    if (m_heroProgressBar)
                        m_heroProgressBar->setVisible(false);
                });
            } else {
                m_heroProgressBar->setVisible(false);
            }
        }
        if (m_heroCard) {
            QString nextStyle;
            if (APPLICATION->settings()->get("DynamicHeroBackdrop").toBool()) {
                struct CachedAccent {
                    qint64 pixmapKey = 0;
                    QColor color;
                };
                static QHash<QString, CachedAccent> s_accentCache;
                const QString iconKey = m_selectedInstance->iconKey();
                const QPixmap sample = instIcon.pixmap(16, 16);
                const qint64 cacheKey = sample.cacheKey();
                QColor accent;
                auto it = s_accentCache.constFind(iconKey);
                if (it != s_accentCache.constEnd() && it->pixmapKey == cacheKey && it->color.isValid()) {
                    accent = it->color;
                } else {
                    if (s_accentCache.size() > 256)
                        s_accentCache.clear();
                    const QImage img = sample.toImage().convertToFormat(QImage::Format_ARGB32);
                    qint64 rSum = 0, gSum = 0, bSum = 0, count = 0;
                    for (int y = 0; y < img.height(); ++y) {
                        for (int x = 0; x < img.width(); ++x) {
                            const QColor c = img.pixelColor(x, y);
                            if (c.alpha() < 128 || c.saturation() < 35)
                                continue;
                            rSum += c.red();
                            gSum += c.green();
                            bSum += c.blue();
                            ++count;
                        }
                    }
                    accent = (count > 0) ? QColor(static_cast<int>(rSum / count), static_cast<int>(gSum / count),
                                                  static_cast<int>(bSum / count))
                                         : QColor(16, 185, 129);
                    s_accentCache.insert(iconKey, { cacheKey, accent });
                }
                const bool isDark = palette().color(QPalette::Window).lightness() < 128;
                const QString base0 = isDark ? QStringLiteral("#14141C") : QStringLiteral("#FFFFFF");
                const QString base1 = isDark ? QStringLiteral("#161A22") : QStringLiteral("#F9FAFB");
                const QString border = isDark ? QStringLiteral("#262634") : QStringLiteral("#D1D5DB");
                const QString tint = QStringLiteral("rgba(%1, %2, %3, %4)")
                                         .arg(accent.red())
                                         .arg(accent.green())
                                         .arg(accent.blue())
                                         .arg(isDark ? QStringLiteral("0.22") : QStringLiteral("0.14"));
                nextStyle =
                    QStringLiteral("QFrame#pfHeroCard { background-color: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 %1, stop:0.6 %2, stop:1 %3); border: 1px solid %4; border-radius: 16px; }")
                        .arg(base0, base1, tint, border);
            }
            if (nextStyle != m_lastHeroStyleSheet) {
                m_lastHeroStyleSheet = nextStyle;
                m_heroCard->setStyleSheet(nextStyle);
            }
        }
        if (m_rightIconBtn)
            m_rightIconBtn->setIcon(instIcon);
        if (m_rightInstName)
            m_rightInstName->setText(m_selectedInstance->name());
        if (m_rightInstSub)
            m_rightInstSub->setText(isBedrock ? tr("BEDROCK") : tr("JAVA"));
        if (m_rightPlaytimeValue) {
            const int64_t played = m_selectedInstance->totalTimePlayed();
            m_rightPlaytimeValue->setText(played > 0 ? Time::prettifyDuration(played, noDays) : QStringLiteral("0s"));
        }
    }

    repolishWidget(m_heroEditionChip);
    repolishWidget(m_heroStatusChip);
    repolishWidget(m_heroLaunchBtn);
}

void MainWindow::updateThemeMenu()
{
    QMenu* themeMenu = ui->actionChangeTheme->menu();

    if (themeMenu) {
        themeMenu->clear();
    } else {
        themeMenu = new QMenu(this);
    }

    auto themes = APPLICATION->themeManager()->getValidApplicationThemes();

    QActionGroup* themesGroup = new QActionGroup(this);

    for (auto* theme : themes) {
        QAction* themeAction = themeMenu->addAction(theme->name());

        themeAction->setCheckable(true);
        if (APPLICATION->settings()->get("ApplicationTheme").toString() == theme->id()) {
            themeAction->setChecked(true);
        }
        themeAction->setActionGroup(themesGroup);

        connect(themeAction, &QAction::triggered, [theme]() {
            APPLICATION->themeManager()->setApplicationTheme(theme->id());
            APPLICATION->settings()->set("ApplicationTheme", theme->id());
        });
    }

    ui->actionChangeTheme->setMenu(themeMenu);
}

void MainWindow::repopulateAccountsMenu()
{
    ui->accountsMenu->clear();

    // NOTE: this is done so the accounts button text is not set to the accounts menu title
    QMenu* accountsButtonMenu = ui->actionAccountsButton->menu();
    if (accountsButtonMenu) {
        accountsButtonMenu->clear();
    } else {
        accountsButtonMenu = new QMenu(this);
        ui->actionAccountsButton->setMenu(accountsButtonMenu);
    }

    auto accounts = APPLICATION->accounts();
    MinecraftAccountPtr defaultAccount = accounts->defaultAccount();

    bool canChangeSkin = defaultAccount && (defaultAccount->accountType() == AccountType::MSA) && !defaultAccount->isActive();
    ui->actionManageSkins->setEnabled(canChangeSkin);

    QString active_profileId = "";
    if (defaultAccount) {
        // this can be called before accountMenuButton exists
        if (ui->actionAccountsButton) {
            auto profileLabel = profileInUseFilter(defaultAccount->displayName(), defaultAccount->isInUse());
            ui->actionAccountsButton->setText(profileLabel);
        }
    }

    QActionGroup* accountsGroup = new QActionGroup(this);

    if (accounts->count() <= 0) {
        ui->actionNoAccountsAdded->setEnabled(false);
        ui->accountsMenu->addAction(ui->actionNoAccountsAdded);
    } else {
        // TODO: Nicer way to iterate?
        for (int i = 0; i < accounts->count(); i++) {
            MinecraftAccountPtr account = accounts->at(i);
            auto profileLabel = profileInUseFilter(account->displayName(), account->isInUse());
            QAction* action = new QAction(profileLabel, this);
            action->setData(i);
            action->setCheckable(true);
            action->setActionGroup(accountsGroup);
            if (defaultAccount == account) {
                action->setChecked(true);
            }

            auto face = account->getFace();
            if (!face.isNull()) {
                action->setIcon(face);
            } else {
                action->setIcon(QIcon::fromTheme("noaccount"));
            }

            const int highestNumberKey = 9;
            if (i < highestNumberKey) {
                action->setShortcut(QKeySequence(tr("Ctrl+%1").arg(i + 1)));
            }

            ui->accountsMenu->addAction(action);
            connect(action, &QAction::triggered, this, &MainWindow::changeActiveAccount);
        }
    }

    ui->accountsMenu->addSeparator();

    ui->actionNoDefaultAccount->setData(-1);
    ui->actionNoDefaultAccount->setChecked(!defaultAccount);
    ui->actionNoDefaultAccount->setActionGroup(accountsGroup);

    ui->accountsMenu->addAction(ui->actionNoDefaultAccount);

    connect(ui->actionNoDefaultAccount, &QAction::triggered, this, &MainWindow::changeActiveAccount);

    ui->accountsMenu->addSeparator();
    ui->accountsMenu->addAction(ui->actionManageSkins);
    ui->accountsMenu->addAction(ui->actionManageAccounts);

    accountsButtonMenu->addActions(ui->accountsMenu->actions());
}

void MainWindow::updatesAllowedChanged(bool allowed)
{
    if (!APPLICATION->updaterEnabled()) {
        return;
    }
    ui->actionCheckUpdate->setEnabled(allowed);
}

/*
 * Assumes the sender is a QAction
 */
void MainWindow::changeActiveAccount()
{
    QAction* sAction = (QAction*)sender();

    // Profile's associated Mojang username
    if (sAction->data().typeId() != QMetaType::Int)
        return;

    QVariant action_data = sAction->data();
    bool valid = false;
    int index = action_data.toInt(&valid);
    if (!valid) {
        index = -1;
    }
    auto accounts = APPLICATION->accounts();
    accounts->setDefaultAccount(index == -1 ? nullptr : accounts->at(index));
    defaultAccountChanged();
}

void MainWindow::defaultAccountChanged()
{
    repopulateAccountsMenu();
    if (m_selectedInstance)
        updateLaunchButton();

    MinecraftAccountPtr account = APPLICATION->accounts()->defaultAccount();

    // FIXME: this needs adjustment for MSA
    if (account && account->profileName() != "") {
        auto profileLabel = profileInUseFilter(account->displayName(), account->isInUse());
        ui->actionAccountsButton->setText(profileLabel);
        auto face = account->getFace();
        if (face.isNull()) {
            ui->actionAccountsButton->setIcon(makePfIcon(PfIcon::Account, QColor(52, 211, 153)));
        } else {
            ui->actionAccountsButton->setIcon(face);
        }
        return;
    }

    // Set the icon to the "no account" icon.
    ui->actionAccountsButton->setIcon(makePfIcon(PfIcon::Account, QColor(52, 211, 153)));
    ui->actionAccountsButton->setText(tr("Accounts"));
}

bool MainWindow::eventFilter(QObject* obj, QEvent* ev)
{
    if (obj == view) {
        if (ev->type() == QEvent::KeyPress) {
            secretEventFilter->input(ev);
            QKeyEvent* keyEvent = static_cast<QKeyEvent*>(ev);
            switch (keyEvent->key()) {
                    /*
                case Qt::Key_Enter:
                case Qt::Key_Return:
                    activateInstance(m_selectedInstance);
                    return true;
                    */
                case Qt::Key_Delete:
                    on_actionDeleteInstance_triggered();
                    return true;
                case Qt::Key_F5:
                    refreshInstances();
                    return true;
                case Qt::Key_F2:
                    on_actionRenameInstance_triggered();
                    return true;
                default:
                    break;
            }
        }
    }
    return QMainWindow::eventFilter(obj, ev);
}


QList<int> stringToIntList(const QString& string)
{
    QStringList split = string.split(',', Qt::SkipEmptyParts);
    QList<int> out;
    for (int i = 0; i < split.size(); ++i) {
        out.append(split.at(i).toInt());
    }
    return out;
}
QString intListToString(const QList<int>& list)
{
    QStringList slist;
    for (int i = 0; i < list.size(); ++i) {
        slist.append(QString::number(list.at(i)));
    }
    return slist.join(',');
}

void MainWindow::onCatToggled(bool state)
{
    setCatBackground(state);
    APPLICATION->settings()->set("TheCat", state);
}

void MainWindow::setCatBackground(bool enabled)
{
    view->setPaintCat(enabled);
    view->viewport()->repaint();
}

void MainWindow::updateCatState()
{
    SettingsObject* settings = APPLICATION->settings();
    const bool catEnabled = settings->get("EnableCat").toBool();
    bool catVisible = settings->get("TheCat").toBool();
    if (!catEnabled && catVisible) {
        settings->set("TheCat", false);
        catVisible = false;
    }

    ui->actionCAT->setVisible(false);
    ui->actionCAT->setChecked(catVisible);
    setCatBackground(catVisible);
}

void MainWindow::runModalTask(Task* task)
{
    connect(task, &Task::failed,
            [this](QString reason) { CustomMessageBox::selectable(this, tr("Error"), reason, QMessageBox::Critical)->show(); });
    connect(task, &Task::succeeded, [this, task]() {
        QStringList warnings = task->warnings();
        if (warnings.count()) {
            CustomMessageBox::selectable(this, tr("Warnings"), warnings.join('\n'), QMessageBox::Warning)->show();
        }
    });
    ProgressDialog loadDialog(this);
    loadDialog.setSkipButton(true, tr("Abort"));
    loadDialog.execWithTask(task);
}

void MainWindow::instanceFromInstanceTask(InstanceTask* rawTask)
{
    unique_qobject_ptr<Task> task(APPLICATION->instances()->wrapInstanceTask(rawTask));
    runModalTask(task.get());
}

void MainWindow::on_actionCopyInstance_triggered()
{
    if (!m_selectedInstance)
        return;

    CopyInstanceDialog copyInstDlg(m_selectedInstance, this);
    if (!copyInstDlg.exec())
        return;

    auto copyTask = new InstanceCopyTask(m_selectedInstance, copyInstDlg.getChosenOptions());
    copyTask->setName(copyInstDlg.instName());
    copyTask->setGroup(copyInstDlg.instGroup());
    copyTask->setIcon(copyInstDlg.iconKey());
    unique_qobject_ptr<Task> task(APPLICATION->instances()->wrapInstanceTask(copyTask));
    runModalTask(task.get());
}

void MainWindow::switchMainTab(int tabIndex)
{
    if (!m_mainStack)
        return;
    m_mainStack->setCurrentIndex(tabIndex);
    ui->instanceToolBar->setVisible(tabIndex == 0);

    const bool inAccounts = (tabIndex == 2 && m_settingsContainer && m_settingsContainer->selectedPage() &&
                             m_settingsContainer->selectedPage()->id() == QLatin1String("accounts"));
    auto setRailActive = [](QToolButton* btn, bool active) {
        if (!btn)
            return;
        const QVariant prev = btn->property("active");
        if (!prev.isValid() || prev.toBool() != active) {
            btn->setProperty("active", active);
            repolishWidget(btn);
        }
    };
    setRailActive(m_navInstancesBtn, tabIndex == 0);
    setRailActive(m_navDownloadBtn, tabIndex == 1);
    setRailActive(m_navSettingsBtn, tabIndex == 2 && !inAccounts);
    setRailActive(m_navAccountsBtn, inAccounts);
    setRailActive(m_navPlayHubBtn, tabIndex == 3);
    setRailActive(m_navServersBtn, tabIndex == 4);
}

void MainWindow::ensureSettingsTab()
{
    if (!m_settingsTab || !APPLICATION->globalSettingsProvider())
        return;

    auto* settingsLayout = qobject_cast<QVBoxLayout*>(m_settingsTab->layout());
    if (!settingsLayout) {
        settingsLayout = new QVBoxLayout(m_settingsTab);
        settingsLayout->setContentsMargins(12, 12, 12, 12);
        settingsLayout->setSpacing(10);

        auto* footerRow = new QHBoxLayout();
        footerRow->setContentsMargins(0, 4, 0, 0);
        footerRow->setSpacing(8);
        footerRow->addStretch(1);

        auto* backBtn = new QPushButton(tr("Back to Instances"), m_settingsTab);
        connect(backBtn, &QPushButton::clicked, this, [this] {
            if (m_settingsContainer) {
                m_settingsContainer->deleteLater();
                m_settingsContainer = nullptr;
            }
            switchMainTab(0);
        });
        footerRow->addWidget(backBtn);

        auto* applyBtn = new QPushButton(tr("Apply Settings"), m_settingsTab);
        applyBtn->setObjectName(QStringLiteral("pfPrimaryBtn"));
        connect(applyBtn, &QPushButton::clicked, this, [this] {
            if (m_settingsContainer && m_settingsContainer->prepareToClose()) {
                emit APPLICATION->globalSettingsApplied();
                m_settingsContainer->deleteLater();
                m_settingsContainer = nullptr;
                switchMainTab(0);
            }
        });
        footerRow->addWidget(applyBtn);

        settingsLayout->addLayout(footerRow);
    }

    if (!m_settingsContainer) {
        m_settingsContainer = new PageContainer(APPLICATION->globalSettingsProvider(), QStringLiteral("launcher"), m_settingsTab);
        connect(m_settingsContainer, &PageContainer::selectedPageChanged, this, [this](BasePage*, BasePage*) {
            if (m_mainStack && m_mainStack->currentIndex() == 2)
                switchMainTab(2);
        });
        settingsLayout->insertWidget(0, m_settingsContainer, 1);
    }
}

void MainWindow::openDownloadTab(const QString& url, const QMap<QString, QString>& extra_info)
{
    if (!m_downloadTab || !m_downloadLayout || m_openingDownloadTab)
        return;
    m_openingDownloadTab = true;
    struct ResetGuard {
        bool& flag;
        ~ResetGuard() { flag = false; }
    } resetGuard{ m_openingDownloadTab };

    QString groupName;
    if (auto* action = qobject_cast<QAction*>(sender())) {
        auto map = action->data().toMap();
        if (map.contains("group"))
            groupName = map["group"].toString();
    }
    if (groupName.isEmpty())
        groupName = APPLICATION->settings()->get("LastUsedGroupForNewInstance").toString();

    if (!m_embeddedNewInst) {
        m_pendingDownloadGroup = groupName;
        m_pendingDownloadUrl = url;
        m_pendingDownloadExtra = extra_info;
        m_hasPendingDownloadTarget = true;
        switchMainTab(1);
        if (!m_creatingEmbeddedNewInst) {
            m_creatingEmbeddedNewInst = true;
            QTimer::singleShot(0, this, [this] {
                m_creatingEmbeddedNewInst = false;
                if (!m_downloadTab || !m_downloadLayout || m_embeddedNewInst)
                    return;
                const QString grp = m_hasPendingDownloadTarget ? m_pendingDownloadGroup : QString();
                const QString pendingUrl = m_hasPendingDownloadTarget ? m_pendingDownloadUrl : QString();
                const QMap<QString, QString> pendingExtra = m_hasPendingDownloadTarget ? m_pendingDownloadExtra : QMap<QString, QString>();
                m_hasPendingDownloadTarget = false;
                m_pendingDownloadExtra.clear();

                m_embeddedNewInst = new NewInstanceDialog(grp, pendingUrl, pendingExtra, m_downloadTab);
                m_embeddedNewInst->setWindowFlags(Qt::Widget);
                m_embeddedNewInst->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
                m_embeddedNewInst->setMinimumSize(0, 0);
                if (m_downloadLayout->indexOf(m_embeddedNewInst) == -1)
                    m_downloadLayout->addWidget(m_embeddedNewInst, 1);

                connect(m_embeddedNewInst, &QDialog::accepted, this, [this] {
                    if (!m_embeddedNewInst)
                        return;
                    APPLICATION->settings()->set("LastUsedGroupForNewInstance", m_embeddedNewInst->instGroup());
                    APPLICATION->settings()->set("LastUsedInstDirForNewInstance", m_embeddedNewInst->instDir());
                    InstanceTask* creationTask = m_embeddedNewInst->extractTask();
                    m_embeddedNewInst->resetForm();
                    switchMainTab(0);
                    if (creationTask)
                        instanceFromInstanceTask(creationTask);
                });
                connect(m_embeddedNewInst, &QDialog::rejected, this, [this] {
                    if (m_embeddedNewInst)
                        m_embeddedNewInst->resetForm();
                    switchMainTab(0);
                });
                m_embeddedNewInst->show();
            });
        }
        return;
    }

    m_embeddedNewInst->applyTarget(groupName, url, extra_info);
    m_embeddedNewInst->show();
    switchMainTab(1);
}

void MainWindow::addInstance(const QString& url, const QMap<QString, QString>& extra_info)
{
    openDownloadTab(url, extra_info);
}

void MainWindow::on_actionAddInstance_triggered()
{
    addInstance();
}

void MainWindow::processURLs(QList<QUrl> urls)
{
    // NOTE: This loop only processes one dropped file!
    for (auto& url : urls) {
        if (url.isEmpty() || url.toString().trimmed().isEmpty())
            continue;

        qDebug() << "Processing" << url;

        // The isLocalFile() check below doesn't work as intended without an explicit scheme.
        if (url.scheme().isEmpty())
            url.setScheme("file");

        ModPlatform::IndexedVersion version;
        QMap<QString, QString> extra_info;
        QUrl local_url;
        if (!url.isLocalFile()) {  // download the remote resource and identify
            if (url.scheme().compare("modrinth", Qt::CaseInsensitive) == 0) {
                const auto packId = ModrinthAPI::getModpackIdFromUrl(url);
                if (!packId.isEmpty()) {
                    extra_info.insert("pack_id", packId);
                    addInstance(url.toString(), extra_info);
                } else {
                    CustomMessageBox::selectable(
                        this, tr("Error"),
                        tr("Unsupported Modrinth link.\n\n%1 currently only supports modpack links such as "
                           "modrinth://modpack/fabulously-optimized.")
                            .arg(BuildConfig.LAUNCHER_DISPLAYNAME),
                        QMessageBox::Critical)
                        ->show();
                }
                continue;
            }

            const bool isExternalURLImport =
                (url.host().toLower() == "import") ||
                (url.path().startsWith("/import", Qt::CaseInsensitive));

            QUrl dl_url;
            if (url.scheme() == "curseforge" || (url.scheme() == BuildConfig.LAUNCHER_APP_BINARY_NAME && url.host() == "install")) {
                // need to find the download link for the modpack / resource
                // format of url curseforge://install?addonId=IDHERE&fileId=IDHERE
                // format of url binaryname://install?platform=curseforge&addonId=IDHERE&fileId=IDHERE
                QUrlQuery query(url);
                
                // check if this is a binaryname:// url
                if (url.scheme() == BuildConfig.LAUNCHER_APP_BINARY_NAME) {
                    // check this is an curseforge platform request
                    if (query.queryItemValue("platform").toLower() != "curseforge") {
                        qDebug() << "Invalid mod distribution platform:" << query.queryItemValue("platform");
                        continue;
                    }
                }

                if (query.allQueryItemValues("addonId").isEmpty() || query.allQueryItemValues("fileId").isEmpty()) {
                    qDebug() << "Invalid curseforge link:" << url;
                    continue;
                }

                auto addonId = query.allQueryItemValues("addonId")[0];
                auto fileId = query.allQueryItemValues("fileId")[0];

                extra_info.insert("pack_id", addonId);
                extra_info.insert("pack_version_id", fileId);

                auto api = FlameAPI();
                auto [job, array] = api.getFile(addonId, fileId);

                connect(job.get(), &Task::failed, this,
                        [this](QString reason) { CustomMessageBox::selectable(this, tr("Error"), reason, QMessageBox::Critical)->show(); });
                connect(job.get(), &Task::succeeded, this, [this, array, addonId, fileId, &dl_url, &version] {
                    qDebug() << "Returned CFURL Json:\n" << array->toStdString().c_str();
                    auto doc = Json::requireDocument(*array);
                    auto data = doc.object()["data"].toObject();
                    // No way to find out if it's a mod or a modpack before here
                    // And also we need to check if it ends with .zip, instead of any better way
                    version = FlameMod::loadIndexedPackVersion(data);
                    auto fileName = version.fileName;

                    // Have to use ensureString then use QUrl to get proper url encoding
                    dl_url = QUrl(version.downloadUrl);
                    if (!dl_url.isValid()) {
                        CustomMessageBox::selectable(
                            this, tr("Error"),
                            tr("The modpack, mod, or resource %1 is blocked for third-parties! Please download it manually.").arg(fileName),
                            QMessageBox::Critical)
                            ->show();
                        return;
                    }

                    QFileInfo dl_file(dl_url.fileName());
                });

                {  // drop stack
                    ProgressDialog dlUrlDialod(this);
                    dlUrlDialod.setSkipButton(true, tr("Abort"));
                    dlUrlDialod.execWithTask(job.get());
                }

            } else if (url.scheme() == BuildConfig.LAUNCHER_APP_BINARY_NAME && !isExternalURLImport) {
                QVariantMap receivedData;
                const QUrlQuery query(url.query());
                const auto items = query.queryItems();
                for (auto it = items.begin(), end = items.end(); it != end; ++it)
                    receivedData.insert(it->first, it->second);
                emit APPLICATION->oauthReplyRecieved(receivedData);
                continue;
            } else if ((url.scheme() == "prismlauncher" || url.scheme() == BuildConfig.LAUNCHER_APP_BINARY_NAME)
                        && isExternalURLImport) {
                // PrismLauncher URL protocol modpack import
                // works for any prism fork
                // preferred import format: prismlauncher://import?url=ENCODED
                const auto host = url.host().toLower();
                const auto path = url.path();

                QString encodedTarget;

                {
                    QUrlQuery query(url);
                    const auto values = query.allQueryItemValues("url");
                    if (!values.isEmpty()) {
                        encodedTarget = values.first();
                    }
                }

                // alternative import format: prismlauncher://import/ENCODED
                if (encodedTarget.isEmpty()) {

                    QString p = path;

                    if (p.startsWith("/import/", Qt::CaseInsensitive)) {
                        p = p.mid(QString("/import/").size());
                    } else if (host == "import" && p.startsWith("/")) {
                        p = p.mid(1);
                    }

                    if (!p.isEmpty() && p != "/import") {
                        encodedTarget = p;
                    }
                }

                if (encodedTarget.isEmpty()) {
                    CustomMessageBox::selectable(
                        this,
                        tr("Error"),
                        tr("Invalid import link: missing 'url' parameter."),
                        QMessageBox::Critical
                    )->show();
                    continue;
                }

                const QString decodedStr = QUrl::fromPercentEncoding(encodedTarget.toUtf8()).trimmed();

                QUrl target = QUrl::fromUserInput(decodedStr);

                // Validate: only allow http(s)
                if (!target.isValid() || (target.scheme() != "https" && target.scheme() != "http")) {
                    CustomMessageBox::selectable(
                        this,
                        tr("Error"),
                        tr("Invalid import link: URL must be http(s)."),
                        QMessageBox::Critical
                    )->show();
                    continue;
                }

                const auto res = QMessageBox::question(
                    this,
                    tr("Install modpack"),
                    tr("Do you want to download and import a modpack from:\n%1\n\nURL:\n%2")
                        .arg(target.host(), target.toString()),
                    QMessageBox::Yes | QMessageBox::No,
                    QMessageBox::Yes
                );
                if (res != QMessageBox::Yes) {
                    continue;
                }

                dl_url = target;
            } else {
                dl_url = url;
            }

            if (!dl_url.isValid()) {
                continue;  // no valid url to download this resource
            }

            const QString path = dl_url.host() + '/' + dl_url.path();
            auto entry = APPLICATION->metacache()->resolveEntry("general", path);
            entry->setStale(true);
            auto dl_job = unique_qobject_ptr<NetJob>(new NetJob(tr("Modpack download"), APPLICATION->network()));
            dl_job->addNetAction(Net::ApiDownload::makeCached(dl_url, entry));
            auto archivePath = entry->getFullPath();

            bool dl_success = false;
            connect(dl_job.get(), &Task::failed, this,
                    [this](QString reason) { CustomMessageBox::selectable(this, tr("Error"), reason, QMessageBox::Critical)->show(); });
            connect(dl_job.get(), &Task::succeeded, this, [&dl_success] { dl_success = true; });

            {  // drop stack
                ProgressDialog dlUrlDialod(this);
                dlUrlDialod.setSkipButton(true, tr("Abort"));
                dlUrlDialod.execWithTask(dl_job.get());
            }

            if (!dl_success) {
                continue;  // no local file to identify
            }
            local_url = QUrl::fromLocalFile(archivePath);

        } else {
            local_url = url;
        }

        auto localFileName = QDir::toNativeSeparators(local_url.toLocalFile());
        QFileInfo localFileInfo(localFileName);

        if (localFileName.isEmpty() || !localFileInfo.exists()) {
            qDebug() << "Ignoring invalid path" << localFileName;
            continue;
        }

        auto type = ResourceUtils::identify(localFileInfo);

        if (ModPlatform::ResourceTypeUtils::VALID_RESOURCES.count(type) == 0) {  // probably instance/modpack
            addInstance(localFileName, extra_info);
            continue;
        }

        if (APPLICATION->instances()->count() <= 0) {
            CustomMessageBox::selectable(this, tr("No instance!"),
                                         tr("No instance available to add the resource to.\nPlease create a new instance before "
                                            "attempting to install this resource again."),
                                         QMessageBox::Critical)
                ->show();
            continue;
        }
        ImportResourceDialog dlg(localFileName, type, this);

        if (dlg.exec() != QDialog::Accepted)
            continue;

        qDebug() << "Adding resource" << localFileName << "to" << dlg.selectedInstanceKey;

        auto inst = APPLICATION->instances()->getInstanceById(dlg.selectedInstanceKey);
        auto minecraftInst = dynamic_cast<MinecraftInstance*>(inst);
        if (!minecraftInst)
            continue;

        switch (type) {
            case ModPlatform::ResourceType::ResourcePack:
                minecraftInst->resourcePackList()->installResourceWithFlameMetadata(localFileName, version);
                break;
            case ModPlatform::ResourceType::TexturePack:
                minecraftInst->texturePackList()->installResourceWithFlameMetadata(localFileName, version);
                break;
            case ModPlatform::ResourceType::DataPack:
                qWarning() << "Importing of Data Packs not supported at this time. Ignoring" << localFileName;
                break;
            case ModPlatform::ResourceType::Mod:
                minecraftInst->loaderModList()->installResourceWithFlameMetadata(localFileName, version);
                break;
            case ModPlatform::ResourceType::ShaderPack:
                minecraftInst->shaderPackList()->installResourceWithFlameMetadata(localFileName, version);
                break;
            case ModPlatform::ResourceType::World:
                minecraftInst->worldList()->installWorld(localFileInfo);
                break;
            case ModPlatform::ResourceType::Unknown:
            default:
                qDebug() << "Can't Identify" << localFileName << "Ignoring it.";
                break;
        }
    }
}

void MainWindow::on_actionREDDIT_triggered()
{
    DesktopServices::openUrl(QUrl(BuildConfig.SUBREDDIT_URL));
}

void MainWindow::on_actionDISCORD_triggered()
{
    DesktopServices::openUrl(QUrl(BuildConfig.DISCORD_URL));
}

void MainWindow::on_actionMATRIX_triggered()
{
    DesktopServices::openUrl(QUrl(BuildConfig.MATRIX_URL));
}

void MainWindow::on_actionChangeInstIcon_triggered()
{
    if (!m_selectedInstance)
        return;

    IconPickerDialog dlg(this);
    dlg.execWithSelection(m_selectedInstance->iconKey());
    if (dlg.result() == QDialog::Accepted) {
        m_selectedInstance->setIconKey(dlg.selectedIconKey);
        auto icon = APPLICATION->icons()->getIcon(dlg.selectedIconKey);
        ui->actionChangeInstIcon->setIcon(icon);
        if (changeIconButton)
            changeIconButton->setIcon(icon);
        updateHeroCard();
    }
}

void MainWindow::iconUpdated(QString icon)
{
    if (icon == m_currentInstIcon) {
        auto new_icon = APPLICATION->icons()->getIcon(m_currentInstIcon);
        ui->actionChangeInstIcon->setIcon(new_icon);
        if (changeIconButton)
            changeIconButton->setIcon(new_icon);
        updateHeroCard();
    }
}

void MainWindow::updateInstanceToolIcon(QString new_icon)
{
    m_currentInstIcon = new_icon;
    auto icon = APPLICATION->icons()->getIcon(m_currentInstIcon);
    ui->actionChangeInstIcon->setIcon(icon);
    if (changeIconButton)
        changeIconButton->setIcon(icon);
    updateHeroCard();
}

void MainWindow::setSelectedInstanceById(const QString& id)
{
    if (id.isNull())
        return;
    const QModelIndex index = APPLICATION->instances()->getInstanceIndexById(id);
    if (index.isValid()) {
        QModelIndex selectionIndex = proxymodel->mapFromSource(index);
        view->selectionModel()->setCurrentIndex(selectionIndex, QItemSelectionModel::ClearAndSelect);
        updateStatusCenter();
    }
}

void MainWindow::on_actionChangeInstGroup_triggered()
{
    if (!m_selectedInstance)
        return;

    InstanceId instId = m_selectedInstance->id();
    QString src(APPLICATION->instances()->getInstanceGroup(instId));

    QStringList groups = APPLICATION->instances()->getGroups();
    groups.prepend("");
    int index = groups.indexOf(src);
    bool ok = false;
    QString dst = QInputDialog::getItem(this, tr("Group name"), tr("Enter a new group name."), groups, index, true, &ok);
    dst = dst.simplified();

    if (ok) {
        APPLICATION->instances()->setInstanceGroup(instId, dst);
    }
}

void MainWindow::deleteGroup(QString group)
{
    Q_ASSERT(!group.isEmpty());

    const int reply = QMessageBox::question(this, tr("Delete group"), tr("Are you sure you want to delete the group '%1'?").arg(group),
                                            QMessageBox::Yes | QMessageBox::No);
    if (reply == QMessageBox::Yes)
        APPLICATION->instances()->deleteGroup(group);
}

void MainWindow::setGroupIcon(QString group)
{
    Q_ASSERT(!group.isEmpty());

    InstanceList* instances = APPLICATION->instances();

    IconPickerDialog dlg(this);
    dlg.execWithSelection(instances->getGroupIconKey(group));

    if (dlg.result() == QDialog::Accepted) {
        instances->setGroupIconKey(group, dlg.selectedIconKey);
        view->updateGeometries();
        view->viewport()->update();
    }
}

void MainWindow::removeGroupIcon(QString group)
{
    Q_ASSERT(!group.isEmpty());

    InstanceList* instances = APPLICATION->instances();
    instances->setGroupIconKey(group, "");
    view->updateGeometries();
    view->viewport()->update();
}

void MainWindow::renameGroup(QString group)
{
    Q_ASSERT(!group.isEmpty());

    QString name = QInputDialog::getText(this, tr("Rename group"), tr("Enter a new group name."), QLineEdit::Normal, group);
    name = name.simplified();
    if (name.isNull() || name == group)
        return;

    const bool empty = name.isEmpty();
    const bool duplicate = APPLICATION->instances()->getGroups().contains(name, Qt::CaseInsensitive) && group.toLower() != name.toLower();

    if (empty || duplicate) {
        QMessageBox::warning(this, tr("Cannot rename group"), empty ? tr("Cannot set empty name.") : tr("Group already exists. :/"));
        return;
    }

    APPLICATION->instances()->renameGroup(group, name);
}

void MainWindow::undoTrashInstance()
{
    if (!APPLICATION->instances()->undoTrashInstance())
        QMessageBox::warning(
            this, tr("Failed to undo trashing instance"),
            tr("Some instances and shortcuts could not be restored.\nPlease check your trashbin to manually restore them."));
    ui->actionUndoTrashInstance->setEnabled(APPLICATION->instances()->trashedSomething());
}

void MainWindow::on_actionViewLauncherRootFolder_triggered()
{
    DesktopServices::openPath(".");
}

void MainWindow::on_actionViewInstanceFolder_triggered()
{
    QString str = APPLICATION->settings()->get("InstanceDir").toString();
    DesktopServices::openPath(str);
}

void MainWindow::on_actionViewCentralModsFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->settings()->get("CentralModsDir").toString(), true);
}

void MainWindow::on_actionViewSkinsFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->settings()->get("SkinsDir").toString(), true);
}

void MainWindow::on_actionViewIconThemeFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->themeManager()->getIconThemesFolder().path(), true);
}

void MainWindow::on_actionViewWidgetThemeFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->themeManager()->getApplicationThemesFolder().path(), true);
}

void MainWindow::on_actionViewCatPackFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->themeManager()->getCatPacksFolder().path(), true);
}

void MainWindow::on_actionViewIconsFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->icons()->getDirectory(), true);
}

void MainWindow::on_actionViewLogsFolder_triggered()
{
    DesktopServices::openPath("logs", true);
}

void MainWindow::on_actionViewJavaFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->javaPath(), true);
}

void MainWindow::on_actionViewTemplateFolder_triggered()
{
    DesktopServices::openPath(APPLICATION->settings()->get("TemplateDir").toString(), true);
}

void MainWindow::refreshInstances()
{
    APPLICATION->instances()->loadList();
}

void MainWindow::attachUpdater(ExternalUpdater* updater)
{
    if (!updater)
        return;

    connect(updater, &ExternalUpdater::canCheckForUpdatesChanged, this, &MainWindow::updatesAllowedChanged, Qt::UniqueConnection);
    connect(
        updater, &ExternalUpdater::updateAvailable, this,
        [this](const QString&, const QString& tag, const QString&, const QString&) {
            if (!m_updateAvailableBtn)
                return;
            m_updateAvailableBtn->setText(tr("Update Available (%1)").arg(tag));
            m_updateAvailableBtn->setVisible(true);
        },
        Qt::UniqueConnection);
    connect(
        updater, &ExternalUpdater::updateCleared, this,
        [this]() {
            if (m_updateAvailableBtn)
                m_updateAvailableBtn->setVisible(false);
        },
        Qt::UniqueConnection);
}

void MainWindow::checkForUpdates()
{
    if (APPLICATION->updaterEnabled()) {
        APPLICATION->triggerUpdateCheck();
    } else {
        qWarning() << "Updater not set up. Cannot check for updates.";
    }
}

void MainWindow::on_actionSettings_triggered()
{
    ensureSettingsTab();
    if (m_settingsContainer)
        m_settingsContainer->selectPage(QStringLiteral("launcher"));
    switchMainTab(2);
}

void MainWindow::globalSettingsClosed()
{
    // FIXME: quick HACK to make this work. improve, optimize.
    APPLICATION->instances()->loadList();
    proxymodel->invalidate();
    proxymodel->sort(0);
    updateMainToolBar();
    updateLaunchButton();
    updateThemeMenu();
    updateCatState();
    updateStatusCenter();
    // This needs to be done to prevent UI elements disappearing in the event the config is changed
    // but Prism Launcher exits abnormally, causing the window state to never be saved:
    APPLICATION->settings()->set("MainWindowState", QString::fromUtf8(saveState().toBase64()));
    update();
}

void MainWindow::on_actionEditInstance_triggered()
{
    if (!m_selectedInstance)
        return;

    if (m_selectedInstance->canEdit()) {
        APPLICATION->showInstanceWindow(m_selectedInstance);
    } else {
        CustomMessageBox::selectable(this, tr("Instance not editable"),
                                     tr("This instance is not editable. It may be broken, invalid, or too old. Check logs for details."),
                                     QMessageBox::Critical)
            ->show();
    }
}

void MainWindow::on_actionManageSkins_triggered()
{
    auto account = APPLICATION->accounts()->defaultAccount();

    if (account && (account->accountType() == AccountType::MSA) && !account->isActive()) {
        SkinManageDialog dialog(this, account);
        dialog.exec();
    }
}

void MainWindow::on_actionManageAccounts_triggered()
{
    ensureSettingsTab();
    if (m_settingsContainer)
        m_settingsContainer->selectPage(QStringLiteral("accounts"));
    switchMainTab(2);
}

void MainWindow::on_actionReportBug_triggered()
{
    DesktopServices::openUrl(QUrl(BuildConfig.BUG_TRACKER_URL));
}

void MainWindow::on_actionClearMetadata_triggered()
{
    // This if contains side effects!
    if (!APPLICATION->metacache()->evictAll()) {
        CustomMessageBox::selectable(this, tr("Error"),
                                     tr("Metadata cache clear Failed!\nTo clear the metadata cache manually, press Folders -> View "
                                        "Launcher Root Folder, and after closing the launcher delete the folder named \"meta\"\n"),
                                     QMessageBox::Warning)
            ->show();
    }

    APPLICATION->metacache()->SaveNow();
}

#ifdef Q_OS_MAC
void MainWindow::on_actionAddToPATH_triggered()
{
    auto binaryPath = APPLICATION->applicationFilePath();
    auto targetPath = QString("/usr/local/bin/%1").arg(BuildConfig.LAUNCHER_APP_BINARY_NAME);
    qDebug() << "Symlinking" << binaryPath << "to" << targetPath;

    QStringList args;
    args << "-e";
    args << QString("do shell script \"mkdir -p /usr/local/bin && ln -sf '%1' '%2'\" with administrator privileges")
                .arg(binaryPath, targetPath);
    auto outcome = QProcess::execute("/usr/bin/osascript", args);
    if (!outcome) {
        QMessageBox::information(this, tr("Successfully added %1 to PATH").arg(BuildConfig.LAUNCHER_DISPLAYNAME),
                                 tr("%1 was successfully added to your PATH. You can now start it by running `%2`.")
                                     .arg(BuildConfig.LAUNCHER_DISPLAYNAME, BuildConfig.LAUNCHER_APP_BINARY_NAME));
    } else {
        QMessageBox::critical(this, tr("Failed to add %1 to PATH").arg(BuildConfig.LAUNCHER_DISPLAYNAME),
                              tr("An error occurred while trying to add %1 to PATH").arg(BuildConfig.LAUNCHER_DISPLAYNAME));
    }
}
#endif

void MainWindow::on_actionOpenWiki_triggered()
{
    DesktopServices::openUrl(QUrl(BuildConfig.WIKI_URL));
}

void MainWindow::onCatChanged(int)
{
    setCatBackground(APPLICATION->settings()->get("TheCat").toBool());
}

void MainWindow::on_actionAbout_triggered()
{
    AboutDialog dialog(this);
    dialog.exec();
}

void MainWindow::on_actionDeleteInstance_triggered()
{
    if (!m_selectedInstance) {
        return;
    }

    if (m_selectedInstance->isRunning()) {
        CustomMessageBox::selectable(this, tr("Cannot Delete Running Instance"),
                                     tr("The selected instance is currently running and cannot be deleted. Please stop the instance before "
                                        "attempting to delete it."),
                                     QMessageBox::Warning, QMessageBox::Ok)
            ->exec();
        return;
    }
    auto id = m_selectedInstance->id();

    QString shortcutStr;
    auto shortcuts = m_selectedInstance->shortcuts();
    if (!shortcuts.isEmpty())
        shortcutStr = tr(" and its %n registered shortcut(s)", "", shortcuts.size());
    auto response = CustomMessageBox::selectable(this, tr("Confirm Deletion"),
                                                 tr("You are about to delete \"%1\"%2.\n"
                                                    "This may be permanent and will completely delete the instance.\n\n"
                                                    "Are you sure?")
                                                     .arg(m_selectedInstance->name(), shortcutStr),
                                                 QMessageBox::Warning, QMessageBox::Yes | QMessageBox::No, QMessageBox::No)
                        ->exec();

    if (response != QMessageBox::Yes)
        return;

    if (!checkLinkedInstances(id, this, tr("Deleting")))
        return;

    if (APPLICATION->instances()->trashInstance(id)) {
        ui->actionUndoTrashInstance->setEnabled(APPLICATION->instances()->trashedSomething());
    } else {
        APPLICATION->instances()->deleteInstance(id);
    }
    APPLICATION->settings()->set("SelectedInstance", QString());
    selectionBad();
}

void MainWindow::on_actionExportInstanceZip_triggered()
{
    if (m_selectedInstance) {
        ExportInstanceDialog dlg(m_selectedInstance, this);
        dlg.exec();
    }
}

void MainWindow::on_actionExportInstanceMrPack_triggered()
{
    if (m_selectedInstance) {
        auto instance = dynamic_cast<MinecraftInstance*>(m_selectedInstance);
        if (instance != nullptr) {
            ExportPackDialog dlg(instance, this);
            dlg.exec();
        }
    }
}

void MainWindow::on_actionExportInstanceFlamePack_triggered()
{
    if (m_selectedInstance) {
        auto instance = dynamic_cast<MinecraftInstance*>(m_selectedInstance);
        if (instance) {
            if (auto cmp = instance->getPackProfile()->getComponent("net.minecraft");
                cmp && cmp->getVersionFile() && cmp->getVersionFile()->type == "snapshot") {
                QMessageBox msgBox(this);
                msgBox.setText("Snapshots are currently not supported by CurseForge modpacks.");
                msgBox.exec();
                return;
            }
            ExportPackDialog dlg(instance, this, ModPlatform::ResourceProvider::FLAME);
            dlg.exec();
        }
    }
}

void MainWindow::on_actionRenameInstance_triggered()
{
    if (m_selectedInstance) {
        view->edit(view->currentIndex());
    }
}

void MainWindow::on_actionViewSelectedInstFolder_triggered()
{
    if (m_selectedInstance) {
        QString str = m_selectedInstance->instanceRoot();
        DesktopServices::openPath(QFileInfo(str));
    }
}

void MainWindow::closeEvent(QCloseEvent* event)
{
    if (m_serversHubWidget && m_serversHubWidget->hasRunningServer()) {
        const auto reply = QMessageBox::warning(
            this, tr("Server Still Running"),
            tr("Local server '%1' is still running.\nStopping it cleanly before exiting may take a few seconds to save the world.\n\n"
               "Stop the server and quit?")
                .arg(m_serversHubWidget->runningServerName()),
            QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel);
        if (reply != QMessageBox::Yes) {
            event->ignore();
            return;
        }
        m_serversHubWidget->stopAllServers();
    }
    // Save the window state and geometry.
    APPLICATION->settings()->set("MainWindowState", QString::fromUtf8(saveState().toBase64()));
    APPLICATION->settings()->set("MainWindowGeometry", QString::fromUtf8(saveGeometry().toBase64()));
    instanceToolbarSetting->set(QString::fromUtf8(ui->instanceToolBar->getVisibilityState().toBase64()));
    event->accept();
    emit isClosing();
}

void MainWindow::changeEvent(QEvent* event)
{
    if (event->type() == QEvent::LanguageChange) {
        retranslateUi();
    } else if (event->type() == QEvent::StyleChange || event->type() == QEvent::PaletteChange) {
        updateHeroCard();
    }
    QMainWindow::changeEvent(event);
}

void MainWindow::instanceActivated(QModelIndex index)
{
    if (!index.isValid())
        return;
    QString id = index.data(InstanceList::InstanceIDRole).toString();
    BaseInstance* inst = APPLICATION->instances()->getInstanceById(id);
    if (!inst)
        return;

    if (APPLICATION->settings()->get("EditInstanceOnDoubleClick").toBool()) {
        if (inst->canEdit()) {
            APPLICATION->showInstanceWindow(inst);
        } else {
            CustomMessageBox::selectable(this, tr("Instance not editable"),
                                         tr("This instance is not editable. It may be broken, invalid, or too old. Check logs for details."),
                                         QMessageBox::Critical)
                ->show();
        }
        return;
    }

    activateInstance(inst);
}

void MainWindow::on_actionLaunchInstance_triggered()
{
    if (m_selectedInstance && !m_selectedInstance->isRunning()) {
        APPLICATION->launch(m_selectedInstance);
    }
}

void MainWindow::activateInstance(BaseInstance* instance)
{
    APPLICATION->launch(instance);
}

void MainWindow::on_actionKillInstance_triggered()
{
    if (m_selectedInstance && m_selectedInstance->isRunning()) {
        APPLICATION->kill(m_selectedInstance);
    }
}

void MainWindow::on_actionCreateInstanceShortcut_triggered()
{
    if (!m_selectedInstance)
        return;

    CreateShortcutDialog shortcutDlg(m_selectedInstance, this);
    if (!shortcutDlg.exec())
        return;
    shortcutDlg.createShortcut();
}

void MainWindow::taskEnd()
{
    QObject* sender = QObject::sender();
    if (sender == m_versionLoadTask)
        m_versionLoadTask = NULL;

    sender->deleteLater();
}

void MainWindow::startTask(Task* task)
{
    connect(task, &Task::succeeded, this, &MainWindow::taskEnd);
    connect(task, &Task::failed, this, &MainWindow::taskEnd);
    task->start();
}

void MainWindow::instanceChanged(const QModelIndex& current, [[maybe_unused]] const QModelIndex& previous)
{
    if (!current.isValid()) {
        APPLICATION->settings()->set("SelectedInstance", QString());
        selectionBad();
        return;
    }
    if (m_selectedInstance) {
        disconnect(m_selectedInstance, &BaseInstance::runningStatusChanged, this, &MainWindow::refreshCurrentInstance);
        disconnect(m_selectedInstance, &BaseInstance::profilerChanged, this, &MainWindow::refreshCurrentInstance);
    }
    QString id = current.data(InstanceList::InstanceIDRole).toString();
    m_selectedInstance = APPLICATION->instances()->getInstanceById(id);
    if (m_selectedInstance) {
        ui->instanceToolBar->setEnabled(true);
        setInstanceActionsEnabled(true);
        ui->actionLaunchInstance->setEnabled(m_selectedInstance->canLaunch());

        ui->actionKillInstance->setEnabled(m_selectedInstance->isRunning());
        ui->actionExportInstance->setEnabled(m_selectedInstance->canExport());
        if (renameButton)
            renameButton->setText(m_selectedInstance->name());
        m_statusLeft->setText(m_selectedInstance->getStatusbarDescription());
        updateStatusCenter();
        updateInstanceToolIcon(m_selectedInstance->iconKey());

        updateLaunchButton();

        APPLICATION->settings()->set("SelectedInstance", m_selectedInstance->id());

        connect(m_selectedInstance, &BaseInstance::runningStatusChanged, this, &MainWindow::refreshCurrentInstance);
        connect(m_selectedInstance, &BaseInstance::profilerChanged, this, &MainWindow::refreshCurrentInstance);
    } else {
        APPLICATION->settings()->set("SelectedInstance", QString());
        selectionBad();
        return;
    }
}

void MainWindow::instanceSelectRequest(QString id)
{
    setSelectedInstanceById(id);
}

void MainWindow::instanceDataChanged(const QModelIndex& topLeft, const QModelIndex& bottomRight)
{
    auto current = view->selectionModel()->currentIndex();
    QItemSelection test(topLeft, bottomRight);
    if (test.contains(current)) {
        instanceChanged(current, current);
    }
}

void MainWindow::selectionBad()
{
    // start by reseting everything...
    m_selectedInstance = nullptr;
    m_statusLeft->setText(tr("No instance selected"));

    statusBar()->clearMessage();
    ui->instanceToolBar->setEnabled(false);
    setInstanceActionsEnabled(false);
    updateLaunchButton();
    if (renameButton)
        renameButton->setText(tr("Rename Instance"));
    updateInstanceToolIcon("grass");

    // ...and then see if we can enable the previously selected instance
    setSelectedInstanceById(APPLICATION->settings()->get("SelectedInstance").toString());
}

void MainWindow::checkInstancePathForProblems()
{
    QString instanceFolder = APPLICATION->settings()->get("InstanceDir").toString();
    if (FS::checkProblemticPathJava(QDir(instanceFolder))) {
        QMessageBox warning(this);
        warning.setText(tr("Your instance folder contains \'!\' and this is known to cause Java problems!"));
        warning.setInformativeText(tr("You have now two options: <br/>"
                                      " - change the instance folder in the settings <br/>"
                                      " - move this installation of %1 to a different folder")
                                       .arg(BuildConfig.LAUNCHER_DISPLAYNAME));
        warning.setDefaultButton(QMessageBox::Ok);
        warning.exec();
    }
    auto tempFolderText =
        tr("This is a problem: <br/>"
           " - The launcher will likely be deleted without warning by the operating system <br/>"
           " - close the launcher now and extract it to a real location, not a temporary folder");
    QString pathfoldername = QDir(instanceFolder).absolutePath();
    if (pathfoldername.contains("Rar$", Qt::CaseInsensitive)) {
        QMessageBox warning(this);
        warning.setText(tr("Your instance folder contains \'Rar$\' - that means you haven't extracted the launcher archive!"));
        warning.setInformativeText(tempFolderText);
        warning.setDefaultButton(QMessageBox::Ok);
        warning.exec();
    } else if (pathfoldername.startsWith(QDir::tempPath()) || pathfoldername.contains("/TempState/")) {
        QMessageBox warning(this);
        warning.setText(tr("Your instance folder is in a temporary folder: \'%1\'!").arg(QDir::tempPath()));
        warning.setInformativeText(tempFolderText);
        warning.setDefaultButton(QMessageBox::Ok);
        warning.exec();
    }
}

void MainWindow::updateStatusCenter()
{
    m_statusCenter->setVisible(APPLICATION->settings()->get("ShowGlobalGameTime").toBool());

    int timePlayed = APPLICATION->instances()->getTotalPlayTime();
    if (timePlayed > 0) {
        m_statusCenter->setText(
            tr("Total playtime: %1")
                .arg(Time::prettifyDuration(timePlayed, APPLICATION->settings()->get("ShowGameTimeWithoutDays").toBool())));
    }
}
// "Instance actions" are actions that require an instance to be selected (i.e. "new instance" is not here)
// Actions that also require other conditions (e.g. a running instance) won't be changed.
void MainWindow::setInstanceActionsEnabled(bool enabled)
{
    ui->actionEditInstance->setEnabled(enabled);
    ui->actionChangeInstGroup->setEnabled(enabled);
    ui->actionViewSelectedInstFolder->setEnabled(enabled);
    ui->actionExportInstance->setEnabled(enabled);
    ui->actionDeleteInstance->setEnabled(enabled);
    ui->actionCopyInstance->setEnabled(enabled);
    ui->actionCreateInstanceShortcut->setEnabled(enabled);
}

void MainWindow::refreshCurrentInstance()
{
    auto current = view->selectionModel()->currentIndex();
    instanceChanged(current, current);
}
