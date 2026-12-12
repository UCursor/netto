// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef CHROME_BROWSER_NETTO_NETTO_AGENT_HOOK_H_
#define CHROME_BROWSER_NETTO_NETTO_AGENT_HOOK_H_

#include <string>
#include <string_view>

namespace netto {

// Default loopback ports for Phase 2 T3 Agent Sidebar + crates/netto-agent bridge.
inline constexpr char kNettoAgentCdpSwitch[] = "netto-agent-cdp";
inline constexpr int kNettoDefaultCdpPort = 9222;
inline constexpr int kNettoDefaultBridgePort = 47910;
inline constexpr char kNettoSidePanelId[] = "netto.agent_sidebar";

std::string ResolveLocalBang(std::string_view query);
bool IsBlockedCloudHost(std::string_view host);

}  // namespace netto

#endif  // CHROME_BROWSER_NETTO_NETTO_AGENT_HOOK_H_
