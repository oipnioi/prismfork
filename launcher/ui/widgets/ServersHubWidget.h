// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include <QMap>
#include <QPointer>
#include <QProcess>
#include <QWidget>

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QSpinBox;
class QTabWidget;
class QTimer;

struct LocalServerEntry {
    QString id;
    QString name;
    QString software;
    QString mcVersion;
    QString jarFile = QStringLiteral("server.jar");
    QString javaPath;
    int ramMb = 2048;
    int port = 25565;
};

class ServersHubWidget : public QWidget {
    Q_OBJECT

   public:
    explicit ServersHubWidget(QWidget* parent = nullptr);
    ~ServersHubWidget() override;

    bool hasRunningServer() const;
    QString runningServerName() const;
    void stopAllServers();
    void reloadServersIfNeeded();
    void reloadServers();

    static QString sanitizeServerId(const QString& raw);
    static bool isSafeSingleSegmentName(const QString& name);
    static bool isPathStrictlyInsideDir(const QString& rootDir, const QString& candidatePath);
    static bool isAllowedJavaExecutable(const QString& javaPath);
    static QString sanitizePropertyValue(const QString& value);
    static QByteArray mergeServerProperties(const QByteArray& existingBytes, const QMap<QString, QString>& updates);

   private:
    QString serversRoot() const;
    QString serverDir(const QString& id) const;
    void selectServer(const QString& id);
    void createServerDialog();
    void startSelected();
    void stopSelected();
    void killSelected();
    void backupSelected();
    void joinLocalServer();
    void copyLanAddress();
    void loadProperties(const QString& id);
    void saveProperties();
    void updateControls();
    void setState(const QString& stateText);
    void appendConsoleChunk(const QString& chunk, bool flushRemainder = false);

    QListWidget* m_serverList = nullptr;
    QLabel* m_headerLabel = nullptr;
    QLabel* m_stateLabel = nullptr;
    QPushButton* m_startBtn = nullptr;
    QPushButton* m_stopBtn = nullptr;
    QPushButton* m_killBtn = nullptr;
    QPushButton* m_backupBtn = nullptr;
    QPushButton* m_joinBtn = nullptr;
    QPushButton* m_copyLanBtn = nullptr;
    QComboBox* m_joinInstanceCombo = nullptr;
    QTabWidget* m_tabs = nullptr;
    QPlainTextEdit* m_consoleView = nullptr;
    QLineEdit* m_commandInput = nullptr;

    QLineEdit* m_propMotd = nullptr;
    QSpinBox* m_propPort = nullptr;
    QSpinBox* m_propMaxPlayers = nullptr;
    QComboBox* m_propGamemode = nullptr;
    QComboBox* m_propDifficulty = nullptr;
    QCheckBox* m_propOnlineMode = nullptr;
    QCheckBox* m_propPvp = nullptr;
    QCheckBox* m_propWhitelist = nullptr;
    QCheckBox* m_propAllowFlight = nullptr;
    QSpinBox* m_propViewDistance = nullptr;
    QLineEdit* m_propLevelName = nullptr;
    QLabel* m_onlineWarnLabel = nullptr;

    QMap<QString, LocalServerEntry> m_entries;
    QString m_selectedId;
    QString m_runningServerId;
    QString m_consoleLineBuffer;
    QPointer<QProcess> m_process;
    QTimer* m_stopTimer = nullptr;
    QString m_stateText = QStringLiteral("Stopped");
    bool m_loadedOnce = false;
    bool m_backupInProgress = false;
};
