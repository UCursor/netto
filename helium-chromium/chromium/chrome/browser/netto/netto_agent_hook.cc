// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later

#include "chrome/browser/netto/netto_agent_hook.h"

#include "chrome/browser/netto/netto_ffi.rs.h"

namespace netto {

std::string ResolveLocalBang(std::string_view query) {
  auto result = rust::resolve_local_bang(::rust::Str(query.data(), query.size()));
  return std::string(result.data(), result.size());
}

bool IsBlockedCloudHost(std::string_view host) {
  return rust::is_blocked_cloud_host(::rust::Str(host.data(), host.size()));
}

}  // namespace netto
