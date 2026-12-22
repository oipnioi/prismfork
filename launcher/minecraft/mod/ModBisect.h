// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QSet>
#include <QString>
#include <QStringList>

class ModBisectState {
   public:
    QStringList originalEnabled;
    QStringList pinned;
    QStringList candidates;
    QStringList currentTestHalf;
    int step = 0;
    bool active = false;

    void start(const QStringList& enabledMods, const QStringList& pinnedMods = {});
    void markCrashed();
    void markWorked();
    bool isDone() const { return active && candidates.size() <= 1; }
    QString suspect() const { return candidates.size() == 1 ? candidates.first() : QString(); }
    int estimatedTotalSteps() const;
    QSet<QString> currentEnabledSet() const;

    bool saveToFile(const QString& path) const;
    static ModBisectState loadFromFile(const QString& path);

    static bool isSafeModFilename(const QString& name);
    static bool isPathInsideDir(const QString& dirPath, const QString& candidatePath);
    static bool applyEnabledSet(const QString& modsDir, const QSet<QString>& enabledSet, const QStringList& originalEnabled);
    bool restoreOriginal(const QString& modsDir) const;

   private:
    void splitCandidates();
};
