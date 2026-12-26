<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { INSTANCE_ICON_KEYS, resolveInstanceIcon } from '../icons'

export interface InstanceRecord {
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

export interface DiscoveredJava {
  path: string
  version: string
  arch: string
}

interface ContentItem {
  fileName: string
  displayName: string
  enabled: boolean
  isDir: boolean
  sizeBytes: number
  modifiedSecs: number | null
}

interface LoaderVersionEntry {
  version: string
  stable: boolean
}

interface ModBisectState {
  originalEnabled: string[]
  pinned: string[]
  suspects: string[]
  activeBatch: string[]
  step: number
  outcome: 'inProgress' | 'noSuspectFound' | { foundSuspect: string }
}

const props = defineProps<{
  isTauri: boolean
  instance: InstanceRecord
  javaList: DiscoveredJava[]
}>()

const emit = defineEmits<{
  (e: 'back'): void
  (e: 'updated', inst: InstanceRecord): void
  (e: 'open-live-log'): void
  (e: 'quick-play', payload: { instanceId: string; target: { multiplayer: string } }): void
}>()

type TabId =
  | 'version'
  | 'mods'
  | 'resourcepacks'
  | 'shaderpacks'
  | 'datapacks'
  | 'saves'
  | 'screenshots'
  | 'servers'
  | 'settings'
  | 'notes'
  | 'logs'

const tabs: { id: TabId; label: string }[] = [
  { id: 'version', label: 'Version' },
  { id: 'mods', label: 'Mods' },
  { id: 'resourcepacks', label: 'Resource Packs' },
  { id: 'shaderpacks', label: 'Shader Packs' },
  { id: 'datapacks', label: 'Data Packs' },
  { id: 'saves', label: 'Worlds' },
  { id: 'screenshots', label: 'Screenshots' },
  { id: 'servers', label: 'Servers' },
  { id: 'settings', label: 'Settings' },
  { id: 'notes', label: 'Notes' },
  { id: 'logs', label: 'Logs' },
]

const activeTab = ref<TabId>('version')
const errorMsg = ref<string | null>(null)
const noticeMsg = ref<string | null>(null)
const saving = ref(false)

// Editable metadata fields
const editName = ref('')
const editGameVersion = ref('')
const editLoader = ref('vanilla')
const editLoaderVersion = ref('')
const editMemoryMb = ref(4096)
const editJavaPath = ref('')
const editGroup = ref('')
const editNotes = ref('')
const editIconKey = ref('grass')
const showEditIconPicker = ref(false)

watch(
  () => props.instance,
  (inst) => {
    editName.value = inst.name
    editGameVersion.value = inst.gameVersion
    editLoader.value = inst.loader || 'vanilla'
    editLoaderVersion.value = inst.loaderVersion ?? ''
    editMemoryMb.value = inst.memoryMb || 4096
    editJavaPath.value = inst.javaPath ?? ''
    editGroup.value = inst.groupName ?? ''
    editNotes.value = inst.notes ?? ''
    editIconKey.value = inst.iconKey || 'grass'
  },
  { immediate: true },
)

// Loader versions & Mojang MC version list state
const loaderVersions = ref<LoaderVersionEntry[]>([])
const loadingLoaderVersions = ref(false)
const mcVersionOptions = ref<string[]>([])
const loadingMcVersions = ref(false)

async function refreshMcVersionOptions() {
  if (!props.isTauri) return
  loadingMcVersions.value = true
  try {
    const list = await invoke<{ id: string }[]>('fetch_mojang_versions', { includeSnapshots: true, forceRefresh: true })
    mcVersionOptions.value = list.map((r) => r.id)
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingMcVersions.value = false
  }
}

async function refreshLoaderVersions() {
  if (!props.isTauri) return
  if (editLoader.value !== 'fabric' && editLoader.value !== 'quilt') {
    loaderVersions.value = []
    return
  }
  loadingLoaderVersions.value = true
  errorMsg.value = null
  try {
    loaderVersions.value = await invoke<LoaderVersionEntry[]>('fetch_loader_versions', {
      loader: editLoader.value,
      mcVersion: editGameVersion.value.trim(),
    })
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingLoaderVersions.value = false
  }
}

watch(editLoader, () => {
  if (editLoader.value === 'fabric' || editLoader.value === 'quilt') {
    void refreshLoaderVersions()
  } else {
    loaderVersions.value = []
  }
})

// Content state
const contentItems = ref<ContentItem[]>([])
const contentSearch = ref('')
const loadingContent = ref(false)

const filteredItems = computed(() => {
  const q = contentSearch.value.trim().toLowerCase()
  if (!q) return contentItems.value
  return contentItems.value.filter((i) => i.displayName.toLowerCase().includes(q))
})

const isContentTab = computed(() =>
  ['mods', 'resourcepacks', 'shaderpacks', 'datapacks', 'saves', 'screenshots'].includes(activeTab.value),
)
const isToggleableTab = computed(() =>
  ['mods', 'resourcepacks', 'shaderpacks', 'datapacks'].includes(activeTab.value),
)

async function loadContent(cat: TabId) {
  if (!props.isTauri) return
  loadingContent.value = true
  errorMsg.value = null
  try {
    contentItems.value = await invoke<ContentItem[]>('list_instance_content', {
      id: props.instance.id,
      category: cat,
    })
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingContent.value = false
  }
}

async function toggleItem(item: ContentItem) {
  if (!props.isTauri) return
  errorMsg.value = null
  try {
    await invoke('toggle_instance_content', {
      id: props.instance.id,
      category: activeTab.value,
      fileName: item.fileName,
    })
    await loadContent(activeTab.value)
  } catch (e) {
    errorMsg.value = String(e)
  }
}

const confirmDeleteFile = ref<string | null>(null)

async function deleteItem(item: ContentItem) {
  if (!props.isTauri) return
  if (confirmDeleteFile.value !== item.fileName) {
    confirmDeleteFile.value = item.fileName
    return
  }
  confirmDeleteFile.value = null
  errorMsg.value = null
  try {
    await invoke('delete_instance_content', {
      id: props.instance.id,
      category: activeTab.value,
      fileName: item.fileName,
    })
    await loadContent(activeTab.value)
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function addLocalContentFile() {
  if (!props.isTauri || !isToggleableTab.value) return
  errorMsg.value = null
  noticeMsg.value = null
  try {
    const picked = await invoke<string | null>('pick_local_file', {
      filterExt: activeTab.value === 'mods' ? 'jar' : 'zip',
    })
    if (!picked) return
    const added = await invoke<string>('add_instance_content_file', {
      id: props.instance.id,
      category: activeTab.value,
      srcPath: picked,
    })
    noticeMsg.value = `Added ${added} to ${activeTab.value}/.`
    await loadContent(activeTab.value)
  } catch (e) {
    errorMsg.value = String(e)
  }
}

// Modrinth update checking & rollback state
interface ModUpdateCandidate {
  fileName: string
  currentSha1: string
  versionId: string
  versionNumber: string
  projectId: string
}

const modUpdates = ref<ModUpdateCandidate[]>([])
const checkingUpdates = ref(false)
const applyingUpdates = ref(false)
const hasRollback = ref(false)

async function refreshRollbackFlag() {
  if (!props.isTauri) return
  try {
    hasRollback.value = await invoke<boolean>('has_instance_mods_rollback', { id: props.instance.id })
  } catch {
    hasRollback.value = false
  }
}

async function checkModUpdates() {
  if (!props.isTauri) return
  checkingUpdates.value = true
  errorMsg.value = null
  noticeMsg.value = null
  try {
    const found = await invoke<ModUpdateCandidate[]>('check_instance_mod_updates', {
      id: props.instance.id,
    })
    modUpdates.value = found
    noticeMsg.value = found.length === 0 ? 'All Modrinth mods are up to date.' : `Found ${found.length} update(s).`
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    checkingUpdates.value = false
  }
}

async function applyUpdates(targets: ModUpdateCandidate[]) {
  if (!props.isTauri || targets.length === 0) return
  applyingUpdates.value = true
  errorMsg.value = null
  noticeMsg.value = null
  try {
    const installed = await invoke<string[]>('apply_instance_mod_updates', {
      id: props.instance.id,
      updates: targets.map((t) => ({ oldFileName: t.fileName, versionId: t.versionId })),
    })
    const doneSet = new Set(targets.map((t) => t.fileName))
    modUpdates.value = modUpdates.value.filter((u) => !doneSet.has(u.fileName))
    noticeMsg.value = `Updated ${installed.length} mod file(s). Snapshot saved for rollback.`
    await Promise.all([loadContent('mods'), refreshRollbackFlag()])
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    applyingUpdates.value = false
  }
}

async function restoreModsRollback() {
  if (!props.isTauri) return
  errorMsg.value = null
  noticeMsg.value = null
  try {
    await invoke('restore_instance_mods_rollback', { id: props.instance.id })
    noticeMsg.value = 'Restored mods/ from last update snapshot.'
    await Promise.all([loadContent('mods'), refreshRollbackFlag()])
  } catch (e) {
    errorMsg.value = String(e)
  }
}

// Instance Servers (servers.dat) state
interface InstanceServerEntry {
  name: string
  ip: string
}

const instanceServers = ref<InstanceServerEntry[]>([])
const loadingServers = ref(false)
const newServerName = ref('')
const newServerIp = ref('')
const confirmDeleteServerIdx = ref<number | null>(null)

async function loadInstanceServers() {
  if (!props.isTauri) return
  loadingServers.value = true
  errorMsg.value = null
  try {
    instanceServers.value = await invoke<InstanceServerEntry[]>('list_instance_servers', {
      id: props.instance.id,
    })
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingServers.value = false
  }
}

async function addInstanceServer() {
  const ip = newServerIp.value.trim()
  if (!props.isTauri || !ip) return
  const next = [...instanceServers.value, { name: newServerName.value.trim() || ip, ip }]
  errorMsg.value = null
  try {
    await invoke('save_instance_servers', { id: props.instance.id, entries: next })
    instanceServers.value = next
    newServerName.value = ''
    newServerIp.value = ''
    noticeMsg.value = `Saved ${ip} to servers.dat.`
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function removeInstanceServer(idx: number) {
  if (!props.isTauri) return
  if (confirmDeleteServerIdx.value !== idx) {
    confirmDeleteServerIdx.value = idx
    return
  }
  confirmDeleteServerIdx.value = null
  const next = instanceServers.value.filter((_, i) => i !== idx)
  errorMsg.value = null
  try {
    await invoke('save_instance_servers', { id: props.instance.id, entries: next })
    instanceServers.value = next
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function openSubfolder(sub?: string) {
  if (!props.isTauri) return
  errorMsg.value = null
  try {
    await invoke('open_instance_folder', {
      id: props.instance.id,
      subfolder: sub ?? null,
    })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

// Mod Bisect state
const bisectState = ref<ModBisectState | null>(null)
const bisectPinned = ref<Record<string, boolean>>({})
const showBisectPanel = ref(false)

const bisectSuspectName = computed(() => {
  const o = bisectState.value?.outcome
  return o && typeof o === 'object' && 'foundSuspect' in o ? o.foundSuspect : null
})

async function refreshBisectStatus() {
  if (!props.isTauri) return
  try {
    bisectState.value = await invoke<ModBisectState | null>('bisect_instance_status', {
      id: props.instance.id,
    })
    if (bisectState.value) showBisectPanel.value = true
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function startBisect() {
  if (!props.isTauri) return
  errorMsg.value = null
  noticeMsg.value = null
  const pinned = Object.entries(bisectPinned.value)
    .filter(([, checked]) => checked)
    .map(([name]) => name)
  try {
    bisectState.value = await invoke<ModBisectState>('bisect_instance_start', {
      id: props.instance.id,
      pinned,
    })
    noticeMsg.value = 'Mod Bisect started. Launch the instance and report Crashed / Working.'
    await loadContent('mods')
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function stepBisect(crashed: boolean) {
  if (!props.isTauri) return
  errorMsg.value = null
  try {
    bisectState.value = await invoke<ModBisectState>('bisect_instance_step', {
      id: props.instance.id,
      crashed,
    })
    await loadContent('mods')
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function restoreBisect() {
  if (!props.isTauri) return
  errorMsg.value = null
  try {
    await invoke('bisect_instance_restore', { id: props.instance.id })
    bisectState.value = null
    noticeMsg.value = 'Restored all original enabled mods.'
    await loadContent('mods')
  } catch (e) {
    errorMsg.value = String(e)
  }
}

// Logs state
const logTail = ref('')
const loadingLogs = ref(false)

async function loadLogTail() {
  if (!props.isTauri) return
  loadingLogs.value = true
  errorMsg.value = null
  try {
    logTail.value = await invoke<string>('read_instance_log', { id: props.instance.id })
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingLogs.value = false
  }
}

// Modrinth inline installer & CurseForge fingerprint identifier
interface ModrinthHit {
  project_id: string
  title: string
  description: string
  downloads: number
  icon_url?: string | null
  author?: string | null
}
interface ModrinthVer {
  id: string
  version_number: string
  version_type: string
}
interface CfMatch {
  fileName: string
  modId: number
  displayName: string
}

const showModrinthDrawer = ref(false)
const mrQuery = ref('')
const mrSort = ref<'downloads' | 'relevance' | 'follows' | 'newest' | 'updated'>('downloads')
const mrResults = ref<ModrinthHit[]>([])
const mrSelected = ref<ModrinthHit | null>(null)
const mrVersions = ref<ModrinthVer[]>([])
const mrInstallDeps = ref(true)
const mrBusy = ref(false)
const cfMatches = ref<CfMatch[]>([])
let mrDebounce: number | null = null

onBeforeUnmount(() => {
  if (mrDebounce !== null) window.clearTimeout(mrDebounce)
})

function mrProjectTypeForTab(tab: TabId): string {
  if (tab === 'resourcepacks') return 'resourcepack'
  if (tab === 'shaderpacks') return 'shader'
  if (tab === 'datapacks') return 'datapack'
  return 'mod'
}

watch(showModrinthDrawer, (open) => {
  if (open && props.isTauri && mrResults.value.length === 0) {
    void runMrSearch()
  }
})

watch([mrQuery, mrSort], () => {
  if (!showModrinthDrawer.value || !props.isTauri) return
  if (mrDebounce !== null) window.clearTimeout(mrDebounce)
  mrDebounce = window.setTimeout(() => {
    void runMrSearch()
  }, 350)
})

async function runMrSearch() {
  if (!props.isTauri) return
  mrBusy.value = true
  mrSelected.value = null
  mrVersions.value = []
  errorMsg.value = null
  try {
    mrResults.value = await invoke<ModrinthHit[]>('search_modrinth', {
      query: mrQuery.value.trim(),
      projectType: mrProjectTypeForTab(activeTab.value),
      loader: activeTab.value === 'mods' ? props.instance.loader : null,
      gameVersion: props.instance.gameVersion,
      index: mrSort.value,
      limit: 18,
    })
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    mrBusy.value = false
  }
}

async function pickMrProject(hit: ModrinthHit) {
  mrSelected.value = hit
  mrVersions.value = []
  errorMsg.value = null
  try {
    mrVersions.value = await invoke<ModrinthVer[]>('list_modrinth_versions', {
      projectId: hit.project_id,
      loader: activeTab.value === 'mods' ? props.instance.loader : null,
      gameVersion: props.instance.gameVersion,
    })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function installMrVersion(versionId: string) {
  if (!props.isTauri) return
  mrBusy.value = true
  errorMsg.value = null
  noticeMsg.value = null
  try {
    const files = await invoke<string[]>('install_modrinth_content', {
      payload: {
        instanceId: props.instance.id,
        category: activeTab.value,
        versionId,
        installDeps: activeTab.value === 'mods' && mrInstallDeps.value,
      },
    })
    noticeMsg.value = `Installed ${files.join(', ')}.`
    await loadContent(activeTab.value)
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    mrBusy.value = false
  }
}

async function identifyCfMods() {
  if (!props.isTauri) return
  errorMsg.value = null
  noticeMsg.value = null
  try {
    cfMatches.value = await invoke<CfMatch[]>('curseforge_identify_mods', {
      instanceId: props.instance.id,
    })
    noticeMsg.value = `Matched ${cfMatches.value.length} mod(s) via CurseForge fingerprint.`
  } catch (e) {
    errorMsg.value = String(e)
  }
}

watch(
  activeTab,
  (tab) => {
    contentSearch.value = ''
    showModrinthDrawer.value = false
    mrResults.value = []
    cfMatches.value = []
    confirmDeleteFile.value = null
    confirmDeleteServerIdx.value = null
    if (isContentTab.value) {
      void loadContent(tab)
      if (tab === 'mods') {
        void refreshBisectStatus()
        void refreshRollbackFlag()
      }
    } else if (tab === 'servers') {
      void loadInstanceServers()
    } else if (tab === 'logs') {
      void loadLogTail()
    } else if (tab === 'version' && (editLoader.value === 'fabric' || editLoader.value === 'quilt')) {
      void refreshLoaderVersions()
    }
  },
  { immediate: true },
)

async function saveChanges() {
  if (!props.isTauri) return
  saving.value = true
  errorMsg.value = null
  noticeMsg.value = null
  try {
    const updated = await invoke<InstanceRecord>('update_instance', {
      payload: {
        id: props.instance.id,
        name: editName.value,
        gameVersion: editGameVersion.value,
        loader: editLoader.value,
        loaderVersion: editLoaderVersion.value || null,
        javaPath: editJavaPath.value || null,
        memoryMb: Number(editMemoryMb.value) || 4096,
        groupName: editGroup.value,
        notes: editNotes.value,
        iconKey: editIconKey.value,
      },
    })
    emit('updated', updated)
    noticeMsg.value = 'Saved instance changes.'
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    saving.value = false
  }
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- Header -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="min-w-0">
        <h2 class="truncate text-[18px] font-extrabold tracking-tight text-[#FAFAFA]">
          Edit Instance — {{ instance.name }}
        </h2>
        <div class="text-[11px] text-[#71717A]">
          {{ instance.edition.toUpperCase() }} · Minecraft {{ instance.gameVersion }} · {{ instance.loader }}
          <span v-if="instance.loaderVersion">({{ instance.loaderVersion }})</span>
        </div>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="emit('back')"
        >
          Back
        </button>
        <button
          type="button"
          :disabled="!isTauri || saving"
          class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] hover:bg-[#34D399] disabled:opacity-40"
          @click="saveChanges"
        >
          {{ saving ? 'Saving...' : 'Save Changes' }}
        </button>
      </div>
    </div>

    <div
      v-if="errorMsg"
      class="flex items-center justify-between rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
    >
      <span>{{ errorMsg }}</span>
      <button type="button" @click="errorMsg = null">×</button>
    </div>
    <div
      v-if="noticeMsg"
      class="flex items-center justify-between rounded-lg border border-[#10B981]/35 bg-[#10B981]/10 px-3 py-2 text-xs text-[#34D399]"
    >
      <span>{{ noticeMsg }}</span>
      <button type="button" @click="noticeMsg = null">×</button>
    </div>

    <!-- 2-Column Split -->
    <div class="flex min-h-0 flex-1 gap-3">
      <aside class="flex w-[172px] shrink-0 flex-col gap-0.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          class="flex items-center gap-2 rounded-[7px] px-2.5 py-[7px] text-left text-[12px] transition"
          :class="
            activeTab === tab.id
              ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]'
              : 'text-[#D4D4D8] hover:bg-[#181822] hover:text-[#FAFAFA]'
          "
          @click="activeTab = tab.id"
        >
          <span class="h-2 w-2 shrink-0 rounded-full" :class="activeTab === tab.id ? 'bg-[#34D399]' : 'bg-[#3A3A4A]'" />
          <span class="truncate">{{ tab.label }}</span>
        </button>
      </aside>

      <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
        <!-- Version / Loader Tab -->
        <div v-if="activeTab === 'version'" class="max-w-xl space-y-4">
          <div class="grid grid-cols-[120px_1fr] items-center gap-3">
            <label class="text-[#A1A1AA]">Minecraft Version</label>
            <div class="flex gap-2">
              <input
                v-model="editGameVersion"
                list="pf-mc-versions"
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
              <datalist id="pf-mc-versions">
                <option v-for="v in mcVersionOptions" :key="v" :value="v" />
              </datalist>
              <button
                type="button"
                :disabled="loadingMcVersions"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA]"
                @click="refreshMcVersionOptions"
              >
                {{ loadingMcVersions ? '...' : 'Fetch List' }}
              </button>
            </div>
            <label class="text-[#A1A1AA]">Mod Loader</label>
            <select
              v-model="editLoader"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            >
              <option value="vanilla">Vanilla</option>
              <option value="fabric">Fabric</option>
              <option value="quilt">Quilt</option>
              <option value="forge">Forge (installer coming later)</option>
              <option value="neoforge">NeoForge (installer coming later)</option>
              <option value="liteloader">LiteLoader (installer coming later)</option>
            </select>
            <label v-if="editLoader === 'fabric' || editLoader === 'quilt'" class="text-[#A1A1AA]">Loader Version</label>
            <div v-if="editLoader === 'fabric' || editLoader === 'quilt'" class="flex gap-2">
              <select
                v-model="editLoaderVersion"
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              >
                <option value="">Latest stable (auto)</option>
                <option v-for="lv in loaderVersions" :key="lv.version" :value="lv.version">
                  {{ lv.version }}{{ lv.stable ? ' (stable)' : '' }}
                </option>
              </select>
              <button
                type="button"
                :disabled="loadingLoaderVersions"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA]"
                @click="refreshLoaderVersions"
              >
                {{ loadingLoaderVersions ? '...' : 'Refresh' }}
              </button>
            </div>
          </div>
          <p class="text-[11px] text-[#71717A]">
            Fabric and Quilt resolve official Maven libraries automatically on Launch.
          </p>
        </div>

        <!-- Content Tabs (Mods, Packs, Worlds, Screenshots) -->
        <div v-else-if="isContentTab" class="flex h-full min-h-0 flex-col gap-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <input
              v-model="contentSearch"
              :placeholder="`Filter ${activeTab}...`"
              class="w-60 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <div class="flex flex-wrap items-center gap-2">
              <button
                v-if="isToggleableTab"
                type="button"
                class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/[0.12] px-3 py-1.5 font-semibold text-[#34D399]"
                @click="showModrinthDrawer = !showModrinthDrawer"
              >
                + Modrinth
              </button>
              <button
                v-if="isToggleableTab"
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="addLocalContentFile"
              >
                + Add File...
              </button>
              <button
                v-if="activeTab === 'mods'"
                type="button"
                :disabled="checkingUpdates"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40"
                @click="checkModUpdates"
              >
                {{ checkingUpdates ? 'Checking...' : 'Check Updates' }}
              </button>
              <button
                v-if="activeTab === 'mods' && hasRollback"
                type="button"
                :disabled="applyingUpdates"
                class="rounded-[8px] border border-amber-400/35 bg-amber-400/10 px-3 py-1.5 text-amber-200"
                @click="restoreModsRollback"
              >
                Rollback Update
              </button>
              <button
                v-if="activeTab === 'mods'"
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="openSubfolder('config')"
              >
                View Configs
              </button>
              <button
                v-if="activeTab === 'mods'"
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="identifyCfMods"
              >
                Identify (CF)
              </button>
              <button
                v-if="activeTab === 'mods'"
                type="button"
                class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/[0.12] px-3 py-1.5 font-semibold text-[#34D399]"
                @click="showBisectPanel = !showBisectPanel"
              >
                {{ bisectState ? 'Mod Bisect (Active)' : 'Mod Bisect' }}
              </button>
              <button
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="openSubfolder(activeTab)"
              >
                Open Folder
              </button>
              <button
                type="button"
                :disabled="loadingContent"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="loadContent(activeTab)"
              >
                Refresh
              </button>
            </div>
          </div>

          <!-- Modrinth Inline Install Drawer -->
          <div
            v-if="showModrinthDrawer && isToggleableTab"
            class="space-y-2 rounded-[10px] border border-[#10B981]/30 bg-[#0F1714] p-3 text-[11px]"
          >
            <form class="flex flex-wrap items-center gap-2" @submit.prevent="runMrSearch">
              <input
                v-model="mrQuery"
                :placeholder="`Search Modrinth ${mrProjectTypeForTab(activeTab)}s for MC ${instance.gameVersion}...`"
                class="min-w-[200px] flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
              <select
                v-model="mrSort"
                class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-2 py-1 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              >
                <option value="downloads">Downloads</option>
                <option value="relevance">Relevance</option>
                <option value="follows">Follows</option>
                <option value="updated">Updated</option>
                <option value="newest">Newest</option>
              </select>
              <label v-if="activeTab === 'mods'" class="flex items-center gap-1.5 text-[#D4D4D8]">
                <input v-model="mrInstallDeps" type="checkbox" class="accent-[#10B981]" />
                Install deps
              </label>
              <button
                type="submit"
                :disabled="mrBusy"
                class="rounded-[8px] bg-[#10B981] px-3 py-1 font-bold text-[#022C22] disabled:opacity-40"
              >
                {{ mrBusy ? '...' : 'Search' }}
              </button>
            </form>
            <div v-if="mrResults.length > 0" class="flex max-h-48 gap-2 overflow-hidden">
              <div class="flex-1 space-y-1 overflow-y-auto pr-1">
                <button
                  v-for="hit in mrResults"
                  :key="hit.project_id"
                  type="button"
                  class="flex w-full items-center gap-2 rounded border px-2 py-1 text-left"
                  :class="mrSelected?.project_id === hit.project_id ? 'border-[#10B981] bg-[#121B18]' : 'border-[#24242F] bg-[#16161D]'"
                  @click="pickMrProject(hit)"
                >
                  <img
                    v-if="hit.icon_url && hit.icon_url.startsWith('https://cdn.modrinth.com/')"
                    :src="hit.icon_url"
                    alt=""
                    class="h-6 w-6 shrink-0 rounded border border-[#2A2A35] object-cover"
                  />
                  <span class="min-w-0 flex-1 truncate font-semibold text-[#34D399]">{{ hit.title }}</span>
                  <span class="shrink-0 text-[#71717A]">{{ hit.downloads.toLocaleString() }} dl</span>
                </button>
              </div>
              <div v-if="mrSelected" class="w-52 shrink-0 space-y-1 overflow-y-auto rounded border border-[#24242F] bg-[#0B0B0F] p-2">
                <div class="truncate font-semibold text-[#FAFAFA]">{{ mrSelected.title }}</div>
                <div v-if="mrVersions.length === 0" class="text-[#71717A]">No matching version.</div>
                <button
                  v-for="v in mrVersions.slice(0, 8)"
                  :key="v.id"
                  type="button"
                  :disabled="mrBusy"
                  class="flex w-full items-center justify-between rounded bg-[#181822] px-2 py-1 text-[#FAFAFA] hover:bg-[#10B981] hover:text-[#022C22]"
                  @click="installMrVersion(v.id)"
                >
                  <span class="truncate font-mono">{{ v.version_number }}</span>
                  <span>Install</span>
                </button>
              </div>
            </div>
          </div>

          <!-- Modrinth Updates Banner -->
          <div
            v-if="activeTab === 'mods' && modUpdates.length > 0"
            class="space-y-1.5 rounded-[10px] border border-[#10B981]/35 bg-[#101815] p-3 text-[11px]"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="font-semibold text-[#34D399]">{{ modUpdates.length }} mod update(s) available on Modrinth</span>
              <button
                type="button"
                :disabled="applyingUpdates"
                class="rounded bg-[#10B981] px-3 py-1 font-bold text-[#022C22] disabled:opacity-40"
                @click="applyUpdates(modUpdates)"
              >
                {{ applyingUpdates ? 'Updating...' : 'Update All' }}
              </button>
            </div>
            <div class="max-h-28 space-y-1 overflow-y-auto">
              <div
                v-for="u in modUpdates"
                :key="u.fileName"
                class="flex items-center justify-between gap-2 rounded border border-[#24242F] bg-[#0E0E13] px-2 py-1"
              >
                <span class="truncate font-mono text-[#E4E4E7]">{{ u.fileName }} → {{ u.versionNumber }}</span>
                <button
                  type="button"
                  :disabled="applyingUpdates"
                  class="shrink-0 rounded bg-[#181822] px-2 py-0.5 text-[#34D399] hover:bg-[#10B981] hover:text-[#022C22]"
                  @click="applyUpdates([u])"
                >
                  Update
                </button>
              </div>
            </div>
          </div>

          <!-- CurseForge Fingerprint Results -->
          <div
            v-if="activeTab === 'mods' && cfMatches.length > 0"
            class="max-h-28 overflow-y-auto rounded-[10px] border border-[#24242F] bg-[#14141A] p-2 text-[11px]"
          >
            <div v-for="m in cfMatches" :key="m.fileName" class="flex justify-between gap-2 py-0.5">
              <span class="truncate font-mono text-[#A1A1AA]">{{ m.fileName }}</span>
              <span class="text-[#34D399]">{{ m.displayName }} (#{{ m.modId }})</span>
            </div>
          </div>

          <!-- Real File-Backed Mod Bisect Panel -->
          <div
            v-if="activeTab === 'mods' && showBisectPanel"
            class="rounded-[10px] border border-[#10B981]/30 bg-[#101815] p-3 text-[11px]"
          >
            <div v-if="!bisectState" class="space-y-2">
              <div class="font-semibold text-[#34D399]">One-Click Mod Bisect</div>
              <p class="text-[#A1A1AA]">
                Pin required dependencies below (e.g. fabric-api), then click Start to binary-search the crashing `.jar`.
              </p>
              <button
                type="button"
                class="rounded-[8px] bg-[#10B981] px-3 py-1 font-bold text-[#022C22]"
                @click="startBisect"
              >
                Start Bisect
              </button>
            </div>
            <div v-else class="space-y-2">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <span class="font-semibold text-[#34D399]">
                  Step {{ bisectState.step }} · {{ bisectState.suspects.length }} suspect(s) left
                </span>
                <button
                  type="button"
                  class="rounded border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[#FAFAFA]"
                  @click="restoreBisect"
                >
                  Restore All Mods
                </button>
              </div>
              <div v-if="bisectSuspectName" class="rounded border border-amber-400/40 bg-amber-400/10 px-2.5 py-1.5 text-amber-200">
                Suspect found: <span class="font-mono font-bold">{{ bisectSuspectName }}</span>
              </div>
              <div v-else-if="bisectState.outcome === 'noSuspectFound'" class="text-[#A1A1AA]">
                No single suspect isolated. Click Restore All Mods.
              </div>
              <div v-else class="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  class="rounded bg-rose-500 px-3 py-1 font-bold text-white"
                  @click="stepBisect(true)"
                >
                  It Crashed
                </button>
                <button
                  type="button"
                  class="rounded bg-[#10B981] px-3 py-1 font-bold text-[#022C22]"
                  @click="stepBisect(false)"
                >
                  Worked Fine
                </button>
              </div>
            </div>
          </div>

          <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
            <table class="w-full border-collapse text-left">
              <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                <tr class="border-b border-[#24242E]">
                  <th v-if="isToggleableTab" class="w-12 px-2 py-1.5 text-center">On</th>
                  <th v-if="activeTab === 'mods' && showBisectPanel && !bisectState" class="w-12 px-2 py-1.5 text-center">Pin</th>
                  <th class="px-3 py-1.5 font-semibold">Name</th>
                  <th class="w-24 px-3 py-1.5 font-semibold">Size</th>
                  <th class="w-20 px-3 py-1.5 text-right font-semibold">Action</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="item in filteredItems" :key="item.fileName" class="border-b border-[#1C1C24] hover:bg-[#181822]">
                  <td v-if="isToggleableTab" class="px-2 py-1.5 text-center">
                    <input
                      type="checkbox"
                      :checked="item.enabled"
                      class="accent-[#10B981]"
                      @change="toggleItem(item)"
                    />
                  </td>
                  <td v-if="activeTab === 'mods' && showBisectPanel && !bisectState" class="px-2 py-1.5 text-center">
                    <input
                      v-model="bisectPinned[item.fileName]"
                      type="checkbox"
                      :disabled="!item.enabled || !item.fileName.toLowerCase().endsWith('.jar')"
                      class="accent-amber-400"
                    />
                  </td>
                  <td class="px-3 py-1.5 font-medium" :class="item.enabled ? 'text-[#FAFAFA]' : 'text-[#71717A] line-through'">
                    {{ item.displayName }}
                  </td>
                  <td class="px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]">
                    {{ item.isDir ? 'Folder' : formatSize(item.sizeBytes) }}
                  </td>
                  <td class="px-3 py-1.5 text-right">
                    <div class="inline-flex items-center gap-1">
                      <button
                        v-if="confirmDeleteFile === item.fileName"
                        type="button"
                        class="rounded bg-rose-500 px-2 py-0.5 text-[11px] font-bold text-white"
                        @click="deleteItem(item)"
                      >
                        Confirm
                      </button>
                      <button
                        v-if="confirmDeleteFile === item.fileName"
                        type="button"
                        class="rounded border border-[#2A2A38] px-1.5 py-0.5 text-[11px] text-[#A1A1AA]"
                        @click="confirmDeleteFile = null"
                      >
                        Cancel
                      </button>
                      <button
                        v-else
                        type="button"
                        class="rounded border border-[#EF4444]/30 px-2 py-0.5 text-[11px] text-[#F87171] hover:bg-[#EF4444]/15"
                        @click="deleteItem(item)"
                      >
                        Delete
                      </button>
                    </div>
                  </td>
                </tr>
                <tr v-if="filteredItems.length === 0">
                  <td colspan="5" class="px-3 py-10 text-center text-[#71717A]">
                    No items found in {{ activeTab }}/.
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <!-- Instance Servers Tab (servers.dat) -->
        <div v-else-if="activeTab === 'servers'" class="flex h-full min-h-0 flex-col gap-3">
          <form class="flex flex-wrap items-center gap-2" @submit.prevent="addInstanceServer">
            <input
              v-model="newServerName"
              placeholder="Server name (optional)"
              class="w-48 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <input
              v-model="newServerIp"
              required
              placeholder="play.example.com:25565"
              class="min-w-[200px] flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40"
            >
              Add Server
            </button>
            <button
              type="button"
              :disabled="loadingServers"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
              @click="loadInstanceServers"
            >
              Refresh
            </button>
          </form>

          <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
            <table class="w-full border-collapse text-left">
              <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                <tr class="border-b border-[#24242E]">
                  <th class="px-3 py-1.5 font-semibold">Name</th>
                  <th class="px-3 py-1.5 font-semibold">Address</th>
                  <th class="w-40 px-3 py-1.5 text-right font-semibold">Action</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(srv, idx) in instanceServers" :key="`${srv.ip}-${idx}`" class="border-b border-[#1C1C24] hover:bg-[#181822]">
                  <td class="px-3 py-1.5 font-medium text-[#FAFAFA]">{{ srv.name }}</td>
                  <td class="px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]">{{ srv.ip }}</td>
                  <td class="px-3 py-1.5 text-right">
                    <div class="inline-flex items-center gap-1.5">
                      <button
                        v-if="instance.edition === 'java'"
                        type="button"
                        class="rounded bg-[#10B981] px-2.5 py-0.5 text-[11px] font-bold text-[#022C22]"
                        @click="emit('quick-play', { instanceId: instance.id, target: { multiplayer: srv.ip } })"
                      >
                        Join
                      </button>
                      <button
                        v-if="confirmDeleteServerIdx === idx"
                        type="button"
                        class="rounded bg-rose-500 px-2 py-0.5 text-[11px] font-bold text-white"
                        @click="removeInstanceServer(idx)"
                      >
                        Confirm
                      </button>
                      <button
                        v-if="confirmDeleteServerIdx === idx"
                        type="button"
                        class="rounded border border-[#2A2A38] px-1.5 py-0.5 text-[11px] text-[#A1A1AA]"
                        @click="confirmDeleteServerIdx = null"
                      >
                        Cancel
                      </button>
                      <button
                        v-else
                        type="button"
                        class="rounded border border-[#EF4444]/30 px-2 py-0.5 text-[11px] text-[#F87171] hover:bg-[#EF4444]/15"
                        @click="removeInstanceServer(idx)"
                      >
                        Delete
                      </button>
                    </div>
                  </td>
                </tr>
                <tr v-if="instanceServers.length === 0">
                  <td colspan="3" class="px-3 py-10 text-center text-[#71717A]">
                    No servers saved in <code>servers.dat</code> yet.
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <!-- Instance Settings Tab -->
        <div v-else-if="activeTab === 'settings'" class="max-w-xl space-y-4">
          <div class="grid grid-cols-[120px_1fr] items-center gap-3">
            <label class="text-[#A1A1AA]">Icon</label>
            <div class="flex items-center gap-3">
              <button
                type="button"
                class="flex h-12 w-12 items-center justify-center rounded-[10px] border border-[#262632] bg-[#14141A] p-1.5 hover:border-[#10B981]"
                @click="showEditIconPicker = !showEditIconPicker"
              >
                <img :src="resolveInstanceIcon(editIconKey)" alt="" class="h-full w-full object-contain" />
              </button>
              <span class="text-[11px] text-[#71717A]">Click to change icon ({{ editIconKey }})</span>
            </div>
            <label class="text-[#A1A1AA]">Name</label>
            <input
              v-model="editName"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <label class="text-[#A1A1AA]">Group</label>
            <input
              v-model="editGroup"
              placeholder="Ungrouped"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <label class="text-[#A1A1AA]">Memory (MB)</label>
            <input
              v-model.number="editMemoryMb"
              type="number"
              min="512"
              max="65536"
              step="256"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <label class="text-[#A1A1AA]">Java Runtime</label>
            <select
              v-model="editJavaPath"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            >
              <option value="">Auto-select matching Java</option>
              <option v-for="j in javaList" :key="j.path" :value="j.path">
                Java {{ j.version }} ({{ j.arch }}) — {{ j.path }}
              </option>
            </select>
            <label class="text-[#A1A1AA]">Directory</label>
            <div class="flex gap-2">
              <input
                :value="instance.instanceDir ?? 'Not created yet'"
                readonly
                class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]"
              />
              <button
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
                @click="openSubfolder()"
              >
                Open
              </button>
            </div>
          </div>
          <div v-if="showEditIconPicker" class="grid max-h-48 grid-cols-8 gap-1.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-2">
            <button
              v-for="key in INSTANCE_ICON_KEYS"
              :key="key"
              type="button"
              :title="key"
              class="flex items-center justify-center rounded-lg border p-1.5 transition"
              :class="editIconKey === key ? 'border-[#10B981] bg-[#10B981]/15' : 'border-[#24242F] bg-[#14141A] hover:border-[#3A3A4E]'"
              @click="editIconKey = key; showEditIconPicker = false"
            >
              <img :src="resolveInstanceIcon(key)" :alt="key" class="h-7 w-7 object-contain" />
            </button>
          </div>
        </div>

        <!-- Notes Tab -->
        <div v-else-if="activeTab === 'notes'" class="flex h-full flex-col gap-2">
          <p class="text-[11px] text-[#71717A]">Notes are saved to SQLite when you click Save Changes.</p>
          <textarea
            v-model="editNotes"
            placeholder="Write modpack notes, server IPs, JVM tips..."
            class="min-h-0 flex-1 resize-none rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 text-[#E4E4E7] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
          />
        </div>

        <!-- Logs Tab -->
        <div v-else-if="activeTab === 'logs'" class="flex h-full min-h-0 flex-col gap-2">
          <div class="flex items-center justify-between">
            <span class="text-[#A1A1AA]">Anonymized tail of <code>logs/latest.log</code></span>
            <div class="flex gap-2">
              <button
                type="button"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[#FAFAFA]"
                @click="emit('open-live-log')"
              >
                Open Live Log
              </button>
              <button
                type="button"
                :disabled="loadingLogs"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[#FAFAFA]"
                @click="loadLogTail"
              >
                Refresh
              </button>
            </div>
          </div>
          <pre class="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 font-mono text-[11px] text-[#D4D4D8]">{{ logTail || 'No logs/latest.log recorded yet.' }}</pre>
        </div>
      </div>
    </div>
  </div>
</template>
