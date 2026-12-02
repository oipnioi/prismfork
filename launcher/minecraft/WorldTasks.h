// SPDX-License-Identifier: GPL-3.0-only
/*
 *  Prism Launcher - Minecraft Launcher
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

#pragma once

#include <QFileInfo>
#include <QPointer>
#include <QString>

#include "tasks/Task.h"

class WorldList;

class InstallWorldTask : public Task {
   public:
    struct Args {
        QPointer<WorldList> worlds;
        QFileInfo sourceFile;
        QString targetDir;
    };

    explicit InstallWorldTask(Args args);

   protected:
    void executeTask() override;

   private:
    Args m_args;
    Task::Ptr m_extractTask;
};

class CopyWorldTask : public Task {
   public:
    struct Args {
        QPointer<WorldList> worlds;
        QFileInfo sourceFile;
        QString targetDir;
        QString targetName;
    };

    explicit CopyWorldTask(Args args);

   protected:
    void executeTask() override;

   private:
    Args m_args;
};

class DeleteWorldTask : public Task {
   public:
    struct Args {
        QPointer<WorldList> worlds;
        QFileInfo sourceFile;
        QString displayName;
    };

    explicit DeleteWorldTask(Args args);

   protected:
    void executeTask() override;

   private:
    Args m_args;
};
