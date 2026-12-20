// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2022 Sefa Eyeoglu <contact@scrumplex.net>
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
 *      Authors: Orochimarufan <orochimarufan.x3@gmail.com>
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

#include "Commandline.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <cstdint>

#include "prismfork_rust.h"

/**
 * @file libutil/src/cmdutils.cpp
 */

namespace Commandline {

// commandline splitter
QStringList splitArgs(const QString& args)
{
    const QByteArray utf8 = args.toUtf8();
    PfByteBuffer out{};
    if (!pf_cmdline_split_args(reinterpret_cast<const uint8_t*>(utf8.constData()), static_cast<size_t>(utf8.size()), &out))
        return {};
    const QByteArray json(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
    pf_free_buffer(out);
    QStringList argv;
    for (const QJsonValue& val : QJsonDocument::fromJson(json).array())
        argv.append(val.toString());
    return argv;
}

QString expandVariables(const QString& input, const QProcessEnvironment& dict)
{
    QJsonObject vars;
    for (const QString& key : dict.keys())
        vars.insert(key, dict.value(key));
    const QByteArray inUtf8 = input.toUtf8();
    const QByteArray varsUtf8 = QJsonDocument(vars).toJson(QJsonDocument::Compact);
    PfByteBuffer out{};
    if (!pf_cmdline_expand_variables(reinterpret_cast<const uint8_t*>(inUtf8.constData()), static_cast<size_t>(inUtf8.size()),
                                     reinterpret_cast<const uint8_t*>(varsUtf8.constData()), static_cast<size_t>(varsUtf8.size()), &out)) {
        return input;
    }
    const QString result = QString::fromUtf8(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
    pf_free_buffer(out);
    return result;
}

QStringList process(const QString& cmd, const QProcessEnvironment& dict)
{
    auto splited = splitArgs(cmd);
    for (auto& arg : splited) {
        arg = expandVariables(arg, dict);
    }
    return splited;
}

QString quoteForSplitCommand(const QString& input)
{
    const QByteArray utf8 = input.toUtf8();
    PfByteBuffer out{};
    if (!pf_cmdline_quote(reinterpret_cast<const uint8_t*>(utf8.constData()), static_cast<size_t>(utf8.size()), &out))
        return input;
    const QString result = QString::fromUtf8(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
    pf_free_buffer(out);
    return result;
}

}  // namespace Commandline
