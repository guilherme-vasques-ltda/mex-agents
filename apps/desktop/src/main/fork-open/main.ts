import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { app, BrowserWindow, ipcMain, Menu, session, type IpcMainEvent, type IpcMainInvokeEvent } from 'electron'
import { traduzir } from '../../renderer/lib/fork-i18n/index.ts'
import { SOURCE_LANGUAGE } from '../../shared/fork-idioma.ts'
import type { AccountState, UpdateState, WindowCommand } from '../../shared/ipc'
import type { SSHState } from '../../shared/ssh'
import { privateDirectory } from '../../shared/fork-private-files'
import { bringToFront, isOpenAsset, open, openPaths } from './isolation'
import { registerOpenHub } from './hub'
import { registerOpenTray } from './bandeja'
import { registerReleaseNotice } from '../fork-release-notice'
import { aoMudarIdiomaDoApp, definirIdiomaDoApp, idiomaDoApp, iniciarIdiomaDoApp, suggestedLanguage } from '../fork-idioma'
import { arquivoEscolhaEntrada, gravarEscolhaEntrada, lerEscolhaEntrada } from '../fork-modo-entrada'
import { registerSpeech } from '../speech'
import { PORTA_PRINCIPAL } from '../fork-oauth-loopback'
import { registrarRetornoDoLogin } from '../fork-oauth-loopback-registro'
import { consumirPlano, descartarPlano, ligarOuvinte } from './plano-login'
import { isWindowSender } from '../fork-chat-sender'

if (process.platform !== 'darwin' || !app.isPackaged || app.getName() !== open.name ||
    JSON.stringify(JSON.parse(readFileSync(join(process.resourcesPath, 'open-profile.json'), 'utf8'))) !== JSON.stringify(open)) {
  throw new Error(traduzir(SOURCE_LANGUAGE, 'marca.open.pacoteInvalido'))
}

app.setName(open.name)
const { userData, homeConfig } = openPaths(app.getPath('home'), app.getPath('appData'))
app.setPath('userData', userData)
app.setPath('sessionData', userData)
app.setPath('logs', privateDirectory(join(userData, 'logs')))
app.setPath('crashDumps', privateDirectory(join(userData, 'crashDumps')))
const temp = privateDirectory(join(homeConfig, 'tmp'))
app.setPath('temp', temp)
app.commandLine.appendSwitch('disable-background-networking')

const assetRoot = join(__dirname, '../renderer')
const chatURL = pathToFileURL(join(assetRoot, 'index.html')).href + '?window=chat'
let window: BrowserWindow | null = null

function openWindow() {
  window = new BrowserWindow({
    width: 1100, height: 760, title: open.name, show: false, titleBarStyle: 'hidden',
    webPreferences: { preload: join(__dirname, '../preload/index.js'), sandbox: true, contextIsolation: true, devTools: false },
  })
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event) => event.preventDefault())
  window.webContents.on('will-frame-navigate', (event) => event.preventDefault())
  const chat = window
  const avisarTelaCheia = () => {
    if (chat.webContents.getURL() === chatURL) {
      chat.webContents.send('app:command', { kind: 'fullScreen', on: chat.isFullScreen() } satisfies WindowCommand)
    }
  }
  chat.on('enter-full-screen', avisarTelaCheia)
  chat.on('leave-full-screen', avisarTelaCheia)
  window.once('ready-to-show', () => window?.showInactive())
  window.on('closed', () => { window = null })
  void window.loadURL(chatURL)
}

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.on('window-all-closed', () => app.quit())
  app.on('second-instance', () => {
    if (!app.isReady()) return
    if (window) bringToFront(window, () => app.focus({ steal: true }))
    else { openWindow(); app.focus({ steal: true }) }
  })
  void app.whenReady().then(() => {
    session.defaultSession.webRequest.onBeforeRequest((details, callback) => callback({ cancel: !isOpenAsset(assetRoot, details.url) }))
    session.defaultSession.setPermissionCheckHandler(() => false)
    session.defaultSession.setPermissionRequestHandler((_contents, _permission, callback) => callback(false))
    session.defaultSession.on('will-download', (event) => event.preventDefault())
    const sync = {
      'app:name': open.name, 'app:scheme': open.scheme, 'app:hostPort': open.port, 'app:version': app.getVersion(),
      'app:computerName': open.name, 'app:suggestedLanguage': suggestedLanguage(), 'app:openedAtLogin': false, 'app:debugOpen': null,
      'island:supported': false,
    }
    for (const [channel, value] of Object.entries(sync)) ipcMain.on(channel, (event) => { event.returnValue = value })
    const state = {
      'ssh:state': { profiles: [], status: {}, attachments: [] } satisfies SSHState,
      'account:state': {
        ready: true, configured: false, busy: false, error: null, user: null, cloudURL: null, socialProviders: [],
        signUp: null, signUpMode: null, waitlist: false, emailCode: false, passwordReset: null, pending: null,
      } satisfies AccountState,
      'account:reconciliationState': { kind: 'none' },
      'updates:state': {
        supported: false, checking: false, availableVersion: null, downloadPercent: null, staged: false,
        installing: false, autoCheck: false, autoDownload: false, lastCheck: null, error: null,
      } satisfies UpdateState,
      'screen:state': { available: false, needsApproval: false, registered: false },
      'app:showInDock': true, 'app:launchAtLogin': false, 'appIcon:selected': null,
    }
    for (const [channel, value] of Object.entries(state)) ipcMain.handle(channel, () => value)
    registerOpenHub(homeConfig, temp, chatURL, () => window)
    // Nível 1 de atualizações: o perfil Open também avisa de nova versão; handlers só aceitam a
    // própria janela do chat (a mesma guarda do hub), e o estado em `userData` segue 0600/regular.
    const daJanela = (event: IpcMainInvokeEvent | IpcMainEvent) =>
      isWindowSender(event, window, chatURL) && event.senderFrame?.url === chatURL
    ipcMain.handle('app:isFullScreen', (event) => daJanela(event) && (window?.isFullScreen() ?? false))
    registerSpeech(daJanela)
    const retornoDoLogin = registrarRetornoDoLogin({
      porta: PORTA_PRINCIPAL,
      allowed: daJanela,
      autorizar: consumirPlano,
      aoFechar: (tentativa) => descartarPlano({ tentativa }),
    })
    ligarOuvinte(() => retornoDoLogin.nonceVivo())
    const avisoDeVersao = registerReleaseNotice({
      windows: () => (window && !window.isDestroyed() && window.webContents.getURL() === chatURL ? [window] : []),
      userDataDir: userData,
      currentVersion: app.getVersion(),
      allowed: daJanela,
    })
    ipcMain.handle('app:escolhaEntrada', (event) => daJanela(event) ? lerEscolhaEntrada(arquivoEscolhaEntrada(userData)) : null)
    ipcMain.handle('app:gravarEscolhaEntrada', (event, escolha: unknown) => {
      const gravou = daJanela(event) && gravarEscolhaEntrada(arquivoEscolhaEntrada(userData), escolha)
      if (gravou) avisoDeVersao?.refresh()
      return gravou
    })
    ipcMain.on('app:setLanguage', (event, idioma: unknown) => { if (daJanela(event)) definirIdiomaDoApp(idioma) })
    iniciarIdiomaDoApp()
    registerOpenTray(open.name, () => window, daJanela, () => { if (window) bringToFront(window, () => app.focus({ steal: true })); else { openWindow(); app.focus({ steal: true }) } })
    const menu = () => Menu.setApplicationMenu(Menu.buildFromTemplate([
      { label: open.name, submenu: [{ label: traduzir(idiomaDoApp(), 'marca.menu.ajustes'), accelerator: 'Cmd+,', click: () => window?.webContents.send('app:command', { kind: 'openSettings' }) }, { role: 'quit' }] },
      { role: 'editMenu', submenu: [{ role: 'undo' }, { role: 'redo' }, { role: 'cut' }, { role: 'copy' }, { role: 'paste' }, { role: 'selectAll' }] },
      { role: 'windowMenu', submenu: [{ role: 'close' }, { role: 'minimize' }] },
    ]))
    menu()
    aoMudarIdiomaDoApp(menu)
    openWindow()
  }).catch(() => app.exit(1))
}
