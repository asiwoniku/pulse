const { app, BrowserWindow, shell } = require('electron')
const path = require('node:path')
const fs = require('node:fs')

let mainWindow

function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1200,
    height: 800,
    minWidth: 768,
    minHeight: 640,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      preload: path.join(__dirname, 'preload.cjs'),
    },
  })

  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    try {
      const target = new URL(url)
      if (target.protocol === 'https:' || target.protocol === 'http:') {
        void shell.openExternal(url)
      }
    } catch (error) {
      console.error('Rejected invalid external URL:', error)
    }
    return { action: 'deny' }
  })

  if (app.isPackaged) {
    const indexPath = path.join(__dirname, '..', 'dist', 'index.html')
    if (fs.existsSync(indexPath)) {
      void mainWindow.loadFile(indexPath)
    } else {
      const message =
        '<h1>Pulse Partner could not start</h1>' +
        '<p>The packaged web application is missing. Rebuild the installer.</p>'
      void mainWindow.loadURL(
        `data:text/html;charset=utf-8,${encodeURIComponent(message)}`,
      )
    }
  } else {
    const devUrl = process.env.PULSE_WEB_URL || 'http://127.0.0.1:5173'
    void mainWindow.loadURL(devUrl)
    mainWindow.webContents.openDevTools({ mode: 'detach' })
  }

  mainWindow.on('closed', () => {
    mainWindow = null
  })
}

app.whenReady().then(() => {
  app.setAppUserModelId('com.pulse.partner')
  createWindow()
  app.on('activate', () => {
    if (mainWindow === null) createWindow()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})