<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { INSTANCE_ICON_KEYS, resolveInstanceIcon } from '../icons'
import DownloadModsDialog from '../components/DownloadModsDialog.vue'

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
  title?: string | null
  version?: string | null
  provider?: string | null
  iconDataUrl?: string | null
  homepage?: string | null
  locked?: boolean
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

interface ModUpdateCandidate {
  fileName: string
  currentSha1: string
  versionId: string
  versionNumber: string
  projectId: string
}

interface InstanceServerEntry {
  name: string
  ip: string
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

const props = defineProps<{
  isTauri: boolean
  instance: InstanceRecord
  javaList: DiscoveredJava[]
  launchState?: 'preparing' | 'running' | null
}>()

const emit = defineEmits<{
  (e: 'back'): void
  (e: 'updated', inst: InstanceRecord): void
  (e: 'open-live-log'): void
  (e: 'quick-play', payload: { instanceId: string; target: { multiplayer: string } }): void
  (e: 'launch'): void
  (e: 'kill'): void
}>()

type TabId =
  | 'liveLog'
  | 'version'
  | 'mods'
  | 'resourcepacks'
  | 'shaderpacks'
  | 'datapacks'
  | 'notes'
  | 'saves'
  | 'servers'
  | 'screenshots'
  | 'settings'
  | 'logs'

const tabs = computed<{ id: TabId; label: string; icon?: string; mask?: string }[]>(() => [
  { id: 'liveLog', label: 'Minecraft Log', mask: '/icons/ui/log.svg' },
  { id: 'version', label: 'Version', icon: resolveInstanceIcon(props.instance.iconKey) },
  { id: 'mods', label: 'Mods', mask: '/icons/ui/loadermods.svg' },
  { id: 'resourcepacks', label: 'Resource Packs', mask: '/icons/ui/resourcepacks.svg' },
  { id: 'shaderpacks', label: 'Shader Packs', mask: '/icons/ui/shaderpacks.svg' },
  { id: 'datapacks', label: 'Data Packs', mask: '/icons/ui/datapacks.svg' },
  { id: 'notes', label: 'Notes', mask: '/icons/ui/notes.svg' },
  { id: 'saves', label: 'Worlds', mask: '/icons/ui/worlds.svg' },
  { id: 'servers', label: 'Servers', mask: '/icons/ui/server.svg' },
  { id: 'screenshots', label: 'Screenshots', mask: '/icons/ui/screenshots.svg' },
  { id: 'settings', label: 'Settings', mask: '/icons/ui/instance-settings.svg' },
  { id: 'logs', label: 'Other Logs', mask: '/icons/ui/log.svg' },
])

const activeTab = ref<TabId>('mods')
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
    const list = await invoke<{ id: string }[]>('fetch_mojang_versions', {
      includeSnapshots: true,
      forceRefresh: true,
    })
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
const selectedFileName = ref<string | null>(null)
const confirmDeleteFile = ref<string | null>(null)

const isContentTab = computed(() =>
  ['mods', 'resourcepacks', 'shaderpacks', 'datapacks', 'saves', 'screenshots'].includes(activeTab.value),
)
const isToggleableTab = computed(() =>
  ['mods', 'resourcepacks', 'shaderpacks', 'datapacks'].includes(activeTab.value),
)

const sortCol = ref<'name' | 'version' | 'modified' | 'source'>('name')
const sortAsc = ref(true)

function toggleSort(col: 'name' | 'version' | 'modified' | 'source') {
  if (sortCol.value === col) {
    sortAsc.value = !sortAsc.value
  } else {
    sortCol.value = col
    sortAsc.value = col === 'name' || col === 'version' || col === 'source'
  }
}

const filteredItems = computed(() => {
  const q = contentSearch.value.trim().toLowerCase()
  const base = !q
    ? contentItems.value
    : contentItems.value.filter(
        (i) =>
          (i.title ?? '').toLowerCase().includes(q) ||
          i.displayName.toLowerCase().includes(q) ||
          (i.version ?? '').toLowerCase().includes(q),
      )
  const dir = sortAsc.value ? 1 : -1
  return [...base].sort((a, b) => {
    if (sortCol.value === 'modified') {
      return ((a.modifiedSecs ?? 0) - (b.modifiedSecs ?? 0)) * dir
    }
    if (sortCol.value === 'version') {
      return (a.version ?? '').localeCompare(b.version ?? '') * dir
    }
    if (sortCol.value === 'source') {
      return (a.provider ?? 'Local').localeCompare(b.provider ?? 'Local') * dir
    }
    return (a.title ?? a.displayName).localeCompare(b.title ?? b.displayName) * dir
  })
})

const installedNamesForDialog = computed(() =>
  contentItems.value.flatMap((i) => (i.title ? [i.displayName, i.title] : [i.displayName])),
)

const selectedItem = computed(
  () => contentItems.value.find((i) => i.fileName === selectedFileName.value) ?? null,
)

const enabledCount = computed(() => contentItems.value.filter((i) => i.enabled).length)

const contentHeading = computed(() => {
  const label = tabs.value.find((t) => t.id === activeTab.value)?.label ?? activeTab.value
  if (isToggleableTab.value) {
    return `${label} (${contentItems.value.length} installed, ${enabledCount.value} enabled)`
  }
  return `${label} (${contentItems.value.length})`
})

function downloadButtonLabel(): string {
  if (activeTab.value === 'resourcepacks') return 'Download Packs'
  if (activeTab.value === 'shaderpacks') return 'Download Shaders'
  if (activeTab.value === 'datapacks') return 'Download Packs'
  return 'Download Mods'
}

async function loadContent(cat: TabId) {
  if (!props.isTauri) return
  loadingContent.value = true
  errorMsg.value = null
  try {
    contentItems.value = await invoke<ContentItem[]>('list_instance_content', {
      id: props.instance.id,
      category: cat,
    })
    if (selectedFileName.value && !contentItems.value.some((i) => i.fileName === selectedFileName.value)) {
      selectedFileName.value = null
    }
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingContent.value = false
  }
}

async function toggleItem(item: ContentItem) {
  if (!props.isTauri || !isToggleableTab.value) return
  errorMsg.value = null
  try {
    const nextName = await invoke<string>('toggle_instance_content', {
      id: props.instance.id,
      category: activeTab.value,
      fileName: item.fileName,
    })
    if (selectedFileName.value === item.fileName) selectedFileName.value = nextName
    await loadContent(activeTab.value)
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function deleteSelectedItem() {
  const item = selectedItem.value
  if (!props.isTauri || !item) return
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
    selectedFileName.value = null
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

async function exportContentList() {
  const lines = contentItems.value.map((i) => {
    const name = i.title || i.displayName
    const ver = i.version ? ` v${i.version}` : ''
    const flag = isToggleableTab.value && !i.enabled ? ' [disabled]' : ''
    return `${name}${ver}${flag} — ${i.displayName}`
  })
  try {
    await navigator.clipboard.writeText(lines.join('\n'))
    noticeMsg.value = `Copied ${lines.length} item(s) to clipboard.`
  } catch {
    errorMsg.value = 'Could not copy list to clipboard.'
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

// Modrinth update checking & rollback state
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

// Instance Servers (servers.dat) state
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

// Download dialog, Change Version, Lock Updates, View Homepage & CF Fingerprint
const showDownloadDialog = ref(false)
const showChangeVersionModal = ref(false)
const cvTargetItem = ref<ContentItem | null>(null)
const cvCurrentVerId = ref('')
const cvVersions = ref<ModrinthVer[]>([])
const cvSelectedVerId = ref('')
const cvLoading = ref(false)
const cvApplying = ref(false)
const cfMatches = ref<CfMatch[]>([])

const activeDownloadCategory = computed<'mods' | 'resourcepacks' | 'shaderpacks' | 'datapacks'>(() => {
  if (activeTab.value === 'resourcepacks') return 'resourcepacks'
  if (activeTab.value === 'shaderpacks') return 'shaderpacks'
  if (activeTab.value === 'datapacks') return 'datapacks'
  return 'mods'
})

async function handleDownloadDialogInstalled(summary: string) {
  noticeMsg.value = summary
  await loadContent(activeTab.value)
}

async function toggleLockSelected() {
  const item = selectedItem.value
  if (!props.isTauri || !item || activeTab.value !== 'mods') return
  errorMsg.value = null
  try {
    const nextLocked = await invoke<boolean>('set_instance_mod_lock', {
      id: props.instance.id,
      fileName: item.fileName,
      locked: !item.locked,
    })
    noticeMsg.value = nextLocked
      ? `Locked updates for ${item.title || item.displayName}.`
      : `Unlocked updates for ${item.title || item.displayName}.`
    await loadContent('mods')
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function openChangeVersionModal() {
  const item = selectedItem.value
  if (!props.isTauri || !item || !isToggleableTab.value) return
  cvTargetItem.value = item
  cvVersions.value = []
  cvCurrentVerId.value = ''
  cvSelectedVerId.value = ''
  showChangeVersionModal.value = true
  cvLoading.value = true
  errorMsg.value = null
  try {
    const current = await invoke<{ id: string; project_id: string } | null>('lookup_modrinth_version_for_file', {
      id: props.instance.id,
      category: activeTab.value,
      fileName: item.fileName,
    })
    if (!current) {
      errorMsg.value = 'This file was not matched on Modrinth by SHA-1.'
      return
    }
    cvCurrentVerId.value = current.id
    const vers = await invoke<ModrinthVer[]>('list_modrinth_versions', {
      projectId: current.project_id,
      loader: activeTab.value === 'mods' ? props.instance.loader : null,
      gameVersion: props.instance.gameVersion,
    })
    cvVersions.value = vers
    cvSelectedVerId.value = vers.find((v) => v.id !== current.id)?.id ?? vers[0]?.id ?? ''
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    cvLoading.value = false
  }
}

async function applyChangedVersion() {
  if (!props.isTauri || !cvTargetItem.value || !cvSelectedVerId.value) return
  cvApplying.value = true
  errorMsg.value = null
  try {
    await invoke('apply_instance_mod_updates', {
      id: props.instance.id,
      updates: [{ oldFileName: cvTargetItem.value.fileName, versionId: cvSelectedVerId.value }],
    })
    showChangeVersionModal.value = false
    noticeMsg.value = `Changed version for ${cvTargetItem.value.title || cvTargetItem.value.displayName}. Snapshot saved for rollback.`
    await Promise.all([loadContent(activeTab.value), refreshRollbackFlag()])
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    cvApplying.value = false
  }
}

async function viewSelectedHomepage() {
  const item = selectedItem.value
  if (!props.isTauri || !item) return
  errorMsg.value = null
  try {
    let url = item.homepage ?? null
    if (!url && isToggleableTab.value) {
      const current = await invoke<{ project_id: string } | null>('lookup_modrinth_version_for_file', {
        id: props.instance.id,
        category: activeTab.value,
        fileName: item.fileName,
      })
      if (current) url = `https://modrinth.com/project/${current.project_id}`
    }
    if (!url) {
      errorMsg.value = 'No homepage URL found for this item.'
      return
    }
    await invoke('open_external_url', { url })
  } catch (e) {
    errorMsg.value = String(e)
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

function selectTab(tab: TabId) {
  if (tab === 'liveLog') {
    emit('open-live-log')
    return
  }
  activeTab.value = tab
}

watch(
  activeTab,
  (tab) => {
    contentSearch.value = ''
    showDownloadDialog.value = false
    cfMatches.value = []
    selectedFileName.value = null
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

function formatModified(secs: number | null): string {
  if (!secs) return '—'
  const d = new Date(secs * 1000)
  return d.toLocaleString(undefined, {
    month: 'numeric',
    day: 'numeric',
    year: '2-digit',
    hour: 'numeric',
    minute: '2-digit',
  })
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-2.5">
    <!-- Compact PrismFork-style Header -->
    <div class="flex shrink-0 items-center justify-between gap-3 border-b border-[#22222B] pb-2">
      <div class="flex min-w-0 items-center gap-2.5">
        <img :src="resolveInstanceIcon(instance.iconKey)" alt="" class="h-7 w-7 shrink-0 object-contain" />
        <div class="min-w-0">
          <h2 class="truncate text-[14px] font-bold text-[#FAFAFA]">
            {{ instance.name }} — Edit Instance
          </h2>
          <div class="text-[11px] text-[#71717A]">
            {{ instance.edition.toUpperCase() }} · Minecraft {{ instance.gameVersion }} · {{ instance.loader }}
            <span v-if="instance.loaderVersion">({{ instance.loaderVersion }})</span>
          </div>
        </div>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          :disabled="!isTauri || saving"
          class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/[0.14] px-3 py-1 text-[12px] font-semibold text-[#34D399] hover:bg-[#10B981]/[0.24] disabled:opacity-40"
          @click="saveChanges"
        >
          {{ saving ? 'Saving...' : 'Save Changes' }}
        </button>
      </div>
    </div>

    <div
      v-if="errorMsg"
      class="flex shrink-0 items-center justify-between rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-xs text-rose-200"
    >
      <span>{{ errorMsg }}</span>
      <button type="button" @click="errorMsg = null">×</button>
    </div>
    <div
      v-if="noticeMsg"
      class="flex shrink-0 items-center justify-between rounded-lg border border-[#10B981]/35 bg-[#10B981]/10 px-3 py-1.5 text-xs text-[#34D399]"
    >
      <span>{{ noticeMsg }}</span>
      <button type="button" @click="noticeMsg = null">×</button>
    </div>

    <!-- Main Split matching PrismFork 1.0.2 (Left Icon Sidebar + Center + Right Action Strip) -->
    <div class="flex min-h-0 flex-1 gap-3">
      <!-- Left Tab Sidebar with recycled PrismFork icons -->
      <aside class="flex w-[172px] shrink-0 flex-col gap-0.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          class="flex items-center gap-2.5 rounded-[7px] px-2.5 py-[7px] text-left text-[12px] transition"
          :class="
            activeTab === tab.id
              ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]'
              : 'text-[#D4D4D8] hover:bg-[#181822] hover:text-[#FAFAFA]'
          "
          @click="selectTab(tab.id)"
        >
          <img v-if="tab.icon" :src="tab.icon" alt="" class="h-4 w-4 shrink-0 object-contain" />
          <span
            v-else-if="tab.mask"
            class="pf-ui-icon h-4 w-4"
            :style="{ WebkitMaskImage: `url('${tab.mask}')`, maskImage: `url('${tab.mask}')` }"
            aria-hidden="true"
          />
          <span class="truncate">{{ tab.label }}</span>
        </button>
      </aside>

      <!-- Center Content Area -->
      <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-hidden">
        <!-- Content Tabs (Mods, Packs, Worlds, Screenshots) -->
        <template v-if="isContentTab">
          <div class="flex min-h-0 flex-1 gap-3 overflow-hidden">
            <!-- Table + Bottom Search -->
            <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2 overflow-hidden">
              <div class="shrink-0 text-[14px] font-bold text-[#FAFAFA]">
                {{ contentHeading }}
              </div>

              <!-- Modrinth Updates Banner -->
              <div
                v-if="activeTab === 'mods' && modUpdates.length > 0"
                class="shrink-0 space-y-1.5 rounded-[10px] border border-[#10B981]/35 bg-[#101815] p-2.5 text-[11px]"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="font-semibold text-[#34D399]">{{ modUpdates.length }} mod update(s) available</span>
                  <button
                    type="button"
                    :disabled="applyingUpdates"
                    class="rounded bg-[#10B981] px-2.5 py-0.5 font-bold text-[#022C22] disabled:opacity-40"
                    @click="applyUpdates(modUpdates)"
                  >
                    {{ applyingUpdates ? 'Updating...' : 'Update All' }}
                  </button>
                </div>
                <div class="max-h-24 space-y-1 overflow-y-auto">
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
                class="max-h-24 shrink-0 overflow-y-auto rounded-[10px] border border-[#24242F] bg-[#14141A] p-2 text-[11px]"
              >
                <div v-for="m in cfMatches" :key="m.fileName" class="flex justify-between gap-2 py-0.5">
                  <span class="truncate font-mono text-[#A1A1AA]">{{ m.fileName }}</span>
                  <span class="text-[#34D399]">{{ m.displayName }} (#{{ m.modId }})</span>
                </div>
              </div>

              <!-- Real File-Backed Mod Bisect Panel -->
              <div
                v-if="activeTab === 'mods' && showBisectPanel"
                class="shrink-0 rounded-[10px] border border-[#10B981]/30 bg-[#101815] p-2.5 text-[11px]"
              >
                <div v-if="!bisectState" class="flex flex-wrap items-center justify-between gap-2">
                  <span class="text-[#A1A1AA]">Pin required dependencies (e.g. fabric-api) in the Pin column, then start bisect.</span>
                  <button
                    type="button"
                    class="rounded-[7px] bg-[#10B981] px-3 py-1 font-bold text-[#022C22]"
                    @click="startBisect"
                  >
                    Start Bisect
                  </button>
                </div>
                <div v-else class="flex flex-wrap items-center justify-between gap-2">
                  <span class="font-semibold text-[#34D399]">
                    Step {{ bisectState.step }} · {{ bisectState.suspects.length }} suspect(s) left
                  </span>
                  <div class="flex items-center gap-1.5">
                    <span v-if="bisectSuspectName" class="rounded border border-amber-400/40 bg-amber-400/10 px-2 py-0.5 font-mono text-amber-200">
                      Suspect: {{ bisectSuspectName }}
                    </span>
                    <template v-else-if="bisectState.outcome === 'inProgress'">
                      <button type="button" class="rounded bg-rose-500 px-2.5 py-0.5 font-bold text-white" @click="stepBisect(true)">Crashed</button>
                      <button type="button" class="rounded bg-[#10B981] px-2.5 py-0.5 font-bold text-[#022C22]" @click="stepBisect(false)">Worked</button>
                    </template>
                    <button type="button" class="rounded border border-[#2A2A38] bg-[#181822] px-2 py-0.5 text-[#FAFAFA]" @click="restoreBisect">
                      Restore All
                    </button>
                  </div>
                </div>
              </div>

              <!-- PrismFork-style Content Table (no per-row Delete clutter) -->
              <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
                <table class="w-full border-collapse text-left text-[12px]">
                  <thead class="sticky top-0 z-10 bg-[#16161E] text-[#9CA3AF]">
                    <tr class="border-b border-[#24242E]">
                      <th v-if="isToggleableTab" class="w-9 px-2 py-1.5" />
                      <th v-if="activeTab === 'mods' && showBisectPanel && !bisectState" class="w-10 px-2 py-1.5 text-center font-semibold">Pin</th>
                      <th class="cursor-pointer select-none px-3 py-1.5 font-semibold hover:text-[#FAFAFA]" @click="toggleSort('name')">
                        Name <span v-if="sortCol === 'name'" class="text-[10px]">{{ sortAsc ? '▲' : '▼' }}</span>
                      </th>
                      <th v-if="activeTab === 'mods'" class="w-36 cursor-pointer select-none px-3 py-1.5 font-semibold hover:text-[#FAFAFA]" @click="toggleSort('version')">
                        Version <span v-if="sortCol === 'version'" class="text-[10px]">{{ sortAsc ? '▲' : '▼' }}</span>
                      </th>
                      <th v-else class="w-24 px-3 py-1.5 font-semibold">Size</th>
                      <th class="w-32 cursor-pointer select-none px-3 py-1.5 font-semibold hover:text-[#FAFAFA]" @click="toggleSort('modified')">
                        Last Modified <span v-if="sortCol === 'modified'" class="text-[10px]">{{ sortAsc ? '▲' : '▼' }}</span>
                      </th>
                      <th v-if="activeTab === 'mods'" class="w-24 cursor-pointer select-none px-3 py-1.5 font-semibold hover:text-[#FAFAFA]" @click="toggleSort('source')">
                        Provider <span v-if="sortCol === 'source'" class="text-[10px]">{{ sortAsc ? '▲' : '▼' }}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr
                      v-for="item in filteredItems"
                      :key="item.fileName"
                      :title="item.fileName"
                      class="cursor-pointer border-b border-[#191922] transition"
                      :class="
                        selectedFileName === item.fileName
                          ? 'bg-[#10B981]/[0.20] text-[#FAFAFA]'
                          : 'hover:bg-[#16161E]'
                      "
                      @click="selectedFileName = item.fileName; confirmDeleteFile = null"
                      @dblclick="isToggleableTab && toggleItem(item)"
                    >
                      <td v-if="isToggleableTab" class="px-2 py-1.5 text-center" @click.stop>
                        <input
                          type="checkbox"
                          :checked="item.enabled"
                          @change="toggleItem(item)"
                        />
                      </td>
                      <td v-if="activeTab === 'mods' && showBisectPanel && !bisectState" class="px-2 py-1.5 text-center" @click.stop>
                        <input
                          v-model="bisectPinned[item.fileName]"
                          type="checkbox"
                          :disabled="!item.enabled || !item.fileName.toLowerCase().endsWith('.jar')"
                          class="accent-amber-400"
                        />
                      </td>
                      <td class="px-3 py-1.5">
                        <div class="flex items-center gap-2.5">
                          <template v-if="activeTab === 'mods'">
                            <img
                              v-if="item.iconDataUrl"
                              :src="item.iconDataUrl"
                              alt=""
                              class="h-6 w-6 shrink-0 rounded-[4px] border border-[#24242F] bg-[#14141A] object-cover"
                            />
                            <span
                              v-else
                              class="pf-ui-icon h-5 w-5 text-[#71717A]"
                              style="-webkit-mask-image: url('/icons/ui/loadermods.svg'); mask-image: url('/icons/ui/loadermods.svg')"
                              aria-hidden="true"
                            />
                          </template>
                          <span
                            class="truncate font-medium"
                            :class="item.enabled ? 'text-[#FAFAFA]' : 'text-[#71717A] line-through'"
                          >
                            {{ item.title || item.displayName }}
                          </span>
                        </div>
                      </td>
                      <td v-if="activeTab === 'mods'" class="max-w-[144px] truncate px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]">
                        <span v-if="item.locked" title="Updates locked" class="mr-1 text-amber-300">🔒</span>{{ item.version || '—' }}
                      </td>
                      <td v-else class="px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]">
                        {{ item.isDir ? 'Folder' : formatSize(item.sizeBytes) }}
                      </td>
                      <td class="px-3 py-1.5 text-[11px] text-[#A1A1AA]">
                        {{ formatModified(item.modifiedSecs) }}
                      </td>
                      <td v-if="activeTab === 'mods'" class="px-3 py-1.5 text-[11px] text-[#A1A1AA]">
                        {{ item.provider || 'Local' }}
                      </td>
                    </tr>
                    <tr v-if="loadingContent && contentItems.length === 0">
                      <td colspan="6" class="px-3 py-10 text-center text-[#A1A1AA]">Loading {{ activeTab }}...</td>
                    </tr>
                    <tr v-else-if="filteredItems.length === 0">
                      <td colspan="6" class="px-3 py-10 text-center text-[#71717A]">
                        No items found in {{ activeTab }}/.
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>

              <!-- Bottom Search Bar -->
              <input
                v-model="contentSearch"
                placeholder="Search"
                class="shrink-0 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
            </div>

            <!-- Right Vertical Action Strip (exact PrismFork 1.0.2 layout) -->
            <div class="flex w-[168px] shrink-0 flex-col gap-0.5 pt-6 text-[12px]">
              <template v-if="isToggleableTab">
                <button
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center font-semibold text-[#FAFAFA] transition hover:bg-[#1E1E28]"
                  @click="showDownloadDialog = true"
                >
                  {{ downloadButtonLabel() }}
                </button>
                <button
                  v-if="activeTab === 'mods'"
                  type="button"
                  :disabled="checkingUpdates"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:opacity-40"
                  @click="checkModUpdates"
                >
                  {{ checkingUpdates ? 'Checking...' : 'Check for Updates' }}
                </button>
                <button
                  type="button"
                  :disabled="!selectedItem"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                  @click="openChangeVersionModal"
                >
                  Change Version
                </button>
                <button
                  v-if="activeTab === 'mods'"
                  type="button"
                  :disabled="!selectedItem"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                  @click="toggleLockSelected"
                >
                  {{ selectedItem?.locked ? 'Unlock Updates' : 'Lock Updates' }}
                </button>
                <button
                  v-if="activeTab === 'mods' && hasRollback"
                  type="button"
                  :disabled="applyingUpdates"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-amber-200 transition hover:bg-amber-400/15 disabled:opacity-40"
                  @click="restoreModsRollback"
                >
                  Rollback Last Update
                </button>
                <button
                  v-if="activeTab === 'mods'"
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center font-semibold text-[#FAFAFA] transition hover:bg-[#1E1E28]"
                  @click="showBisectPanel = !showBisectPanel"
                >
                  {{ bisectState ? 'Bisect (Active)' : 'Find Crashing Mod (Bisect)' }}
                </button>
                <button
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center font-semibold text-[#FAFAFA] transition hover:bg-[#1E1E28]"
                  @click="addLocalContentFile"
                >
                  Add File
                </button>
              </template>

              <div class="my-1.5 h-px bg-[#22222B]" />

              <template v-if="confirmDeleteFile && selectedItem">
                <button
                  type="button"
                  class="rounded-[7px] bg-rose-500 px-2.5 py-1.5 text-center font-bold text-white hover:bg-rose-600"
                  @click="deleteSelectedItem"
                >
                  Confirm Remove
                </button>
                <button
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#A1A1AA] hover:bg-[#1E1E28]"
                  @click="confirmDeleteFile = null"
                >
                  Cancel
                </button>
              </template>
              <button
                v-else
                type="button"
                :disabled="!selectedItem"
                class="rounded-[7px] px-2.5 py-1.5 text-center text-[#F87171] transition hover:bg-[#EF4444]/15 disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                @click="deleteSelectedItem"
              >
                Remove
              </button>

              <template v-if="isToggleableTab">
                <button
                  type="button"
                  :disabled="!selectedItem || selectedItem.enabled"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                  @click="selectedItem && !selectedItem.enabled && toggleItem(selectedItem)"
                >
                  Enable
                </button>
                <button
                  type="button"
                  :disabled="!selectedItem || !selectedItem.enabled"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                  @click="selectedItem && selectedItem.enabled && toggleItem(selectedItem)"
                >
                  Disable
                </button>
                <button
                  type="button"
                  :disabled="!selectedItem"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B] disabled:hover:bg-transparent"
                  @click="viewSelectedHomepage"
                >
                  View Homepage
                </button>
              </template>

              <button
                type="button"
                :disabled="contentItems.length === 0"
                class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28] disabled:cursor-not-allowed disabled:text-[#52525B]"
                @click="exportContentList"
              >
                Export List
              </button>
              <button
                v-if="activeTab === 'mods'"
                type="button"
                class="rounded-[7px] px-2.5 py-1.5 text-center text-[#A1A1AA] transition hover:bg-[#1E1E28] hover:text-[#FAFAFA]"
                @click="identifyCfMods"
              >
                Identify (CF)
              </button>

              <div class="mt-auto flex flex-col gap-0.5 pt-3">
                <button
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28]"
                  @click="openSubfolder(activeTab)"
                >
                  View Folder
                </button>
                <button
                  v-if="activeTab === 'mods'"
                  type="button"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#E4E4E7] transition hover:bg-[#1E1E28]"
                  @click="openSubfolder('config')"
                >
                  View Configs
                </button>
                <button
                  type="button"
                  :disabled="loadingContent"
                  class="rounded-[7px] px-2.5 py-1.5 text-center text-[#A1A1AA] transition hover:bg-[#1E1E28] hover:text-[#FAFAFA] disabled:opacity-40"
                  @click="loadContent(activeTab)"
                >
                  Refresh
                </button>
              </div>
            </div>
          </div>
        </template>

        <!-- Version / Loader Tab -->
        <div v-else-if="activeTab === 'version'" class="h-full overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
          <div class="max-w-xl space-y-4">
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
        </div>

        <!-- Instance Servers Tab (servers.dat) -->
        <div v-else-if="activeTab === 'servers'" class="flex h-full min-h-0 flex-col gap-3 rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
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
            <button type="submit" :disabled="!isTauri" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40">
              Add Server
            </button>
            <button type="button" :disabled="loadingServers" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]" @click="loadInstanceServers">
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
        <div v-else-if="activeTab === 'settings'" class="h-full overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
          <div class="max-w-xl space-y-4">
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
              <input v-model="editName" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none" />
              <label class="text-[#A1A1AA]">Group</label>
              <input v-model="editGroup" placeholder="Ungrouped" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none" />
              <label class="text-[#A1A1AA]">Memory (MB)</label>
              <input v-model.number="editMemoryMb" type="number" min="512" max="65536" step="256" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none" />
              <label class="text-[#A1A1AA]">Java Runtime</label>
              <select v-model="editJavaPath" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none">
                <option value="">Auto-select matching Java</option>
                <option v-for="j in javaList" :key="j.path" :value="j.path">
                  Java {{ j.version }} ({{ j.arch }}) — {{ j.path }}
                </option>
              </select>
              <label class="text-[#A1A1AA]">Directory</label>
              <div class="flex gap-2">
                <input :value="instance.instanceDir ?? 'Not created yet'" readonly class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#A1A1AA]" />
                <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]" @click="openSubfolder()">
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
        </div>

        <!-- Notes Tab -->
        <div v-else-if="activeTab === 'notes'" class="flex h-full flex-col gap-2 rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
          <p class="text-[11px] text-[#71717A]">Notes are saved to SQLite when you click Save Changes.</p>
          <textarea
            v-model="editNotes"
            placeholder="Write modpack notes, server IPs, JVM tips..."
            class="min-h-0 flex-1 resize-none rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 text-[#E4E4E7] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
          />
        </div>

        <!-- Other Logs Tab -->
        <div v-else-if="activeTab === 'logs'" class="flex h-full min-h-0 flex-col gap-2 rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
          <div class="flex items-center justify-between">
            <span class="text-[#A1A1AA]">Anonymized tail of <code>logs/latest.log</code></span>
            <div class="flex gap-2">
              <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[#FAFAFA]" @click="emit('open-live-log')">
                Open Live Log
              </button>
              <button type="button" :disabled="loadingLogs" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[#FAFAFA]" @click="loadLogTail">
                Refresh
              </button>
            </div>
          </div>
          <pre class="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3 font-mono text-[11px] text-[#D4D4D8]">{{ logTail || 'No logs/latest.log recorded yet.' }}</pre>
        </div>
      </div>
    </div>

    <!-- Bottom Footer matching PrismFork 1.0.2 (Launch / Kill / Close) -->
    <div class="flex shrink-0 items-center justify-between border-t border-[#22222B] pt-2 text-[12px]">
      <div class="text-[11px] text-[#71717A]">
        {{ isToggleableTab ? 'Double-click a row to enable/disable' : '' }}
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          :disabled="!isTauri || launchState === 'preparing' || launchState === 'running'"
          class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] hover:bg-[#34D399] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
          @click="emit('launch')"
        >
          {{ launchState === 'preparing' ? 'Preparing...' : 'Launch' }}
        </button>
        <button
          type="button"
          :disabled="!isTauri || launchState !== 'running'"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#EF4444]/50 hover:text-[#F87171] disabled:cursor-not-allowed disabled:opacity-40"
          @click="emit('kill')"
        >
          Kill
        </button>
        <button
          type="button"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="emit('back')"
        >
          Close
        </button>
      </div>
    </div>

    <!-- Dedicated PrismFork Download Mods / Packs Modal -->
    <DownloadModsDialog
      v-if="showDownloadDialog"
      :is-tauri="isTauri"
      :instance-id="instance.id"
      :instance-name="instance.name"
      :category="activeDownloadCategory"
      :loader="instance.loader"
      :game-version="instance.gameVersion"
      :installed-names="installedNamesForDialog"
      @close="showDownloadDialog = false"
      @installed="handleDownloadDialogInstalled"
    />

    <!-- Change Version Modal -->
    <div
      v-if="showChangeVersionModal && cvTargetItem"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      @click.self="showChangeVersionModal = false"
    >
      <div class="w-full max-w-md rounded-[12px] border border-[#2A2A38] bg-[#14141A] p-4 text-[12px] shadow-2xl">
        <div class="mb-3 flex items-center justify-between">
          <h3 class="truncate font-bold text-[#FAFAFA]">
            Change Version — {{ cvTargetItem.title || cvTargetItem.displayName }}
          </h3>
          <button type="button" class="text-[#A1A1AA] hover:text-white" @click="showChangeVersionModal = false">×</button>
        </div>
        <div v-if="cvLoading" class="py-6 text-center text-[#A1A1AA]">Looking up Modrinth versions...</div>
        <div v-else-if="cvVersions.length === 0" class="py-6 text-center text-[#71717A]">
          No compatible versions found on Modrinth.
        </div>
        <div v-else class="space-y-3">
          <select
            v-model="cvSelectedVerId"
            class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]"
          >
            <option v-for="v in cvVersions" :key="v.id" :value="v.id">
              {{ v.version_number }} ({{ v.version_type }}){{ v.id === cvCurrentVerId ? ' — current' : '' }}
            </option>
          </select>
          <div class="flex justify-end gap-2">
            <button
              type="button"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]"
              @click="showChangeVersionModal = false"
            >
              Cancel
            </button>
            <button
              type="button"
              :disabled="cvApplying || !cvSelectedVerId || cvSelectedVerId === cvCurrentVerId"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40"
              @click="applyChangedVersion"
            >
              {{ cvApplying ? 'Applying...' : 'Switch Version' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
