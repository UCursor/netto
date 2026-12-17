function enableActionSidePanel() {
  if (chrome.sidePanel && chrome.sidePanel.setPanelBehavior) {
    chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true }).catch(() => {})
  }
}

chrome.runtime.onInstalled.addListener(enableActionSidePanel)
chrome.runtime.onStartup.addListener(enableActionSidePanel)

chrome.action.onClicked.addListener(async (tab) => {
  if (chrome.sidePanel && chrome.sidePanel.open && tab && tab.windowId) {
    await chrome.sidePanel.open({ windowId: tab.windowId }).catch(() => {})
  }
})

chrome.runtime.onMessage.addListener((msg) => {
  if (!msg || typeof msg !== 'object') return

  if (msg.type === 'netto-notify' && chrome.notifications) {
    chrome.notifications.create(`netto-help-${Date.now()}`, {
      type: 'basic',
      iconUrl: 'icons/assistant-128.png',
      title: msg.title || 'Netto needs your help',
      message: msg.message || 'Please step in to complete this action in the browser.',
      priority: 2,
    }, () => {})
  }

  if (msg.type === 'netto-badge' && chrome.action) {
    if (msg.state === 'active') {
      chrome.action.setBadgeText({ text: 'AI' }).catch(() => {})
      chrome.action.setBadgeBackgroundColor({ color: '#18181B' }).catch(() => {})
      if (chrome.action.setBadgeTextColor) {
        chrome.action.setBadgeTextColor({ color: '#FFFFFF' }).catch(() => {})
      }
    } else if (msg.state === 'help') {
      chrome.action.setBadgeText({ text: '!' }).catch(() => {})
      chrome.action.setBadgeBackgroundColor({ color: '#F59E0B' }).catch(() => {})
    } else {
      chrome.action.setBadgeText({ text: '' }).catch(() => {})
    }
  }
})
