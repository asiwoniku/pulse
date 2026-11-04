const { app, BrowserWindow } = require('electron');
const path = require('path');
const fs = require('fs');

let mainWindow;

function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1200,
    height: 800,
    minWidth: 1024,
    minHeight: 768,
    webPreferences: {
      nodeIntegration: false,
      contextIsolation: true,
      preload: path.join(__dirname, 'preload.js'),
    },
  });

  // Load the built web app (vite build output)
  const indexPath = path.join(__dirname, '..', 'dist', 'index.html');
  if (fs.existsSync(indexPath)) {
    mainWindow.loadFile(indexPath);
  } else {
    // Dev fallback: serve from the vite dev server via page URL.
    // In production, the built bundle is always present.
    const isDev = process.env.NODE_ENV !== 'production';
    if (isDev) {
      mainWindow.loadURL('http://localhost:5173');
      mainWindow.webContents.openDevTools();
    } else {
      // Fallback to file system if the build directory is unavailable.
      if (fs.existsSync(path.join(__dirname, '..', 'dist', 'index.html'))) {
        mainWindow.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));
      } else {
        mainWindow.loadURL('data:text/html,<html><body><h1>Pulse Partner</h1><p>Map data and interactions require network access.</p></body></html>');
      }
    }
  }

  mainWindow.on('closed', () => {
    mainWindow = null;
  });
}

app.whenReady().then(createWindow);

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    app.quit();
  }
});

app.on('activate', () => {
  if (mainWindow === null) {
    createWindow();
  }
});

module.exports = { app };