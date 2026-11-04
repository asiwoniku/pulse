const { contextBridge } = require('electron');

contextBridge.exposeInMainWorld('electronAPI', {

  async proxyApiRequest(input, init) {
    const token = window.localStorage.getItem('pulse.session');
    const headers = new Headers(init?.headers || {});
    if (token) {
      try {
        const { access_token } = JSON.parse(token);
        if (access_token) headers.set('Authorization', Bearer );
      } catch { /* ignore */ }
    }
    const url = new URL(input, window.location.origin);
    const absoluteUrl = url.origin + url.pathname + url.search;
    return fetch(absoluteUrl, {
      method: init?.method ?? 'GET',
      headers,
      body: init?.body ?? undefined,
      credentials: 'include',
    });
  },

  async checkBackendStatus() {
    try {
      const res = await this.proxyApiRequest('/api/status');
      const text = await res.text();
      let data = null;
      if (text) {
        try { data = JSON.parse(text); } catch { data = text; }
      }
      return { configured: res.ok, status: res.status, data };
    } catch (err) {
      return { configured: false, status: 0, data: null };
    }
  },

  openExternal(url) {
    const { shell } = require('electron');
    shell.openExternal(url).catch(() => {});
  },

  reload() {
    const { BrowserWindow } = require('electron');
    const mainWindow = BrowserWindow.getFocusedWindow();
    if (mainWindow) mainWindow.reload();
  }
});

