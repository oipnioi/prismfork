// SPDX-FileCopyrightText: 2023 kumquat-ir 66188216+kumquat-ir@users.noreply.github.com
//
// SPDX-License-Identifier: LGPL-3.0-only

#include "qdcss.h"
#include "prismfork_rust.h"

QDCSS::QDCSS(QString s)
{
    const QByteArray utf8 = s.toUtf8();
    PfByteBuffer out{};
    if (!pf_qdcss_parse(reinterpret_cast<const uint8_t*>(utf8.constData()), static_cast<size_t>(utf8.size()), &out)) {
        return;
    }

    const QByteArray raw(reinterpret_cast<const char*>(out.ptr), static_cast<qsizetype>(out.len));
    pf_free_buffer(out);

    int pos = 0;
    while (pos < raw.size()) {
        int keyEnd = raw.indexOf('\0', pos);
        if (keyEnd < 0)
            break;
        QString key = QString::fromUtf8(raw.constData() + pos, keyEnd - pos);
        pos = keyEnd + 1;
        int valEnd = raw.indexOf('\0', pos);
        if (valEnd < 0)
            break;
        QString value = QString::fromUtf8(raw.constData() + pos, valEnd - pos);
        pos = valEnd + 1;
        m_data[key].append(value);
    }
}

std::optional<QString>* QDCSS::get(QString key)
{
    auto found = m_data.find(key);

    if (found == m_data.end() || found->empty()) {
        return new std::optional<QString>;
    }

    return new std::optional<QString>(found->back());
}
