// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2024 Tayou <git@tayou.org>
 *  Copyright (C) 2024 TheKodeToad <TheKodeToad@proton.me>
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
#include "DarkTheme.h"

#include <QObject>

QString DarkTheme::id()
{
    return "dark";
}

QString DarkTheme::name()
{
    return QObject::tr("Dark (PrismFork)");
}

QPalette DarkTheme::colorScheme()
{
    // LeviLauncher Hero dark obsidian palette with Emerald #10B981 brand accent
    QPalette darkPalette;
    darkPalette.setColor(QPalette::Window, QColor(11, 11, 15));
    darkPalette.setColor(QPalette::WindowText, QColor(250, 250, 250));
    darkPalette.setColor(QPalette::Base, QColor(17, 17, 22));
    darkPalette.setColor(QPalette::AlternateBase, QColor(22, 22, 30));
    darkPalette.setColor(QPalette::ToolTipBase, QColor(24, 24, 34));
    darkPalette.setColor(QPalette::ToolTipText, QColor(250, 250, 250));
    darkPalette.setColor(QPalette::Text, QColor(250, 250, 250));
    darkPalette.setColor(QPalette::Button, QColor(22, 22, 30));
    darkPalette.setColor(QPalette::ButtonText, QColor(244, 244, 245));
    darkPalette.setColor(QPalette::BrightText, QColor(248, 113, 113));
    darkPalette.setColor(QPalette::Link, QColor(56, 189, 248));
    darkPalette.setColor(QPalette::Highlight, QColor(16, 185, 129));
    darkPalette.setColor(QPalette::HighlightedText, QColor(2, 44, 34));
    darkPalette.setColor(QPalette::PlaceholderText, QColor(113, 113, 122));
    return fadeInactive(darkPalette, fadeAmount(), fadeColor());
}

double DarkTheme::fadeAmount()
{
    return 0.45;
}

QColor DarkTheme::fadeColor()
{
    return QColor(17, 17, 22);
}

bool DarkTheme::hasStyleSheet()
{
    return true;
}

QString DarkTheme::appStyleSheet()
{
    return QStringLiteral(
        "QMainWindow, QDialog { background-color: #0B0B0F; color: #FAFAFA; }\n"
        "QToolTip { color: #FAFAFA; background-color: #181822; border: 1px solid #2E2E3B; border-radius: 6px; padding: 5px 8px; }\n"
        "QMenuBar { background-color: #111116; color: #E4E4E7; border-bottom: 1px solid #22222B; }\n"
        "QMenuBar::item:selected, QMenu::item:selected { background-color: rgba(16, 185, 129, 0.22); color: #FAFAFA; border-radius: 6px; }\n"
        "QMenu { background-color: #14141A; color: #FAFAFA; border: 1px solid #272734; border-radius: 8px; padding: 4px; }\n"
        "QMenu::item { padding: 6px 22px 6px 10px; border-radius: 6px; }\n"
        "QMenu::separator { height: 1px; background: #24242F; margin: 4px 8px; }\n"
        "QToolBar#mainToolBar { background-color: #111116; border: none; border-bottom: 1px solid #22222B; spacing: 8px; padding: 6px 14px; }\n"
        "QToolBar#mainToolBar QToolButton { background-color: #181820; color: #D4D4D8; border: 1px solid #2A2A35; border-radius: 12px; padding: 4px 12px; font-size: 11px; font-weight: 500; }\n"
        "QToolBar#mainToolBar QToolButton:hover { background-color: #20202C; border-color: #3A3A4A; color: #FAFAFA; }\n"
        "QToolBar#mainToolBar QToolButton#pfTopCreateBtn { background-color: #1C1C24; color: #FAFAFA; border: 1px solid #2E2E3B; font-weight: 600; }\n"
        "QToolBar#mainToolBar QToolButton#pfTopCreateBtn:hover { background-color: #252532; border-color: #3F3F52; }\n"
        "QToolBar#mainToolBar QToolButton#pfUpdateBtn { background-color: rgba(16, 185, 129, 0.16); color: #34D399; border: 1px solid rgba(16, 185, 129, 0.45); font-weight: 700; }\n"
        "QToolBar#mainToolBar QToolButton#pfUpdateBtn:hover { background-color: rgba(16, 185, 129, 0.28); color: #FAFAFA; border-color: #34D399; }\n"
        "QLabel#pfBrandTitle { color: #FAFAFA; font-weight: 700; font-size: 13px; padding-right: 4px; }\n"
        "QLabel#pfBrandBadge { background-color: rgba(16, 185, 129, 0.12); color: #34D399; border: 1px solid rgba(16, 185, 129, 0.28); border-radius: 9px; padding: 2px 8px; font-size: 10px; font-weight: 600; }\n"
        "QWidget#pfNavRail { background-color: #0F0F14; border-right: 1px solid #22222B; }\n"
        "QWidget#pfNavRail QToolButton { background-color: transparent; color: #9CA3AF; border: 1px solid transparent; border-radius: 12px; padding: 6px; }\n"
        "QWidget#pfNavRail QToolButton:hover { background-color: #181822; color: #FAFAFA; }\n"
        "QWidget#pfNavRail QToolButton[active=\"true\"] { background-color: rgba(16, 185, 129, 0.14); border: 1px solid rgba(16, 185, 129, 0.34); border-left: 3px solid #10B981; color: #34D399; }\n"
        "QFrame#pfHeroCard { background-color: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 #14141C, stop:0.65 #161A22, stop:1 #11221D); border: 1px solid #262634; border-radius: 16px; }\n"
        "QLabel#pfHeroTitle { color: #FAFAFA; font-size: 20px; font-weight: 800; }\n"
        "QLabel#pfHeroMeta { color: #A1A1AA; font-size: 12px; }\n"
        "QLabel#pfHeroEditionChip[edition=\"java\"] { background-color: rgba(56, 189, 248, 0.15); color: #38BDF8; border: 1px solid rgba(56, 189, 248, 0.35); border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroEditionChip[edition=\"bedrock\"] { background-color: rgba(16, 185, 129, 0.16); color: #34D399; border: 1px solid rgba(16, 185, 129, 0.36); border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroEditionChip[edition=\"none\"] { background-color: rgba(161, 161, 170, 0.14); color: #A1A1AA; border: 1px solid #2A2A36; border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroStatusChip { background-color: rgba(16, 185, 129, 0.12); color: #34D399; border: 1px solid rgba(16, 185, 129, 0.28); border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 600; }\n"
        "QLabel#pfHeroStatusChip[running=\"true\"] { background-color: rgba(245, 158, 11, 0.16); color: #FBBF24; border-color: rgba(245, 158, 11, 0.36); }\n"
        "QToolButton#pfHeroLaunchBtn { background-color: #10B981; color: #022C22; border: none; border-radius: 14px; padding: 10px 22px; font-weight: 800; font-size: 13px; }\n"
        "QToolButton#pfHeroLaunchBtn:hover { background-color: #34D399; }\n"
        "QToolButton#pfHeroLaunchBtn:pressed { background-color: #059669; }\n"
        "QToolButton#pfHeroLaunchBtn[running=\"true\"] { background-color: #EF4444; color: #FFFFFF; }\n"
        "QToolButton#pfHeroLaunchBtn[running=\"true\"]:hover { background-color: #F87171; }\n"
        "QToolButton#pfHeroLaunchBtn:disabled { background-color: #1E1E28; color: #71717A; }\n"
        "QToolButton#pfHeroMenuBtn { background-color: #059669; color: #022C22; border: none; border-radius: 12px; padding: 10px 8px; font-weight: 700; }\n"
        "QToolButton#pfHeroMenuBtn:hover { background-color: #10B981; }\n"
        "QToolButton#pfHeroMenuBtn:disabled { background-color: #1E1E28; color: #71717A; }\n"
        "QTabBar#pfEditionTabs { background: transparent; }\n"
        "QTabBar#pfEditionTabs::tab { background-color: #14141A; color: #A1A1AA; border: 1px solid #24242E; border-radius: 10px; padding: 6px 14px; margin-right: 6px; font-weight: 600; }\n"
        "QTabBar#pfEditionTabs::tab:hover { background-color: #1C1C26; color: #FAFAFA; }\n"
        "QTabBar#pfEditionTabs::tab:selected { background-color: rgba(16, 185, 129, 0.16); border-color: rgba(16, 185, 129, 0.38); color: #34D399; }\n"
        "QToolBar#instanceToolBar { background-color: #111116; border: none; border-left: 1px solid #22222B; spacing: 5px; padding: 10px 10px; }\n"
        "QFrame#pfRightInstCard { background-color: #16161D; border: 1px solid #24242F; border-radius: 10px; }\n"
        "QToolButton#pfRightIconBtn { background-color: #1E1E28; border: 1px solid #2C2C3A; border-radius: 8px; padding: 2px; }\n"
        "QToolButton#pfRightIconBtn:hover { border-color: #10B981; }\n"
        "QLabel#pfRightInstName { color: #FAFAFA; font-size: 11px; font-weight: 700; }\n"
        "QLabel#pfRightInstSub { color: #34D399; font-size: 10px; font-weight: 600; }\n"
        "QToolBar#instanceToolBar QToolButton { background-color: #16161D; color: #E4E4E7; border: 1px solid #24242F; border-radius: 8px; padding: 6px 10px; text-align: left; }\n"
        "QToolBar#instanceToolBar QToolButton:hover { background-color: #1E1E28; border-color: #363646; }\n"
        "QToolBar#instanceToolBar QToolButton:disabled { background-color: #121218; color: #52525B; border-color: #1C1C24; }\n"
        "QToolBar#instanceToolBar QToolButton[danger=\"true\"]:enabled { color: #F87171; border-color: rgba(239, 68, 68, 0.28); }\n"
        "QToolBar#instanceToolBar QToolButton[danger=\"true\"]:enabled:hover { background-color: rgba(239, 68, 68, 0.12); border-color: rgba(239, 68, 68, 0.5); }\n"
        "QToolBar#instanceToolBar QLabel#pfRightSectionLabel { color: #71717A; font-size: 10px; font-weight: 700; padding: 4px 4px 2px 4px; }\n"
        "QWidget#pfRightFooter { border-top: 1px solid #22222B; padding-top: 6px; }\n"
        "QLabel#pfRightFooterLabel { color: #71717A; font-size: 11px; }\n"
        "QLabel#pfRightFooterValue { color: #FAFAFA; font-size: 11px; font-weight: 600; }\n"
        "QLineEdit, QComboBox, QSpinBox, QAbstractSpinBox { background-color: #14141A; color: #FAFAFA; border: 1px solid #262632; border-radius: 8px; padding: 5px 9px; selection-background-color: #10B981; selection-color: #022C22; }\n"
        "QLineEdit:focus, QComboBox:focus, QSpinBox:focus { border-color: #10B981; }\n"
        "QComboBox::drop-down { border: none; width: 20px; }\n"
        "QPushButton { background-color: #181822; color: #FAFAFA; border: 1px solid #2A2A38; border-radius: 8px; padding: 6px 14px; font-weight: 600; }\n"
        "QPushButton:hover { background-color: #21212E; border-color: #3A3A4E; }\n"
        "QPushButton:default, QPushButton#pfPrimaryBtn { background-color: #10B981; color: #022C22; border-color: #10B981; font-weight: 700; }\n"
        "QPushButton:default:hover, QPushButton#pfPrimaryBtn:hover { background-color: #34D399; border-color: #34D399; }\n"
        "QPushButton:default:disabled, QPushButton#pfPrimaryBtn:disabled { background-color: #1E1E28; color: #71717A; border-color: #262632; }\n"
        "QTreeView, QTableView, QListView#pageList { background-color: #111116; alternate-background-color: #15151C; border: 1px solid #24242E; border-radius: 10px; outline: none; selection-background-color: rgba(16, 185, 129, 0.22); selection-color: #FAFAFA; }\n"
        "QTreeView::item, QListView#pageList::item { padding: 5px 8px; border-radius: 6px; }\n"
        "QTreeView::item:selected, QListView#pageList::item:selected { background-color: rgba(16, 185, 129, 0.22); color: #34D399; }\n"
        "QHeaderView::section { background-color: #16161E; color: #9CA3AF; border: none; border-bottom: 1px solid #24242E; padding: 6px 8px; font-weight: 600; }\n"
        "QToolBar#newsToolBar, QStatusBar { background-color: #0E0E13; color: #9CA3AF; border-top: 1px solid #202029; }\n"
        "QScrollBar:vertical { background: transparent; width: 8px; margin: 2px; }\n"
        "QScrollBar::handle:vertical { background: #2C2C3A; border-radius: 4px; min-height: 24px; }\n"
        "QScrollBar::handle:vertical:hover { background: #3F3F52; }\n"
        "QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical, QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical { background: none; height: 0px; }\n"
        "QCheckBox, QRadioButton { color: #FAFAFA; spacing: 8px; }\n"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #3A3A4A; border-radius: 4px; background-color: #14141A; }\n"
        "QCheckBox::indicator:hover { border-color: #10B981; }\n"
        "QCheckBox::indicator:checked { background-color: #10B981; border-color: #10B981; }\n"
        "QCheckBox::indicator:disabled { background-color: #121218; border-color: #262632; }\n"
        "QRadioButton::indicator { width: 16px; height: 16px; border: 1px solid #3A3A4A; border-radius: 8px; background-color: #14141A; }\n"
        "QRadioButton::indicator:hover { border-color: #10B981; }\n"
        "QRadioButton::indicator:checked { background-color: #10B981; border: 3px solid #14141A; }\n"
        "QToolButton:focus, QWidget#pfNavRail QToolButton:focus, QTabBar#pfEditionTabs::tab:focus { border: 1px solid #34D399; outline: none; }\n");
}

QString DarkTheme::tooltip()
{
    return "";
}
