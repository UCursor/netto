// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#include "chrome/browser/ui/views/side_panel/netto_assistant/netto_assistant_side_panel_coordinator.h"

#include <memory>

#include "base/functional/bind.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/side_panel/side_panel_entry.h"
#include "chrome/browser/ui/side_panel/side_panel_registry.h"
#include "chrome/browser/ui/views/side_panel/side_panel_web_ui_view.h"
#include "chrome/browser/ui/webui/side_panel/netto_assistant/netto_assistant_ui.h"
#include "chrome/common/webui_url_constants.h"
#include "chrome/grit/generated_resources.h"
#include "ui/base/metadata/metadata_impl_macros.h"
#include "ui/base/unowned_user_data/user_data_factory.h"
#include "url/gurl.h"

namespace {
constexpr int kNettoAssistantDefaultContentWidth = 380;
}  // namespace

using SidePanelWebUIViewT_NettoAssistantUI =
    SidePanelWebUIViewT<NettoAssistantUI>;
BEGIN_TEMPLATE_METADATA(SidePanelWebUIViewT_NettoAssistantUI,
                        SidePanelWebUIViewT)
END_METADATA

DEFINE_USER_DATA(NettoAssistantSidePanelCoordinator);

// static
NettoAssistantSidePanelCoordinator* NettoAssistantSidePanelCoordinator::From(
    BrowserWindowInterface* browser) {
  return browser ? NettoAssistantSidePanelCoordinator::Get(
                       browser->GetUnownedUserDataHost())
                 : nullptr;
}

NettoAssistantSidePanelCoordinator::NettoAssistantSidePanelCoordinator(
    ui::UnownedUserDataHost& unowned_user_data_host,
    SidePanelRegistry& global_registry)
    : scoped_unowned_user_data_(unowned_user_data_host, *this) {
  global_registry.Register(std::make_unique<SidePanelEntry>(
      SidePanelEntry::Key(SidePanelEntry::Id::kAssistant),
      base::BindRepeating(
          &NettoAssistantSidePanelCoordinator::CreateAssistantWebView,
          base::Unretained(this)),
      base::BindRepeating([]() { return kNettoAssistantDefaultContentWidth; })));
}

NettoAssistantSidePanelCoordinator::~NettoAssistantSidePanelCoordinator() =
    default;

std::unique_ptr<views::View>
NettoAssistantSidePanelCoordinator::CreateAssistantWebView(
    SidePanelEntryScope& scope) {
  return std::make_unique<SidePanelWebUIViewT<NettoAssistantUI>>(
      scope, base::RepeatingClosure(), base::RepeatingClosure(),
      std::make_unique<WebUIContentsWrapperT<NettoAssistantUI>>(
          GURL(chrome::kNettoAssistantURL),
          scope.GetBrowserWindowInterface().GetProfile(),
          IDS_NETTO_ASSISTANT_TITLE,
          /*esc_closes_ui=*/false));
}
