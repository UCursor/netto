// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef CHROME_BROWSER_UI_WEBUI_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_UI_H_
#define CHROME_BROWSER_UI_WEBUI_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_UI_H_

#include <optional>
#include <string_view>

#include "chrome/browser/ui/webui/top_chrome/top_chrome_web_ui_controller.h"
#include "chrome/browser/ui/webui/top_chrome/top_chrome_webui_config.h"

class NettoAssistantUI;

class NettoAssistantUIConfig
    : public DefaultTopChromeWebUIConfig<NettoAssistantUI> {
 public:
  NettoAssistantUIConfig();

  // DefaultTopChromeWebUIConfig:
  bool IsPreloadable() override;
  std::optional<int> GetCommandIdForTesting() override;
};

class NettoAssistantUI : public TopChromeWebUIController {
 public:
  explicit NettoAssistantUI(content::WebUI* web_ui);
  NettoAssistantUI(const NettoAssistantUI&) = delete;
  NettoAssistantUI& operator=(const NettoAssistantUI&) = delete;
  ~NettoAssistantUI() override;

  // TopChromeWebUIController:
  void WebUIPrimaryPageChanged(content::Page& page) override;

  void NotifyReadyToShow();

  static constexpr std::string_view GetWebUIName() {
    // Must match an entry in
    // tools/metrics/histograms/metadata/page/histograms.xml (WebUIName).
    // Telemetry is disabled in Netto; reuse the unused desktop Feed slot to
    // pass WebUIContentsWrapperT's static_assert without churning histograms.
    return "Feed";
  }

 private:
  WEB_UI_CONTROLLER_TYPE_DECL();
};

#endif  // CHROME_BROWSER_UI_WEBUI_SIDE_PANEL_NETTO_ASSISTANT_NETTO_ASSISTANT_UI_H_
