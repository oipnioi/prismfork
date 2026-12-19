// SPDX-FileCopyrightText: 2023 Rachel Powers <508861+Ryex@users.noreply.github.com>
//
// SPDX-License-Identifier: GPL-3.0-only

/*
 *  Prism Launcher - Minecraft Launcher
 *  Copyright (C) 2023 Rachel Powers <508861+Ryex@users.noreply.github.com>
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
 */

#include "PrismExternalUpdater.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMessageBox>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QProcess>
#include <QProgressDialog>
#include <QSettings>
#include <QTimer>
#include <QUrl>
#include <algorithm>
#include <memory>

#include "Application.h"
#include "DesktopServices.h"
#include "StringUtils.h"
#include "Version.h"

#include "BuildConfig.h"
#include "prismfork_rust.h"

#include "ui/dialogs/UpdateAvailableDialog.h"

namespace {
QUrl githubReleasesApiUrl(bool allowBeta)
{
    const QUrl repoUrl(BuildConfig.UPDATER_GITHUB_REPO);
    QString repoPath = repoUrl.path();
    while (repoPath.startsWith(QLatin1Char('/')))
        repoPath.remove(0, 1);
    while (repoPath.endsWith(QLatin1Char('/')))
        repoPath.chop(1);
    if (repoPath.isEmpty())
        return {};
    if (allowBeta)
        return QUrl(QStringLiteral("https://api.github.com/repos/%1/releases?per_page=5").arg(repoPath));
    return QUrl(QStringLiteral("https://api.github.com/repos/%1/releases/latest").arg(repoPath));
}
}  // namespace

class PrismExternalUpdater::Private {
   public:
    QDir appDir;
    QDir dataDir;
    QTimer updateTimer;
    bool allowBeta{};
    bool autoCheck{};
    bool checking{ false };
    double updateInterval{};
    QDateTime lastCheck;
    std::unique_ptr<QSettings> settings;
    QPointer<QNetworkReply> activeReply;
    QString latestVersionName;
    QString latestVersionTag;
    QString latestReleaseNotes;
    QString latestReleaseUrl;

    QWidget* parent{};
};

PrismExternalUpdater::PrismExternalUpdater(QWidget* parent, const QString& appDir, const QString& dataDir)
    : priv(new PrismExternalUpdater::Private())
{
    priv->appDir = QDir(appDir);
    priv->dataDir = QDir(dataDir);
    auto settingsFile = priv->dataDir.absoluteFilePath("prismfork_update.cfg");
    priv->settings = std::make_unique<QSettings>(settingsFile, QSettings::Format::IniFormat);
    priv->allowBeta = priv->settings->value("allow_beta", false).toBool();
    priv->autoCheck = priv->settings->value("auto_check", true).toBool();
    bool intervalOk = false;
    // default once per day
    priv->updateInterval = priv->settings->value("update_interval", 86400).toInt(&intervalOk);
    if (!intervalOk) {
        priv->updateInterval = 86400;
    }
    if (const auto lastCheck = priv->settings->value("last_check"); !lastCheck.isNull() && lastCheck.isValid()) {
        priv->lastCheck = QDateTime::fromString(lastCheck.toString(), Qt::ISODate);
    }
    priv->parent = parent;
    connectTimer();
    resetAutoCheckTimer();
    if (priv->updateInterval == 0) {  // "On Launch"
        checkForUpdates(false);
    }
}

PrismExternalUpdater::~PrismExternalUpdater()
{
    if (priv->activeReply) {
        priv->activeReply->abort();
        priv->activeReply->deleteLater();
    }
    if (priv->updateTimer.isActive()) {
        priv->updateTimer.stop();
    }
    disconnectTimer();
    priv->settings->sync();
    delete priv;
}

void PrismExternalUpdater::checkForUpdates()
{
    checkForUpdates(true);
}

void PrismExternalUpdater::checkForUpdates(bool triggeredByUser) const
{
    if (priv->checking)
        return;

    const QUrl apiUrl = githubReleasesApiUrl(priv->allowBeta);
    if (!apiUrl.isValid() || !APPLICATION || !APPLICATION->network())
        return;

    auto* self = const_cast<PrismExternalUpdater*>(this);
    priv->checking = true;
    emit self->canCheckForUpdatesChanged(false);

    QNetworkRequest request(apiUrl);
    request.setTransferTimeout(8000);
    request.setRawHeader("Accept", "application/vnd.github+json");
    request.setHeader(QNetworkRequest::UserAgentHeader, APPLICATION->getUserAgent());

    QNetworkReply* reply = APPLICATION->network()->get(request);
    priv->activeReply = reply;

    connect(reply, &QNetworkReply::finished, self, [this, self, reply, triggeredByUser]() {
        reply->deleteLater();
        if (priv->activeReply == reply)
            priv->activeReply.clear();
        priv->checking = false;
        emit self->canCheckForUpdatesChanged(APPLICATION->updatesAreAllowed());

        priv->lastCheck = QDateTime::currentDateTime();
        priv->settings->setValue("last_check", priv->lastCheck.toString(Qt::ISODate));
        priv->settings->sync();

        const int httpStatus = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (reply->error() != QNetworkReply::NoError) {
            qDebug() << "Update check skipped/failed:" << httpStatus << reply->errorString();
            if (triggeredByUser) {
                if (httpStatus == 404) {
                    QMessageBox::information(
                        priv->parent, tr("No Update Available"),
                        tr("No releases have been published yet. You are running %1.").arg(BuildConfig.printableVersionString()));
                } else {
                    QMessageBox::information(priv->parent, tr("Update Check Failed"),
                                             tr("Could not check for updates:\n%1").arg(reply->errorString()));
                }
            }
            return;
        }

        const QByteArray payload = reply->readAll();
        const QByteArray curVerUtf8 = BuildConfig.printableVersionString().toUtf8();
        PfByteBuffer parsedOut{};
        if (!pf_updater_parse_github_release(reinterpret_cast<const uint8_t*>(payload.constData()), static_cast<size_t>(payload.size()),
                                             reinterpret_cast<const uint8_t*>(curVerUtf8.constData()), static_cast<size_t>(curVerUtf8.size()),
                                             &parsedOut)) {
            if (triggeredByUser) {
                QMessageBox::information(priv->parent, tr("No Update Available"),
                                         tr("You are running the latest version (%1).").arg(BuildConfig.printableVersionString()));
            }
            return;
        }

        const QByteArray parsedJson(reinterpret_cast<const char*>(parsedOut.ptr), static_cast<qsizetype>(parsedOut.len));
        pf_free_buffer(parsedOut);
        const QJsonObject releaseObj = QJsonDocument::fromJson(parsedJson).object();
        const QString tag = releaseObj.value("tag").toString();

        if (releaseObj.value("is_newer").toBool()) {
            const QString name = releaseObj.value("name").toString();
            const QString notes = releaseObj.value("notes").toString();
            QString htmlUrl = releaseObj.value("html_url").toString();
            if (htmlUrl.isEmpty())
                htmlUrl = QStringLiteral("%1/releases/tag/%2").arg(BuildConfig.UPDATER_GITHUB_REPO, tag);

            priv->latestVersionName = name;
            priv->latestVersionTag = tag;
            priv->latestReleaseNotes = notes;
            priv->latestReleaseUrl = htmlUrl;

            priv->settings->beginGroup("skip");
            const bool skip = !triggeredByUser && priv->settings->value(tag, false).toBool();
            priv->settings->endGroup();
            if (skip)
                return;

            emit self->updateAvailable(name, tag, notes, htmlUrl);
            if (triggeredByUser)
                showAvailableUpdateDialog();
        } else {
            emit self->updateCleared();
            if (triggeredByUser) {
                QMessageBox::information(priv->parent, tr("No Update Available"),
                                         tr("You are running the latest version (%1).").arg(BuildConfig.printableVersionString()));
            }
        }
    });
}

bool PrismExternalUpdater::getAutomaticallyChecksForUpdates()
{
    return priv->autoCheck;
}

double PrismExternalUpdater::getUpdateCheckInterval()
{
    return priv->updateInterval;
}

bool PrismExternalUpdater::getBetaAllowed()
{
    return priv->allowBeta;
}

void PrismExternalUpdater::setAutomaticallyChecksForUpdates(bool check)
{
    priv->autoCheck = check;
    priv->settings->setValue("auto_check", check);
    priv->settings->sync();
    resetAutoCheckTimer();
}

void PrismExternalUpdater::setUpdateCheckInterval(double seconds)
{
    priv->updateInterval = seconds;
    priv->settings->setValue("update_interval", seconds);
    priv->settings->sync();
    resetAutoCheckTimer();
}

void PrismExternalUpdater::setBetaAllowed(bool allowed)
{
    priv->allowBeta = allowed;
    priv->settings->setValue("allow_beta", allowed);
    priv->settings->sync();
}

void PrismExternalUpdater::resetAutoCheckTimer() const
{
    if (priv->autoCheck && priv->updateInterval > 0) {
        auto now = QDateTime::currentDateTime();

        qint64 timeoutMs = 0;

        if (priv->lastCheck.isValid()) {
            const qint64 diff = priv->lastCheck.secsTo(now);
            const qint64 secsLeft = std::max<qint64>(priv->updateInterval - diff, 0);
            timeoutMs = secsLeft * 1000;
        }

        timeoutMs = std::min(timeoutMs, static_cast<qint64>(INT_MAX));

        qDebug() << "Auto update timer starting," << timeoutMs / 1000 << "seconds left";
        priv->updateTimer.start(static_cast<int>(timeoutMs));
    } else {
        if (priv->updateTimer.isActive()) {
            priv->updateTimer.stop();
        }
    }
}

void PrismExternalUpdater::connectTimer()
{
    connect(&priv->updateTimer, &QTimer::timeout, this, &PrismExternalUpdater::autoCheckTimerFired);
}

void PrismExternalUpdater::disconnectTimer()
{
    disconnect(&priv->updateTimer, &QTimer::timeout, this, &PrismExternalUpdater::autoCheckTimerFired);
}

void PrismExternalUpdater::autoCheckTimerFired() const
{
    qDebug() << "Auto update Timer fired";
    checkForUpdates(false);
}

void PrismExternalUpdater::offerUpdate(const QString& versionName,
                                       const QString& versionTag,
                                       const QString& releaseNotes,
                                       const bool triggeredByUser) const
{
    priv->settings->beginGroup("skip");
    auto shouldSkip = !triggeredByUser && priv->settings->value(versionTag, false).toBool();
    priv->settings->endGroup();

    if (shouldSkip) {
        if (triggeredByUser) {
            auto msgBox = QMessageBox(QMessageBox::Information, tr("No Update Available"), tr("There are no new updates available."),
                                      QMessageBox::Ok, priv->parent);
            msgBox.setMinimumWidth(460);
            msgBox.adjustSize();
            msgBox.exec();
        }
        return;
    }

    UpdateAvailableDialog dlg(BuildConfig.printableVersionString(), versionName, releaseNotes, priv->parent);

    auto result = dlg.exec();
    qDebug() << "offer dlg result" << result;

    priv->settings->beginGroup("skip");
    if (result == UpdateAvailableDialog::Skip) {
        priv->settings->setValue(versionTag, true);
        emit const_cast<PrismExternalUpdater*>(this)->updateCleared();
    } else {
        if (result == UpdateAvailableDialog::Install) {
            performUpdate(versionTag);
            emit const_cast<PrismExternalUpdater*>(this)->updateCleared();
        }
        priv->settings->remove(versionTag);
    }
    priv->settings->endGroup();
    priv->settings->sync();
}

void PrismExternalUpdater::showAvailableUpdateDialog() const
{
    if (priv->latestVersionTag.isEmpty())
        return;
    offerUpdate(priv->latestVersionName, priv->latestVersionTag, priv->latestReleaseNotes, true);
}

void PrismExternalUpdater::performUpdate(const QString& versionTag) const
{
    auto exeName = QStringLiteral("%1_updater").arg(BuildConfig.LAUNCHER_APP_BINARY_NAME);
#ifdef Q_OS_WIN32
    exeName.append(".exe");
#else
    exeName = QString("bin/%1").arg(exeName);
#endif

    const QString updaterPath = priv->appDir.absoluteFilePath(exeName);
    if (!QFileInfo::exists(updaterPath)) {
        const QString url = priv->latestReleaseUrl.isEmpty()
                                ? QStringLiteral("%1/releases").arg(BuildConfig.UPDATER_GITHUB_REPO)
                                : priv->latestReleaseUrl;
        DesktopServices::openUrl(QUrl(url));
        return;
    }

    QProcess proc;
#ifdef Q_OS_WIN32
    auto env = QProcessEnvironment::systemEnvironment();
    env.insert("__COMPAT_LAYER", "RUNASINVOKER");
    proc.setProcessEnvironment(env);
#endif

    QStringList args = { "--dir", priv->dataDir.absolutePath(), "--install-version", versionTag };
    if (priv->allowBeta) {
        args.append("--pre-release");
    }

    proc.setProgram(updaterPath);
    proc.setArguments(args);
    auto result = proc.startDetached();
    if (!result) {
        qDebug() << "Failed to start updater:" << proc.error() << proc.errorString();
        const QString url = priv->latestReleaseUrl.isEmpty()
                                ? QStringLiteral("%1/releases").arg(BuildConfig.UPDATER_GITHUB_REPO)
                                : priv->latestReleaseUrl;
        QMessageBox::warning(priv->parent, tr("Update Failed"),
                             tr("Could not launch the updater (%1). Opening the release page instead.").arg(proc.errorString()));
        DesktopServices::openUrl(QUrl(url));
        return;
    }
    QCoreApplication::exit();
}
