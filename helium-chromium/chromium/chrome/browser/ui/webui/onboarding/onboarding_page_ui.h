// Copyright 2025 The Helium Authors
// You can use, redistribute, and/or modify this source code under
// the terms of the GPL-3.0 license that can be found in the LICENSE file.

#ifndef CHROME_BROWSER_UI_WEBUI_ONBOARDING_ONBOARDING_PAGE_UI_H_
#define CHROME_BROWSER_UI_WEBUI_ONBOARDING_ONBOARDING_PAGE_UI_H_

#include <string_view>

#include "chrome/common/webui_url_constants.h"
#include "content/public/browser/web_ui_controller.h"
#include "content/public/browser/webui_config.h"

class HeliumOnboardingPage;
class HeliumWelcomePage;

class HeliumOnboardingPageConfig
    : public content::DefaultWebUIConfig<HeliumOnboardingPage> {
 public:
  HeliumOnboardingPageConfig()
      : DefaultWebUIConfig(content::kChromeUIScheme, chrome::kHeliumSetupHost) {
  }
};

class HeliumWelcomePageConfig
    : public content::DefaultWebUIConfig<HeliumWelcomePage> {
 public:
  HeliumWelcomePageConfig()
      : DefaultWebUIConfig(content::kChromeUIScheme, chrome::kNettoWelcomeHost) {
  }
};

class HeliumOnboardingPage : public content::WebUIController {
 public:
  explicit HeliumOnboardingPage(content::WebUI* web_ui);

  HeliumOnboardingPage(const HeliumOnboardingPage&) = delete;
  HeliumOnboardingPage& operator=(const HeliumOnboardingPage&) = delete;
  ~HeliumOnboardingPage() override;

 protected:
  HeliumOnboardingPage(content::WebUI* web_ui, std::string_view host);
};

class HeliumWelcomePage : public HeliumOnboardingPage {
 public:
  explicit HeliumWelcomePage(content::WebUI* web_ui);

  HeliumWelcomePage(const HeliumWelcomePage&) = delete;
  HeliumWelcomePage& operator=(const HeliumWelcomePage&) = delete;
  ~HeliumWelcomePage() override;
};

#endif  // CHROME_BROWSER_UI_WEBUI_ONBOARDING_ONBOARDING_PAGE_UI_H_
