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

#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <optional>

#include "prismfork_rust.h"

struct GradleSpecifier {
    GradleSpecifier() { m_valid = false; }
    GradleSpecifier(const QString& value)
    {
        /*
        org.gradle.test.classifiers : service : 1.0 : jdk15 @ jar
         0 "org.gradle.test.classifiers:service:1.0:jdk15@jar"
         1 "org.gradle.test.classifiers"
         2 "service"
         3 "1.0"
         4 "jdk15"
         5 "jar"
        */
        const QByteArray utf8 = value.toUtf8();
        PfByteBuffer out{};
        if (!pf_gradle_parse(reinterpret_cast<const uint8_t*>(utf8.constData()), static_cast<size_t>(utf8.size()), &out)) {
            m_valid = false;
            m_invalidValue = value;
            return;
        }
        const QByteArray json(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
        pf_free_buffer(out);
        const QJsonObject obj = QJsonDocument::fromJson(json).object();
        m_valid = true;
        m_groupId = obj.value(QStringLiteral("group")).toString();
        m_artifactId = obj.value(QStringLiteral("artifact")).toString();
        m_version = obj.value(QStringLiteral("version")).toString();
        m_classifier = obj.value(QStringLiteral("classifier")).toString();
        const QJsonValue extVal = obj.value(QStringLiteral("extension"));
        if (extVal.isString()) {
            m_extension = extVal.toString();
        }
    }
    QString serialize() const
    {
        if (!m_valid) {
            return m_invalidValue;
        }
        QString retval = m_groupId + ":" + m_artifactId + ":" + m_version;
        if (!m_classifier.isEmpty()) {
            retval += ":" + m_classifier;
        }
        if (m_extension.has_value()) {
            retval += "@" + m_extension.value();
        }
        return retval;
    }
    QString getFileName() const
    {
        if (!m_valid) {
            return QString();
        }
        QString filename = m_artifactId + '-' + m_version;
        if (!m_classifier.isEmpty()) {
            filename += "-" + m_classifier;
        }
        filename += "." + m_extension.value_or("jar");
        return filename;
    }
    QString toPath(const QString& filenameOverride = QString()) const
    {
        if (!m_valid) {
            return QString();
        }
        const QByteArray specUtf8 = serialize().toUtf8();
        PfByteBuffer out{};
        if (!pf_gradle_to_path(reinterpret_cast<const uint8_t*>(specUtf8.constData()), static_cast<size_t>(specUtf8.size()), &out)) {
            return QString();
        }
        QString basePath = QString::fromUtf8(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
        pf_free_buffer(out);
        if (filenameOverride.isEmpty()) {
            return basePath;
        }
        const QByteArray overrideUtf8 = filenameOverride.toUtf8();
        if (filenameOverride.contains(QLatin1Char('/'))
            || !pf_is_safe_relative_archive_path(reinterpret_cast<const uint8_t*>(overrideUtf8.constData()),
                                                 static_cast<size_t>(overrideUtf8.size()))) {
            return QString();
        }
        return basePath.left(basePath.lastIndexOf(QLatin1Char('/')) + 1) + filenameOverride;
    }
    inline bool valid() const { return m_valid; }
    inline QString version() const { return m_version; }
    inline QString groupId() const { return m_groupId; }
    inline QString artifactId() const { return m_artifactId; }
    inline void setClassifier(const QString& classifier) { m_classifier = classifier; }
    inline QString classifier() const { return m_classifier; }
    inline std::optional<QString> extension() const { return m_extension; }
    inline QString artifactPrefix() const { return m_groupId + ":" + m_artifactId; }
    bool matchName(const GradleSpecifier& other) const
    {
        return other.artifactId() == artifactId() && other.groupId() == groupId() && other.classifier() == classifier();
    }
    bool operator ==(const GradleSpecifier &other) const = default;

   private:
    QString m_invalidValue;
    QString m_groupId;
    QString m_artifactId;
    QString m_version;
    QString m_classifier;
    std::optional<QString> m_extension;
    bool m_valid = false;
};
