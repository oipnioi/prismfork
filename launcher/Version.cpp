// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2023 flowln <flowlnlnln@gmail.com>
 *  Copyright (C) 2022 Sefa Eyeoglu <contact@scrumplex.net>
 *  Copyright (c) 2026 Trial97 <alexandru.tripon97@gmail.com>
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
 */
#include "Version.h"

#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QUrl>
#include <compare>

#include "prismfork_rust.h"

/// qDebug print support for the Version class
QDebug operator<<(QDebug debug, const Version& v)
{
    const QDebugStateSaver saver(debug);

    debug.nospace() << "Version{ string: " << v.toString() << ", sections: [ ";

    bool first = true;
    for (const auto& s : v.m_sections) {
        if (!first) {
            debug.nospace() << ", ";
        }
        debug.nospace() << s.value;
        first = false;
    }

    debug.nospace() << " ]" << " }";

    return debug;
}

std::strong_ordering Version::Section::operator<=>(const Section& other) const
{
    // If both components are numeric, compare numerically (codepoint-wise)
    if (this->t == Type::Numeric && other.t == Type::Numeric) {
        auto aLen = this->value.size();
        if (aLen != other.value.size()) {
            // Lengths differ; compare by length
            return aLen <=> other.value.size();
        }
        // Compare by digits
        auto cmp = QString::compare(this->value, other.value);
        if (cmp < 0) {
            return std::strong_ordering::less;
        }
        if (cmp > 0) {
            return std::strong_ordering::greater;
        }
        return std::strong_ordering::equal;
    }
    // One or both are null
    if (this->t == Type::Null) {
        if (other.t == Type::PreRelease) {
            return std::strong_ordering::greater;
        }
        return std::strong_ordering::less;
    }
    if (other.t == Type::Null) {
        if (this->t == Type::PreRelease) {
            return std::strong_ordering::less;
        }
        return std::strong_ordering::greater;
    }
    // Textual comparison (differing type, or both textual/pre-release)
    auto minLen = qMin(this->value.size(), other.value.size());
    for (int i = 0; i < minLen; i++) {
        auto a = this->value.at(i);
        auto b = other.value.at(i);
        if (a != b) {
            // Compare by rune
            return a.unicode() <=> b.unicode();
        }
    }
    // Compare by length
    return this->value.size() <=> other.value.size();
}

void Version::parse()
{
    const QByteArray utf8 = m_string.toUtf8();
    PfByteBuffer out{};
    if (!pf_version_parse_sections(reinterpret_cast<const uint8_t*>(utf8.constData()), static_cast<size_t>(utf8.size()), &out)) {
        return;
    }
    const QByteArray json(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
    pf_free_buffer(out);
    for (const QJsonValue& item : QJsonDocument::fromJson(json).array()) {
        const QJsonObject obj = item.toObject();
        const QString kindStr = obj.value(QStringLiteral("kind")).toString();
        Section::Type t = Section::Type::Textual;
        if (kindStr == QLatin1String("numeric")) {
            t = Section::Type::Numeric;
        } else if (kindStr == QLatin1String("prerelease")) {
            t = Section::Type::PreRelease;
        } else if (kindStr == QLatin1String("null")) {
            t = Section::Type::Null;
        }
        m_sections.append(Section(t, obj.value(QStringLiteral("value")).toString()));
    }
}

std::strong_ordering Version::operator<=>(const Version& other) const
{
    if (!m_sections.isEmpty() && !other.m_sections.isEmpty()) {
        const auto size = qMax(m_sections.size(), other.m_sections.size());
        for (int i = 0; i < size; ++i) {
            auto sec1 = (i >= m_sections.size()) ? Section() : m_sections.at(i);
            auto sec2 = (i >= other.m_sections.size()) ? Section() : other.m_sections.at(i);

            if (auto cmpSec = sec1 <=> sec2; cmpSec != std::strong_ordering::equal) {
                return cmpSec;
            }
        }
        return std::strong_ordering::equal;
    }
    const QByteArray aUtf8 = m_string.toUtf8();
    const QByteArray bUtf8 = other.m_string.toUtf8();
    int32_t cmp = 0;
    if (pf_version_compare(reinterpret_cast<const uint8_t*>(aUtf8.constData()), static_cast<size_t>(aUtf8.size()),
                           reinterpret_cast<const uint8_t*>(bUtf8.constData()), static_cast<size_t>(bUtf8.size()), &cmp)) {
        if (cmp < 0)
            return std::strong_ordering::less;
        if (cmp > 0)
            return std::strong_ordering::greater;
        return std::strong_ordering::equal;
    }
    return std::strong_ordering::equal;
}
