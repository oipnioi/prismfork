<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'
import {
  EXTRA_ACCENTS,
  PRESET_ACCENTS,
  extractThemeSettings,
  type ThemeMode,
  type ThemeSettings,
  type UiRadiusMode,
  type WallpaperBaseMode,
} from '../theme'

export interface AccountRecord {
  id: string
  username: string
  accountType: 'msa' | 'offline'
  isDefault: boolean
  uuid: string | null
  skinUrl: string | null
  capeUrl: string | null
  ownsMinecraft: boolean
  sortOrder: number
  createdAt: number
}

export interface DiscoveredJava {
  path: string
  version: string
  arch: string
}

interface MsaClientIdStatus {
  configured: boolean
  source: 'env' | 'settings' | 'none'
}

interface MsaDeviceStartView {
  userCode: string
  verificationUri: string
  expiresIn: number
  interval: number
  message: string
}

interface MsaPollView {
  status: 'pending' | 'slowDown' | 'authorized' | 'expired' | 'declined' | 'failed' | 'cancelled'
  intervalSecs: number
  account: AccountRecord | null
  message: string | null
}

interface WorldToolEntry {
  name: string
  command: string
}

const props = defineProps<{
  isTauri: boolean
  initialCategory: string
  accounts: AccountRecord[]
  javaList: DiscoveredJava[]
  savedSettings: Record<string, string>
}>()

const emit = defineEmits<{
  (e: 'back'): void
  (e: 'settings-applied', next: Record<string, string>): void
  (e: 'theme-preview', next: ThemeSettings): void
  (e: 'refresh-java'): void
  (e: 'java-updated', list: DiscoveredJava[]): void
  (e: 'add-offline', username: string): void
  (e: 'delete-account', id: string): void
  (e: 'accounts-changed'): void
}>()

const { locale } = useI18n()

const categories = [
  { id: 'general', label: 'General', keywords: 'sort rename toolbar double click updater folders instances icons mods skins downloads blocked metadata dependencies incompatibilities console log limit tasks retry timeout' },
  { id: 'language', label: 'Language', keywords: 'language locale english vietnamese tieng viet' },
  { id: 'appearance', label: 'Appearance', keywords: 'personalization theme dark light system accent color wallpaper background blur opacity compact radius motion cat console font icons' },
  { id: 'minecraft', label: 'Minecraft', keywords: 'window width height maximized hide quit console crash datapacks game time playtime hours latest version online fixes glfw openal sdl native' },
  { id: 'java', label: 'Java', keywords: 'java executable detect memory xms xmx permgen args jvm compatibility wizard auto-download temurin jre installations' },
  { id: 'accounts', label: 'Accounts', keywords: 'account microsoft offline login skin cape default oauth client id' },
  { id: 'services', label: 'Services', keywords: 'pastebin mclo metadata assets legacy fml user agent api key modrinth curseforge technic fallback' },
  { id: 'tools', label: 'Tools', keywords: 'editor jprofiler visualvm world tools update folder' },
  { id: 'proxy', label: 'Proxy', keywords: 'proxy http socks5 system host port auth username password' },
] as const

type CategoryId = (typeof categories)[number]['id']

const activeCategory = ref<CategoryId>((props.initialCategory as CategoryId) || 'general')
const appearanceSubTab = ref<'theme' | 'layout' | 'wallpaper' | 'classic'>('theme')
const javaSubTab = ref<'general' | 'installations'>('general')
const settingsSearch = ref('')

watch(
  () => props.initialCategory,
  (val) => {
    if (val && categories.some((c) => c.id === val)) {
      activeCategory.value = val as CategoryId
    }
  },
)

const searchQuery = computed(() => settingsSearch.value.trim().toLowerCase())

function matchesSearch(text: string): boolean {
  if (!searchQuery.value) return true
  return text.toLowerCase().includes(searchQuery.value)
}

function categoryMatchHit(cat: (typeof categories)[number]): boolean {
  if (!searchQuery.value) return false
  return `${cat.label} ${cat.keywords}`.toLowerCase().includes(searchQuery.value)
}

watch(searchQuery, (q) => {
  if (!q) return
  const cur = categories.find((c) => c.id === activeCategory.value)
  if (cur && categoryMatchHit(cur)) return
  const first = categories.find((c) => categoryMatchHit(c))
  if (first) activeCategory.value = first.id
})

// ---------------- General (LauncherPage.ui) ----------------
const instanceSorting = ref<'name' | 'lastPlayed' | 'playtime'>('name')
const instanceRenaming = ref<'ask' | 'always' | 'never'>('ask')
const replaceToolbar = ref(false)
const editOnDoubleClick = ref(false)
const autoUpdateCheck = ref(true)
const updateIntervalHours = ref(24)

const folderInstances = ref('instances')
const folderTemplates = ref('instance-template')
const folderIcons = ref('icons')
const folderMods = ref('mods')
const folderJava = ref('java')
const folderSkins = ref('skins')
const folderDownloads = ref('downloads')
const extraInstanceDirs = ref<string[]>([])
const newExtraDir = ref('')

const downloadsWatchRecursive = ref(false)
const downloadsMoveBlocked = ref(false)
const trackModMetadata = ref(true)
const autoInstallDeps = ref(true)
const showModIncompat = ref(false)
const promptModpackUpdate = ref(true)
const modUpdateChannel = ref<'all' | 'release' | 'release_beta'>('all')
const downloadFilesOnCreate = ref(true)

const logHistoryLimit = ref(100000)
const stopLogOnOverflow = ref(false)
const concurrentTasks = ref(6)
const concurrentDownloads = ref(6)
const networkRetryLimit = ref(2)
const httpTimeoutSecs = ref(30)

// ---------------- Appearance + Personalization ----------------
const themeMode = ref<ThemeMode>('dark')
const accentColor = ref('#10B981')
const wallpaperBaseMode = ref<WallpaperBaseMode>('none')
const wallpaperBaseCustomColor = ref('#0B0B0F')
const compactLayout = ref(false)
const reduceMotion = ref(false)
const uiRadius = ref<UiRadiusMode>('rounded')
const wallpaperDataUrl = ref('')
const wallpaperOpacity = ref(28)
const wallpaperBlur = ref(8)
const wallpaperFileInput = ref<HTMLInputElement | null>(null)

const iconTheme = ref('pe_colored')
const catPack = ref('kitteh')
const enableCat = ref(false)
const catOpacity = ref(100)
const catFit = ref<'fit' | 'fill' | 'stretch'>('fit')
const consoleFont = ref('monospace')
const consoleFontSize = ref(11)

// ---------------- Minecraft (MinecraftSettingsWidget.ui) ----------------
const startMaximized = ref(false)
const defaultWinW = ref(854)
const defaultWinH = ref(480)
const closeOnLaunch = ref(false)
const quitAfterGameStop = ref(false)
const showConsoleOnLaunch = ref(false)
const showConsoleOnCrash = ref(true)
const autoCloseConsole = ref(false)
const globalDataPacksEnabled = ref(false)
const globalDataPacksPath = ref('datapacks')
const showGameTime = ref(true)
const recordGameTime = ref(true)
const countGameTime = ref(true)
const showGlobalGameTime = ref(true)
const showGameTimeHoursOnly = ref(false)
const alwaysLatestMc = ref(false)
const latestMcMode = ref<'release' | 'any'>('release')
const onlineFixes = ref(false)
const useNativeGlfw = ref(false)
const nativeGlfwPath = ref('')
const useNativeOpenAl = ref(false)
const nativeOpenAlPath = ref('')
const useNativeSdl = ref(false)
const nativeSdlPath = ref('')

// ---------------- Java (JavaSettingsWidget.ui) ----------------
const globalJavaPath = ref('')
const skipJavaCompat = ref(false)
const skipJavaWizard = ref(false)
const autoDetectJava = ref(true)
const autoDownloadMojangJava = ref(false)
const minMemoryMb = ref(512)
const defaultMemoryMb = ref(4096)
const permGenMb = ref(128)
const lowMemWarning = ref(true)
const globalJvmArgs = ref('')
const javaBusyMajor = ref<number | null>(null)

// ---------------- Services (APIPage.ui) ----------------
const pasteServiceType = ref('mclogs')
const pasteBaseUrl = ref('')
const metaServerUrl = ref('')
const assetsServerUrl = ref('')
const legacyFmlUrl = ref('')
const customUserAgent = ref('')
const msaClientIdInput = ref('')
const modrinthTokenNote = ref('')
const fallbackMrBlockedMods = ref(true)
const technicClientId = ref('')
const msaClientStatus = ref<MsaClientIdStatus>({ configured: false, source: 'none' })
const cfKeyInput = ref('')
const cfKeyStatus = ref<MsaClientIdStatus>({ configured: false, source: 'none' })

// ---------------- Tools (ExternalToolsPage.ui) ----------------
const jsonEditorPath = ref('')
const jprofilerPath = ref('')
const jvisualvmPath = ref('')
const worldTools = ref<WorldToolEntry[]>([])
const newToolName = ref('')
const newToolCmd = ref('')
const updateResult = ref<{ tag: string; name: string; is_newer: boolean; html_url: string; notes: string } | null>(null)
const checkingUpdate = ref(false)

// ---------------- Proxy (ProxyPage.ui) ----------------
const proxyType = ref<'system' | 'none' | 'socks5' | 'http'>('none')
const proxyHost = ref('')
const proxyPort = ref('8080')
const proxyUser = ref('')

// Status notices
const accountError = ref<string | null>(null)
const accountNotice = ref<string | null>(null)

function numOr(raw: string | undefined, fallback: number): number {
  const n = Number(raw)
  return Number.isFinite(n) && n > 0 ? n : fallback
}

function hydrateSettings(map: Record<string, string>) {
  if (map.instanceSorting === 'name' || map.instanceSorting === 'lastPlayed' || map.instanceSorting === 'playtime') {
    instanceSorting.value = map.instanceSorting
  }
  if (map.instanceRenaming === 'ask' || map.instanceRenaming === 'always' || map.instanceRenaming === 'never') {
    instanceRenaming.value = map.instanceRenaming
  }
  replaceToolbar.value = map.replaceToolbar === 'true'
  editOnDoubleClick.value = map.editOnDoubleClick === 'true'
  autoUpdateCheck.value = map.autoUpdateCheck !== 'false'
  updateIntervalHours.value = map.updateIntervalHours !== undefined ? Math.max(0, Math.min(168, Number(map.updateIntervalHours) || 0)) : 24

  if (map.folderInstances) folderInstances.value = map.folderInstances
  if (map.folderTemplates) folderTemplates.value = map.folderTemplates
  if (map.folderIcons) folderIcons.value = map.folderIcons
  if (map.folderMods) folderMods.value = map.folderMods
  if (map.folderJava) folderJava.value = map.folderJava
  if (map.folderSkins) folderSkins.value = map.folderSkins
  if (map.folderDownloads) folderDownloads.value = map.folderDownloads
  if (map.extraInstanceDirs) {
    try {
      const parsed = JSON.parse(map.extraInstanceDirs)
      if (Array.isArray(parsed)) extraInstanceDirs.value = parsed.map(String)
    } catch {
      extraInstanceDirs.value = []
    }
  } else {
    extraInstanceDirs.value = []
  }

  downloadsWatchRecursive.value = map.downloadsWatchRecursive === 'true'
  downloadsMoveBlocked.value = map.downloadsMoveBlocked === 'true'
  trackModMetadata.value = map.trackModMetadata !== 'false'
  autoInstallDeps.value = map.autoInstallDeps !== 'false'
  showModIncompat.value = map.showModIncompat === 'true'
  promptModpackUpdate.value = map.promptModpackUpdate !== 'false'
  if (map.modUpdateChannel === 'all' || map.modUpdateChannel === 'release' || map.modUpdateChannel === 'release_beta') {
    modUpdateChannel.value = map.modUpdateChannel
  }
  downloadFilesOnCreate.value = map.downloadFilesOnCreate !== 'false'

  logHistoryLimit.value = numOr(map.logHistoryLimit, 100000)
  stopLogOnOverflow.value = map.stopLogOnOverflow === 'true'
  concurrentTasks.value = numOr(map.concurrentTasks, 6)
  concurrentDownloads.value = numOr(map.concurrentDownloads, 6)
  networkRetryLimit.value = map.networkRetryLimit !== undefined ? Math.max(0, Number(map.networkRetryLimit) || 0) : 2
  httpTimeoutSecs.value = numOr(map.httpTimeoutSecs, 30)

  const theme = extractThemeSettings(map)
  themeMode.value = theme.themeMode
  accentColor.value = theme.accentColor
  wallpaperBaseMode.value = theme.baseMode
  wallpaperBaseCustomColor.value = theme.baseCustomColor
  compactLayout.value = theme.compactLayout
  reduceMotion.value = theme.reduceMotion
  uiRadius.value = theme.uiRadius
  wallpaperDataUrl.value = theme.wallpaperDataUrl
  wallpaperOpacity.value = theme.wallpaperOpacity
  wallpaperBlur.value = theme.wallpaperBlur

  if (map.iconTheme) iconTheme.value = map.iconTheme
  if (map.catPack) catPack.value = map.catPack
  enableCat.value = map.enableCat === 'true'
  if (map.catOpacity !== undefined) catOpacity.value = Math.max(0, Math.min(100, Number(map.catOpacity) || 100))
  if (map.catFit === 'fit' || map.catFit === 'fill' || map.catFit === 'stretch') catFit.value = map.catFit
  if (map.consoleFont) consoleFont.value = map.consoleFont
  consoleFontSize.value = numOr(map.consoleFontSize, 11)

  startMaximized.value = map.startMaximized === 'true'
  defaultWinW.value = numOr(map.defaultWinW, 854)
  defaultWinH.value = numOr(map.defaultWinH, 480)
  closeOnLaunch.value = map.closeOnLaunch === 'true'
  quitAfterGameStop.value = map.quitAfterGameStop === 'true'
  showConsoleOnLaunch.value = map.showConsoleOnLaunch === 'true'
  showConsoleOnCrash.value = map.showConsoleOnCrash !== 'false'
  autoCloseConsole.value = map.autoCloseConsole === 'true'
  globalDataPacksEnabled.value = map.globalDataPacksEnabled === 'true'
  if (map.globalDataPacksPath) globalDataPacksPath.value = map.globalDataPacksPath
  showGameTime.value = map.showGameTime !== 'false'
  recordGameTime.value = map.recordGameTime !== 'false'
  countGameTime.value = map.countGameTime !== 'false'
  showGlobalGameTime.value = map.showGlobalGameTime !== 'false'
  showGameTimeHoursOnly.value = map.showGameTimeHoursOnly === 'true'
  alwaysLatestMc.value = map.alwaysLatestMc === 'true'
  if (map.latestMcMode === 'release' || map.latestMcMode === 'any') latestMcMode.value = map.latestMcMode
  onlineFixes.value = map.onlineFixes === 'true'
  useNativeGlfw.value = map.useNativeGlfw === 'true'
  nativeGlfwPath.value = map.nativeGlfwPath ?? ''
  useNativeOpenAl.value = map.useNativeOpenAl === 'true'
  nativeOpenAlPath.value = map.nativeOpenAlPath ?? ''
  useNativeSdl.value = map.useNativeSdl === 'true'
  nativeSdlPath.value = map.nativeSdlPath ?? ''

  globalJavaPath.value = map.globalJavaPath ?? ''
  skipJavaCompat.value = map.skipJavaCompat === 'true'
  skipJavaWizard.value = map.skipJavaWizard === 'true'
  autoDetectJava.value = map.autoDetectJava !== 'false'
  autoDownloadMojangJava.value = map.autoDownloadMojangJava === 'true'
  minMemoryMb.value = numOr(map.minMemoryMb, 512)
  defaultMemoryMb.value = numOr(map.defaultMemoryMb, 4096)
  permGenMb.value = numOr(map.permGenMb, 128)
  lowMemWarning.value = map.lowMemWarning !== 'false'
  globalJvmArgs.value = map.globalJvmArgs ?? ''

  if (map.pasteServiceType) pasteServiceType.value = map.pasteServiceType
  pasteBaseUrl.value = map.pasteBaseUrl ?? ''
  metaServerUrl.value = map.metaServerUrl ?? ''
  assetsServerUrl.value = map.assetsServerUrl ?? ''
  legacyFmlUrl.value = map.legacyFmlUrl ?? ''
  customUserAgent.value = map.customUserAgent ?? ''
  if (typeof map.msaClientId === 'string') msaClientIdInput.value = map.msaClientId
  fallbackMrBlockedMods.value = map.fallbackMrBlockedMods !== 'false'
  technicClientId.value = map.technicClientId ?? ''

  jsonEditorPath.value = map.jsonEditorPath ?? ''
  jprofilerPath.value = map.jprofilerPath ?? ''
  jvisualvmPath.value = map.jvisualvmPath ?? ''
  if (map.worldTools) {
    try {
      const arr = JSON.parse(map.worldTools)
      if (Array.isArray(arr)) {
        worldTools.value = arr.filter((x) => x && typeof x.name === 'string' && typeof x.command === 'string')
      }
    } catch {
      worldTools.value = []
    }
  } else {
    worldTools.value = []
  }

  if (map.proxyType === 'system' || map.proxyType === 'none' || map.proxyType === 'socks5' || map.proxyType === 'http') {
    proxyType.value = map.proxyType
  }
  proxyHost.value = map.proxyHost ?? ''
  proxyPort.value = map.proxyPort ?? '8080'
  proxyUser.value = map.proxyUser ?? ''
}

watch(() => props.savedSettings, hydrateSettings, { immediate: true, deep: true })

// Live Personalization preview before clicking Apply
watch(
  [
    themeMode,
    accentColor,
    wallpaperBaseMode,
    wallpaperBaseCustomColor,
    compactLayout,
    reduceMotion,
    uiRadius,
    wallpaperDataUrl,
    wallpaperOpacity,
    wallpaperBlur,
  ],
  () => {
    emit('theme-preview', {
      themeMode: themeMode.value,
      accentColor: accentColor.value,
      baseMode: wallpaperBaseMode.value,
      baseCustomColor: wallpaperBaseCustomColor.value,
      compactLayout: compactLayout.value,
      reduceMotion: reduceMotion.value,
      uiRadius: uiRadius.value,
      wallpaperDataUrl: wallpaperDataUrl.value,
      wallpaperOpacity: wallpaperOpacity.value,
      wallpaperBlur: wallpaperBlur.value,
    })
  },
)

function handleWallpaperFile(ev: Event) {
  const input = ev.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  if (file.size > 2 * 1024 * 1024) {
    accountError.value = 'Wallpaper image must be 2 MB or smaller.'
    input.value = ''
    return
  }
  const allowed = ['image/png', 'image/jpeg', 'image/webp', 'image/gif']
  if (!allowed.includes(file.type)) {
    accountError.value = 'Supported wallpaper formats: PNG, JPG, WEBP, GIF.'
    input.value = ''
    return
  }
  const reader = new FileReader()
  reader.onload = () => {
    if (typeof reader.result === 'string') {
      wallpaperDataUrl.value = reader.result
    }
  }
  reader.readAsDataURL(file)
  input.value = ''
}

function addExtraInstanceDir() {
  const v = newExtraDir.value.trim()
  if (!v || extraInstanceDirs.value.includes(v)) return
  extraInstanceDirs.value.push(v)
  newExtraDir.value = ''
}

function addWorldTool() {
  const name = newToolName.value.trim()
  const command = newToolCmd.value.trim()
  if (!name || !command) return
  worldTools.value.push({ name, command })
  newToolName.value = ''
  newToolCmd.value = ''
}

function resetCurrentChanges() {
  hydrateSettings(props.savedSettings)
  accountNotice.value = 'Reverted unsaved changes.'
}

async function saveSetting(key: string, value: string) {
  if (!props.isTauri) return
  await invoke('set_setting', { key, value })
}

async function applySettings() {
  accountError.value = null
  accountNotice.value = null
  const next: Record<string, string> = {
    locale: locale.value,
    instanceSorting: instanceSorting.value,
    instanceRenaming: instanceRenaming.value,
    replaceToolbar: String(replaceToolbar.value),
    editOnDoubleClick: String(editOnDoubleClick.value),
    autoUpdateCheck: String(autoUpdateCheck.value),
    updateIntervalHours: String(Math.max(0, Math.min(168, Number(updateIntervalHours.value) || 0))),
    folderInstances: folderInstances.value.trim() || 'instances',
    folderTemplates: folderTemplates.value.trim() || 'instance-template',
    folderIcons: folderIcons.value.trim() || 'icons',
    folderMods: folderMods.value.trim() || 'mods',
    folderJava: folderJava.value.trim() || 'java',
    folderSkins: folderSkins.value.trim() || 'skins',
    folderDownloads: folderDownloads.value.trim() || 'downloads',
    extraInstanceDirs: JSON.stringify(extraInstanceDirs.value),
    downloadsWatchRecursive: String(downloadsWatchRecursive.value),
    downloadsMoveBlocked: String(downloadsMoveBlocked.value),
    trackModMetadata: String(trackModMetadata.value),
    autoInstallDeps: String(autoInstallDeps.value),
    showModIncompat: String(showModIncompat.value),
    promptModpackUpdate: String(promptModpackUpdate.value),
    modUpdateChannel: modUpdateChannel.value,
    downloadFilesOnCreate: String(downloadFilesOnCreate.value),
    logHistoryLimit: String(Math.max(10000, Math.min(1000000, Number(logHistoryLimit.value) || 100000))),
    stopLogOnOverflow: String(stopLogOnOverflow.value),
    concurrentTasks: String(Math.max(1, Number(concurrentTasks.value) || 6)),
    concurrentDownloads: String(Math.max(1, Number(concurrentDownloads.value) || 6)),
    networkRetryLimit: String(Math.max(0, Number(networkRetryLimit.value) || 2)),
    httpTimeoutSecs: String(Math.max(5, Number(httpTimeoutSecs.value) || 30)),

    themeMode: themeMode.value,
    accentColor: accentColor.value.toUpperCase(),
    wallpaperBaseMode: wallpaperBaseMode.value,
    wallpaperBaseCustomColor: wallpaperBaseCustomColor.value.toUpperCase(),
    compactLayout: String(compactLayout.value),
    reduceMotion: String(reduceMotion.value),
    uiRadius: uiRadius.value,
    wallpaperDataUrl: wallpaperDataUrl.value,
    wallpaperOpacity: String(Math.max(0, Math.min(100, Number(wallpaperOpacity.value) || 28))),
    wallpaperBlur: String(Math.max(0, Math.min(24, Number(wallpaperBlur.value) || 0))),
    themePreset: compactLayout.value ? 'compact' : 'emerald',
    iconTheme: iconTheme.value,
    catPack: catPack.value,
    enableCat: String(enableCat.value),
    catOpacity: String(catOpacity.value),
    catFit: catFit.value,
    consoleFont: consoleFont.value,
    consoleFontSize: String(Math.max(8, Math.min(18, Number(consoleFontSize.value) || 11))),

    startMaximized: String(startMaximized.value),
    defaultWinW: String(Math.max(320, Number(defaultWinW.value) || 854)),
    defaultWinH: String(Math.max(240, Number(defaultWinH.value) || 480)),
    closeOnLaunch: String(closeOnLaunch.value),
    quitAfterGameStop: String(quitAfterGameStop.value),
    showConsoleOnLaunch: String(showConsoleOnLaunch.value),
    showConsoleOnCrash: String(showConsoleOnCrash.value),
    autoCloseConsole: String(autoCloseConsole.value),
    globalDataPacksEnabled: String(globalDataPacksEnabled.value),
    globalDataPacksPath: globalDataPacksPath.value.trim() || 'datapacks',
    showGameTime: String(showGameTime.value),
    recordGameTime: String(recordGameTime.value),
    countGameTime: String(countGameTime.value),
    showGlobalGameTime: String(showGlobalGameTime.value),
    showGameTimeHoursOnly: String(showGameTimeHoursOnly.value),
    alwaysLatestMc: String(alwaysLatestMc.value),
    latestMcMode: latestMcMode.value,
    onlineFixes: String(onlineFixes.value),
    useNativeGlfw: String(useNativeGlfw.value),
    nativeGlfwPath: nativeGlfwPath.value.trim(),
    useNativeOpenAl: String(useNativeOpenAl.value),
    nativeOpenAlPath: nativeOpenAlPath.value.trim(),
    useNativeSdl: String(useNativeSdl.value),
    nativeSdlPath: nativeSdlPath.value.trim(),

    globalJavaPath: globalJavaPath.value.trim(),
    skipJavaCompat: String(skipJavaCompat.value),
    skipJavaWizard: String(skipJavaWizard.value),
    autoDetectJava: String(autoDetectJava.value),
    autoDownloadMojangJava: String(autoDownloadMojangJava.value),
    minMemoryMb: String(Math.max(128, Number(minMemoryMb.value) || 512)),
    defaultMemoryMb: String(Math.max(512, Math.min(65536, Number(defaultMemoryMb.value) || 4096))),
    permGenMb: String(Math.max(32, Number(permGenMb.value) || 128)),
    lowMemWarning: String(lowMemWarning.value),
    globalJvmArgs: globalJvmArgs.value.trim(),

    pasteServiceType: pasteServiceType.value,
    pasteBaseUrl: pasteBaseUrl.value.trim(),
    metaServerUrl: metaServerUrl.value.trim(),
    assetsServerUrl: assetsServerUrl.value.trim(),
    legacyFmlUrl: legacyFmlUrl.value.trim(),
    customUserAgent: customUserAgent.value.trim(),
    fallbackMrBlockedMods: String(fallbackMrBlockedMods.value),
    technicClientId: technicClientId.value.trim(),

    jsonEditorPath: jsonEditorPath.value.trim(),
    jprofilerPath: jprofilerPath.value.trim(),
    jvisualvmPath: jvisualvmPath.value.trim(),
    worldTools: JSON.stringify(worldTools.value),

    proxyType: proxyType.value,
    proxyHost: proxyHost.value.trim(),
    proxyPort: proxyPort.value.trim(),
    proxyUser: proxyUser.value.trim(),
  }
  try {
    await Promise.all(Object.entries(next).map(([k, v]) => saveSetting(k, v)))
    emit('settings-applied', next)
    accountNotice.value = 'Settings saved.'
  } catch (e) {
    accountError.value = String(e)
  }
}

async function openDataSubfolder(subfolder?: string) {
  if (!props.isTauri) return
  try {
    await invoke('open_data_folder', { subfolder: subfolder ?? null })
  } catch (e) {
    accountError.value = String(e)
  }
}

async function checkUpdateNow() {
  if (!props.isTauri) return
  checkingUpdate.value = true
  accountError.value = null
  try {
    updateResult.value = await invoke('check_launcher_update')
    accountNotice.value = updateResult.value
      ? updateResult.value.is_newer
        ? `Update available: ${updateResult.value.tag}`
        : `You are up to date (${updateResult.value.tag}).`
      : 'No published releases found.'
  } catch (e) {
    accountError.value = String(e)
  } finally {
    checkingUpdate.value = false
  }
}

async function triggerInstallJava(major: number) {
  if (!props.isTauri) return
  accountError.value = null
  accountNotice.value = null
  javaBusyMajor.value = major
  try {
    const list = await invoke<DiscoveredJava[]>('install_java_runtime', { major })
    emit('java-updated', list)
    accountNotice.value = `Installed Temurin JRE ${major}.`
  } catch (e) {
    accountError.value = String(e)
  } finally {
    javaBusyMajor.value = null
  }
}

// ---------------- Accounts & API Keys ----------------
const selectedAccountId = ref<string | null>(null)
const selectedAccount = computed(() => props.accounts.find((a) => a.id === selectedAccountId.value) ?? null)
const accountBusy = ref(false)
const showOfflineModal = ref(false)
const offlineUsername = ref('')
const showSkinModal = ref(false)
const skinFilePath = ref('')
const skinVariant = ref<'classic' | 'slim'>('classic')
const ownedCapes = ref<{ id: string; state: string; url: string; alias: string }[]>([])
const skinBusy = ref(false)

async function openSkinModal() {
  if (!selectedAccount.value || selectedAccount.value.accountType !== 'msa') return
  showSkinModal.value = true
  ownedCapes.value = []
  accountError.value = null
  try {
    ownedCapes.value = await invoke('list_account_capes', { accountId: selectedAccount.value.id })
  } catch (e) {
    accountError.value = String(e)
  }
}

async function browseSkinPng() {
  if (!props.isTauri) return
  accountError.value = null
  try {
    const picked = await invoke<string | null>('pick_local_file', { filterExt: 'png' })
    if (picked) skinFilePath.value = picked
  } catch (e) {
    accountError.value = String(e)
  }
}

async function submitUploadSkin() {
  if (!selectedAccount.value || !skinFilePath.value.trim()) return
  skinBusy.value = true
  accountError.value = null
  accountNotice.value = null
  try {
    await invoke('upload_account_skin', {
      accountId: selectedAccount.value.id,
      pngPath: skinFilePath.value.trim(),
      variant: skinVariant.value,
    })
    accountNotice.value = 'Skin uploaded successfully.'
    skinFilePath.value = ''
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  } finally {
    skinBusy.value = false
  }
}

async function equipCape(capeId: string) {
  if (!selectedAccount.value) return
  skinBusy.value = true
  accountError.value = null
  try {
    await invoke('set_account_cape', { accountId: selectedAccount.value.id, capeId })
    ownedCapes.value = await invoke('list_account_capes', { accountId: selectedAccount.value.id })
    accountNotice.value = capeId ? 'Cape updated.' : 'Cape hidden.'
  } catch (e) {
    accountError.value = String(e)
  } finally {
    skinBusy.value = false
  }
}

const showMsaModal = ref(false)
const msaDeviceInfo = ref<MsaDeviceStartView | null>(null)
const msaStatusText = ref('')
const msaCopiedField = ref<'code' | 'url' | null>(null)
let msaPollTimer: number | null = null

function clearPollTimer() {
  if (msaPollTimer !== null) {
    window.clearTimeout(msaPollTimer)
    msaPollTimer = null
  }
}

async function refreshMsaClientStatus() {
  if (!props.isTauri) return
  try {
    msaClientStatus.value = await invoke<MsaClientIdStatus>('msa_client_id_status')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function refreshCfKeyStatus() {
  if (!props.isTauri) return
  try {
    cfKeyStatus.value = await invoke<MsaClientIdStatus>('curseforge_key_status')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function saveCfApiKey() {
  accountError.value = null
  accountNotice.value = null
  try {
    await invoke('set_curseforge_api_key', { apiKey: cfKeyInput.value.trim() })
    cfKeyInput.value = ''
    await refreshCfKeyStatus()
    accountNotice.value = cfKeyStatus.value.configured
      ? 'Saved CurseForge API key in OS keyring.'
      : 'Cleared CurseForge API key from OS keyring.'
  } catch (e) {
    accountError.value = String(e)
  }
}

async function saveMsaClientId() {
  accountError.value = null
  accountNotice.value = null
  try {
    await saveSetting('msaClientId', msaClientIdInput.value.trim())
    await refreshMsaClientStatus()
    accountNotice.value = msaClientIdInput.value.trim()
      ? 'Saved Microsoft OAuth Client ID.'
      : 'Cleared saved Microsoft OAuth Client ID.'
  } catch (e) {
    accountError.value = String(e)
  }
}

watch(
  activeCategory,
  (cat) => {
    if (cat === 'accounts' || cat === 'services') void refreshMsaClientStatus()
    if (cat === 'services') void refreshCfKeyStatus()
  },
  { immediate: true },
)

function submitOfflineAccount() {
  const name = offlineUsername.value.trim()
  if (!name) return
  emit('add-offline', name)
  offlineUsername.value = ''
  showOfflineModal.value = false
}

async function copyText(text: string, field: 'code' | 'url') {
  try {
    await navigator.clipboard.writeText(text)
    msaCopiedField.value = field
    window.setTimeout(() => {
      if (msaCopiedField.value === field) msaCopiedField.value = null
    }, 1500)
  } catch {
    accountError.value = 'Could not copy to clipboard.'
  }
}

function scheduleNextPoll(intervalSecs: number) {
  clearPollTimer()
  msaPollTimer = window.setTimeout(() => {
    void pollMsaLogin()
  }, Math.max(2, intervalSecs) * 1000)
}

async function startMsaLogin() {
  if (!props.isTauri) return
  accountError.value = null
  accountNotice.value = null
  accountBusy.value = true
  try {
    const info = await invoke<MsaDeviceStartView>('msa_start_login')
    msaDeviceInfo.value = info
    msaStatusText.value = 'Waiting for you to finish signing in on your browser...'
    showMsaModal.value = true
    scheduleNextPoll(info.interval)
  } catch (e) {
    accountError.value = String(e)
  } finally {
    accountBusy.value = false
  }
}

async function pollMsaLogin() {
  if (!showMsaModal.value) return
  try {
    const res = await invoke<MsaPollView>('msa_poll_login')
    if (res.status === 'pending') {
      scheduleNextPoll(res.intervalSecs)
      return
    }
    if (res.status === 'slowDown') {
      msaStatusText.value = 'Still waiting (polling slowed per Microsoft policy)...'
      scheduleNextPoll(res.intervalSecs)
      return
    }
    clearPollTimer()
    showMsaModal.value = false
    msaDeviceInfo.value = null
    if (res.status === 'authorized' && res.account) {
      accountNotice.value = `Signed in as ${res.account.username}.`
      selectedAccountId.value = res.account.id
      emit('accounts-changed')
    } else if (res.message) {
      accountError.value = res.message
    }
  } catch (e) {
    clearPollTimer()
    showMsaModal.value = false
    msaDeviceInfo.value = null
    accountError.value = String(e)
  }
}

async function cancelMsaLogin() {
  clearPollTimer()
  showMsaModal.value = false
  msaDeviceInfo.value = null
  if (props.isTauri) {
    try {
      await invoke('msa_cancel_login')
    } catch {
      // Ignore
    }
  }
}

async function refreshSelectedAccount() {
  if (!selectedAccount.value || selectedAccount.value.accountType !== 'msa') return
  accountError.value = null
  accountNotice.value = null
  accountBusy.value = true
  try {
    const updated = await invoke<AccountRecord>('msa_refresh_account', { id: selectedAccount.value.id })
    accountNotice.value = `Refreshed ${updated.username}.`
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  } finally {
    accountBusy.value = false
  }
}

async function setDefaultSelected() {
  if (!selectedAccountId.value) return
  accountError.value = null
  try {
    await invoke('set_default_account', { id: selectedAccountId.value })
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function clearDefaultAccount() {
  accountError.value = null
  try {
    await invoke('clear_default_account')
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function moveSelected(moveUp: boolean) {
  if (!selectedAccountId.value) return
  accountError.value = null
  try {
    await invoke('move_account', { id: selectedAccountId.value, moveUp })
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

onBeforeUnmount(() => {
  clearPollTimer()
  if (showMsaModal.value && props.isTauri) {
    void invoke('msa_cancel_login')
  }
})
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- LeviLauncher-style Header + Horizontal Pill Tab Bar -->
    <section class="shrink-0 rounded-[18px] border border-[#24242E] bg-[#111116] px-5 pt-4 pb-3">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 class="text-[24px] font-extrabold leading-tight tracking-tight text-[#34D399]">Settings</h1>
          <p class="mt-0.5 text-[12px] text-[#A1A1AA]">Configure common launcher options and PrismFork defaults</p>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <input
            v-model="settingsSearch"
            placeholder="Search settings"
            class="w-[210px] rounded-[10px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
          />
          <button
            type="button"
            class="rounded-[10px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
            @click="resetCurrentChanges"
          >
            Reset
          </button>
          <button
            type="button"
            class="rounded-[10px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] hover:bg-[#34D399]"
            @click="applySettings"
          >
            Apply
          </button>
        </div>
      </div>

      <!-- Horizontal Pill Tab Bar (all 9 PrismFork 1.0.2 categories) -->
      <nav class="mt-3.5 flex items-center gap-1 overflow-x-auto rounded-full border border-[#22222B] bg-[#0E0E13] p-1">
        <button
          v-for="cat in categories"
          :key="cat.id"
          type="button"
          class="flex shrink-0 flex-1 items-center justify-center gap-1.5 rounded-full px-3 py-1.5 text-[12px] font-semibold whitespace-nowrap transition"
          :class="
            activeCategory === cat.id
              ? 'bg-[#1C1C24] text-[#FAFAFA] shadow-sm'
              : categoryMatchHit(cat)
                ? 'bg-[#10B981]/15 text-[#34D399]'
                : 'text-[#A1A1AA] hover:bg-[#16161D] hover:text-[#FAFAFA]'
          "
          @click="activeCategory = cat.id"
        >
          <span>{{ cat.label }}</span>
        </button>
      </nav>
    </section>

    <!-- Error / Notice Banners -->
    <div
      v-if="accountError"
      class="flex shrink-0 items-center justify-between gap-2 rounded-xl border border-rose-500/40 bg-rose-500/10 px-3.5 py-2 text-xs text-rose-200"
    >
      <span>{{ accountError }}</span>
      <button type="button" class="text-rose-300 hover:text-white" @click="accountError = null">×</button>
    </div>
    <div
      v-if="accountNotice"
      class="flex shrink-0 items-center justify-between gap-2 rounded-xl border border-[#10B981]/35 bg-[#10B981]/10 px-3.5 py-2 text-xs text-[#34D399]"
    >
      <span>{{ accountNotice }}</span>
      <button type="button" class="hover:text-white" @click="accountNotice = null">×</button>
    </div>

    <!-- Main Scrollable Cards Container -->
    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto pr-0.5 text-[12px]">
      <!-- ==================== 1. GENERAL ==================== -->
      <template v-if="activeCategory === 'general'">
        <section v-if="matchesSearch('user interface sorting renaming toolbar double click')" class="space-y-4 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">User Interface</h2>

          <div class="grid gap-4 md:grid-cols-2">
            <div class="space-y-2 rounded-[12px] border border-[#22222B] bg-[#14141A] p-3.5">
              <div class="text-[11px] font-semibold uppercase tracking-wide text-[#A1A1AA]">Instance Sorting</div>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceSorting" type="radio" value="name" /> By name
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceSorting" type="radio" value="lastPlayed" /> By last launched
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceSorting" type="radio" value="playtime" /> By total time played
              </label>
            </div>

            <div class="space-y-2 rounded-[12px] border border-[#22222B] bg-[#14141A] p-3.5">
              <div class="text-[11px] font-semibold uppercase tracking-wide text-[#A1A1AA]">Instance Renaming</div>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceRenaming" type="radio" value="ask" /> Ask what to do
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceRenaming" type="radio" value="always" /> Always rename the folder
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="instanceRenaming" type="radio" value="never" /> Never rename the folder
              </label>
            </div>
          </div>

          <div class="divide-y divide-[#1E1E28]">
            <label class="flex cursor-pointer items-center justify-between gap-4 py-2.5">
              <div>
                <div class="font-semibold text-[#FAFAFA]">Replace toolbar with menubar</div>
                <div class="text-[11px] text-[#71717A]">Keyboard-friendly compact command layout preference.</div>
              </div>
              <input v-model="replaceToolbar" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between gap-4 py-2.5">
              <div>
                <div class="font-semibold text-[#FAFAFA]">Edit instance on double click instead of launching</div>
                <div class="text-[11px] text-[#71717A]">Matches PrismFork double-click instance preference.</div>
              </div>
              <input v-model="editOnDoubleClick" type="checkbox" class="h-4 w-4" />
            </label>
          </div>
        </section>

        <section v-if="matchesSearch('updater check updates interval hours')" class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 class="text-[14px] font-bold text-[#FAFAFA]">Updater</h2>
              <p class="text-[11px] text-[#71717A]">Control automatic update checks from GitHub Releases.</p>
            </div>
            <button
              type="button"
              :disabled="!isTauri || checkingUpdate"
              class="rounded-[10px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#10B981] disabled:opacity-40"
              @click="checkUpdateNow"
            >
              {{ checkingUpdate ? 'Checking...' : 'Check for Updates' }}
            </button>
          </div>
          <label class="flex cursor-pointer items-center justify-between gap-4 py-1">
            <span class="text-[#E4E4E7]">Check for updates automatically</span>
            <input v-model="autoUpdateCheck" type="checkbox" class="h-4 w-4" />
          </label>
          <div class="flex items-center justify-between gap-4">
            <span class="text-[#A1A1AA]">How Often? (0 = On Launch, hours)</span>
            <input
              v-model.number="updateIntervalHours"
              type="number"
              min="0"
              max="168"
              class="w-28 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-right text-[#FAFAFA]"
            />
          </div>
          <div v-if="updateResult" class="rounded-[10px] border border-[#24242F] bg-[#14141A] p-3">
            <div class="font-semibold text-[#34D399]">{{ updateResult.name }} ({{ updateResult.tag }})</div>
            <p class="mt-1 whitespace-pre-wrap text-[11px] text-[#A1A1AA]">{{ updateResult.notes.slice(0, 400) }}</p>
            <a v-if="updateResult.html_url.startsWith('https://')" :href="updateResult.html_url" target="_blank" rel="noopener noreferrer" class="mt-2 inline-block text-[11px] text-[#34D399] hover:underline">Open Release Page ↗</a>
          </div>
        </section>

        <section v-if="matchesSearch('folders instances template icons mods java skins downloads')" class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Folders</h2>
          <div class="grid gap-2">
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Instances:</span>
              <input v-model="folderInstances" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('instances')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Instance Template:</span>
              <input v-model="folderTemplates" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('templates')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Icons:</span>
              <input v-model="folderIcons" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('icons')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Mods:</span>
              <input v-model="folderMods" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('mods')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Auto Java Download:</span>
              <input v-model="folderJava" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('java')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Skins:</span>
              <input v-model="folderSkins" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder('skins')">Open</button>
            </div>
            <div class="grid grid-cols-[150px_1fr_auto] items-center gap-2">
              <span class="text-[#A1A1AA]">Downloads:</span>
              <input v-model="folderDownloads" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#E4E4E7]" />
              <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder()">Open</button>
            </div>
          </div>

          <div class="border-t border-[#22222B] pt-3">
            <div class="mb-2 text-[12px] font-semibold text-[#FAFAFA]">Additional Instance Folders</div>
            <div class="space-y-1.5">
              <div v-for="(d, idx) in extraInstanceDirs" :key="d" class="flex items-center justify-between gap-2 rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#D4D4D8]">
                <span class="truncate">{{ d }}</span>
                <button type="button" class="text-rose-400 hover:text-rose-200" @click="extraInstanceDirs.splice(idx, 1)">Remove</button>
              </div>
              <div class="flex gap-2">
                <input v-model="newExtraDir" placeholder="Add folder path..." class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
                <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA]" @click="addExtraInstanceDir">Add</button>
              </div>
            </div>
          </div>
        </section>

        <section v-if="matchesSearch('mods modpacks blocked subfolders metadata dependencies incompatibilities update channel create')" class="space-y-2 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Mods and Modpacks</h2>
          <div class="divide-y divide-[#1E1E28]">
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Check subfolders for blocked mods</span>
              <input v-model="downloadsWatchRecursive" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Move blocked mods instead of copying them</span>
              <input v-model="downloadsMoveBlocked" type="checkbox" class="h-4 w-4" />
            </label>
            <div class="py-2">
              <label class="flex cursor-pointer items-center justify-between">
                <span>Keep track of mod metadata</span>
                <input v-model="trackModMetadata" type="checkbox" class="h-4 w-4" />
              </label>
              <p v-if="!trackModMetadata" class="mt-1 text-[11px] text-amber-300">
                Warning: Disabling mod metadata may disable QoL features such as mod updating.
              </p>
            </div>
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Install dependencies automatically</span>
              <input v-model="autoInstallDeps" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Detect and show mod incompatibilities (experimental)</span>
              <input v-model="showModIncompat" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Suggest to update an existing instance during modpack installation</span>
              <input v-model="promptModpackUpdate" type="checkbox" class="h-4 w-4" />
            </label>
            <div class="flex items-center justify-between gap-4 py-2">
              <span>Mod Update Channel</span>
              <select v-model="modUpdateChannel" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
                <option value="all">All (Release, Beta, Alpha)</option>
                <option value="release">Release only</option>
                <option value="release_beta">Release and Beta</option>
              </select>
            </div>
            <label class="flex cursor-pointer items-center justify-between py-2">
              <span>Download game files during instance creation</span>
              <input v-model="downloadFilesOnCreate" type="checkbox" class="h-4 w-4" />
            </label>
          </div>
        </section>

        <section v-if="matchesSearch('console log history limit overflow tasks concurrent downloads retry timeout')" class="grid gap-3 md:grid-cols-2">
          <div class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Console</h2>
            <div class="flex items-center justify-between gap-3">
              <span class="text-[#A1A1AA]">Log History Limit (lines)</span>
              <input v-model.number="logHistoryLimit" type="number" min="10000" max="1000000" step="10000" class="w-32 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-right text-[#FAFAFA]" />
            </div>
            <label class="flex cursor-pointer items-center justify-between gap-3">
              <span>Stop logging when log overflows</span>
              <input v-model="stopLogOnOverflow" type="checkbox" class="h-4 w-4" />
            </label>
          </div>

          <div class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Tasks</h2>
            <div class="grid grid-cols-[1fr_92px] items-center gap-2">
              <span class="text-[#A1A1AA]">Concurrent Task Limit</span>
              <input v-model.number="concurrentTasks" type="number" min="1" max="32" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
              <span class="text-[#A1A1AA]">Concurrent Download Limit</span>
              <input v-model.number="concurrentDownloads" type="number" min="1" max="32" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
              <span class="text-[#A1A1AA]">Network Retry Limit</span>
              <input v-model.number="networkRetryLimit" type="number" min="0" max="10" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
              <span class="text-[#A1A1AA]">HTTP Timeout (s)</span>
              <input v-model.number="httpTimeoutSecs" type="number" min="5" max="300" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
            </div>
          </div>
        </section>
      </template>

      <!-- ==================== 2. LANGUAGE ==================== -->
      <section v-else-if="activeCategory === 'language'" class="rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
        <div class="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h2 class="text-[15px] font-bold text-[#FAFAFA]">Language</h2>
            <p class="mt-0.5 text-[11px] text-[#71717A]">Choose the launcher interface display language.</p>
          </div>
          <select
            v-model="locale"
            class="w-[220px] rounded-[10px] border border-[#262632] bg-[#14141A] px-3 py-2 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
          >
            <option value="en">English (United States)</option>
            <option value="vi">Tiếng Việt (Vietnam)</option>
          </select>
        </div>
      </section>

      <!-- ==================== 3. APPEARANCE + PERSONALIZATION ==================== -->
      <template v-else-if="activeCategory === 'appearance'">
        <div class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <!-- LeviLauncher Personalization sub-pills -->
          <div class="flex flex-wrap items-center gap-1.5 rounded-full border border-[#22222B] bg-[#0E0E13] p-1 w-fit">
            <button
              v-for="tab in [
                { id: 'theme', label: 'Theme and colors' },
                { id: 'layout', label: 'Layout and motion' },
                { id: 'wallpaper', label: 'Wallpaper' },
                { id: 'classic', label: 'Classic & Console' },
              ]"
              :key="tab.id"
              type="button"
              class="rounded-full px-3.5 py-1.5 text-[12px] font-semibold transition"
              :class="appearanceSubTab === tab.id ? 'bg-[#10B981] text-[#022C22]' : 'text-[#A1A1AA] hover:text-[#FAFAFA]'"
              @click="appearanceSubTab = tab.id as typeof appearanceSubTab"
            >
              {{ tab.label }}
            </button>
          </div>

          <!-- Personalization: Theme & Colors -->
          <div v-if="appearanceSubTab === 'theme'" class="space-y-5 pt-2">
            <div>
              <h3 class="text-[14px] font-bold text-[#FAFAFA]">Theme Mode</h3>
              <p class="text-[11px] text-[#71717A]">Choose the application theme (updates immediately).</p>
              <div class="mt-2.5 grid grid-cols-3 gap-1 rounded-full border border-[#22222B] bg-[#0E0E13] p-1">
                <button
                  v-for="m in [
                    { id: 'light', label: 'Light Mode' },
                    { id: 'dark', label: 'Dark Mode' },
                    { id: 'system', label: 'Follow System' },
                  ]"
                  :key="m.id"
                  type="button"
                  class="rounded-full py-2 text-[12px] font-semibold transition"
                  :class="themeMode === m.id ? 'bg-[#1C1C24] text-[#FAFAFA]' : 'text-[#A1A1AA] hover:text-[#FAFAFA]'"
                  @click="themeMode = m.id as ThemeMode"
                >
                  {{ m.label }}
                </button>
              </div>
            </div>

            <div class="space-y-3 rounded-[14px] border border-[#22222B] bg-[#14141A] p-4">
              <div>
                <h4 class="text-[13px] font-bold text-[#FAFAFA]">Theme Color</h4>
                <p class="text-[11px] text-[#71717A]">The primary accent color of the application.</p>
              </div>

              <div>
                <div class="mb-2 text-[10px] font-bold uppercase tracking-wider text-[#71717A]">Preset Colors</div>
                <div class="flex flex-wrap items-center gap-2 rounded-[12px] border border-[#22222B] bg-[#0E0E13] p-2.5">
                  <button
                    v-for="c in PRESET_ACCENTS"
                    :key="c.hex"
                    type="button"
                    :title="c.name"
                    class="h-7 w-7 rounded-full border-2 transition"
                    :class="accentColor.toUpperCase() === c.hex.toUpperCase() ? 'scale-110 border-white ring-2 ring-[#10B981]/50' : 'border-transparent hover:scale-105'"
                    :style="{ backgroundColor: c.hex }"
                    @click="accentColor = c.hex"
                  />
                </div>
              </div>

              <div>
                <div class="mb-2 text-[10px] font-bold uppercase tracking-wider text-[#71717A]">More Colors</div>
                <div class="flex flex-wrap items-center gap-2 rounded-[12px] border border-[#22222B] bg-[#0E0E13] p-2.5">
                  <button
                    v-for="hex in EXTRA_ACCENTS"
                    :key="hex"
                    type="button"
                    :title="hex"
                    class="h-6 w-6 rounded-full border-2 transition"
                    :class="accentColor.toUpperCase() === hex.toUpperCase() ? 'scale-110 border-white' : 'border-transparent hover:scale-105'"
                    :style="{ backgroundColor: hex }"
                    @click="accentColor = hex"
                  />
                  <label class="flex h-6 cursor-pointer items-center gap-1.5 rounded-full border border-[#2A2A38] bg-[#181822] px-2 text-[10px] text-[#FAFAFA]" title="Custom accent color">
                    <input v-model="accentColor" type="color" class="h-4 w-4 cursor-pointer border-0 bg-transparent p-0" />
                    <span class="font-mono">{{ accentColor.toUpperCase() }}</span>
                  </label>
                </div>
              </div>

              <div>
                <h4 class="text-[13px] font-bold text-[#FAFAFA]">Base Mode</h4>
                <p class="mb-2 text-[11px] text-[#71717A]">Add a solid color mask under the background image to enhance contrast.</p>
                <div class="grid grid-cols-3 gap-1 rounded-full border border-[#22222B] bg-[#0E0E13] p-1">
                  <button
                    v-for="b in [
                      { id: 'none', label: 'None' },
                      { id: 'theme', label: 'Follow Theme Color' },
                      { id: 'custom', label: 'Custom Color' },
                    ]"
                    :key="b.id"
                    type="button"
                    class="rounded-full py-1.5 text-[12px] font-semibold transition"
                    :class="wallpaperBaseMode === b.id ? 'bg-[#10B981] text-[#022C22]' : 'text-[#A1A1AA] hover:text-[#FAFAFA]'"
                    @click="wallpaperBaseMode = b.id as WallpaperBaseMode"
                  >
                    {{ b.label }}
                  </button>
                </div>
                <div v-if="wallpaperBaseMode === 'custom'" class="mt-2 flex items-center gap-2">
                  <span class="text-[#A1A1AA]">Overlay tint:</span>
                  <input v-model="wallpaperBaseCustomColor" type="color" class="h-7 w-10 cursor-pointer rounded border border-[#2A2A38] bg-transparent" />
                  <span class="font-mono text-[11px] text-[#A1A1AA]">{{ wallpaperBaseCustomColor }}</span>
                </div>
              </div>
            </div>
          </div>

          <!-- Personalization: Layout & Motion -->
          <div v-else-if="appearanceSubTab === 'layout'" class="divide-y divide-[#1E1E28] pt-2">
            <label class="flex cursor-pointer items-center justify-between gap-4 py-3">
              <div>
                <div class="font-semibold text-[#FAFAFA]">Compact Layout</div>
                <div class="text-[11px] text-[#71717A]">Denser instance cards and spacing across workspace lists.</div>
              </div>
              <input v-model="compactLayout" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between gap-4 py-3">
              <div>
                <div class="font-semibold text-[#FAFAFA]">Reduce Motion</div>
                <div class="text-[11px] text-[#71717A]">Disable UI transition animations for instant frame snaps.</div>
              </div>
              <input v-model="reduceMotion" type="checkbox" class="h-4 w-4" />
            </label>
            <div class="flex flex-wrap items-center justify-between gap-4 py-3">
              <div>
                <div class="font-semibold text-[#FAFAFA]">Corner Radius</div>
                <div class="text-[11px] text-[#71717A]">Control surface roundness style.</div>
              </div>
              <select v-model="uiRadius" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
                <option value="sharp">Sharp</option>
                <option value="rounded">Rounded (Default)</option>
                <option value="soft">Soft</option>
              </select>
            </div>
          </div>

          <!-- Personalization: Wallpaper -->
          <div v-else-if="appearanceSubTab === 'wallpaper'" class="space-y-4 pt-2">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 class="text-[14px] font-bold text-[#FAFAFA]">Background Wallpaper</h3>
                <p class="text-[11px] text-[#71717A]">PNG, JPG, WEBP, or GIF up to 2 MB. Stored locally in SQLite.</p>
              </div>
              <div class="flex gap-2">
                <input ref="wallpaperFileInput" type="file" accept="image/png,image/jpeg,image/webp,image/gif" class="hidden" @change="handleWallpaperFile" />
                <button type="button" class="rounded-[10px] bg-[#10B981] px-3.5 py-1.5 font-bold text-[#022C22]" @click="wallpaperFileInput?.click()">
                  Choose Image...
                </button>
                <button type="button" :disabled="!wallpaperDataUrl" class="rounded-[10px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA] disabled:opacity-40" @click="wallpaperDataUrl = ''">
                  Clear
                </button>
              </div>
            </div>

            <div class="grid gap-4 md:grid-cols-2">
              <label class="space-y-1">
                <div class="flex justify-between text-[#D4D4D8]">
                  <span>Opacity</span>
                  <span class="font-mono">{{ wallpaperOpacity }}%</span>
                </div>
                <input v-model.number="wallpaperOpacity" type="range" min="0" max="100" class="w-full" />
              </label>
              <label class="space-y-1">
                <div class="flex justify-between text-[#D4D4D8]">
                  <span>Blur</span>
                  <span class="font-mono">{{ wallpaperBlur }}px</span>
                </div>
                <input v-model.number="wallpaperBlur" type="range" min="0" max="24" class="w-full" />
              </label>
            </div>

            <div class="relative h-36 overflow-hidden rounded-[12px] border border-[#24242E] bg-[#0B0B0F]">
              <img
                v-if="wallpaperDataUrl"
                :src="wallpaperDataUrl"
                alt="Wallpaper preview"
                class="h-full w-full scale-105 object-cover"
                :style="{ opacity: wallpaperOpacity / 100, filter: `blur(${wallpaperBlur}px)` }"
              />
              <div class="absolute inset-0 flex items-center justify-center text-[12px] text-[#D4D4D8]">
                {{ wallpaperDataUrl ? 'Live Wallpaper Preview' : 'No wallpaper selected' }}
              </div>
            </div>
          </div>

          <!-- Classic PrismFork AppearanceWidget.ui -->
          <div v-else class="space-y-4 pt-2">
            <div class="grid gap-3 md:grid-cols-2">
              <div class="flex items-center justify-between gap-2">
                <span class="text-[#A1A1AA]">Icon Theme</span>
                <select v-model="iconTheme" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
                  <option value="pe_colored">PE Colored</option>
                  <option value="pe_dark">PE Dark</option>
                  <option value="pe_light">PE Light</option>
                  <option value="breeze_dark">Breeze Dark</option>
                  <option value="flat">Flat</option>
                </select>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-[#A1A1AA]">Cat Pack</span>
                <select v-model="catPack" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
                  <option value="kitteh">Kitteh</option>
                  <option value="rory">Rory</option>
                  <option value="teawie">Teawie</option>
                </select>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-[#A1A1AA]">Console Font</span>
                <input v-model="consoleFont" class="w-40 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-[#A1A1AA]">Font Size (px)</span>
                <input v-model.number="consoleFontSize" type="number" min="8" max="18" class="w-24 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-right text-[#FAFAFA]" />
              </div>
            </div>

            <div class="space-y-2 rounded-[12px] border border-[#22222B] bg-[#14141A] p-3.5">
              <label class="flex cursor-pointer items-center justify-between">
                <span class="font-semibold text-[#FAFAFA]">Enable cat</span>
                <input v-model="enableCat" type="checkbox" class="h-4 w-4" />
              </label>
              <div class="grid gap-3 md:grid-cols-2">
                <label class="space-y-1">
                  <div class="flex justify-between text-[#A1A1AA]">
                    <span>Cat Opacity</span>
                    <span>{{ catOpacity }}%</span>
                  </div>
                  <input v-model.number="catOpacity" type="range" min="0" max="100" :disabled="!enableCat" class="w-full" />
                </label>
                <div class="flex items-center justify-between gap-2">
                  <span class="text-[#A1A1AA]">Cat Scaling</span>
                  <select v-model="catFit" :disabled="!enableCat" class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1 text-[#FAFAFA] disabled:opacity-40">
                    <option value="fit">Fit</option>
                    <option value="fill">Fill</option>
                    <option value="stretch">Stretch</option>
                  </select>
                </div>
              </div>
            </div>

            <div
              class="rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 text-[#A1A1AA]"
              :style="{ fontFamily: consoleFont, fontSize: `${consoleFontSize}px` }"
            >
              [12:00:00] [main/INFO]: Console preview — PrismFork Unified Edition
            </div>
          </div>
        </div>
      </template>

      <!-- ==================== 4. MINECRAFT ==================== -->
      <template v-else-if="activeCategory === 'minecraft'">
        <section v-if="matchesSearch('window width height maximized hide launcher quit')" class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Game Window</h2>
          <label class="flex cursor-pointer items-center justify-between py-1">
            <span>Start Minecraft maximized</span>
            <input v-model="startMaximized" type="checkbox" class="h-4 w-4" />
          </label>
          <p v-if="startMaximized" class="text-[11px] text-amber-300">
            Warning: The maximized option may not be fully supported on all Minecraft versions.
          </p>
          <div class="flex flex-wrap items-center gap-3 py-1">
            <span class="text-[#A1A1AA]">Window Size:</span>
            <input v-model.number="defaultWinW" type="number" min="320" class="w-24 rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
            <span>×</span>
            <input v-model.number="defaultWinH" type="number" min="240" class="w-24 rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-right text-[#FAFAFA]" />
            <span class="text-[#71717A]">pixels</span>
          </div>
          <label class="flex cursor-pointer items-center justify-between py-1">
            <span>When the game window opens, hide the launcher</span>
            <input v-model="closeOnLaunch" type="checkbox" class="h-4 w-4" />
          </label>
          <label class="flex cursor-pointer items-center justify-between py-1">
            <span>When the game window closes, quit the launcher</span>
            <input v-model="quitAfterGameStop" type="checkbox" class="h-4 w-4" />
          </label>
        </section>

        <section v-if="matchesSearch('console crash datapacks game time playtime hours latest version')" class="grid gap-3 md:grid-cols-2">
          <div class="space-y-2 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Console Window</h2>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Show console when game is launched</span>
              <input v-model="showConsoleOnLaunch" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Show console when game crashes</span>
              <input v-model="showConsoleOnCrash" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Hide console when game quits</span>
              <input v-model="autoCloseConsole" type="checkbox" class="h-4 w-4" />
            </label>
            <div class="border-t border-[#22222B] pt-2.5">
              <label class="flex cursor-pointer items-center justify-between py-1">
                <span class="font-semibold text-[#FAFAFA]">Global Data Packs</span>
                <input v-model="globalDataPacksEnabled" type="checkbox" class="h-4 w-4" />
              </label>
              <input v-model="globalDataPacksPath" :disabled="!globalDataPacksEnabled" placeholder="datapacks" class="mt-1 w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 font-mono text-[11px] text-[#FAFAFA] disabled:opacity-40" />
            </div>
          </div>

          <div class="space-y-2 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Game Time & Version</h2>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Show time spent playing instances</span>
              <input v-model="showGameTime" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Record time spent playing instances</span>
              <input v-model="recordGameTime" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Count into total time played</span>
              <input v-model="countGameTime" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Show total time played across instances</span>
              <input v-model="showGlobalGameTime" type="checkbox" class="h-4 w-4" />
            </label>
            <label class="flex cursor-pointer items-center justify-between py-1">
              <span>Always show durations in hours</span>
              <input v-model="showGameTimeHoursOnly" type="checkbox" class="h-4 w-4" />
            </label>
            <div class="border-t border-[#22222B] pt-2.5 flex items-center justify-between gap-2">
              <label class="flex cursor-pointer items-center gap-2">
                <input v-model="alwaysLatestMc" type="checkbox" class="h-4 w-4" />
                <span>Always use latest MC</span>
              </label>
              <select v-model="latestMcMode" :disabled="!alwaysLatestMc" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA] disabled:opacity-40">
                <option value="release">Release</option>
                <option value="any">Any</option>
              </select>
            </div>
          </div>
        </section>

        <section v-if="matchesSearch('legacy online fixes native libraries glfw openal sdl')" class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Legacy Tweaks & Native Libraries</h2>
          <label class="flex cursor-pointer items-center justify-between py-1">
            <span>Enable online fixes (experimental)</span>
            <input v-model="onlineFixes" type="checkbox" class="h-4 w-4" />
          </label>
          <div class="grid gap-2 pt-1">
            <div class="grid grid-cols-[220px_1fr] items-center gap-2">
              <label class="flex cursor-pointer items-center gap-2"><input v-model="useNativeGlfw" type="checkbox" /> Use system GLFW</label>
              <input v-model="nativeGlfwPath" :disabled="!useNativeGlfw" placeholder="Library path..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 font-mono text-[11px] text-[#FAFAFA] disabled:opacity-40" />
            </div>
            <div class="grid grid-cols-[220px_1fr] items-center gap-2">
              <label class="flex cursor-pointer items-center gap-2"><input v-model="useNativeOpenAl" type="checkbox" /> Use system OpenAL</label>
              <input v-model="nativeOpenAlPath" :disabled="!useNativeOpenAl" placeholder="Library path..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 font-mono text-[11px] text-[#FAFAFA] disabled:opacity-40" />
            </div>
            <div class="grid grid-cols-[220px_1fr] items-center gap-2">
              <label class="flex cursor-pointer items-center gap-2"><input v-model="useNativeSdl" type="checkbox" /> Use system SDL</label>
              <input v-model="nativeSdlPath" :disabled="!useNativeSdl" placeholder="Library path..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 font-mono text-[11px] text-[#FAFAFA] disabled:opacity-40" />
            </div>
          </div>
        </section>
      </template>

      <!-- ==================== 5. JAVA ==================== -->
      <template v-else-if="activeCategory === 'java'">
        <div class="space-y-4 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <div class="flex items-center gap-1 rounded-full border border-[#22222B] bg-[#0E0E13] p-1 w-fit">
            <button type="button" class="rounded-full px-3.5 py-1.5 font-semibold" :class="javaSubTab === 'general' ? 'bg-[#10B981] text-[#022C22]' : 'text-[#A1A1AA]'" @click="javaSubTab = 'general'">General</button>
            <button type="button" class="rounded-full px-3.5 py-1.5 font-semibold" :class="javaSubTab === 'installations' ? 'bg-[#10B981] text-[#022C22]' : 'text-[#A1A1AA]'" @click="javaSubTab = 'installations'">Installations</button>
          </div>

          <div v-if="javaSubTab === 'general'" class="space-y-4">
            <div class="space-y-2">
              <h3 class="text-[13px] font-bold text-[#FAFAFA]">Java Installation</h3>
              <div class="flex gap-2">
                <input v-model="globalJavaPath" placeholder="Auto-select per Minecraft version" class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
                <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA]" @click="emit('refresh-java')">Detect</button>
              </div>
              <div class="grid gap-1.5 pt-1 md:grid-cols-2">
                <label class="flex cursor-pointer items-center gap-2"><input v-model="skipJavaCompat" type="checkbox" /> Skip Java compatibility checks</label>
                <label class="flex cursor-pointer items-center gap-2"><input v-model="skipJavaWizard" type="checkbox" /> Skip Java setup prompt on startup</label>
                <label class="flex cursor-pointer items-center gap-2"><input v-model="autoDetectJava" type="checkbox" /> Auto-detect Java version</label>
                <label class="flex cursor-pointer items-center gap-2"><input v-model="autoDownloadMojangJava" type="checkbox" /> Auto-download Mojang Java</label>
              </div>
            </div>

            <div class="space-y-2 border-t border-[#22222B] pt-3">
              <h3 class="text-[13px] font-bold text-[#FAFAFA]">Memory</h3>
              <div class="grid grid-cols-[190px_140px_auto] items-center gap-2">
                <span class="text-[#A1A1AA]">Minimum Memory Usage:</span>
                <input v-model.number="minMemoryMb" type="number" min="128" max="65536" step="128" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-right text-[#FAFAFA]" />
                <span class="text-[#71717A]">MiB (-Xms)</span>

                <span class="text-[#A1A1AA]">Maximum Memory Usage:</span>
                <input v-model.number="defaultMemoryMb" type="number" min="512" max="65536" step="256" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-right text-[#FAFAFA]" />
                <span class="text-[#71717A]">MiB (-Xmx)</span>

                <span class="text-[#A1A1AA]">PermGen Size:</span>
                <input v-model.number="permGenMb" type="number" min="32" max="4096" step="16" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-right text-[#FAFAFA]" />
                <span class="text-[#71717A]">MiB (-XX:PermSize)</span>
              </div>
              <label class="flex cursor-pointer items-center gap-2 pt-1"><input v-model="lowMemWarning" type="checkbox" /> Warn when there is not enough free memory</label>
            </div>

            <div class="space-y-2 border-t border-[#22222B] pt-3">
              <h3 class="text-[13px] font-bold text-[#FAFAFA]">Java Arguments</h3>
              <textarea v-model="globalJvmArgs" rows="3" placeholder="-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions ..." class="w-full rounded-[10px] border border-[#262632] bg-[#0B0B0F] p-3 font-mono text-[11px] text-[#FAFAFA]" />
            </div>
          </div>

          <div v-else class="space-y-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <h3 class="text-[13px] font-bold text-[#FAFAFA]">Managed & Discovered Installations</h3>
              <div class="flex flex-wrap items-center gap-1.5">
                <button
                  v-for="major in [8, 17, 21]"
                  :key="major"
                  type="button"
                  :disabled="!isTauri || javaBusyMajor !== null"
                  class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/[0.12] px-2.5 py-1 text-[11px] font-semibold text-[#34D399] hover:bg-[#10B981]/[0.2] disabled:opacity-40"
                  @click="triggerInstallJava(major)"
                >
                  {{ javaBusyMajor === major ? `Installing ${major}...` : `Install JRE ${major}` }}
                </button>
                <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 font-semibold text-[#FAFAFA] disabled:opacity-40" @click="emit('refresh-java')">Scan</button>
              </div>
            </div>
            <div v-if="javaList.length === 0" class="py-6 text-center text-[#71717A]">No Java runtimes discovered yet.</div>
            <div v-for="j in javaList" :key="j.path" class="rounded-[10px] border border-[#24242F] bg-[#14141A] px-3.5 py-2.5">
              <div class="font-semibold text-[#34D399]">Java {{ j.version }} ({{ j.arch }})</div>
              <div class="truncate font-mono text-[11px] text-[#71717A]">{{ j.path }}</div>
            </div>
          </div>
        </div>
      </template>

      <!-- ==================== 6. ACCOUNTS ==================== -->
      <section v-else-if="activeCategory === 'accounts'" class="flex min-h-[420px] flex-col gap-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
        <div class="flex min-h-[280px] flex-1 gap-3">
          <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
            <table class="w-full border-collapse text-left">
              <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                <tr class="border-b border-[#24242E]">
                  <th class="w-8 px-2 py-1.5" />
                  <th class="px-3 py-1.5 font-semibold">Username</th>
                  <th class="px-3 py-1.5 font-semibold">Type</th>
                  <th class="px-3 py-1.5 font-semibold">Status</th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="acc in accounts"
                  :key="acc.id"
                  class="cursor-pointer border-b border-[#1C1C24]"
                  :class="selectedAccountId === acc.id ? 'bg-[#10B981]/[0.16] text-[#34D399]' : 'text-[#E4E4E7] hover:bg-[#181822]'"
                  @click="selectedAccountId = acc.id"
                >
                  <td class="px-2 py-2 text-center font-bold text-[#34D399]">{{ acc.isDefault ? '✓' : '' }}</td>
                  <td class="px-3 py-2 font-medium">
                    <div class="flex items-center gap-2">
                      <img v-if="acc.skinUrl" :src="acc.skinUrl" alt="" class="h-5 w-5 rounded-[4px] border border-[#2A2A35] object-cover" />
                      <span>{{ acc.username }}</span>
                    </div>
                  </td>
                  <td class="px-3 py-2 uppercase text-[#A1A1AA]">{{ acc.accountType }}</td>
                  <td class="px-3 py-2" :class="acc.accountType === 'msa' && !acc.ownsMinecraft ? 'text-amber-300' : 'text-[#34D399]'">
                    {{ acc.accountType === 'msa' && !acc.ownsMinecraft ? 'No License' : 'Ready' }}
                  </td>
                </tr>
                <tr v-if="accounts.length === 0">
                  <td colspan="4" class="px-3 py-10 text-center text-[#71717A]">No accounts added yet.</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div class="flex w-[156px] shrink-0 flex-col gap-1.5">
            <button type="button" :disabled="!isTauri || accountBusy" class="rounded-[8px] border border-[#10B981]/40 bg-[#10B981]/[0.14] px-3 py-1.5 text-left font-semibold text-[#34D399] hover:bg-[#10B981]/[0.22] disabled:opacity-40" @click="startMsaLogin">Add Microsoft</button>
            <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left font-semibold text-[#FAFAFA] hover:border-[#10B981] disabled:opacity-40" @click="showOfflineModal = true">Add Offline</button>
            <button type="button" :disabled="!selectedAccount || selectedAccount.accountType !== 'msa' || accountBusy" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] disabled:opacity-40" @click="refreshSelectedAccount">Refresh</button>
            <button type="button" :disabled="!selectedAccountId" class="rounded-[8px] border border-[#EF4444]/[0.28] bg-[#16161D] px-3 py-1.5 text-left text-[#F87171] disabled:opacity-40" @click="selectedAccountId && emit('delete-account', selectedAccountId)">Remove</button>
            <button type="button" :disabled="!selectedAccountId" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] disabled:opacity-40" @click="setDefaultSelected">Set Default</button>
            <button type="button" :disabled="accounts.length === 0" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] disabled:opacity-40" @click="clearDefaultAccount">No Default</button>
            <button type="button" :disabled="!selectedAccountId" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] disabled:opacity-40" @click="moveSelected(true)">Move Up</button>
            <button type="button" :disabled="!selectedAccountId" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] disabled:opacity-40" @click="moveSelected(false)">Move Down</button>
            <button type="button" :disabled="!selectedAccount || selectedAccount.accountType !== 'msa' || accountBusy" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#10B981] disabled:opacity-40" @click="openSkinModal">Manage Skins</button>
          </div>
        </div>

        <div class="rounded-[12px] border border-[#24242F] bg-[#14141A] p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="font-semibold text-[#FAFAFA]">Microsoft OAuth Client ID</div>
            <span class="rounded px-2 py-0.5 text-[10px] font-semibold" :class="msaClientStatus.configured ? 'bg-[#10B981]/15 text-[#34D399]' : 'bg-amber-500/15 text-amber-300'">
              {{ msaClientStatus.source === 'env' ? 'Configured (env)' : msaClientStatus.source === 'settings' ? 'Configured (settings)' : 'Not configured' }}
            </span>
          </div>
          <form class="mt-2 flex gap-2" @submit.prevent="saveMsaClientId">
            <input v-model="msaClientIdInput" placeholder="Azure App Client ID (UUID)" class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <button type="submit" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA] disabled:opacity-40">Save Client ID</button>
          </form>
        </div>
      </section>

      <!-- ==================== 7. SERVICES (APIPage.ui) ==================== -->
      <template v-else-if="activeCategory === 'services'">
        <section v-if="matchesSearch('pastebin metadata assets legacy fml user agent')" class="grid gap-3 md:grid-cols-2">
          <div class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Pastebin Service</h2>
            <select v-model="pasteServiceType" class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
              <option value="mclogs">mclo.gs</option>
              <option value="0x0">0x0.st</option>
              <option value="hastebin">Hastebin</option>
              <option value="paste_ee">paste.ee</option>
            </select>
            <input v-model="pasteBaseUrl" placeholder="Base URL (Use Default)" class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
          </div>

          <div class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">User Agent</h2>
            <input v-model="customUserAgent" placeholder="Use Default" class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <p class="text-[11px] text-[#71717A]">Supports <code>$LAUNCHER_VER</code> placeholder.</p>
          </div>
        </section>

        <section v-if="matchesSearch('metadata assets legacy fml server url')" class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Servers</h2>
          <div class="grid grid-cols-[180px_1fr] items-center gap-2">
            <span class="text-[#A1A1AA]">Metadata Server:</span>
            <input v-model="metaServerUrl" placeholder="Use Default" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <span class="text-[#A1A1AA]">Assets Server:</span>
            <input v-model="assetsServerUrl" placeholder="Use Default" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <span class="text-[#A1A1AA]">Legacy FML Libraries:</span>
            <input v-model="legacyFmlUrl" placeholder="Use Default" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
          </div>
        </section>

        <section v-if="matchesSearch('api keys curseforge modrinth microsoft technic fallback')" class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">API Keys</h2>

          <div class="rounded-[12px] border border-[#24242F] bg-[#14141A] p-4">
            <div class="flex items-center justify-between gap-2">
              <div class="font-semibold text-[#FAFAFA]">CurseForge API Key</div>
              <span class="rounded px-2 py-0.5 text-[10px] font-semibold" :class="cfKeyStatus.configured ? 'bg-[#10B981]/15 text-[#34D399]' : 'bg-amber-500/15 text-amber-300'">
                {{ cfKeyStatus.source === 'env' ? 'Configured (env)' : cfKeyStatus.source === 'settings' ? 'Configured (keyring)' : 'Not configured' }}
              </span>
            </div>
            <p class="mt-1 text-[11px] text-[#71717A]">Stored in OS keyring (never SQLite). Submit empty to clear.</p>
            <form class="mt-2.5 flex gap-2" @submit.prevent="saveCfApiKey">
              <input v-model="cfKeyInput" type="password" placeholder="Paste CurseForge API key..." class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
              <button type="submit" :disabled="!isTauri" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40">Save Key</button>
            </form>
            <label class="mt-3 flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
              <input v-model="fallbackMrBlockedMods" type="checkbox" class="h-4 w-4" />
              <span>Enable fallback to Modrinth for blocked mods</span>
            </label>
          </div>

          <div class="grid gap-3 md:grid-cols-2">
            <div class="rounded-[12px] border border-[#24242F] bg-[#14141A] p-3.5">
              <div class="mb-1 font-semibold text-[#FAFAFA]">Microsoft Authentication</div>
              <div class="flex gap-2">
                <input v-model="msaClientIdInput" placeholder="Use Default" class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-2.5 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
                <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" @click="saveMsaClientId">Save</button>
              </div>
            </div>
            <div class="rounded-[12px] border border-[#24242F] bg-[#14141A] p-3.5">
              <div class="mb-1 font-semibold text-[#FAFAFA]">Technic Client ID</div>
              <input v-model="technicClientId" placeholder="Use Default" class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-2.5 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            </div>
          </div>

          <div class="rounded-[12px] border border-[#24242F] bg-[#14141A] p-3.5">
            <div class="mb-1 font-semibold text-[#FAFAFA]">Modrinth Token</div>
            <input v-model="modrinthTokenNote" type="password" placeholder="Optional — only needed for private Modrinth data (not stored in SQLite)" class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-2.5 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
          </div>
        </section>
      </template>

      <!-- ==================== 8. TOOLS (ExternalToolsPage.ui) ==================== -->
      <template v-else-if="activeCategory === 'tools'">
        <section class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Updates & Data</h2>
          <div class="flex flex-wrap gap-2">
            <button type="button" :disabled="!isTauri || checkingUpdate" class="rounded-[10px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40" @click="checkUpdateNow">
              {{ checkingUpdate ? 'Checking...' : 'Check for Updates' }}
            </button>
            <button type="button" :disabled="!isTauri" class="rounded-[10px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] disabled:opacity-40" @click="openDataSubfolder()">
              Open Data Folder
            </button>
          </div>
        </section>

        <section class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Editors & Profilers</h2>
          <div class="grid grid-cols-[130px_1fr] items-center gap-2">
            <span class="text-[#A1A1AA]">Text Editor:</span>
            <input v-model="jsonEditorPath" placeholder="Path to editor executable..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <span class="text-[#A1A1AA]">JProfiler:</span>
            <input v-model="jprofilerPath" placeholder="Path to JProfiler..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <span class="text-[#A1A1AA]">VisualVM:</span>
            <input v-model="jvisualvmPath" placeholder="Path to VisualVM..." class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
          </div>
        </section>

        <section class="space-y-3 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <div>
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">World Tools</h2>
            <p class="text-[11px] text-[#71717A]">Custom tools launchable on worlds. Supports <code>${WORLD_PATH}</code>.</p>
          </div>
          <div v-for="(wt, idx) in worldTools" :key="`${wt.name}:${idx}`" class="flex items-center justify-between gap-2 rounded-[10px] border border-[#24242F] bg-[#14141A] px-3 py-2">
            <div class="min-w-0">
              <div class="font-semibold text-[#FAFAFA]">{{ wt.name }}</div>
              <div class="truncate font-mono text-[11px] text-[#71717A]">{{ wt.command }}</div>
            </div>
            <button type="button" class="text-rose-400 hover:text-rose-200" @click="worldTools.splice(idx, 1)">Remove</button>
          </div>
          <div class="flex flex-wrap gap-2">
            <input v-model="newToolName" placeholder="Tool name" class="w-40 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]" />
            <input v-model="newToolCmd" placeholder="Command (e.g. nbtexplorer ${WORLD_PATH})" class="min-w-[200px] flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA]" @click="addWorldTool">Add</button>
          </div>
        </section>
      </template>

      <!-- ==================== 9. PROXY (ProxyPage.ui) ==================== -->
      <template v-else-if="activeCategory === 'proxy'">
        <div class="rounded-xl border border-[#24242E] bg-[#111116] px-4 py-2.5 text-[11px] text-[#A1A1AA]">
          This only applies to the launcher. Minecraft does not accept proxy settings.
        </div>

        <section class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
          <h2 class="text-[14px] font-bold text-[#FAFAFA]">Type</h2>
          <div class="grid gap-2 md:grid-cols-4">
            <label class="flex cursor-pointer items-center gap-2 rounded-[10px] border border-[#22222B] bg-[#14141A] px-3 py-2">
              <input v-model="proxyType" type="radio" value="system" /> Use system settings
            </label>
            <label class="flex cursor-pointer items-center gap-2 rounded-[10px] border border-[#22222B] bg-[#14141A] px-3 py-2">
              <input v-model="proxyType" type="radio" value="none" /> None
            </label>
            <label class="flex cursor-pointer items-center gap-2 rounded-[10px] border border-[#22222B] bg-[#14141A] px-3 py-2">
              <input v-model="proxyType" type="radio" value="socks5" /> SOCKS5
            </label>
            <label class="flex cursor-pointer items-center gap-2 rounded-[10px] border border-[#22222B] bg-[#14141A] px-3 py-2">
              <input v-model="proxyType" type="radio" value="http" /> HTTP
            </label>
          </div>
        </section>

        <section class="grid gap-3 md:grid-cols-2">
          <div class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Address and Port</h2>
            <div class="flex gap-2">
              <input v-model="proxyHost" :disabled="proxyType === 'none' || proxyType === 'system'" placeholder="127.0.0.1" class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" />
              <input v-model="proxyPort" :disabled="proxyType === 'none' || proxyType === 'system'" placeholder="8080" class="w-24 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-right text-[#FAFAFA] disabled:opacity-40" />
            </div>
          </div>

          <div class="space-y-2.5 rounded-[18px] border border-[#24242E] bg-[#111116] p-5">
            <h2 class="text-[14px] font-bold text-[#FAFAFA]">Authentication</h2>
            <input v-model="proxyUser" :disabled="proxyType === 'none' || proxyType === 'system'" placeholder="Username" class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" />
            <p class="text-[11px] text-[#71717A]">Proxy passwords are intentionally not saved in plaintext SQLite.</p>
          </div>
        </section>
      </template>
    </div>

    <!-- Footer Bar -->
    <div class="flex shrink-0 items-center justify-end gap-2 border-t border-[#22222B] pt-2.5">
      <button
        type="button"
        class="rounded-[10px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
        @click="emit('back')"
      >
        Back to Instances
      </button>
      <button
        type="button"
        class="rounded-[10px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] hover:bg-[#34D399]"
        @click="applySettings"
      >
        Apply Settings
      </button>
    </div>

    <!-- Add Offline Modal -->
    <div v-if="showOfflineModal" class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4" @click.self="showOfflineModal = false">
      <form class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5" @submit.prevent="submitOfflineAccount">
        <h3 class="mb-3 text-base font-semibold text-[#FAFAFA]">Add Offline Account</h3>
        <input v-model="offlineUsername" required maxlength="16" placeholder="Username (A-Z, 0-9, _)" class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA]" />
        <div class="mt-4 flex justify-end gap-2">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-xs text-[#FAFAFA]" @click="showOfflineModal = false">Cancel</button>
          <button type="submit" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22]">Add</button>
        </div>
      </form>
    </div>

    <!-- Skins & Capes Modal -->
    <div v-if="showSkinModal && selectedAccount" class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4" @click.self="showSkinModal = false">
      <div class="w-full max-w-md space-y-4 rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-[12px]">
        <div class="flex items-center justify-between">
          <h3 class="text-base font-semibold text-[#FAFAFA]">Skins & Capes — {{ selectedAccount.username }}</h3>
          <button type="button" class="text-[#A1A1AA] hover:text-white" @click="showSkinModal = false">×</button>
        </div>
        <form class="space-y-2 rounded-[10px] border border-[#24242F] bg-[#0B0B0F] p-3" @submit.prevent="submitUploadSkin">
          <div class="font-semibold text-[#E4E4E7]">Upload Skin (PNG, &lt; 1 MB)</div>
          <div class="flex gap-2">
            <input v-model="skinFilePath" required placeholder="Path to skin.png" class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]" />
            <button type="button" :disabled="!isTauri" class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[11px] font-semibold text-[#FAFAFA]" @click="browseSkinPng">Browse...</button>
          </div>
          <div class="flex items-center justify-between gap-2">
            <select v-model="skinVariant" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-[#FAFAFA]">
              <option value="classic">Classic (Steve)</option>
              <option value="slim">Slim (Alex)</option>
            </select>
            <button type="submit" :disabled="skinBusy" class="rounded-[8px] bg-[#10B981] px-4 py-1 font-bold text-[#022C22] disabled:opacity-40">{{ skinBusy ? 'Uploading...' : 'Upload' }}</button>
          </div>
        </form>
        <div class="space-y-2">
          <div class="flex items-center justify-between">
            <span class="font-semibold text-[#E4E4E7]">Owned Capes ({{ ownedCapes.length }})</span>
            <button type="button" :disabled="skinBusy" class="text-[11px] text-[#A1A1AA] hover:text-[#FAFAFA]" @click="equipCape('')">Hide Cape</button>
          </div>
          <div v-if="ownedCapes.length === 0" class="text-[11px] text-[#71717A]">No capes found on this account.</div>
          <div v-for="c in ownedCapes" :key="c.id" class="flex items-center justify-between rounded-[8px] border border-[#24242F] bg-[#0B0B0F] px-3 py-2">
            <div class="flex items-center gap-2">
              <img v-if="c.url" :src="c.url" alt="" class="h-6 w-5 rounded border border-[#2A2A35] object-cover" />
              <span class="text-[#FAFAFA]">{{ c.alias || c.id }}</span>
            </div>
            <button type="button" :disabled="skinBusy || c.state === 'ACTIVE'" class="rounded px-2.5 py-1 text-[11px] font-semibold" :class="c.state === 'ACTIVE' ? 'bg-[#10B981]/20 text-[#34D399]' : 'bg-[#181822] text-[#FAFAFA]'" @click="equipCape(c.id)">{{ c.state === 'ACTIVE' ? 'Active' : 'Equip' }}</button>
          </div>
        </div>
      </div>
    </div>

    <!-- Microsoft Device Code Modal -->
    <div v-if="showMsaModal && msaDeviceInfo" class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4" @click.self="cancelMsaLogin">
      <div class="w-full max-w-md rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-[12px]">
        <h3 class="text-base font-semibold text-[#FAFAFA]">Sign in with Microsoft</h3>
        <p class="mt-1.5 text-[#A1A1AA]">Open the verification page below and enter your one-time code.</p>
        <div class="mt-4 space-y-3 rounded-[10px] border border-[#24242F] bg-[#0B0B0F] p-3">
          <div>
            <div class="text-[10px] uppercase tracking-wider text-[#71717A]">Verification URL</div>
            <div class="mt-1 flex items-center justify-between gap-2">
              <a :href="msaDeviceInfo.verificationUri" target="_blank" rel="noopener noreferrer" class="truncate font-mono text-[#34D399] hover:underline">{{ msaDeviceInfo.verificationUri }}</a>
              <button type="button" class="shrink-0 rounded border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[11px] text-[#FAFAFA]" @click="copyText(msaDeviceInfo.verificationUri, 'url')">{{ msaCopiedField === 'url' ? 'Copied' : 'Copy URL' }}</button>
            </div>
          </div>
          <div>
            <div class="text-[10px] uppercase tracking-wider text-[#71717A]">Code</div>
            <div class="mt-1 flex items-center justify-between gap-2">
              <span class="font-mono text-xl font-extrabold tracking-widest text-[#FAFAFA]">{{ msaDeviceInfo.userCode }}</span>
              <button type="button" class="shrink-0 rounded bg-[#10B981] px-3 py-1 text-[11px] font-bold text-[#022C22]" @click="copyText(msaDeviceInfo.userCode, 'code')">{{ msaCopiedField === 'code' ? 'Copied' : 'Copy Code' }}</button>
            </div>
          </div>
        </div>
        <p class="mt-3 text-[11px] text-[#A1A1AA]">{{ msaStatusText }}</p>
        <div class="mt-4 flex justify-end">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-xs font-semibold text-[#FAFAFA]" @click="cancelMsaLogin">Cancel</button>
        </div>
      </div>
    </div>
  </div>
</template>
