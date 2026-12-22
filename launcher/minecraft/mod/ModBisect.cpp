// SPDX-License-Identifier: GPL-3.0-only

#include "ModBisect.h"

#include <cmath>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>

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

bool ModBisectState::isSafeModFilename(const QString& name)
{
    if (name.isEmpty() || name.size() > 255 || name == QLatin1String(".") || name == QLatin1String(".."))
        return false;
    if (!name.endsWith(QLatin1String(".jar"), Qt::CaseInsensitive))
        return false;
    if (name.endsWith(QLatin1Char(' ')) || name.endsWith(QLatin1Char('.')))
        return false;
    for (const QChar ch : name) {
        const ushort code = ch.unicode();
        if (code < 0x20 || ch == QLatin1Char('/') || ch == QLatin1Char('\\') || ch == QLatin1Char(':'))
            return false;
    }
    return true;
}

bool ModBisectState::isPathInsideDir(const QString& dirPath, const QString& candidatePath)
{
    const QString rootCanon = QDir::cleanPath(QFileInfo(dirPath).canonicalFilePath());
    if (rootCanon.isEmpty())
        return false;
    QFileInfo candInfo(candidatePath);
    QString candCanon = candInfo.canonicalFilePath();
    if (candCanon.isEmpty()) {
        // File may not exist yet: resolve parent directory canonically.
        const QString parentCanon = QFileInfo(candInfo.dir().absolutePath()).canonicalFilePath();
        if (parentCanon.isEmpty())
            return false;
        candCanon = QDir(parentCanon).filePath(candInfo.fileName());
    }
    candCanon = QDir::cleanPath(candCanon);
#ifdef Q_OS_WIN
    const Qt::CaseSensitivity cs = Qt::CaseInsensitive;
#else
    const Qt::CaseSensitivity cs = Qt::CaseSensitive;
#endif
    const QString prefix = rootCanon.endsWith(QLatin1Char('/')) ? rootCanon : (rootCanon + QLatin1Char('/'));
    return candCanon.startsWith(prefix, cs);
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
    QSaveFile f(path);
    if (!f.open(QIODevice::WriteOnly))
        return false;
    const QByteArray data = QJsonDocument(obj).toJson(QJsonDocument::Compact);
    if (f.write(data) != data.size())
        return false;
    return f.commit();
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
    st.step = qMax(1, obj.value(QStringLiteral("step")).toInt(1));
    auto readSafeList = [&obj](const QString& key) {
        QStringList out;
        for (const auto& v : obj.value(key).toArray()) {
            const QString s = v.toString();
            if (isSafeModFilename(s))
                out.append(s);
        }
        return out;
    };
    st.originalEnabled = readSafeList(QStringLiteral("originalEnabled"));
    const QSet<QString> origSet(st.originalEnabled.begin(), st.originalEnabled.end());
    auto filterSubset = [&origSet](const QStringList& list) {
        QStringList out;
        for (const QString& s : list) {
            if (origSet.contains(s))
                out.append(s);
        }
        return out;
    };
    st.pinned = filterSubset(readSafeList(QStringLiteral("pinned")));
    st.candidates = filterSubset(readSafeList(QStringLiteral("candidates")));
    st.currentTestHalf = filterSubset(readSafeList(QStringLiteral("currentTestHalf")));
    if (st.active && st.originalEnabled.isEmpty())
        st.active = false;
    return st;
}

bool ModBisectState::applyEnabledSet(const QString& modsDir, const QSet<QString>& enabledSet, const QStringList& originalEnabled)
{
    const QDir dir(modsDir);
    bool allOk = true;
    for (const QString& name : originalEnabled) {
        if (!isSafeModFilename(name)) {
            allOk = false;
            continue;
        }
        const bool shouldEnable = enabledSet.contains(name);
        const QString enabledPath = dir.filePath(name);
        const QString disabledPath = enabledPath + QStringLiteral(".disabled");
        if (!isPathInsideDir(modsDir, enabledPath) || !isPathInsideDir(modsDir, disabledPath)) {
            allOk = false;
            continue;
        }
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
