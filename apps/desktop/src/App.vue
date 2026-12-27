<script setup lang="ts">
import { computed, onBeforeUnmount, onErrorCaptured, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import CreateInstanceView from './views/CreateInstanceView.vue'
import EditInstanceView from './views/EditInstanceView.vue'
import ServersHubView from './views/ServersHubView.vue'
import PlayHubView from './views/PlayHubView.vue'
import SettingsView from './views/SettingsView.vue'
import { loadCustomIcons, resolveInstanceIcon } from './icons'
import { applyThemeToDocument, extractThemeSettings, type ThemeSettings } from './theme'

type NavKey = 'instances' | 'editInstance' | 'playHub' | 'servers' | 'create' | 'settings' | 'accounts'
type EditionFilter = 'all' | 'java' | 'bedrock'

interface LauncherInfo {
  name: string
  edition: string
  version: string
  os: string
  arch: string
}

interface InstanceRecord {
  id: string
  name: string
  edition: 'java' | 'bedrock'
  gameVersion: string
  loader: string
  loaderVersion: string | null
  javaPath: string | null
  memoryMb: number
  groupName: string
  iconKey: string
  notes: string
  instanceDir: string | null
  lastPlayed: number | null
  totalPlaytimeSecs: number
  createdAt: number
}

interface AccountRecord {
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

interface DiscoveredJava {
  path: string
  version: string
  arch: string
}

interface PlaytimeStats {
  totalSecs: number
  javaSecs: number
  bedrockSecs: number
  instanceCount: number
  mostPlayedName: string | null
}

const { t, locale } = useI18n()

const activeNav = ref<NavKey>('instances')
const settingsCategory = ref('general')
const editionFilter = ref<EditionFilter>('all')
const searchQuery = ref('')
const sortMode = ref<'name' | 'lastPlayed' | 'playtime'>('name')
const collapsedGroups = ref<Record<string, boolean>>({})
const savedSettings = ref<Record<string, string>>({})
const launcherInfo = ref<LauncherInfo | null>(null)
const isTauri = ref(true)

const instances = ref<InstanceRecord[]>([])
const selectedId = ref<string | null>(null)
const accounts = ref<AccountRecord[]>([])
const javaList = ref<DiscoveredJava[]>([])
const playtimeStats = ref<PlaytimeStats | null>(null)
const statusMessage = ref<string | null>(null)

// Modals
const showStatsModal = ref(false)
const showCoopModal = ref(false)
const showHelpModal = ref(false)
const showLogModal = ref(false)
const showLaunchMenu = ref(false)
const showGroupModal = ref(false)
const showCopyModal = ref(false)
const showDeleteModal = ref(false)
const showFoldersMenu = ref(false)
const groupInput = ref('')

const launcherFolders = [
  { key: 'root', label: 'Launcher Root Folder', subfolder: null },
  { key: 'instances', label: 'Instances Folder', subfolder: 'instances' },
  { key: 'mods', label: 'Central Mods Folder', subfolder: 'mods' },
  { key: 'icons', label: 'Icons Folder', subfolder: 'icons' },
  { key: 'skins', label: 'Skins Folder', subfolder: 'skins' },
  { key: 'java', label: 'Java Runtimes Folder', subfolder: 'java' },
  { key: 'servers', label: 'Servers Folder', subfolder: 'servers' },
  { key: 'exports', label: 'Exports Folder', subfolder: 'exports' },
  { key: 'logs', label: 'Logs Folder', subfolder: 'logs' },
] as const

async function openLauncherFolder(subfolder: string | null) {
  showFoldersMenu.value = false
  if (!isTauri.value) return
  statusMessage.value = null
  try {
    await invoke('open_data_folder', { subfolder })
  } catch (e) {
    statusMessage.value = String(e)
  }
}

onErrorCaptured((err) => {
  statusMessage.value = `UI error: ${err instanceof Error ? err.message : String(err)}`
  return false
})
const copyNameInput = ref('')
const actionNotice = ref<string | null>(null)

// Live Java Launch state
interface LaunchProgressPayload {
  instanceId: string
  stage: string
  message: string
  current: number
  total: number
}
interface LaunchLogPayload {
  instanceId: string
  line: string
}
interface LaunchStatePayload {
  instanceId: string
  status: 'preparing' | 'running' | 'stopped' | 'crashed'
  exitCode: number | null
  crashDiagnosis: string | null
  message: string | null
}

const instanceStates = ref<Record<string, 'preparing' | 'running'>>({})
const launchProgress = ref<Record<string, LaunchProgressPayload>>({})
const instanceLogs = ref<Record<string, string[]>>({})
const lastCrash = ref<Record<string, { exitCode: number | null; diagnosis: string | null; message: string | null }>>({})
const unlisteners: UnlistenFn[] = []

const selectedLaunchState = computed(() =>
  selectedInstance.value ? instanceStates.value[selectedInstance.value.id] ?? null : null,
)
const selectedProgress = computed(() =>
  selectedInstance.value ? launchProgress.value[selectedInstance.value.id] ?? null : null,
)
const selectedLogs = computed(() =>
  selectedInstance.value ? instanceLogs.value[selectedInstance.value.id] ?? [] : [],
)
const selectedCrash = computed(() =>
  selectedInstance.value ? lastCrash.value[selectedInstance.value.id] ?? null : null,
)

function formatDiagnosis(raw: string | null | undefined): string {
  if (!raw) return ''
  const parts = raw.split('|')
  return parts.length > 1 ? parts.slice(1).join(' ') : raw
}

// Co-op modal state
const coopLogPath = ref('')
const coopFoundLink = ref<string | null>(null)
const coopSearched = ref(false)
const scanningCoop = ref(false)
const coopE4mcInstalled = ref<boolean | null>(null)
const installingE4mc = ref(false)
const coopError = ref<string | null>(null)

const filteredInstances = computed(() => {
  const q = searchQuery.value.trim().toLowerCase()
  const list = instances.value.filter((inst) => {
    if (editionFilter.value !== 'all' && inst.edition !== editionFilter.value) return false
    if (q && !inst.name.toLowerCase().includes(q) && !inst.gameVersion.toLowerCase().includes(q)) return false
    return true
  })
  return [...list].sort((a, b) => {
    if (sortMode.value === 'lastPlayed') return (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0)
    if (sortMode.value === 'playtime') return b.totalPlaytimeSecs - a.totalPlaytimeSecs
    return a.name.localeCompare(b.name)
  })
})

const selectedInstance = computed(
  () => instances.value.find((i) => i.id === selectedId.value) ?? filteredInstances.value[0] ?? null,
)

const groupedInstances = computed(() => {
  const buckets = new Map<string, InstanceRecord[]>()
  for (const inst of filteredInstances.value) {
    const key = inst.groupName?.trim() || t('filters.ungrouped')
    const arr = buckets.get(key)
    if (arr) {
      arr.push(inst)
    } else {
      buckets.set(key, [inst])
    }
  }
  return Array.from(buckets.entries()).sort(([a], [b]) => {
    const ungrouped = t('filters.ungrouped')
    if (a === ungrouped) return -1
    if (b === ungrouped) return 1
    return a.localeCompare(b)
  })
})

function isGroupOpen(name: string): boolean {
  return !collapsedGroups.value[name]
}

function toggleGroup(name: string) {
  collapsedGroups.value[name] = !collapsedGroups.value[name]
}

const activeAccount = computed(
  () => accounts.value.find((a) => a.isDefault) ?? accounts.value[0] ?? null,
)

const existingGroups = computed(() =>
  Array.from(
    new Set(
      instances.value
        .map((i) => i.groupName?.trim() ?? '')
        .filter((g) => g.length > 0),
    ),
  ).sort((a, b) => a.localeCompare(b)),
)

const defaultMemoryMb = computed(() => {
  const raw = Number(savedSettings.value.defaultMemoryMb)
  return Number.isFinite(raw) && raw >= 512 && raw <= 65536 ? raw : 4096
})

function formatDuration(secs: number): string {
  if (!secs || secs <= 0) return '0s'
  const mins = Math.floor(secs / 60)
  const rem = secs % 60
  if (mins >= 60) {
    const hrs = Math.floor(mins / 60)
    const rmins = mins % 60
    return `${hrs}h ${rmins}min`
  }
  if (mins > 0) return `${mins}min ${rem}s`
  return `${rem}s`
}

function toggleLocale() {
  locale.value = locale.value === 'en' ? 'vi' : 'en'
  if (isTauri.value) {
    void invoke('set_setting', { key: 'locale', value: locale.value })
  }
}

async function refreshInstances() {
  if (!isTauri.value) return
  instances.value = await invoke<InstanceRecord[]>('list_instances')
  playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
  if (!selectedId.value && instances.value.length > 0) {
    selectedId.value = instances.value[0].id
  }
}

async function refreshAccounts() {
  if (!isTauri.value) return
  accounts.value = await invoke<AccountRecord[]>('list_accounts')
}

async function runDiscoverJava() {
  if (!isTauri.value) return
  javaList.value = await invoke<DiscoveredJava[]>('discover_java')
}

function handleJavaUpdated(list: DiscoveredJava[]) {
  javaList.value = list
}

// Help & News state
const newsEntries = ref<{ tag: string; title: string; publishedAt: string; summary: string; url: string }[]>([])
const loadingNews = ref(false)
const bedrockStatus = ref<{ os: string; available: boolean; backend: string; detail: string } | null>(null)

async function openHelpModal() {
  showHelpModal.value = true
  if (isTauri.value && newsEntries.value.length === 0) {
    loadingNews.value = true
    try {
      newsEntries.value = await invoke('fetch_launcher_news')
    } catch {
      // Non-fatal offline
    } finally {
      loadingNews.value = false
    }
  }
  if (isTauri.value && !bedrockStatus.value) {
    try {
      bedrockStatus.value = await invoke('bedrock_probe_runtime')
    } catch {
      // Non-fatal
    }
  }
}

async function handleLaunchSelected() {
  if (!isTauri.value || !selectedInstance.value) return
  const inst = selectedInstance.value
  showLaunchMenu.value = false
  statusMessage.value = null
  actionNotice.value = null
  if (inst.edition === 'bedrock') {
    try {
      const msg = await invoke<string>('bedrock_launch_instance', { instanceId: inst.id })
      actionNotice.value = msg
    } catch (e) {
      statusMessage.value = String(e)
    }
    return
  }
  delete lastCrash.value[inst.id]
  instanceLogs.value[inst.id] = []
  try {
    await invoke('launch_instance', {
      payload: {
        instanceId: inst.id,
        accountId: activeAccount.value?.id ?? null,
        quickPlay: null,
      },
    })
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleKillSelected() {
  if (!isTauri.value || !selectedInstance.value) return
  showLaunchMenu.value = false
  statusMessage.value = null
  try {
    await invoke('kill_instance', { instanceId: selectedInstance.value.id })
  } catch (e) {
    statusMessage.value = String(e)
  }
}

function clearSelectedLogs() {
  if (!selectedInstance.value) return
  instanceLogs.value[selectedInstance.value.id] = []
}

async function copySelectedLogs() {
  try {
    await navigator.clipboard.writeText(selectedLogs.value.join('\n'))
  } catch {
    statusMessage.value = 'Could not copy logs to clipboard.'
  }
}

async function loadCachedJavaOrDiscover() {
  if (!isTauri.value) return
  try {
    const cached = await invoke<DiscoveredJava[]>('list_cached_java')
    if (cached.length > 0) {
      javaList.value = cached
      return
    }
    await runDiscoverJava()
  } catch (e) {
    statusMessage.value = String(e)
  }
}

const activeTheme = ref<ThemeSettings>(extractThemeSettings({}))

const wallpaperBaseOverlay = computed(() => {
  if (!activeTheme.value.wallpaperDataUrl) return 'transparent'
  if (activeTheme.value.baseMode === 'theme') return activeTheme.value.accentColor
  if (activeTheme.value.baseMode === 'custom') return activeTheme.value.baseCustomColor
  return 'transparent'
})

function handleThemePreview(next: ThemeSettings) {
  activeTheme.value = next
  applyThemeToDocument(next)
}

async function loadSettings() {
  if (!isTauri.value) return
  try {
    const map = await invoke<Record<string, string>>('get_all_settings')
    savedSettings.value = map
    activeTheme.value = extractThemeSettings(map)
    applyThemeToDocument(activeTheme.value)
    if (map.locale === 'en' || map.locale === 'vi') {
      locale.value = map.locale
    }
    if (map.instanceSorting === 'name' || map.instanceSorting === 'lastPlayed' || map.instanceSorting === 'playtime') {
      sortMode.value = map.instanceSorting
    }
  } catch (e) {
    statusMessage.value = String(e)
  }
}

function handleSettingsApplied(next: Record<string, string>) {
  savedSettings.value = { ...savedSettings.value, ...next }
  activeTheme.value = extractThemeSettings(savedSettings.value)
  applyThemeToDocument(activeTheme.value)
  if (next.instanceSorting === 'name' || next.instanceSorting === 'lastPlayed' || next.instanceSorting === 'playtime') {
    sortMode.value = next.instanceSorting
  }
}

function openSettings(category: string) {
  settingsCategory.value = category
  activeNav.value = 'settings'
}

async function handleCreateFromView(payload: {
  name: string
  edition: 'java' | 'bedrock'
  gameVersion: string
  loader: string
  loaderVersion: string | null
  memoryMb: number
  groupName: string
  iconKey: string
}) {
  statusMessage.value = null
  try {
    const created = await invoke<InstanceRecord>('create_instance', { payload })
    instances.value.unshift(created)
    selectedId.value = created.id
    playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
    activeNav.value = 'instances'
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleAddOfflineFromView(username: string) {
  statusMessage.value = null
  try {
    const acc = await invoke<AccountRecord>('add_offline_account', { username })
    accounts.value.push(acc)
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleDeleteInstance(id: string) {
  statusMessage.value = null
  showDeleteModal.value = false
  try {
    await invoke('delete_instance', { id })
    instances.value = instances.value.filter((i) => i.id !== id)
    if (selectedId.value === id) {
      selectedId.value = instances.value[0]?.id ?? null
    }
    playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
  } catch (e) {
    statusMessage.value = String(e)
  }
}

function handleImportedInstance(inst: unknown) {
  const rec = inst as InstanceRecord
  instances.value.unshift(rec)
  selectedId.value = rec.id
  activeNav.value = 'instances'
  void refreshInstances()
}

function handleInstanceUpdated(updated: InstanceRecord) {
  instances.value = instances.value.map((i) => (i.id === updated.id ? updated : i))
}

function openChangeGroupModal() {
  if (!selectedInstance.value) return
  groupInput.value = selectedInstance.value.groupName ?? ''
  showGroupModal.value = true
}

async function submitChangeGroup() {
  if (!selectedInstance.value) return
  statusMessage.value = null
  try {
    const updated = await invoke<InstanceRecord>('set_instance_group', {
      id: selectedInstance.value.id,
      groupName: groupInput.value,
    })
    handleInstanceUpdated(updated)
    showGroupModal.value = false
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleOpenFolder() {
  if (!selectedInstance.value) return
  statusMessage.value = null
  try {
    await invoke('open_instance_folder', { id: selectedInstance.value.id, subfolder: null })
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleExportSelected() {
  if (!selectedInstance.value) return
  statusMessage.value = null
  actionNotice.value = null
  try {
    const res = await invoke<{ path: string; fileName: string }>('export_instance', {
      id: selectedInstance.value.id,
    })
    actionNotice.value = `Exported to ${res.path}`
  } catch (e) {
    statusMessage.value = String(e)
  }
}

function openCopyModal() {
  if (!selectedInstance.value) return
  copyNameInput.value = `${selectedInstance.value.name} Copy`
  showCopyModal.value = true
}

async function submitCopyInstance() {
  if (!selectedInstance.value || !copyNameInput.value.trim()) return
  statusMessage.value = null
  try {
    const copied = await invoke<InstanceRecord>('copy_instance', {
      id: selectedInstance.value.id,
      newName: copyNameInput.value.trim(),
    })
    instances.value.unshift(copied)
    selectedId.value = copied.id
    showCopyModal.value = false
    playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleCreateShortcut() {
  if (!selectedInstance.value) return
  statusMessage.value = null
  actionNotice.value = null
  try {
    const path = await invoke<string>('create_instance_shortcut', { id: selectedInstance.value.id })
    actionNotice.value = `Shortcut created: ${path}`
  } catch (e) {
    statusMessage.value = String(e)
  }
}

function handleCardDoubleClick(inst: InstanceRecord) {
  selectedId.value = inst.id
  if (savedSettings.value.editOnDoubleClick === 'true') {
    activeNav.value = 'editInstance'
  } else if (inst.edition === 'java' && !instanceStates.value[inst.id]) {
    void handleLaunchSelected()
  }
}

async function handleDeleteAccount(id: string) {
  statusMessage.value = null
  try {
    await invoke('delete_account', { id })
    accounts.value = accounts.value.filter((a) => a.id !== id)
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function openCoopModal() {
  showCoopModal.value = true
  coopError.value = null
  coopSearched.value = false
  coopFoundLink.value = null
  coopE4mcInstalled.value = null
  if (isTauri.value && selectedInstance.value && selectedInstance.value.edition === 'java') {
    scanningCoop.value = true
    try {
      const res = await invoke<{ e4mcInstalled: boolean; link: string | null }>(
        'coop_check_instance',
        { instanceId: selectedInstance.value.id },
      )
      coopE4mcInstalled.value = res.e4mcInstalled
      coopFoundLink.value = res.link
      coopSearched.value = true
    } catch (e) {
      coopError.value = String(e)
    } finally {
      scanningCoop.value = false
    }
  }
}

async function handleInstallE4mc() {
  if (!isTauri.value || !selectedInstance.value) return
  installingE4mc.value = true
  coopError.value = null
  try {
    await invoke('coop_install_e4mc', { instanceId: selectedInstance.value.id })
    coopE4mcInstalled.value = true
  } catch (e) {
    coopError.value = String(e)
  } finally {
    installingE4mc.value = false
  }
}

async function handleQuickPlay(payload: {
  instanceId: string
  target: { singleplayer: string } | { multiplayer: string }
}) {
  if (!isTauri.value) return
  selectedId.value = payload.instanceId
  activeNav.value = 'instances'
  statusMessage.value = null
  try {
    await invoke('launch_instance', {
      payload: {
        instanceId: payload.instanceId,
        accountId: activeAccount.value?.id ?? null,
        quickPlay: payload.target,
      },
    })
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleJoinServer(payload: { instanceId: string; addr: string }) {
  await handleQuickPlay({ instanceId: payload.instanceId, target: { multiplayer: payload.addr } })
}

async function handleScanCoop() {
  if (!isTauri.value || !coopLogPath.value.trim()) return
  scanningCoop.value = true
  coopSearched.value = false
  try {
    coopFoundLink.value = await invoke<string | null>('scan_coop_link', {
      logPath: coopLogPath.value.trim(),
    })
    coopSearched.value = true
  } finally {
    scanningCoop.value = false
  }
}

onMounted(async () => {
  try {
    launcherInfo.value = await invoke<LauncherInfo>('get_launcher_info')
    await Promise.all([loadSettings(), loadCustomIcons(isTauri.value), refreshInstances(), refreshAccounts(), loadCachedJavaOrDiscover()])

    const running = await invoke<string[]>('list_running_instances')
    for (const id of running) {
      instanceStates.value[id] = 'running'
    }

    unlisteners.push(
      await listen<LaunchProgressPayload>('launch-progress', (event) => {
        launchProgress.value[event.payload.instanceId] = event.payload
      }),
      await listen<LaunchLogPayload>('launch-log', (event) => {
        const id = event.payload.instanceId
        const arr = instanceLogs.value[id] ?? []
        arr.push(event.payload.line)
        if (arr.length > 500) arr.splice(0, arr.length - 500)
        instanceLogs.value[id] = arr
      }),
      await listen<LaunchStatePayload>('launch-state', (event) => {
        const p = event.payload
        if (p.status === 'preparing' || p.status === 'running') {
          instanceStates.value[p.instanceId] = p.status
          if (p.status === 'running') {
            delete launchProgress.value[p.instanceId]
          }
          return
        }
        delete instanceStates.value[p.instanceId]
        delete launchProgress.value[p.instanceId]
        if (p.status === 'crashed') {
          lastCrash.value[p.instanceId] = {
            exitCode: p.exitCode,
            diagnosis: p.crashDiagnosis,
            message: p.message,
          }
          if (selectedInstance.value?.id === p.instanceId) {
            showLogModal.value = true
          }
        }
        void refreshInstances()
      }),
    )
  } catch {
    isTauri.value = false
    launcherInfo.value = {
      name: 'PrismFork',
      edition: 'Unified Edition',
      version: '0.1.0',
      os: 'web',
      arch: 'preview',
    }
  }
})

onBeforeUnmount(() => {
  for (const unlisten of unlisteners) {
    unlisten()
  }
  unlisteners.length = 0
})
</script>

<template>
  <div class="relative flex h-screen w-screen flex-col overflow-hidden bg-[#0B0B0F] text-[#FAFAFA]">
    <!-- Personalization Wallpaper Backdrop -->
    <div
      v-if="activeTheme.wallpaperDataUrl"
      class="pointer-events-none fixed inset-0 z-0 overflow-hidden"
      aria-hidden="true"
    >
      <img
        :src="activeTheme.wallpaperDataUrl"
        alt=""
        class="h-full w-full scale-105 object-cover"
        :style="{
          opacity: activeTheme.wallpaperOpacity / 100,
          filter: `blur(${activeTheme.wallpaperBlur}px)`,
        }"
      />
      <div
        v-if="activeTheme.baseMode !== 'none'"
        class="absolute inset-0 opacity-25"
        :style="{ backgroundColor: wallpaperBaseOverlay }"
      />
    </div>

    <!-- Top Header Bar (mainToolBar) -->
    <header class="relative z-10 flex h-12 shrink-0 items-center justify-between border-b border-[#22222B] bg-[#111116] px-[14px] py-[6px]">
      <div class="flex items-center gap-2.5">
        <div class="flex items-center gap-2">
          <svg class="h-6 w-6 shrink-0" viewBox="0 0 32 32" fill="none" aria-hidden="true">
            <path d="M16 3L29 27H3L16 3Z" fill="#10B981" fill-opacity="0.16" stroke="#34D399" stroke-width="2.2" />
            <path d="M16 11L22.5 23H9.5L16 11Z" fill="#34D399" fill-opacity="0.72" />
          </svg>
          <span class="pr-1 text-[13px] font-bold tracking-tight text-[#FAFAFA]">{{ t('brand.name') }}</span>
        </div>
        <span
          class="rounded-[9px] border border-[#10B981]/28 bg-[#10B981]/[0.12] px-2 py-0.5 text-[10px] font-semibold tracking-wider text-[#34D399]"
        >
          {{ t('brand.edition') }}
        </span>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-[12px] border border-[#2E2E3B] bg-[#1C1C24] px-3 py-1 text-[11px] font-semibold text-[#FAFAFA] transition hover:border-[#3F3F52] hover:bg-[#252532]"
          @click="activeNav = 'create'"
        >
          {{ t('brand.createBtn') }}
        </button>

        <button
          type="button"
          class="flex items-center gap-2 rounded-[12px] border border-[#2A2A35] bg-[#181820] py-[3px] pl-[5px] pr-2.5 text-[11px] font-medium text-[#D4D4D8] transition hover:border-[#3A3A4A] hover:bg-[#20202C] hover:text-[#FAFAFA]"
          @click="openSettings('accounts')"
        >
          <img
            v-if="activeAccount?.skinUrl"
            :src="activeAccount.skinUrl"
            alt=""
            class="h-5 w-5 rounded-[4px] border border-[#2A2A35] object-cover"
          />
          <span
            v-else-if="activeAccount"
            class="flex h-5 w-5 items-center justify-center rounded-[4px] text-[10px] font-bold text-white"
            :class="activeAccount.accountType === 'msa' ? 'bg-[#10B981]/85' : 'bg-[#E11D48]/85'"
          >
            {{ activeAccount.username[0].toUpperCase() }}
          </span>
          <span
            v-else
            class="flex h-5 w-5 items-center justify-center rounded-[4px] bg-[#24242F] text-[#9CA3AF]"
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="8" r="4" />
              <path d="M5 20a7 7 0 0 1 14 0" />
            </svg>
          </span>
          <span class="max-w-[110px] truncate">{{ activeAccount ? activeAccount.username : t('brand.noAccount') }}</span>
          <span class="text-[9px] text-[#71717A]">▾</span>
        </button>

        <button
          type="button"
          class="rounded-[8px] border border-[#2A2A35] bg-[#181820] px-2 py-1 text-[10px] font-medium text-[#A1A1AA] transition hover:border-[#3A3A4A] hover:text-[#FAFAFA]"
          @click="toggleLocale"
        >
          {{ locale === 'en' ? 'VI' : 'EN' }}
        </button>
      </div>
    </header>

    <!-- Body: 56px Left Rail + Main Workspace + 228px Right Dock -->
    <div class="relative z-10 flex min-h-0 flex-1 overflow-hidden">
      <!-- Left Nav Rail (pfNavRail, 56px) -->
      <aside class="flex w-[56px] shrink-0 flex-col items-center justify-between border-r border-[#22222B] bg-[#0F0F14] py-3">
        <nav class="flex flex-col items-center gap-1.5">
          <!-- 1. Instances (4-square grid) -->
          <button
            type="button"
            :title="t('nav.instances')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'instances'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="activeNav = 'instances'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <rect x="3" y="3" width="7" height="7" rx="1.5" />
              <rect x="14" y="3" width="7" height="7" rx="1.5" />
              <rect x="3" y="14" width="7" height="7" rx="1.5" />
              <rect x="14" y="14" width="7" height="7" rx="1.5" />
            </svg>
          </button>

          <!-- 2. Play Hub (play triangle) -->
          <button
            type="button"
            :title="t('nav.playHub')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'playHub'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="activeNav = 'playHub'"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
              <path d="M8 5v14l11-7z" />
            </svg>
          </button>

          <!-- 3. Servers Hub (folder) -->
          <button
            type="button"
            :title="t('nav.servers')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'servers'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="activeNav = 'servers'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
            </svg>
          </button>

          <!-- 4. Create / Download (+) -->
          <button
            type="button"
            :title="t('nav.create')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'create'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="activeNav = 'create'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
              <path d="M12 5v14M5 12h14" />
            </svg>
          </button>

          <!-- 5. Folders Quick-Open Menu (matching PrismFork MainWindow foldersMenu) -->
          <div class="relative">
            <button
              type="button"
              title="Open Launcher Folders"
              class="relative flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
              :class="
                showFoldersMenu
                  ? 'border-[#10B981]/35 bg-[#10B981]/[0.14] text-[#34D399]'
                  : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
              "
              @click="showFoldersMenu = !showFoldersMenu"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
              </svg>
              <span class="absolute bottom-2 right-1.5 text-[8px] leading-none">▾</span>
            </button>

            <div
              v-if="showFoldersMenu"
              class="fixed inset-0 z-30"
              @click="showFoldersMenu = false"
            />
            <div
              v-if="showFoldersMenu"
              class="absolute left-[50px] top-0 z-40 w-52 rounded-[10px] border border-[#2A2A38] bg-[#16161D] p-1 text-[12px] shadow-xl"
            >
              <button
                v-if="selectedInstance"
                type="button"
                class="flex w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[#34D399] hover:bg-[#22222E]"
                @click="showFoldersMenu = false; handleOpenFolder()"
              >
                <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/viewfolder.svg'); mask-image: url('/icons/ui/viewfolder.svg')" aria-hidden="true" />
                <span class="truncate">Selected: {{ selectedInstance.name }}</span>
              </button>
              <div v-if="selectedInstance" class="my-1 h-px bg-[#24242F]" />
              <button
                v-for="item in launcherFolders"
                :key="item.key"
                type="button"
                :disabled="!isTauri"
                class="flex w-full items-center gap-2 rounded-[6px] px-2.5 py-1.5 text-left text-[#E4E4E7] hover:bg-[#22222E] disabled:opacity-40"
                @click="openLauncherFolder(item.subfolder)"
              >
                <span class="pf-ui-icon text-[#9CA3AF]" style="-webkit-mask-image: url('/icons/ui/viewfolder.svg'); mask-image: url('/icons/ui/viewfolder.svg')" aria-hidden="true" />
                <span>{{ item.label }}</span>
              </button>
            </div>
          </div>

          <!-- 6. Settings (proper gear/cog SVG icon) -->
          <button
            type="button"
            :title="t('nav.settings')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'settings' && settingsCategory !== 'accounts'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="openSettings('general')"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
              <circle cx="12" cy="12" r="3" />
              <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
            </svg>
          </button>
        </nav>

        <div class="flex flex-col items-center gap-1.5">
          <!-- Help / Info -->
          <button
            type="button"
            :title="t('nav.help')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border border-transparent text-[#9CA3AF] transition hover:bg-[#181822] hover:text-[#FAFAFA]"
            @click="openHelpModal"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="12" r="9" />
              <path d="M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .8-1 1.7" />
              <circle cx="12" cy="17" r="0.8" fill="currentColor" />
            </svg>
          </button>

          <!-- Accounts -->
          <button
            type="button"
            :title="t('nav.accounts')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'settings' && settingsCategory === 'accounts'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="openSettings('accounts')"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="8" r="4" />
              <path d="M5 20a7 7 0 0 1 14 0" />
            </svg>
          </button>
        </div>
      </aside>

      <!-- Main Workspace -->
      <main class="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto bg-[#0B0B0F] p-5">
        <div
          v-if="statusMessage"
          class="flex items-center justify-between gap-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
        >
          <span>{{ statusMessage }}</span>
          <button type="button" class="text-rose-300 hover:text-white" @click="statusMessage = null">×</button>
        </div>
        <div
          v-if="actionNotice"
          class="flex items-center justify-between gap-2 rounded-lg border border-[#10B981]/35 bg-[#10B981]/10 px-3 py-2 text-xs text-[#34D399]"
        >
          <span class="truncate">{{ actionNotice }}</span>
          <button type="button" class="hover:text-white" @click="actionNotice = null">×</button>
        </div>

        <!-- Instances View -->
        <template v-if="activeNav === 'instances'">
          <!-- Hero Spotlight Card (pfHeroCard) -->
          <section
            class="flex min-h-[112px] flex-wrap items-center justify-between gap-4 rounded-[16px] border border-[#262634] px-[20px] py-[18px]"
            style="background: linear-gradient(135deg, #14141C 0%, #161A22 65%, #11221D 100%)"
          >
            <div class="flex min-w-0 flex-1 items-center gap-4">
              <div
                class="flex h-[56px] w-[56px] shrink-0 items-center justify-center rounded-xl border p-1.5"
                :class="
                  selectedInstance?.edition === 'bedrock'
                    ? 'border-[#10B981]/35 bg-[#10B981]/15'
                    : 'border-[#38BDF8]/35 bg-[#38BDF8]/15'
                "
              >
                <img
                  v-if="selectedInstance"
                  :src="resolveInstanceIcon(selectedInstance.iconKey)"
                  :alt="selectedInstance.name"
                  class="h-full w-full object-contain"
                />
                <img
                  v-else
                  src="/icons/instances/grass.svg"
                  alt="PrismFork"
                  class="h-full w-full object-contain opacity-80"
                />
              </div>

              <div class="min-w-0 flex-1">
                <div class="mb-1 flex flex-wrap items-center gap-2">
                  <span
                    class="rounded-[9px] border px-[9px] py-[2px] text-[10px] font-bold tracking-wider"
                    :class="
                      selectedInstance?.edition === 'bedrock'
                        ? 'border-[#10B981]/[0.36] bg-[#10B981]/[0.16] text-[#34D399]'
                        : 'border-[#38BDF8]/[0.35] bg-[#38BDF8]/[0.15] text-[#38BDF8]'
                    "
                  >
                    {{ selectedInstance?.edition === 'bedrock' ? t('hero.bedrockEdition') : t('hero.javaEdition') }}
                  </span>
                  <span
                    class="rounded-[9px] border px-[9px] py-[2px] text-[10px] font-semibold"
                    :class="
                      selectedLaunchState === 'running'
                        ? 'border-[#38BDF8]/40 bg-[#38BDF8]/15 text-[#38BDF8]'
                        : selectedLaunchState === 'preparing'
                          ? 'border-amber-400/40 bg-amber-400/15 text-amber-300'
                          : 'border-[#10B981]/[0.28] bg-[#10B981]/[0.12] text-[#34D399]'
                    "
                  >
                    {{
                      selectedLaunchState === 'running'
                        ? 'Running'
                        : selectedLaunchState === 'preparing'
                          ? 'Preparing...'
                          : t('hero.statusReady')
                    }}
                  </span>
                  <button
                    type="button"
                    class="text-[11px] font-medium text-[#D4D4D8] transition hover:text-[#34D399]"
                    @click="showStatsModal = true"
                  >
                    {{ t('hero.stats') }}
                  </button>
                </div>

                <h1 class="truncate text-[20px] font-extrabold leading-tight tracking-tight text-[#FAFAFA]">
                  {{ selectedInstance ? selectedInstance.name : t('hero.emptyTitle') }}
                </h1>
                <p class="mt-0.5 line-clamp-2 text-[12px] text-[#A1A1AA]">
                  {{
                    selectedInstance
                      ? `Minecraft ${selectedInstance.gameVersion}, ${selectedInstance.loader}, total played for ${formatDuration(selectedInstance.totalPlaytimeSecs)}`
                      : t('hero.emptyMeta')
                  }}
                </p>
              </div>
            </div>

            <!-- Action Buttons (all 42px tall) -->
            <div class="relative flex shrink-0 items-center gap-1.5">
              <button
                v-if="selectedLaunchState === 'running'"
                type="button"
                class="flex h-[42px] items-center gap-1.5 rounded-[14px] bg-[#EF4444] px-[22px] text-[13px] font-extrabold text-white transition hover:bg-[#DC2626]"
                @click="handleKillSelected"
              >
                Kill
              </button>
              <button
                v-else-if="selectedLaunchState === 'preparing'"
                type="button"
                disabled
                class="flex h-[42px] cursor-wait items-center gap-1.5 rounded-[14px] bg-[#10B981]/60 px-[20px] text-[13px] font-extrabold text-[#022C22]"
              >
                Preparing...
              </button>
              <button
                v-else
                type="button"
                :disabled="!isTauri || !selectedInstance"
                class="flex h-[42px] items-center gap-1.5 rounded-[14px] bg-[#10B981] px-[22px] text-[13px] font-extrabold text-[#022C22] transition hover:bg-[#34D399] disabled:cursor-not-allowed disabled:opacity-45"
                @click="handleLaunchSelected"
              >
                <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor">
                  <path d="M8 5v14l11-7z" />
                </svg>
                {{ t('hero.launch') }}
              </button>
              <button
                type="button"
                :disabled="!selectedInstance"
                class="flex h-[42px] w-[34px] items-center justify-center rounded-[12px] bg-[#059669] text-[11px] font-bold text-[#022C22] transition hover:bg-[#10B981] disabled:cursor-not-allowed disabled:opacity-45"
                @click="showLaunchMenu = !showLaunchMenu"
              >
                ▾
              </button>
              <div
                v-if="showLaunchMenu && selectedInstance"
                class="absolute right-16 top-[48px] z-30 w-40 rounded-[10px] border border-[#2A2A38] bg-[#16161D] p-1 text-xs shadow-xl"
              >
                <button
                  type="button"
                  class="flex w-full rounded-[6px] px-2.5 py-1.5 text-left text-[#FAFAFA] hover:bg-[#22222E]"
                  @click="showLaunchMenu = false; showLogModal = true"
                >
                  View Live Log
                </button>
                <button
                  v-if="selectedLaunchState === 'running'"
                  type="button"
                  class="flex w-full rounded-[6px] px-2.5 py-1.5 text-left text-[#F87171] hover:bg-[#EF4444]/15"
                  @click="handleKillSelected"
                >
                  Kill Instance
                </button>
              </div>
              <button
                type="button"
                class="h-[42px] rounded-[12px] border border-[#2E2E3B] bg-[#181822] px-[14px] text-[12px] font-semibold text-[#FAFAFA] transition hover:border-[#3F3F52] hover:bg-[#21212E]"
                @click="openCoopModal"
              >
                {{ t('hero.coop') }}
              </button>
            </div>
          </section>

          <!-- Launch Progress Strip -->
          <div
            v-if="selectedProgress && selectedLaunchState === 'preparing'"
            class="rounded-[10px] border border-[#10B981]/30 bg-[#111916] px-4 py-2 text-[11px]"
          >
            <div class="flex items-center justify-between text-[#D4D4D8]">
              <span class="truncate">{{ selectedProgress.message }}</span>
              <span class="font-mono text-[#34D399]">
                {{ selectedProgress.current }}/{{ selectedProgress.total }}
              </span>
            </div>
            <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[#1E2A25]">
              <div
                class="h-full bg-[#10B981] transition-all"
                :style="{
                  width: `${selectedProgress.total > 0 ? Math.min(100, Math.round((selectedProgress.current / selectedProgress.total) * 100)) : 10}%`,
                }"
              />
            </div>
          </div>

          <!-- Filter Tabs / Sort / Search Row -->
          <section class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-1.5">
              <button
                v-for="filter in (['all', 'java', 'bedrock'] as EditionFilter[])"
                :key="filter"
                type="button"
                class="rounded-[10px] border px-[14px] py-[6px] text-[12px] font-semibold transition"
                :class="
                  editionFilter === filter
                    ? 'border-[#10B981]/[0.38] bg-[#10B981]/[0.16] text-[#34D399]'
                    : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA] hover:bg-[#1C1C26] hover:text-[#FAFAFA]'
                "
                @click="editionFilter = filter"
              >
                {{ t(`filters.${filter}`) }}
              </button>
            </div>

            <div class="flex items-center gap-2">
              <select
                v-model="sortMode"
                class="rounded-[8px] border border-[#262632] bg-[#14141A] px-[10px] py-[5px] text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              >
                <option value="name">{{ t('filters.sortName') }}</option>
                <option value="lastPlayed">{{ t('filters.sortLastPlayed') }}</option>
                <option value="playtime">{{ t('filters.sortPlaytime') }}</option>
              </select>

              <input
                v-model="searchQuery"
                type="search"
                :placeholder="t('filters.searchPlaceholder')"
                class="w-48 rounded-[8px] border border-[#262632] bg-[#14141A] px-[10px] py-[5px] text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none sm:w-56"
              />
            </div>
          </section>

          <!-- Collapsible Instance Groups -->
          <section class="flex flex-col gap-4">
            <div
              v-if="filteredInstances.length === 0"
              class="flex flex-col items-center justify-center rounded-[12px] border border-dashed border-[#24242F] bg-[#111116] p-10 text-center"
            >
              <div class="text-sm font-medium text-[#E4E4E7]">{{ t('empty.title') }}</div>
              <p class="mt-1 text-xs text-[#71717A]">{{ t('empty.subtitle') }}</p>
            </div>

            <div v-for="[groupName, groupList] in groupedInstances" :key="groupName" class="flex flex-col gap-2.5">
              <button
                type="button"
                class="flex items-center gap-2 text-left text-[12px] font-semibold text-[#E4E4E7] hover:text-[#FAFAFA]"
                @click="toggleGroup(groupName)"
              >
                <span class="text-[#A1A1AA]">{{ isGroupOpen(groupName) ? '⌄' : '›' }}</span>
                <span>{{ groupName }}</span>
                <span class="text-[10px] font-normal text-[#71717A]">({{ groupList.length }})</span>
                <span class="h-px flex-1 bg-[#22222B]" />
              </button>

              <div
                v-if="isGroupOpen(groupName)"
                class="grid gap-3"
                style="grid-template-columns: repeat(auto-fill, minmax(220px, 248px))"
              >
                <button
                  v-for="inst in groupList"
                  :key="inst.id"
                  type="button"
                  class="flex items-center gap-3 rounded-[12px] px-[14px] py-[12px] text-left transition"
                  :class="
                    selectedInstance?.id === inst.id
                      ? 'border-[1.5px] border-[#10B981] bg-[#121B18]'
                      : 'border border-[#24242E] bg-[#111116] hover:border-[#363646]'
                  "
                  @click="selectedId = inst.id"
                  @dblclick="handleCardDoubleClick(inst)"
                >
                  <div
                    class="flex h-[40px] w-[40px] shrink-0 items-center justify-center rounded-lg p-1"
                    :class="
                      inst.edition === 'bedrock'
                        ? 'bg-[#10B981]/[0.14]'
                        : 'bg-[#38BDF8]/[0.12]'
                    "
                  >
                    <img :src="resolveInstanceIcon(inst.iconKey)" :alt="inst.name" class="h-full w-full object-contain" />
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[12px] font-semibold text-[#FAFAFA]">{{ inst.name }}</div>
                    <div class="mt-1 flex items-center gap-1.5 text-[10px]">
                      <span
                        class="rounded px-1.5 py-[1px] font-bold"
                        :class="
                          inst.edition === 'bedrock'
                            ? 'bg-[#10B981]/[0.18] text-[#34D399]'
                            : 'bg-[#38BDF8]/[0.18] text-[#38BDF8]'
                        "
                      >
                        {{ inst.edition === 'bedrock' ? 'BE' : 'JE' }}
                      </span>
                      <span class="text-[#A1A1AA]">
                        {{ inst.edition === 'bedrock' ? 'Bedrock' : 'Java' }}
                      </span>
                    </div>
                  </div>
                </button>
              </div>
            </div>
          </section>
        </template>

        <!-- Edit Instance View (full height) -->
        <EditInstanceView
          v-else-if="activeNav === 'editInstance' && selectedInstance"
          :is-tauri="isTauri"
          :instance="selectedInstance"
          :java-list="javaList"
          :launch-state="selectedLaunchState"
          @back="activeNav = 'instances'"
          @updated="handleInstanceUpdated"
          @open-live-log="showLogModal = true"
          @quick-play="handleQuickPlay"
          @launch="handleLaunchSelected"
          @kill="handleKillSelected"
        />

        <!-- Create / Download View (full height) -->
        <CreateInstanceView
          v-else-if="activeNav === 'create'"
          :is-tauri="isTauri"
          :default-memory-mb="defaultMemoryMb"
          :existing-groups="existingGroups"
          @created="handleCreateFromView"
          @imported="handleImportedInstance"
          @cancel="activeNav = 'instances'"
          @help="showHelpModal = true"
        />

        <!-- Play Hub (full height) -->
        <PlayHubView
          v-else-if="activeNav === 'playHub'"
          :is-tauri="isTauri"
          @quick-play="handleQuickPlay"
        />

        <!-- Servers Hub (full height) -->
        <ServersHubView
          v-else-if="activeNav === 'servers'"
          :is-tauri="isTauri"
          :instances="instances"
          @join-server="handleJoinServer"
        />

        <!-- Settings & Accounts Shared View (full height) -->
        <SettingsView
          v-else-if="activeNav === 'settings' || activeNav === 'accounts'"
          :is-tauri="isTauri"
          :initial-category="activeNav === 'accounts' ? 'accounts' : settingsCategory"
          :accounts="accounts"
          :java-list="javaList"
          :saved-settings="savedSettings"
          @back="activeNav = 'instances'"
          @settings-applied="handleSettingsApplied"
          @theme-preview="handleThemePreview"
          @refresh-java="runDiscoverJava"
          @java-updated="handleJavaUpdated"
          @add-offline="handleAddOfflineFromView"
          @delete-account="handleDeleteAccount"
          @accounts-changed="refreshAccounts"
        />
      </main>

      <!-- Right Dock (instanceToolBar, 228px — shown only on Instances tab) -->
      <aside
        v-if="activeNav === 'instances'"
        class="hidden w-[228px] shrink-0 flex-col border-l border-[#22222B] bg-[#111116] p-[10px] lg:flex"
      >
        <!-- Subtle Grip Indicator -->
        <div class="mb-2 flex justify-center text-[10px] tracking-[2px] text-[#52525B]" aria-hidden="true">⋮⋮⋮</div>

        <!-- Top Instance Card (pfRightInstCard) -->
        <div
          v-if="selectedInstance"
          class="mb-2.5 flex items-center gap-2.5 rounded-[10px] border border-[#24242F] bg-[#16161D] p-[8px]"
        >
          <div
            class="flex h-[32px] w-[32px] shrink-0 items-center justify-center rounded-[8px] border border-[#2C2C3A] bg-[#1E1E28] p-1"
          >
            <img :src="resolveInstanceIcon(selectedInstance.iconKey)" :alt="selectedInstance.name" class="h-full w-full object-contain" />
          </div>
          <div class="min-w-0">
            <div class="truncate text-[11px] font-bold text-[#FAFAFA]">{{ selectedInstance.name }}</div>
            <div class="text-[10px] font-semibold text-[#34D399]">
              {{ selectedInstance.edition.toUpperCase() }}
            </div>
          </div>
        </div>
        <div v-else class="mb-2.5 rounded-[10px] border border-[#24242F] bg-[#16161D] p-3 text-[11px] text-[#71717A]">
          {{ t('dock.noneSelected') }}
        </div>

        <div class="px-1 pb-1.5 pt-1 text-[10px] font-bold tracking-wider text-[#71717A]">
          {{ t('dock.heading') }}
        </div>

        <div class="flex flex-col gap-[5px]">
          <button
            type="button"
            :disabled="!selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="activeNav = 'editInstance'"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/instance-settings.svg'); mask-image: url('/icons/ui/instance-settings.svg')" aria-hidden="true" />
            {{ t('dock.edit') }}
          </button>

          <button
            type="button"
            :disabled="!isTauri || !selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="openChangeGroupModal"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/tag.svg'); mask-image: url('/icons/ui/tag.svg')" aria-hidden="true" />
            {{ t('dock.changeGroup') }}
          </button>

          <button
            type="button"
            :disabled="!isTauri || !selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="handleOpenFolder"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/viewfolder.svg'); mask-image: url('/icons/ui/viewfolder.svg')" aria-hidden="true" />
            {{ t('dock.folder') }}
          </button>

          <button
            type="button"
            :disabled="!isTauri || !selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="handleExportSelected"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/export.svg'); mask-image: url('/icons/ui/export.svg')" aria-hidden="true" />
            {{ t('dock.export') }}
          </button>

          <button
            type="button"
            :disabled="!isTauri || !selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="openCopyModal"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/copy.svg'); mask-image: url('/icons/ui/copy.svg')" aria-hidden="true" />
            {{ t('dock.copy') }}
          </button>

          <button
            type="button"
            :disabled="!selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border px-[10px] py-[6px] text-left text-[12px] transition"
            :class="
              selectedInstance
                ? 'border-[#EF4444]/[0.28] bg-[#16161D] text-[#F87171] hover:border-[#EF4444]/50 hover:bg-[#EF4444]/[0.12]'
                : 'cursor-not-allowed border-[#1E1E28] bg-[#121218] text-[#52525B]'
            "
            @click="selectedInstance && (showDeleteModal = true)"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/delete.svg'); mask-image: url('/icons/ui/delete.svg')" aria-hidden="true" />
            {{ t('dock.delete') }}
          </button>

          <button
            type="button"
            :disabled="!isTauri || !selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-[8px] border border-[#24242F] bg-[#16161D] px-[10px] py-[6px] text-left text-[12px] text-[#E4E4E7] transition hover:border-[#3A3A4E] hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
            @click="handleCreateShortcut"
          >
            <span class="pf-ui-icon" style="-webkit-mask-image: url('/icons/ui/shortcut.svg'); mask-image: url('/icons/ui/shortcut.svg')" aria-hidden="true" />
            {{ t('dock.createShortcut') }}
          </button>
        </div>

        <!-- Bottom Playtime Footer (pfRightFooter) -->
        <div class="mt-auto flex items-center justify-between border-t border-[#22222B] pt-[6px] text-[11px]">
          <span class="text-[#71717A]">{{ t('dock.playtime') }}</span>
          <span class="font-semibold text-[#FAFAFA]">
            {{ selectedInstance ? formatDuration(selectedInstance.totalPlaytimeSecs) : '0s' }}
          </span>
        </div>
      </aside>
    </div>

    <!-- Stats Modal -->
    <div
      v-if="showStatsModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showStatsModal = false"
    >
      <div class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5">
        <h3 class="mb-3 text-base font-semibold text-[#FAFAFA]">{{ t('stats.title') }}</h3>
        <div class="space-y-2 text-xs">
          <div class="flex justify-between">
            <span class="text-[#A1A1AA]">{{ t('stats.total') }}</span>
            <span class="font-semibold text-[#34D399]">{{ formatDuration(playtimeStats?.totalSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-[#A1A1AA]">{{ t('stats.java') }}</span>
            <span class="text-[#FAFAFA]">{{ formatDuration(playtimeStats?.javaSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-[#A1A1AA]">{{ t('stats.bedrock') }}</span>
            <span class="text-[#FAFAFA]">{{ formatDuration(playtimeStats?.bedrockSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-[#A1A1AA]">{{ t('stats.instances') }}</span>
            <span class="text-[#FAFAFA]">{{ playtimeStats?.instanceCount ?? instances.length }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-[#A1A1AA]">{{ t('stats.mostPlayed') }}</span>
            <span class="truncate pl-4 text-[#FAFAFA]">{{ playtimeStats?.mostPlayedName ?? t('stats.none') }}</span>
          </div>
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-[8px] border border-[#2A2A38] bg-[#181822] py-1.5 text-xs font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="showStatsModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>

    <!-- Co-op Modal -->
    <div
      v-if="showCoopModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showCoopModal = false"
    >
      <div class="w-full max-w-md rounded-[16px] border border-[#262634] bg-[#14141A] p-5">
        <h3 class="text-base font-semibold text-[#FAFAFA]">{{ t('coop.title') }}</h3>
        <p class="mt-1 text-xs text-[#A1A1AA]">{{ t('coop.subtitle') }}</p>
        <div v-if="coopError" class="mt-2 rounded border border-rose-500/40 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-200">
          {{ coopError }}
        </div>
        <div v-if="selectedInstance?.edition === 'java'" class="mt-3 flex items-center justify-between rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 text-xs">
          <span :class="coopE4mcInstalled ? 'text-[#34D399]' : 'text-amber-300'">
            {{ coopE4mcInstalled ? 'e4mc mod installed' : 'e4mc mod not detected' }}
          </span>
          <button
            v-if="coopE4mcInstalled === false"
            type="button"
            :disabled="installingE4mc"
            class="rounded bg-[#10B981] px-2.5 py-1 text-[11px] font-bold text-[#022C22] disabled:opacity-40"
            @click="handleInstallE4mc"
          >
            {{ installingE4mc ? 'Installing...' : 'Install e4mc' }}
          </button>
        </div>
        <form class="mt-3 flex gap-2" @submit.prevent="handleScanCoop">
          <input
            v-model="coopLogPath"
            :placeholder="t('coop.placeholder')"
            class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-xs text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
          />
          <button
            type="submit"
            :disabled="!isTauri || scanningCoop"
            class="rounded-[8px] bg-[#10B981] px-3 py-1.5 text-xs font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
          >
            {{ scanningCoop ? '...' : t('coop.scan') }}
          </button>
        </form>
        <div v-if="coopSearched" class="mt-3 rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 text-xs">
          <template v-if="coopFoundLink">
            <div class="text-[#A1A1AA]">{{ t('coop.found') }}</div>
            <div class="font-mono font-semibold text-[#34D399]">{{ coopFoundLink }}</div>
          </template>
          <div v-else class="text-[#A1A1AA]">{{ t('coop.notFound') }}</div>
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-[8px] border border-[#2A2A38] bg-[#181822] py-1.5 text-xs font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="showCoopModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>

    <!-- Change Group Modal -->
    <div
      v-if="showGroupModal && selectedInstance"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showGroupModal = false"
    >
      <form class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5" @submit.prevent="submitChangeGroup">
        <h3 class="mb-3 text-base font-semibold text-[#FAFAFA]">Change Group</h3>
        <input
          v-model="groupInput"
          list="pf-dock-groups"
          placeholder="Group name (empty for Ungrouped)"
          class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
        <datalist id="pf-dock-groups">
          <option v-for="g in existingGroups" :key="g" :value="g" />
        </datalist>
        <div class="mt-4 flex justify-end gap-2">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-xs text-[#FAFAFA]" @click="showGroupModal = false">
            Cancel
          </button>
          <button type="submit" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22]">
            Save
          </button>
        </div>
      </form>
    </div>

    <!-- Copy Instance Modal -->
    <div
      v-if="showCopyModal && selectedInstance"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showCopyModal = false"
    >
      <form class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5" @submit.prevent="submitCopyInstance">
        <h3 class="mb-3 text-base font-semibold text-[#FAFAFA]">Copy Instance</h3>
        <input
          v-model="copyNameInput"
          required
          placeholder="New instance name"
          class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
        <div class="mt-4 flex justify-end gap-2">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-xs text-[#FAFAFA]" @click="showCopyModal = false">
            Cancel
          </button>
          <button type="submit" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22]">
            Copy
          </button>
        </div>
      </form>
    </div>

    <!-- Delete Confirmation Modal -->
    <div
      v-if="showDeleteModal && selectedInstance"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showDeleteModal = false"
    >
      <div class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-xs">
        <h3 class="text-base font-semibold text-[#FAFAFA]">Delete Instance?</h3>
        <p class="mt-2 text-[#A1A1AA]">
          This permanently removes <span class="font-semibold text-[#FAFAFA]">{{ selectedInstance.name }}</span> and its folder from disk.
        </p>
        <div class="mt-4 flex justify-end gap-2">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]" @click="showDeleteModal = false">
            Cancel
          </button>
          <button
            type="button"
            class="rounded-[8px] bg-rose-500 px-4 py-1.5 font-bold text-white hover:bg-rose-600"
            @click="handleDeleteInstance(selectedInstance.id)"
          >
            Delete
          </button>
        </div>
      </div>
    </div>

    <!-- Live Log / Crash Diagnostics Modal -->
    <div
      v-if="showLogModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      @click.self="showLogModal = false"
    >
      <div class="flex h-[75vh] w-full max-w-3xl flex-col rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-xs">
        <div class="mb-3 flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <h3 class="text-base font-semibold text-[#FAFAFA]">
              Game Log — {{ selectedInstance?.name ?? 'Instance' }}
            </h3>
            <span
              v-if="selectedCrash"
              class="rounded bg-rose-500/20 px-2 py-0.5 text-[10px] font-semibold text-rose-300"
            >
              Exit {{ selectedCrash.exitCode ?? '?' }}
            </span>
          </div>
          <div class="flex items-center gap-2">
            <button
              type="button"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[#FAFAFA]"
              @click="copySelectedLogs"
            >
              Copy
            </button>
            <button
              type="button"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[#FAFAFA]"
              @click="clearSelectedLogs"
            >
              Clear
            </button>
            <button
              type="button"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[#FAFAFA]"
              @click="showLogModal = false"
            >
              Close
            </button>
          </div>
        </div>

        <div
          v-if="selectedCrash"
          class="mb-3 rounded-[10px] border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-rose-200"
        >
          <div class="font-semibold">{{ selectedCrash.message || 'Game exited unexpectedly.' }}</div>
          <div v-if="selectedCrash.diagnosis" class="mt-1 text-[11px] text-rose-100">
            Diagnosis: {{ formatDiagnosis(selectedCrash.diagnosis) }}
          </div>
        </div>

        <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 font-mono text-[11px] text-[#D4D4D8]">
          <div v-if="selectedLogs.length === 0" class="text-[#71717A]">
            No log lines captured yet. Launch this Java instance to stream logs.
          </div>
          <div v-for="(line, idx) in selectedLogs" :key="idx" class="whitespace-pre-wrap break-all">
            {{ line }}
          </div>
        </div>
      </div>
    </div>

    <!-- Help / Info & News Modal -->
    <div
      v-if="showHelpModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showHelpModal = false"
    >
      <div class="w-full max-w-lg rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-xs">
        <h3 class="text-base font-semibold text-[#FAFAFA]">{{ t('help.title') }}</h3>
        <p class="mt-2 text-[#A1A1AA]">{{ t('help.body') }}</p>
        <div v-if="launcherInfo" class="mt-3 rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 font-mono text-[11px] text-[#E4E4E7]">
          v{{ launcherInfo.version }} · {{ launcherInfo.os }}/{{ launcherInfo.arch }}
        </div>
        <div v-if="bedrockStatus" class="mt-2 rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 text-[11px]">
          <span class="font-semibold" :class="bedrockStatus.available ? 'text-[#34D399]' : 'text-amber-300'">
            Bedrock ({{ bedrockStatus.backend }}):
          </span>
          <span class="ml-1 text-[#A1A1AA]">{{ bedrockStatus.detail }}</span>
        </div>
        <div class="mt-3">
          <div class="mb-1.5 font-semibold text-[#E4E4E7]">Release News</div>
          <div v-if="loadingNews" class="text-[#71717A]">Loading release notes...</div>
          <div v-else-if="newsEntries.length === 0" class="text-[#71717A]">No release feed available offline.</div>
          <div v-else class="max-h-40 space-y-2 overflow-y-auto pr-1">
            <div v-for="n in newsEntries" :key="n.tag" class="rounded border border-[#24242F] bg-[#111116] p-2">
              <div class="flex justify-between gap-2">
                <span class="font-semibold text-[#34D399]">{{ n.title }}</span>
                <span class="text-[10px] text-[#71717A]">{{ n.publishedAt }}</span>
              </div>
              <p class="mt-0.5 line-clamp-2 text-[11px] text-[#A1A1AA]">{{ n.summary }}</p>
            </div>
          </div>
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-[8px] border border-[#2A2A38] bg-[#181822] py-1.5 text-xs font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="showHelpModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>
  </div>
</template>
