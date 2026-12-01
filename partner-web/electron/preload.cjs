const { contextBridge } = require('electron')

contextBridge.exposeInMainWorld('electronAPI', {
  apiBaseUrl: process.env.PULSE_API_URL || 'http://127.0.0.1:8000',
})
