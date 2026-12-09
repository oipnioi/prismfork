#include "SetupWizard.h"

#include "JavaWizardPage.h"
#include "LanguageWizardPage.h"

#include <Application.h>
#include <FileSystem.h>
#include "translations/TranslationsModel.h"

#include <BuildConfig.h>
#include <QAbstractButton>
#include <QPalette>
#include "ui/themes/ThemeManager.h"

SetupWizard::SetupWizard(QWidget* parent) : QWizard(parent)
{
    setObjectName(QStringLiteral("SetupWizard"));
    setWindowIcon(APPLICATION->logo());
    resize(700, 680);
    setMinimumSize(540, 540);
    setWizardStyle(QWizard::ClassicStyle);
    setOptions(QWizard::NoCancelButton | QWizard::IndependentPages | QWizard::HaveCustomButton1);

    QPalette wizPalette;
    wizPalette.setColor(QPalette::Window, QColor(11, 11, 15));
    wizPalette.setColor(QPalette::WindowText, QColor(250, 250, 250));
    wizPalette.setColor(QPalette::Base, QColor(20, 20, 26));
    wizPalette.setColor(QPalette::AlternateBase, QColor(25, 25, 34));
    wizPalette.setColor(QPalette::Text, QColor(250, 250, 250));
    wizPalette.setColor(QPalette::Button, QColor(24, 24, 34));
    wizPalette.setColor(QPalette::ButtonText, QColor(250, 250, 250));
    wizPalette.setColor(QPalette::Highlight, QColor(16, 185, 129));
    wizPalette.setColor(QPalette::HighlightedText, QColor(2, 44, 34));
    setPalette(wizPalette);

    setStyleSheet(QStringLiteral(
        "QWizard#SetupWizard, QWizard#SetupWizard QWizardPage { background-color: #0B0B0F; color: #FAFAFA; }\n"
        "QWizard#SetupWizard QLabel { background: transparent; color: #FAFAFA; }\n"
        "QWizard#SetupWizard QLineEdit, QWizard#SetupWizard QComboBox, QWizard#SetupWizard QListView, QWizard#SetupWizard QTreeView {\n"
        "  background-color: #14141A; alternate-background-color: #191922; color: #FAFAFA; border: 1px solid #262632; border-radius: 8px; padding: 4px 6px; outline: none;\n"
        "}\n"
        "QWizard#SetupWizard QHeaderView::section { background-color: #16161E; color: #A1A1AA; border: none; border-bottom: 1px solid #262632; padding: 6px 10px; font-weight: 600; }\n"
        "QWizard#SetupWizard QListView::item:selected, QWizard#SetupWizard QTreeView::item:selected {\n"
        "  background-color: rgba(16, 185, 129, 0.20); color: #34D399;\n"
        "}\n"
        "QWizard#SetupWizard QCheckBox, QWizard#SetupWizard QRadioButton { background: transparent; color: #FAFAFA; spacing: 8px; }\n"
        "QWizard#SetupWizard QCheckBox::indicator { width: 16px; height: 16px; border: 1px solid #3A3A4A; border-radius: 4px; background-color: #14141A; }\n"
        "QWizard#SetupWizard QCheckBox::indicator:hover { border-color: #10B981; }\n"
        "QWizard#SetupWizard QCheckBox::indicator:checked { background-color: #10B981; border-color: #10B981; }\n"
        "QWizard#SetupWizard QRadioButton::indicator { width: 16px; height: 16px; border: 1px solid #3A3A4A; border-radius: 8px; background-color: #14141A; }\n"
        "QWizard#SetupWizard QRadioButton::indicator:checked { background-color: #10B981; border: 3px solid #14141A; }\n"
        "QWizard#SetupWizard QScrollBar:vertical { background: transparent; width: 8px; margin: 2px; }\n"
        "QWizard#SetupWizard QScrollBar::handle:vertical { background: #2C2C3A; border-radius: 4px; min-height: 24px; }\n"
        "QWizard#SetupWizard QScrollBar::handle:vertical:hover { background: #3F3F52; }\n"
        "QWizard#SetupWizard QScrollBar::add-line:vertical, QWizard#SetupWizard QScrollBar::sub-line:vertical, QWizard#SetupWizard QScrollBar::add-page:vertical, QWizard#SetupWizard QScrollBar::sub-page:vertical { background: none; height: 0px; }\n"
        "QWizard#SetupWizard QPushButton {\n"
        "  background-color: #181822; color: #FAFAFA; border: 1px solid #2A2A38; border-radius: 8px; padding: 6px 14px; font-weight: 600;\n"
        "}\n"
        "QWizard#SetupWizard QPushButton:hover { background-color: #21212E; border-color: #3A3A4E; }\n"
        "QWizard#SetupWizard QPushButton:default {\n"
        "  background-color: #10B981; color: #022C22; border-color: #10B981; font-weight: 700;\n"
        "}\n"
        "QWizard#SetupWizard QPushButton:default:hover { background-color: #34D399; border-color: #34D399; }\n"));

    retranslate();

    if (auto* customButton = button(QWizard::CustomButton1)) {
        connect(customButton, &QAbstractButton::clicked, this, [this]() {
            if (auto* basePagePtr = getCurrentBasePage()) {
                basePagePtr->refresh();
            }
        });
    }

    connect(this, &QWizard::currentIdChanged, this, &SetupWizard::pageChanged);
}

void SetupWizard::retranslate()
{
    setButtonText(QWizard::NextButton, tr("&Next >"));
    setButtonText(QWizard::BackButton, tr("< &Back"));
    setButtonText(QWizard::FinishButton, tr("&Finish"));
    setButtonText(QWizard::CustomButton1, tr("&Refresh"));
    setWindowTitle(tr("%1 Quick Setup").arg(BuildConfig.LAUNCHER_DISPLAYNAME));
}

BaseWizardPage* SetupWizard::getBasePage(int id)
{
    if (id == -1)
        return nullptr;
    auto pagePtr = page(id);
    if (!pagePtr)
        return nullptr;
    return dynamic_cast<BaseWizardPage*>(pagePtr);
}

BaseWizardPage* SetupWizard::getCurrentBasePage()
{
    return getBasePage(currentId());
}

void SetupWizard::pageChanged(int id)
{
    auto basePagePtr = getBasePage(id);
    if (!basePagePtr) {
        return;
    }
    if (basePagePtr->wantsRefreshButton()) {
        setButtonLayout({ QWizard::CustomButton1, QWizard::Stretch, QWizard::BackButton, QWizard::NextButton, QWizard::FinishButton });
    } else {
        setButtonLayout({ QWizard::Stretch, QWizard::BackButton, QWizard::NextButton, QWizard::FinishButton });
    }
}

void SetupWizard::showEvent(QShowEvent* event)
{
    QWizard::showEvent(event);
#ifdef Q_OS_MACOS
    if (!m_titlebarStyled) {
        m_titlebarStyled = true;
        APPLICATION->themeManager()->setTitlebarColorOnMac(winId(), QColor(11, 11, 15));
    }
#endif
}

void SetupWizard::changeEvent(QEvent* event)
{
    if (event->type() == QEvent::LanguageChange) {
        retranslate();
    }
    QWizard::changeEvent(event);
}

SetupWizard::~SetupWizard() {}
