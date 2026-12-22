// SPDX-License-Identifier: GPL-3.0-only

#include "ModBisect.h"

#include <cmath>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

void ModBisectState::start(const QStringList& enabledMods, const QStringList& pinnedMods)
{
    originalEnabled = enabledMods;
    pinned = pinnedMods;
    candidates.clear();
    const QSet<QString> pinnedSet(pinnedMods.begin(), pinnedMods.end());
    for (const QString& mod : enabledMods) {
        if (!pinnedSet.contains(mod))
            candidates.append(mod);
    }
    step = 1;
    active = true;
    splitCandidates();
}

void ModBisectState::splitCandidates()
{
    currentTestHalf.clear();
    if (candidates.size() <= 1)
        return;
    const int half = candidates.size() / 2;
    for (int i = 0; i < half; ++i)
        currentTestHalf.append(candidates[i]);
}

void ModBisectState::markCrashed()
{
    if (!active || candidates.size() <= 1)
        return;
    candidates = currentTestHalf;
    ++step;
    splitCandidates();
}

void ModBisectState::markWorked()
{
    if (!active || candidates.size() <= 1)
        return;
    const QSet<QString> tested(currentTestHalf.begin(), currentTestHalf.end());
    QStringList remaining;
    for (const QString& mod : candidates) {
        if (!tested.contains(mod))
            remaining.append(mod);
    }
    candidates = remaining;
    ++step;
    splitCandidates();
}

int ModBisectState::estimatedTotalSteps() const
{
    if (candidates.size() <= 1)
        return step;
    return step + static_cast<int>(std::ceil(std::log2(static_cast<double>(candidates.size()))));
}

QSet<QString> ModBisectState::currentEnabledSet() const
{
    QSet<QString> set(pinned.begin(), pinned.end());
    for (const QString& mod : currentTestHalf)
        set.insert(mod);
    if (candidates.size() == 1)
        set.insert(candidates.first());
    return set;
}

bool ModBisectState::saveToFile(const QString& path) const
{
    QJsonObject obj;
    obj.insert(QStringLiteral("active"), active);
    obj.insert(QStringLiteral("step"), step);
    obj.insert(QStringLiteral("originalEnabled"), QJsonArray::fromStringList(originalEnabled));
    obj.insert(QStringLiteral("pinned"), QJsonArray::fromStringList(pinned));
    obj.insert(QStringLiteral("candidates"), QJsonArray::fromStringList(candidates));
    obj.insert(QStringLiteral("currentTestHalf"), QJsonArray::fromStringList(currentTestHalf));
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate))
        return false;
    return f.write(QJsonDocument(obj).toJson(QJsonDocument::Compact)) > 0;
}

ModBisectState ModBisectState::loadFromFile(const QString& path)
{
    ModBisectState st;
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly))
        return st;
    const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
    if (!doc.isObject())
        return st;
    const QJsonObject obj = doc.object();
    st.active = obj.value(QStringLiteral("active")).toBool();
    st.step = obj.value(QStringLiteral("step")).toInt();
    auto readList = [&obj](const QString& key) {
        QStringList out;
        for (const auto& v : obj.value(key).toArray())
            out.append(v.toString());
        return out;
    };
    st.originalEnabled = readList(QStringLiteral("originalEnabled"));
    st.pinned = readList(QStringLiteral("pinned"));
    st.candidates = readList(QStringLiteral("candidates"));
    st.currentTestHalf = readList(QStringLiteral("currentTestHalf"));
    return st;
}

bool ModBisectState::applyEnabledSet(const QString& modsDir, const QSet<QString>& enabledSet, const QStringList& originalEnabled)
{
    const QDir dir(modsDir);
    bool allOk = true;
    for (const QString& name : originalEnabled) {
        const bool shouldEnable = enabledSet.contains(name);
        const QString enabledPath = dir.filePath(name);
        const QString disabledPath = enabledPath + QStringLiteral(".disabled");
        if (shouldEnable) {
            if (QFile::exists(disabledPath) && !QFile::exists(enabledPath))
                allOk = QFile::rename(disabledPath, enabledPath) && allOk;
        } else {
            if (QFile::exists(enabledPath) && !QFile::exists(disabledPath))
                allOk = QFile::rename(enabledPath, disabledPath) && allOk;
        }
    }
    return allOk;
}

bool ModBisectState::restoreOriginal(const QString& modsDir) const
{
    const QSet<QString> orig(originalEnabled.begin(), originalEnabled.end());
    return applyEnabledSet(modsDir, orig, originalEnabled);
}
