#include "SetupWizard.h"

#include "JavaWizardPage.h"
#include "LanguageWizardPage.h"

#include <Application.h>
#include <FileSystem.h>
#include "translations/TranslationsModel.h"

#include <BuildConfig.h>
#include <QAbstractButton>

SetupWizard::SetupWizard(QWidget* parent) : QWizard(parent)
{
    setObjectName(QStringLiteral("SetupWizard"));
    setWindowIcon(APPLICATION->logo());
    resize(660, 640);
    setMinimumSize(420, 460);
    setWizardStyle(QWizard::ModernStyle);
    setOptions(QWizard::NoCancelButton | QWizard::IndependentPages | QWizard::HaveCustomButton1);
    setStyleSheet(QStringLiteral(
        "QWizard#SetupWizard, QWizard#SetupWizard QWidget { background-color: #0B0B0F; color: #FAFAFA; }\n"
        "QWizard#SetupWizard QLabel { background: transparent; color: #FAFAFA; }\n"
        "QWizard#SetupWizard QLineEdit, QWizard#SetupWizard QComboBox, QWizard#SetupWizard QListView, QWizard#SetupWizard QTreeView {\n"
        "  background-color: #14141A; color: #FAFAFA; border: 1px solid #262632; border-radius: 8px; padding: 5px 8px;\n"
        "}\n"
        "QWizard#SetupWizard QListView::item:selected, QWizard#SetupWizard QTreeView::item:selected {\n"
        "  background-color: rgba(16, 185, 129, 0.20); color: #34D399;\n"
        "}\n"
        "QWizard#SetupWizard QPushButton {\n"
        "  background-color: #181822; color: #FAFAFA; border: 1px solid #2A2A38; border-radius: 8px; padding: 6px 14px; font-weight: 600;\n"
        "}\n"
        "QWizard#SetupWizard QPushButton:hover { background-color: #21212E; border-color: #3A3A4E; }\n"
        "QWizard#SetupWizard QPushButton:default {\n"
        "  background-color: #10B981; color: #022C22; border-color: #10B981; font-weight: 700;\n"
        "}\n"
        "QWizard#SetupWizard QPushButton:default:hover { background-color: #34D399; border-color: #34D399; }\n"));

    retranslate();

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
        auto customButton = button(QWizard::CustomButton1);
        connect(customButton, &QAbstractButton::clicked, [this]() {
            auto basePagePtr = getCurrentBasePage();
            if (basePagePtr) {
                basePagePtr->refresh();
            }
        });
    } else {
        setButtonLayout({ QWizard::Stretch, QWizard::BackButton, QWizard::NextButton, QWizard::FinishButton });
    }
}

void SetupWizard::changeEvent(QEvent* event)
{
    if (event->type() == QEvent::LanguageChange) {
        retranslate();
    }
    QWizard::changeEvent(event);
}

SetupWizard::~SetupWizard() {}
