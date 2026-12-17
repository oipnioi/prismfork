// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2024 Tayou <git@tayou.org>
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
#include "BrightTheme.h"

#include <QObject>

QString BrightTheme::id()
{
    return "bright";
}

QString BrightTheme::name()
{
    return QObject::tr("Bright");
}

QPalette BrightTheme::colorScheme()
{
    QPalette brightPalette;
    brightPalette.setColor(QPalette::Window, QColor(255, 255, 255));
    brightPalette.setColor(QPalette::WindowText, QColor(17, 17, 17));
    brightPalette.setColor(QPalette::Base, QColor(250, 250, 250));
    brightPalette.setColor(QPalette::AlternateBase, QColor(240, 240, 240));
    brightPalette.setColor(QPalette::ToolTipBase, QColor(17, 17, 17));
    brightPalette.setColor(QPalette::ToolTipText, QColor(255, 255, 255));
    brightPalette.setColor(QPalette::Text, Qt::black);
    brightPalette.setColor(QPalette::Button, QColor(249, 249, 249));
    brightPalette.setColor(QPalette::ButtonText, Qt::black);
    brightPalette.setColor(QPalette::BrightText, Qt::red);
    brightPalette.setColor(QPalette::Link, QColor(37, 137, 164));
    brightPalette.setColor(QPalette::Highlight, QColor(137, 207, 84));
    brightPalette.setColor(QPalette::HighlightedText, Qt::black);
    return fadeInactive(brightPalette, fadeAmount(), fadeColor());
}

double BrightTheme::fadeAmount()
{
    return 0.5;
}

QColor BrightTheme::fadeColor()
{
    return QColor(255, 255, 255);
}

bool BrightTheme::hasStyleSheet()
{
    return true;
}

QString BrightTheme::appStyleSheet()
{
    return QStringLiteral(
        "QMainWindow, QDialog { background-color: #F4F5F7; color: #111827; }\n"
        "QToolTip { color: #111827; background-color: #FFFFFF; border: 1px solid #D1D5DB; border-radius: 6px; padding: 5px 8px; }\n"
        "QMenuBar { background-color: #FFFFFF; color: #1F2937; border-bottom: 1px solid #E5E7EB; }\n"
        "QMenuBar::item:selected, QMenu::item:selected { background-color: rgba(16, 185, 129, 0.16); color: #065F46; border-radius: 6px; }\n"
        "QMenu { background-color: #FFFFFF; color: #111827; border: 1px solid #D1D5DB; border-radius: 8px; padding: 4px; }\n"
        "QMenu::item { padding: 6px 22px 6px 10px; border-radius: 6px; }\n"
        "QMenu::separator { height: 1px; background: #E5E7EB; margin: 4px 8px; }\n"
        "QToolBar#mainToolBar { background-color: #FFFFFF; border: none; border-bottom: 1px solid #E5E7EB; spacing: 8px; padding: 6px 14px; }\n"
        "QToolBar#mainToolBar QToolButton { background-color: #F3F4F6; color: #1F2937; border: 1px solid #D1D5DB; border-radius: 12px; padding: 4px 12px; font-size: 11px; font-weight: 500; }\n"
        "QToolBar#mainToolBar QToolButton:hover { background-color: #E5E7EB; border-color: #9CA3AF; color: #111827; }\n"
        "QToolBar#mainToolBar QToolButton#pfTopCreateBtn { background-color: #ECFDF5; color: #065F46; border: 1px solid #A7F3D0; font-weight: 600; }\n"
        "QToolBar#mainToolBar QToolButton#pfTopCreateBtn:hover { background-color: #D1FAE5; border-color: #6EE7B7; }\n"
        "QToolBar#mainToolBar QToolButton#pfUpdateBtn { background-color: rgba(16, 185, 129, 0.14); color: #047857; border: 1px solid rgba(16, 185, 129, 0.45); font-weight: 700; }\n"
        "QToolBar#mainToolBar QToolButton#pfUpdateBtn:hover { background-color: #10B981; color: #FFFFFF; border-color: #10B981; }\n"
        "QLabel#pfBrandTitle { color: #111827; font-weight: 700; font-size: 13px; padding-right: 4px; }\n"
        "QLabel#pfBrandBadge { background-color: #ECFDF5; color: #047857; border: 1px solid #A7F3D0; border-radius: 9px; padding: 2px 8px; font-size: 10px; font-weight: 600; }\n"
        "QWidget#pfNavRail { background-color: #FFFFFF; border-right: 1px solid #E5E7EB; }\n"
        "QWidget#pfNavRail QToolButton { background-color: transparent; color: #4B5563; border: 1px solid transparent; border-radius: 12px; padding: 6px; }\n"
        "QWidget#pfNavRail QToolButton:hover { background-color: #F3F4F6; color: #111827; }\n"
        "QWidget#pfNavRail QToolButton[active=\"true\"] { background-color: #ECFDF5; border: 1px solid #A7F3D0; border-left: 3px solid #10B981; color: #047857; }\n"
        "QFrame#pfHeroCard { background-color: qlineargradient(x1:0, y1:0, x2:1, y2:1, stop:0 #FFFFFF, stop:0.65 #F9FAFB, stop:1 #ECFDF5); border: 1px solid #D1D5DB; border-radius: 16px; }\n"
        "QLabel#pfHeroTitle { color: #111827; font-size: 20px; font-weight: 800; }\n"
        "QLabel#pfHeroMeta { color: #4B5563; font-size: 12px; }\n"
        "QLabel#pfHeroEditionChip[edition=\"java\"] { background-color: #E0F2FE; color: #0369A1; border: 1px solid #7DD3FC; border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroEditionChip[edition=\"bedrock\"] { background-color: #ECFDF5; color: #047857; border: 1px solid #6EE7B7; border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroEditionChip[edition=\"none\"] { background-color: #F3F4F6; color: #4B5563; border: 1px solid #D1D5DB; border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 700; }\n"
        "QLabel#pfHeroStatusChip { background-color: #ECFDF5; color: #047857; border: 1px solid #A7F3D0; border-radius: 9px; padding: 2px 9px; font-size: 10px; font-weight: 600; }\n"
        "QLabel#pfHeroStatusChip[running=\"true\"] { background-color: #FEF3C7; color: #B45309; border-color: #FCD34D; }\n"
        "QToolButton#pfHeroLaunchBtn { background-color: #10B981; color: #022C22; border: none; border-radius: 14px; padding: 10px 22px; font-weight: 800; font-size: 13px; }\n"
        "QToolButton#pfHeroLaunchBtn:hover { background-color: #059669; color: #FFFFFF; }\n"
        "QToolButton#pfHeroLaunchBtn:pressed { background-color: #047857; color: #FFFFFF; }\n"
        "QToolButton#pfHeroLaunchBtn[running=\"true\"] { background-color: #EF4444; color: #FFFFFF; }\n"
        "QToolButton#pfHeroLaunchBtn[running=\"true\"]:hover { background-color: #DC2626; }\n"
        "QToolButton#pfHeroLaunchBtn:disabled { background-color: #E5E7EB; color: #6B7280; }\n"
        "QToolButton#pfHeroMenuBtn { background-color: #059669; color: #FFFFFF; border: none; border-radius: 12px; padding: 10px 8px; font-weight: 700; }\n"
        "QToolButton#pfHeroMenuBtn:hover { background-color: #047857; }\n"
        "QToolButton#pfHeroMenuBtn:disabled { background-color: #E5E7EB; color: #6B7280; }\n"
        "QTabBar#pfEditionTabs { background: transparent; }\n"
        "QTabBar#pfEditionTabs::tab { background-color: #FFFFFF; color: #4B5563; border: 1px solid #D1D5DB; border-radius: 10px; padding: 6px 14px; margin-right: 6px; font-weight: 600; }\n"
        "QTabBar#pfEditionTabs::tab:hover { background-color: #F3F4F6; color: #111827; }\n"
        "QTabBar#pfEditionTabs::tab:selected { background-color: #ECFDF5; border-color: #10B981; color: #047857; }\n"
        "QToolBar#instanceToolBar { background-color: #FFFFFF; border: none; border-left: 1px solid #E5E7EB; spacing: 5px; padding: 10px 10px; }\n"
        "QFrame#pfRightInstCard { background-color: #F9FAFB; border: 1px solid #E5E7EB; border-radius: 10px; }\n"
        "QToolButton#pfRightIconBtn { background-color: #FFFFFF; border: 1px solid #D1D5DB; border-radius: 8px; padding: 2px; }\n"
        "QToolButton#pfRightIconBtn:hover { border-color: #10B981; }\n"
        "QLabel#pfRightInstName { color: #111827; font-size: 11px; font-weight: 700; }\n"
        "QLabel#pfRightInstSub { color: #047857; font-size: 10px; font-weight: 600; }\n"
        "QToolBar#instanceToolBar QToolButton { background-color: #F9FAFB; color: #1F2937; border: 1px solid #E5E7EB; border-radius: 8px; padding: 6px 10px; text-align: left; }\n"
        "QToolBar#instanceToolBar QToolButton:hover { background-color: #F3F4F6; border-color: #D1D5DB; }\n"
        "QToolBar#instanceToolBar QToolButton:disabled { background-color: #F9FAFB; color: #9CA3AF; border-color: #F3F4F6; }\n"
        "QToolBar#instanceToolBar QToolButton[danger=\"true\"]:enabled { color: #DC2626; border-color: #FECACA; }\n"
        "QToolBar#instanceToolBar QToolButton[danger=\"true\"]:enabled:hover { background-color: #FEF2F2; border-color: #F87171; }\n"
        "QToolBar#instanceToolBar QLabel#pfRightSectionLabel { color: #4B5563; font-size: 10px; font-weight: 700; padding: 4px 4px 2px 4px; }\n"
        "QWidget#pfRightFooter { border-top: 1px solid #E5E7EB; padding-top: 6px; }\n"
        "QLabel#pfRightFooterLabel { color: #4B5563; font-size: 11px; }\n"
        "QLabel#pfRightFooterValue { color: #111827; font-size: 11px; font-weight: 600; }\n"
        "QLineEdit, QComboBox, QSpinBox, QAbstractSpinBox { background-color: #FFFFFF; color: #111827; border: 1px solid #D1D5DB; border-radius: 8px; padding: 5px 9px; selection-background-color: #10B981; selection-color: #FFFFFF; }\n"
        "QLineEdit:focus, QComboBox:focus, QSpinBox:focus { border-color: #10B981; }\n"
        "QComboBox::drop-down { border: none; width: 20px; }\n"
        "QPushButton { background-color: #FFFFFF; color: #111827; border: 1px solid #D1D5DB; border-radius: 8px; padding: 6px 14px; font-weight: 600; }\n"
        "QPushButton:hover { background-color: #F3F4F6; border-color: #9CA3AF; }\n"
        "QPushButton:default, QPushButton#pfPrimaryBtn { background-color: #10B981; color: #022C22; border-color: #10B981; font-weight: 700; }\n"
        "QPushButton:default:hover, QPushButton#pfPrimaryBtn:hover { background-color: #059669; color: #FFFFFF; border-color: #059669; }\n"
        "QPushButton:default:disabled, QPushButton#pfPrimaryBtn:disabled { background-color: #E5E7EB; color: #6B7280; border-color: #D1D5DB; }\n"
        "QTreeView, QTableView, QListView#pageList { background-color: #FFFFFF; alternate-background-color: #F9FAFB; border: 1px solid #E5E7EB; border-radius: 10px; outline: none; selection-background-color: rgba(16, 185, 129, 0.16); selection-color: #065F46; }\n"
        "QTreeView::item, QListView#pageList::item { padding: 5px 8px; border-radius: 6px; }\n"
        "QTreeView::item:selected, QListView#pageList::item:selected { background-color: rgba(16, 185, 129, 0.16); color: #065F46; }\n"
        "QHeaderView::section { background-color: #F9FAFB; color: #374151; border: none; border-bottom: 1px solid #E5E7EB; padding: 6px 8px; font-weight: 600; }\n"
        "QToolBar#newsToolBar, QStatusBar { background-color: #FFFFFF; color: #4B5563; border-top: 1px solid #E5E7EB; }\n"
        "QScrollBar:vertical { background: transparent; width: 8px; margin: 2px; }\n"
        "QScrollBar::handle:vertical { background: #CBD5E1; border-radius: 4px; min-height: 24px; }\n"
        "QScrollBar::handle:vertical:hover { background: #94A3B8; }\n"
        "QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical, QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical { background: none; height: 0px; }\n"
        "QCheckBox, QRadioButton { color: #111827; spacing: 8px; }\n"
        "QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #9CA3AF; border-radius: 4px; background-color: #FFFFFF; }\n"
        "QCheckBox::indicator:hover { border-color: #10B981; }\n"
        "QCheckBox::indicator:checked { background-color: #10B981; border-color: #10B981; }\n"
        "QCheckBox::indicator:disabled { background-color: #F3F4F6; border-color: #D1D5DB; }\n"
        "QRadioButton::indicator { width: 16px; height: 16px; border: 1px solid #9CA3AF; border-radius: 8px; background-color: #FFFFFF; }\n"
        "QRadioButton::indicator:hover { border-color: #10B981; }\n"
        "QRadioButton::indicator:checked { background-color: #10B981; border: 3px solid #FFFFFF; }\n"
        "QToolButton:focus, QWidget#pfNavRail QToolButton:focus, QTabBar#pfEditionTabs::tab:focus { border: 1px solid #34D399; outline: none; }\n");
}
QString BrightTheme::tooltip()
{
    return QString();
}
