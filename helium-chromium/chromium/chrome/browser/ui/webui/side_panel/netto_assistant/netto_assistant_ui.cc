// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#include "chrome/browser/ui/webui/side_panel/netto_assistant/netto_assistant_ui.h"

#include <memory>

#include "base/functional/bind.h"
#include "base/memory/raw_ptr.h"
#include "base/values.h"
#include "chrome/app/chrome_command_ids.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/common/webui_url_constants.h"
#include "components/netto_assistant/resources/grit/netto_assistant_generated.h"
#include "components/netto_assistant/resources/grit/netto_assistant_generated_map.h"
#include "content/public/browser/web_ui.h"
#include "content/public/browser/web_ui_data_source.h"
#include "content/public/browser/web_ui_message_handler.h"
#include "content/public/common/url_constants.h"
#include "services/network/public/mojom/content_security_policy.mojom.h"
#include "ui/webui/webui_util.h"

namespace {

class NettoAssistantMessageHandler : public content::WebUIMessageHandler {
 public:
  explicit NettoAssistantMessageHandler(NettoAssistantUI* controller)
      : controller_(controller) {}
  ~NettoAssistantMessageHandler() override = default;

  void RegisterMessages() override {
    web_ui()->RegisterMessageCallback(
        "showUI",
        base::BindRepeating(&NettoAssistantMessageHandler::HandleShowUI,
                            base::Unretained(this)));
  }

 private:
  void HandleShowUI(const base::ListValue& args) {
    if (controller_) {
      controller_->NotifyReadyToShow();
    }
  }

  raw_ptr<NettoAssistantUI> controller_;
};

}  // namespace

NettoAssistantUIConfig::NettoAssistantUIConfig()
    : DefaultTopChromeWebUIConfig(content::kChromeUIScheme,
                                  chrome::kNettoAssistantHost) {}

bool NettoAssistantUIConfig::IsPreloadable() {
  return false;
}

std::optional<int> NettoAssistantUIConfig::GetCommandIdForTesting() {
  return IDC_SHOW_NETTO_ASSISTANT;
}

NettoAssistantUI::NettoAssistantUI(content::WebUI* web_ui)
    : TopChromeWebUIController(web_ui, /*enable_chrome_send=*/true) {
  Profile* const profile = Profile::FromWebUI(web_ui);
  content::WebUIDataSource* source = content::WebUIDataSource::CreateAndAdd(
      profile, chrome::kNettoAssistantHost);

  webui::SetupWebUIDataSource(source, kNettoAssistantGenerated,
                              IDR_NETTO_ASSISTANT_INDEX_HTML);

  source->DisableTrustedTypesCSP();
  source->OverrideContentSecurityPolicy(
      network::mojom::CSPDirectiveName::ConnectSrc,
      "connect-src 'self' http://127.0.0.1:* ws://127.0.0.1:* "
      "http://localhost:* ws://localhost:* "
      "https://api.anthropic.com https://api.openai.com "
      "https://generativelanguage.googleapis.com https://api.groq.com;");
  source->OverrideContentSecurityPolicy(
      network::mojom::CSPDirectiveName::ImgSrc,
      "img-src 'self' data: blob:;");
  source->OverrideContentSecurityPolicy(
      network::mojom::CSPDirectiveName::StyleSrc,
      "style-src 'self' 'unsafe-inline';");
  source->OverrideContentSecurityPolicy(
      network::mojom::CSPDirectiveName::FontSrc,
      "font-src 'self' data:;");

  web_ui->AddMessageHandler(
      std::make_unique<NettoAssistantMessageHandler>(this));
}

NettoAssistantUI::~NettoAssistantUI() = default;

void NettoAssistantUI::WebUIPrimaryPageChanged(content::Page& page) {
  TopChromeWebUIController::WebUIPrimaryPageChanged(page);
  NotifyReadyToShow();
}

void NettoAssistantUI::NotifyReadyToShow() {
  if (embedder()) {
    embedder()->ShowUI();
  }
}

WEB_UI_CONTROLLER_TYPE_IMPL(NettoAssistantUI)
