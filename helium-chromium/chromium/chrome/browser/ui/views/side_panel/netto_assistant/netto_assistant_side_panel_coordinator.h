// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef CHROME_BROWSER_UI_VIEWS_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_SIDE_PANEL_COORDINATOR_H_
#define CHROME_BROWSER_UI_VIEWS_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_SIDE_PANEL_COORDINATOR_H_

#include <memory>

#include "ui/base/unowned_user_data/scoped_unowned_user_data.h"

class BrowserWindowInterface;
class SidePanelEntryScope;
class SidePanelRegistry;

namespace ui {
class UnownedUserDataHost;
}  // namespace ui

namespace views {
class View;
}  // namespace views

// Registers Netto's native built-in Assistant SidePanelEntry.
class NettoAssistantSidePanelCoordinator {
 public:
  NettoAssistantSidePanelCoordinator(
      ui::UnownedUserDataHost& unowned_user_data_host,
      SidePanelRegistry& global_registry);
  ~NettoAssistantSidePanelCoordinator();

  static NettoAssistantSidePanelCoordinator* From(
      BrowserWindowInterface* browser);

  DECLARE_USER_DATA(NettoAssistantSidePanelCoordinator);

 private:
  std::unique_ptr<views::View> CreateAssistantWebView(
      SidePanelEntryScope& scope);

  ui::ScopedUnownedUserData<NettoAssistantSidePanelCoordinator>
      scoped_unowned_user_data_;
};

#endif  // CHROME_BROWSER_UI_VIEWS_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_SIDE_PANEL_COORDINATOR_H_
