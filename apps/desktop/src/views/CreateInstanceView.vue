<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import IconPickerDialog from '../components/IconPickerDialog.vue'
import { resolveInstanceIcon } from '../icons'

export interface MojangVersionRow {
  id: string
  versionType?: string
  type?: string
  releaseTime?: string
}

function rowVersionType(row: MojangVersionRow): string {
  return (row.versionType ?? row.type ?? '').toLowerCase()
}

interface ModrinthProjectHit {
  project_id: string
  slug: string
  title: string
  description: string
  project_type: string
  downloads: number
  icon_url?: string | null
  author?: string | null
}

interface ModrinthVersionLite {
  id: string
  name: string
  version_number: string
  version_type: string
  game_versions: string[]
  loaders: string[]
}

interface LaunchProgressPayload {
  instanceId: string
  stage: string
  message: string
  current: number
  total: number
}

interface CurseForgeModHit {
  id: number
  slug: string
  name: string
  summary: string
  downloadCount: number
}

const props = defineProps<{
  isTauri: boolean
  defaultMemoryMb?: number
  existingGroups?: string[]
}>()

const emit = defineEmits<{
  (e: 'created', payload: {
    name: string
    edition: 'java' | 'bedrock'
    gameVersion: string
    loader: string
    loaderVersion: string | null
    memoryMb: number
    groupName: string
    iconKey: string
  }): void
  (e: 'imported', inst: unknown): void
  (e: 'cancel'): void
  (e: 'help'): void
}>()

const sources = [
  { id: 'custom', label: 'Custom', icon: '/icons/sources/custom.svg' },
  { id: 'bedrock', label: 'Minecraft Bedrock', icon: '/icons/sources/bedrock.svg' },
  { id: 'import', label: 'Import', icon: '/icons/sources/import.svg' },
  { id: 'atlauncher', label: 'ATLauncher', icon: '/icons/sources/atlauncher.svg' },
  { id: 'curseforge', label: 'CurseForge', icon: '/icons/sources/curseforge.svg' },
  { id: 'ftb', label: 'FTB', icon: '/icons/sources/ftb.svg' },
  { id: 'ftb-legacy', label: 'FTB Legacy', icon: '/icons/sources/ftb.svg' },
  { id: 'ftb-app', label: 'FTB App Import', icon: '/icons/sources/ftb.svg' },
  { id: 'modrinth', label: 'Modrinth', icon: '/icons/sources/modrinth.svg' },
  { id: 'technic', label: 'Technic', icon: '/icons/sources/technic.svg' },
] as const

type SourceId = (typeof sources)[number]['id']

const activeSource = ref<SourceId>('custom')
const instanceName = ref('')
const instanceGroup = ref('')
const instanceLocation = ref('Default (instances)')
const instanceIconKey = ref<string>('grass')
const userPickedIcon = ref(false)
const showIconPicker = ref(false)
const useTemplate = ref(false)

function loaderIconPath(name: string): string | null {
  switch (name.toLowerCase()) {
    case 'fabric':
      return '/icons/instances/fabricmc.svg'
    case 'quilt':
      return '/icons/instances/quiltmc.svg'
    case 'neoforge':
      return '/icons/instances/neoforged.svg'
    case 'forge':
      return '/icons/instances/gear.svg'
    default:
      return null
  }
}

// Custom Minecraft versions state
const filterReleases = ref(true)
const filterSnapshots = ref(false)
const filterBetas = ref(false)
const filterAlphas = ref(false)
const filterExperiments = ref(false)
const versionSearch = ref('')
const selectedVersion = ref('1.21.4')
const mojangRows = ref<MojangVersionRow[]>([])
const hasAllVersionsLoaded = ref(false)
const loadingVersions = ref(false)
const versionError = ref<string | null>(null)

// Mod Loader state
const loaderOptions = ['None', 'NeoForge', 'Forge', 'Fabric', 'Quilt', 'LiteLoader'] as const
const selectedLoader = ref<(typeof loaderOptions)[number]>('None')
const loaderSearch = ref('')
const loaderVersions = ref<{ version: string; stable: boolean }[]>([])
const selectedLoaderVersion = ref<string>('')
const loadingLoaders = ref(false)
const loaderError = ref<string | null>(null)

const filteredLoaderVersions = computed(() => {
  const q = loaderSearch.value.trim().toLowerCase()
  return q ? loaderVersions.value.filter((l) => l.version.toLowerCase().includes(q)) : loaderVersions.value
})

async function refreshLoaderVersions() {
  if (!props.isTauri) return
  const key = selectedLoader.value.toLowerCase()
  if (key !== 'fabric' && key !== 'quilt') {
    loaderVersions.value = []
    selectedLoaderVersion.value = ''
    loaderError.value = null
    return
  }
  loadingLoaders.value = true
  loaderError.value = null
  try {
    const list = await invoke<{ version: string; stable: boolean }[]>('fetch_loader_versions', {
      loader: key,
      mcVersion: selectedVersion.value,
    })
    loaderVersions.value = list
    selectedLoaderVersion.value = list.find((l) => l.stable)?.version ?? list[0]?.version ?? ''
  } catch (e) {
    loaderError.value = String(e)
  } finally {
    loadingLoaders.value = false
  }
}

watch([selectedLoader, selectedVersion], () => {
  void refreshLoaderVersions()
})

// Bedrock state (ported from PrismFork BedrockPage.cpp / BedrockVersionList.cpp)
interface BedrockCatalogEntry {
  version: string
  channel: string
  packageFamilyName: string
  isInstalled: boolean
  isGdk: boolean
  isUwp: boolean
  installLocation: string
  packageFullName: string
  isRegistered: boolean
  isDevelopmentMode: boolean
  downloadUrls: string[]
  md5: string
  updateId: string
  timestamp: number
  recommended: boolean
}

interface BedrockProgressPayload {
  stage: string
  message: string
  current: number
  total: number
}

const BEDROCK_RELEASE_FAMILY = 'Microsoft.MinecraftUWP_8wekyb3d8bbwe'
const BEDROCK_PREVIEW_FAMILY = 'Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe'

const bedrockEntries = ref<BedrockCatalogEntry[]>([])
const bedrockLoadedOnce = ref(false)
const loadingBedrock = ref(false)
const creatingBedrock = ref(false)
const bedrockError = ref<string | null>(null)
const bedrockProgress = ref<BedrockProgressPayload | null>(null)
const bedrockFilterChannel = ref<'' | 'Release' | 'Preview' | 'Beta'>('')
const bedrockFilterStatus = ref<'' | 'installed' | 'not_installed'>('')
const bedrockFilterPkg = ref<'' | 'GDK' | 'UWP'>('')
const selectedBedrockEntry = ref<BedrockCatalogEntry | null>(null)
const bedrockFamily = ref(BEDROCK_RELEASE_FAMILY)
const bedrockUseUwp = ref(true)
const bedrockUseGdk = ref(false)
let unlistenBedrockProgress: UnlistenFn | null = null

const filteredBedrockEntries = computed(() =>
  bedrockEntries.value.filter((entry) => {
    if (bedrockFilterChannel.value && entry.channel.toLowerCase() !== bedrockFilterChannel.value.toLowerCase()) {
      return false
    }
    if (bedrockFilterStatus.value === 'installed' && !entry.isInstalled) return false
    if (bedrockFilterStatus.value === 'not_installed' && entry.isInstalled) return false
    if (bedrockFilterPkg.value === 'GDK' && !entry.isGdk) return false
    if (bedrockFilterPkg.value === 'UWP' && !entry.isUwp) return false
    return true
  }),
)

const bedrockHintText = computed(() => {
  const sel = selectedBedrockEntry.value
  if (sel && bedrockFamily.value.trim().toLowerCase() === sel.packageFamilyName.toLowerCase()) {
    if (!sel.isInstalled) {
      if (sel.isUwp) {
        return `Selected ${sel.version} (${sel.channel}, UWP) is not installed. Clicking OK will download and register it on Windows (requires Developer Mode).`
      }
      return `Selected ${sel.version} (${sel.channel}, GDK) is not installed. Clicking OK will download the .msixvc installer and install it via Windows AppX.`
    }
    if (sel.installLocation) {
      return `Using installed Bedrock folder: ${sel.installLocation}`
    }
  }
  return ''
})

function selectBedrockEntry(entry: BedrockCatalogEntry) {
  selectedBedrockEntry.value = entry
  if (entry.packageFamilyName) {
    bedrockFamily.value = entry.packageFamilyName
  }
  bedrockUseGdk.value = entry.isGdk
  bedrockUseUwp.value = entry.isUwp || !entry.isGdk
}

async function refreshBedrockVersions(forceRefresh = false) {
  if (!props.isTauri) return
  loadingBedrock.value = true
  bedrockLoadedOnce.value = true
  bedrockError.value = null
  try {
    const list = await invoke<BedrockCatalogEntry[]>('list_bedrock_versions', { forceRefresh })
    bedrockEntries.value = list
    if (!selectedBedrockEntry.value && list.length > 0) {
      const rec = list.find((e) => e.recommended) ?? list[0]
      selectBedrockEntry(rec)
    }
  } catch (e) {
    bedrockError.value = String(e)
  } finally {
    loadingBedrock.value = false
  }
}

async function submitCreateBedrock() {
  if (!props.isTauri || creatingBedrock.value) return
  const family = bedrockFamily.value.trim()
  if (!family) {
    bedrockError.value = 'Package Family Name cannot be empty.'
    return
  }
  const sel =
    selectedBedrockEntry.value &&
    family.toLowerCase() === selectedBedrockEntry.value.packageFamilyName.toLowerCase()
      ? selectedBedrockEntry.value
      : null
  const channel = sel?.channel ?? (family.toLowerCase() === BEDROCK_PREVIEW_FAMILY.toLowerCase() ? 'Preview' : 'Release')
  const version = sel?.version ?? '1.0.0'
  const fallbackName = sel
    ? `Minecraft Bedrock ${sel.version}`
    : channel === 'Preview'
      ? 'Minecraft Bedrock Preview'
      : 'Minecraft Bedrock'

  creatingBedrock.value = true
  bedrockError.value = null
  bedrockProgress.value = sel && !sel.isInstalled
    ? { stage: 'prepare', message: `Preparing Minecraft Bedrock ${sel.version}...`, current: 0, total: 1 }
    : null
  try {
    const created = await invoke('create_bedrock_instance', {
      payload: {
        name: instanceName.value.trim() || fallbackName,
        groupName: normalizedGroupName(),
        iconKey: instanceIconKey.value,
        memoryMb: props.defaultMemoryMb ?? 4096,
        packageFamilyName: family,
        isUwp: bedrockUseUwp.value,
        isGdk: bedrockUseGdk.value,
        version,
        channel,
        installLocation: sel?.installLocation || null,
        selectedEntry: sel,
      },
    })
    emit('imported', created)
  } catch (e) {
    bedrockError.value = String(e)
  } finally {
    creatingBedrock.value = false
    bedrockProgress.value = null
  }
}

// Modrinth state
const modrinthQuery = ref('')
const modrinthSort = ref<'downloads' | 'relevance' | 'follows' | 'newest' | 'updated'>('downloads')
const modrinthLoader = ref('')
const modrinthGameVer = ref('')
const modrinthResults = ref<ModrinthProjectHit[]>([])
const modrinthLoadedOnce = ref(false)
const searchingModrinth = ref(false)
const loadingMoreModrinth = ref(false)
const modrinthHasMore = ref(true)
const MR_PAGE_SIZE = 24
const selectedModrinthHit = ref<ModrinthProjectHit | null>(null)
const selectedModrinthVersionId = ref<string | null>(null)
const modrinthVersions = ref<ModrinthVersionLite[]>([])
const loadingModrinthVersions = ref(false)
const installingModpack = ref(false)
const installProgress = ref<LaunchProgressPayload | null>(null)
const sourceError = ref<string | null>(null)
let modrinthDebounce: number | null = null
let unlistenProgress: UnlistenFn | null = null

// Import state
const importFilePath = ref('')
const importGameVersion = ref('1.21.4')
const importingArchive = ref(false)

function normalizedGroupName(): string {
  const g = instanceGroup.value.trim()
  return g.toLowerCase() === 'no group' ? '' : g
}

async function browseImportArchive() {
  if (!props.isTauri) return
  sourceError.value = null
  try {
    const picked = await invoke<string | null>('pick_local_file', { filterExt: 'mrpack' })
    if (picked) importFilePath.value = picked
  } catch (e) {
    sourceError.value = String(e)
  }
}

// CurseForge state
const cfQuery = ref('')
const cfResults = ref<CurseForgeModHit[]>([])
const searchingCf = ref(false)
const loadingMoreCf = ref(false)
const cfHasMore = ref(true)
const CF_PAGE_SIZE = 20
const cfKeyConfigured = ref(false)

async function refreshCfStatus() {
  if (!props.isTauri) return
  try {
    const st = await invoke<{ configured: boolean }>('curseforge_key_status')
    cfKeyConfigured.value = st.configured
  } catch {
    cfKeyConfigured.value = false
  }
}

// External catalogs (ATLauncher, FTB, Technic)
interface ExternalPackHit {
  id: string
  name: string
  description: string
  source: string
  url: string | null
}
const extQuery = ref('')
const extResults = ref<ExternalPackHit[]>([])
const searchingExt = ref(false)

async function searchExternalCatalog() {
  if (!props.isTauri) return
  const src = activeSource.value
  const cmd =
    src === 'atlauncher'
      ? 'search_atlauncher'
      : src === 'ftb'
        ? 'search_ftb'
        : src === 'technic'
          ? 'search_technic'
          : null
  if (!cmd) return
  searchingExt.value = true
  sourceError.value = null
  try {
    extResults.value = await invoke<ExternalPackHit[]>(cmd, { query: extQuery.value.trim() })
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    searchingExt.value = false
  }
}

watch(activeSource, (src) => {
  sourceError.value = null
  bedrockError.value = null
  extResults.value = []
  if (src === 'curseforge') void refreshCfStatus()
  if (src === 'modrinth' && !modrinthLoadedOnce.value && props.isTauri) {
    void searchModrinth()
  }
  if (src === 'bedrock') {
    if (!userPickedIcon.value) instanceIconKey.value = 'bedrock'
    if (!bedrockLoadedOnce.value && props.isTauri) void refreshBedrockVersions(false)
  } else if (src === 'custom' && !userPickedIcon.value && instanceIconKey.value === 'bedrock') {
    instanceIconKey.value = 'grass'
  }
})

watch([modrinthQuery, modrinthSort, modrinthLoader, modrinthGameVer], () => {
  if (activeSource.value !== 'modrinth' || !props.isTauri) return
  if (modrinthDebounce !== null) window.clearTimeout(modrinthDebounce)
  modrinthDebounce = window.setTimeout(() => {
    void searchModrinth()
  }, 350)
})

watch([filterSnapshots, filterBetas, filterAlphas, filterExperiments], () => {
  const needsAll =
    filterSnapshots.value || filterBetas.value || filterAlphas.value || filterExperiments.value
  if (needsAll && !hasAllVersionsLoaded.value && props.isTauri) {
    void refreshMojangVersions(true)
  }
})

async function selectModrinthProject(hit: ModrinthProjectHit) {
  selectedModrinthHit.value = hit
  selectedModrinthVersionId.value = null
  modrinthVersions.value = []
  loadingModrinthVersions.value = true
  sourceError.value = null
  try {
    const list = await invoke<ModrinthVersionLite[]>('list_modrinth_versions', {
      projectId: hit.project_id,
      loader: null,
      gameVersion: null,
    })
    modrinthVersions.value = list
    selectedModrinthVersionId.value = list[0]?.id ?? null
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    loadingModrinthVersions.value = false
  }
}

async function installSelectedModpack(versionId: string) {
  if (!props.isTauri || !selectedModrinthHit.value) return
  installingModpack.value = true
  installProgress.value = { instanceId: '', stage: 'download', message: 'Downloading .mrpack...', current: 0, total: 1 }
  sourceError.value = null
  try {
    const created = await invoke('install_modrinth_modpack', {
      payload: {
        versionId,
        name: instanceName.value.trim() || selectedModrinthHit.value.title,
        groupName: normalizedGroupName(),
      },
    })
    emit('imported', created)
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    installingModpack.value = false
    installProgress.value = null
  }
}

async function submitImportArchive() {
  if (!props.isTauri || !importFilePath.value.trim()) return
  importingArchive.value = true
  sourceError.value = null
  try {
    const created = await invoke('import_local_archive', {
      payload: {
        filePath: importFilePath.value.trim(),
        name: instanceName.value.trim() || null,
        groupName: normalizedGroupName(),
        gameVersion: importGameVersion.value.trim() || null,
      },
    })
    emit('imported', created)
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    importingArchive.value = false
  }
}

async function searchCurseForge(append = false) {
  const isAppend = append === true
  if (!props.isTauri || !cfQuery.value.trim()) return
  if (isAppend) {
    if (searchingCf.value || loadingMoreCf.value || !cfHasMore.value) return
    loadingMoreCf.value = true
  } else {
    searchingCf.value = true
    cfHasMore.value = true
    sourceError.value = null
  }
  const offset = isAppend ? cfResults.value.length : 0
  try {
    const batch = await invoke<CurseForgeModHit[]>('search_curseforge', {
      query: cfQuery.value.trim(),
      classId: 4471,
      gameVersion: null,
      limit: CF_PAGE_SIZE,
      offset,
    })
    if (batch.length < CF_PAGE_SIZE) cfHasMore.value = false
    if (isAppend) {
      const seen = new Set(cfResults.value.map((h) => h.id))
      cfResults.value = [...cfResults.value, ...batch.filter((h) => !seen.has(h.id))]
    } else {
      cfResults.value = batch
    }
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    searchingCf.value = false
    loadingMoreCf.value = false
  }
}

function handleCfScroll(ev: Event) {
  const el = ev.target as HTMLElement | null
  if (!el || searchingCf.value || loadingMoreCf.value) return
  if (el.scrollTop + el.clientHeight >= el.scrollHeight - 140) {
    void searchCurseForge(true)
  }
}

const filteredVersions = computed(() => {
  const q = versionSearch.value.trim().toLowerCase()
  return mojangRows.value.filter((row) => {
    const type = rowVersionType(row)
    const isRelease = type === 'release'
    const isSnapshot = type === 'snapshot'
    const isBeta = type === 'old_beta'
    const isAlpha = type === 'old_alpha'
    const isExperiment = !isRelease && !isSnapshot && !isBeta && !isAlpha
    if (isRelease && !filterReleases.value) return false
    if (isSnapshot && !filterSnapshots.value) return false
    if (isBeta && !filterBetas.value) return false
    if (isAlpha && !filterAlphas.value) return false
    if (isExperiment && !filterExperiments.value) return false
    if (q && !row.id.toLowerCase().includes(q)) return false
    return true
  })
})

const suggestedName = computed(() => {
  if (activeSource.value === 'bedrock') {
    const sel = selectedBedrockEntry.value
    if (sel && bedrockFamily.value.trim().toLowerCase() === sel.packageFamilyName.toLowerCase()) {
      return `Minecraft Bedrock ${sel.version}`
    }
    return bedrockFamily.value.trim().toLowerCase() === BEDROCK_PREVIEW_FAMILY.toLowerCase()
      ? 'Minecraft Bedrock Preview'
      : 'Minecraft Bedrock'
  }
  if (activeSource.value === 'modrinth' && selectedModrinthHit.value) return selectedModrinthHit.value.title
  return selectedVersion.value || 'New Instance'
})

const latestReleaseId = computed(
  () => mojangRows.value.find((r) => rowVersionType(r) === 'release')?.id ?? null,
)

onMounted(async () => {
  if (!props.isTauri) return
  if (mojangRows.value.length === 0) {
    void refreshMojangVersions(false)
  }
  try {
    unlistenProgress = await listen<LaunchProgressPayload>('launch-progress', (event) => {
      if (installingModpack.value) {
        installProgress.value = event.payload
      }
    })
    unlistenBedrockProgress = await listen<BedrockProgressPayload>('bedrock-progress', (event) => {
      if (creatingBedrock.value) {
        bedrockProgress.value = event.payload
      }
    })
  } catch {
    // Non-fatal in web preview
  }
})

onBeforeUnmount(() => {
  if (modrinthDebounce !== null) window.clearTimeout(modrinthDebounce)
  if (unlistenProgress) {
    unlistenProgress()
    unlistenProgress = null
  }
  if (unlistenBedrockProgress) {
    unlistenBedrockProgress()
    unlistenBedrockProgress = null
  }
})

async function refreshMojangVersions(forceAll?: boolean, forceRefresh?: boolean) {
  if (!props.isTauri) return
  const includeSnapshots =
    forceAll === true ||
    filterSnapshots.value ||
    filterBetas.value ||
    filterAlphas.value ||
    filterExperiments.value
  loadingVersions.value = true
  versionError.value = null
  try {
    const list = await invoke<MojangVersionRow[]>('fetch_mojang_versions', {
      includeSnapshots,
      forceRefresh: forceRefresh === true,
    })
    mojangRows.value = list
    if (includeSnapshots) hasAllVersionsLoaded.value = true
    if (list.length > 0 && !list.some((r) => r.id === selectedVersion.value)) {
      selectedVersion.value = list.find((r) => rowVersionType(r) === 'release')?.id ?? list[0].id
    }
  } catch (e) {
    versionError.value = String(e)
  } finally {
    loadingVersions.value = false
  }
}

async function searchModrinth(append = false) {
  const isAppend = append === true
  if (!props.isTauri) return
  if (isAppend) {
    if (searchingModrinth.value || loadingMoreModrinth.value || !modrinthHasMore.value) return
    loadingMoreModrinth.value = true
  } else {
    searchingModrinth.value = true
    modrinthLoadedOnce.value = true
    modrinthHasMore.value = true
    selectedModrinthHit.value = null
    selectedModrinthVersionId.value = null
    modrinthVersions.value = []
    sourceError.value = null
  }
  const offset = isAppend ? modrinthResults.value.length : 0
  try {
    const batch = await invoke<ModrinthProjectHit[]>('search_modrinth', {
      query: modrinthQuery.value.trim(),
      projectType: 'modpack',
      loader: modrinthLoader.value || null,
      gameVersion: modrinthGameVer.value.trim() || null,
      index: modrinthSort.value,
      limit: MR_PAGE_SIZE,
      offset,
    })
    if (batch.length < MR_PAGE_SIZE) modrinthHasMore.value = false
    if (isAppend) {
      const seen = new Set(modrinthResults.value.map((h) => h.project_id))
      modrinthResults.value = [...modrinthResults.value, ...batch.filter((h) => !seen.has(h.project_id))]
    } else {
      modrinthResults.value = batch
    }
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    searchingModrinth.value = false
    loadingMoreModrinth.value = false
  }
}

function handleModrinthScroll(ev: Event) {
  const el = ev.target as HTMLElement | null
  if (!el || searchingModrinth.value || loadingMoreModrinth.value) return
  if (el.scrollTop + el.clientHeight >= el.scrollHeight - 140) {
    void searchModrinth(true)
  }
}

const okDisabled = computed(() => {
  if (!props.isTauri || installingModpack.value || importingArchive.value || creatingBedrock.value) return true
  if (activeSource.value === 'custom') return false
  if (activeSource.value === 'bedrock') return !bedrockFamily.value.trim()
  if (activeSource.value === 'modrinth') return !selectedModrinthVersionId.value
  if (activeSource.value === 'import') return !importFilePath.value.trim()
  return true
})

const okLabel = computed(() => {
  if (installingModpack.value || creatingBedrock.value) return 'Installing...'
  if (importingArchive.value) return 'Importing...'
  if (activeSource.value === 'modrinth') return 'Install'
  if (activeSource.value === 'import') return 'Import'
  return 'OK'
})

function handleOk() {
  if (activeSource.value === 'modrinth') {
    if (selectedModrinthVersionId.value) {
      void installSelectedModpack(selectedModrinthVersionId.value)
    }
    return
  }
  if (activeSource.value === 'import') {
    void submitImportArchive()
    return
  }
  if (activeSource.value === 'bedrock') {
    void submitCreateBedrock()
    return
  }
  if (activeSource.value !== 'custom') {
    return
  }
  const loader = selectedLoader.value === 'None' ? 'vanilla' : selectedLoader.value.toLowerCase()
  emit('created', {
    name: instanceName.value.trim() || `${selectedVersion.value}`,
    edition: 'java',
    gameVersion: selectedVersion.value,
    loader,
    loaderVersion:
      loader === 'fabric' || loader === 'quilt'
        ? selectedLoaderVersion.value || null
        : null,
    memoryMb: props.defaultMemoryMb ?? 4096,
    groupName: normalizedGroupName(),
    iconKey: instanceIconKey.value,
  })
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- Top Metadata Row -->
    <div class="flex shrink-0 items-center gap-4">
      <button
        type="button"
        title="Choose instance icon"
        class="flex h-[84px] w-[84px] shrink-0 items-center justify-center rounded-[12px] border border-[#262632] bg-[#14141A] p-2.5 transition hover:border-[#10B981] hover:bg-[#161D1A]"
        @click="showIconPicker = true"
      >
        <img :src="resolveInstanceIcon(instanceIconKey)" alt="Instance icon" class="h-full w-full object-contain" />
      </button>

      <div class="grid flex-1 grid-cols-[72px_1fr] items-center gap-x-3 gap-y-2 text-[12px]">
        <label class="text-right text-[#A1A1AA]">Name:</label>
        <input
          v-model="instanceName"
          :placeholder="suggestedName"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />

        <label class="text-right text-[#A1A1AA]">Group:</label>
        <input
          v-model="instanceGroup"
          list="pf-existing-groups"
          placeholder="No group"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />

        <label class="text-right text-[#A1A1AA]">Location:</label>
        <select
          v-model="instanceLocation"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
        >
          <option>Default (instances)</option>
        </select>
      </div>
      <datalist id="pf-existing-groups">
        <option v-for="g in (existingGroups ?? [])" :key="g" :value="g" />
      </datalist>
    </div>

    <!-- Middle 2-Column Split -->
    <div class="flex min-h-0 flex-1 gap-3">
      <!-- Left Source Sidebar (~185px) -->
      <aside class="flex w-[185px] shrink-0 flex-col gap-0.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
        <button
          v-for="s in sources"
          :key="s.id"
          type="button"
          class="flex items-center gap-2 rounded-[7px] px-2.5 py-[6px] text-left text-[12px] transition"
          :class="
            activeSource === s.id
              ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]'
              : 'text-[#D4D4D8] hover:bg-[#181822] hover:text-[#FAFAFA]'
          "
          @click="activeSource = s.id"
        >
          <img :src="s.icon" alt="" class="h-4 w-4 shrink-0 object-contain" />
          <span class="truncate">{{ s.label }}</span>
        </button>
      </aside>

      <!-- Right Source Panel -->
      <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <!-- Custom Source -->
        <template v-if="activeSource === 'custom'">
          <h2 class="mb-2 shrink-0 text-[15px] font-bold text-[#FAFAFA]">Custom</h2>

          <!-- Top: Minecraft Versions Table + Filter -->
          <div class="flex min-h-0 flex-1 gap-3">
            <div class="flex min-h-0 flex-1 flex-col gap-2">
              <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#111116]">
                <table class="w-full border-collapse text-left text-[12px]">
                  <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                    <tr class="border-b border-[#24242E]">
                      <th class="px-3 py-1.5 font-semibold">Version</th>
                      <th class="px-3 py-1.5 font-semibold">Released</th>
                      <th class="px-3 py-1.5 font-semibold">Type</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-if="loadingVersions && mojangRows.length === 0">
                      <td colspan="3" class="px-3 py-10 text-center text-[#A1A1AA]">
                        Loading Minecraft versions from Mojang...
                      </td>
                    </tr>
                    <tr v-else-if="filteredVersions.length === 0">
                      <td colspan="3" class="px-3 py-10 text-center text-[#71717A]">
                        {{ versionError ? 'Failed to load versions. Click Refresh to retry.' : 'No Minecraft versions match your filters.' }}
                      </td>
                    </tr>
                    <tr
                      v-for="row in filteredVersions"
                      :key="row.id"
                      class="cursor-pointer border-b border-[#1C1C24] transition"
                      :class="
                        selectedVersion === row.id
                          ? 'bg-[#10B981]/[0.18] text-[#34D399]'
                          : 'text-[#E4E4E7] hover:bg-[#181822]'
                      "
                      @click="selectedVersion = row.id"
                    >
                      <td class="px-3 py-1.5 font-medium">
                        <span v-if="latestReleaseId === row.id" class="mr-1 text-[#34D399]">★</span>{{ row.id }}
                      </td>
                      <td class="px-3 py-1.5 text-[#A1A1AA]">{{ (row.releaseTime ?? '').slice(0, 10) }}</td>
                      <td class="px-3 py-1.5 text-[#A1A1AA]">{{ rowVersionType(row) }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>

              <div class="flex shrink-0 items-center gap-2">
                <input
                  v-model="versionSearch"
                  placeholder="Search versions..."
                  class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
                />
                <button
                  type="button"
                  :disabled="!isTauri || loadingVersions"
                  class="min-w-[78px] shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-50"
                  @click="refreshMojangVersions(undefined, true)"
                >
                  {{ loadingVersions ? 'Loading' : 'Refresh' }}
                </button>
              </div>
              <div v-if="versionError" class="text-[11px] text-[#F87171]">{{ versionError }}</div>
            </div>

            <!-- Right Filter Box -->
            <div class="flex w-[140px] shrink-0 flex-col gap-1.5 pt-1 text-[12px]">
              <div class="mb-0.5 text-[11px] font-semibold text-[#A1A1AA]">Filter</div>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="filterReleases" type="checkbox" class="accent-[#10B981]" />
                Releases
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="filterSnapshots" type="checkbox" class="accent-[#10B981]" />
                Snapshots
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="filterBetas" type="checkbox" class="accent-[#10B981]" />
                Betas
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="filterAlphas" type="checkbox" class="accent-[#10B981]" />
                Alphas
              </label>
              <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                <input v-model="filterExperiments" type="checkbox" class="accent-[#10B981]" />
                Experiments
              </label>
            </div>
          </div>

          <!-- Bottom: Mod Loader Section -->
          <div class="mt-3 flex h-[175px] shrink-0 gap-3">
            <div class="flex min-h-0 flex-1 flex-col gap-2">
              <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#111116] text-[12px]">
                <div v-if="selectedLoader === 'None'" class="flex h-full items-center justify-center text-[#71717A]">
                  No mod loader is selected.
                </div>
                <div
                  v-else-if="selectedLoader !== 'Fabric' && selectedLoader !== 'Quilt'"
                  class="flex h-full items-center justify-center px-4 text-center text-[#A1A1AA]"
                >
                  {{ selectedLoader }} installer support arrives in a follow-up slice.
                </div>
                <div v-else-if="loadingLoaders" class="flex h-full items-center justify-center text-[#A1A1AA]">
                  Loading {{ selectedLoader }} versions...
                </div>
                <div v-else-if="loaderError" class="p-3 text-[#F87171]">{{ loaderError }}</div>
                <table v-else class="w-full border-collapse text-left">
                  <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                    <tr class="border-b border-[#24242E]">
                      <th class="px-3 py-1 font-semibold">{{ selectedLoader }} Version</th>
                      <th class="px-3 py-1 font-semibold">Stability</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr
                      v-for="lv in filteredLoaderVersions"
                      :key="lv.version"
                      class="cursor-pointer border-b border-[#1C1C24]"
                      :class="selectedLoaderVersion === lv.version ? 'bg-[#10B981]/[0.18] text-[#34D399]' : 'text-[#E4E4E7] hover:bg-[#181822]'"
                      @click="selectedLoaderVersion = lv.version"
                    >
                      <td class="px-3 py-1 font-mono">{{ lv.version }}</td>
                      <td class="px-3 py-1 text-[11px]" :class="lv.stable ? 'text-[#34D399]' : 'text-[#71717A]'">
                        {{ lv.stable ? 'stable' : 'beta' }}
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <div class="flex shrink-0 items-center gap-2">
                <input
                  v-model="loaderSearch"
                  placeholder="Search loader versions..."
                  class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
                />
                <button
                  type="button"
                  :disabled="!isTauri || loadingLoaders || (selectedLoader !== 'Fabric' && selectedLoader !== 'Quilt')"
                  class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
                  @click="refreshLoaderVersions"
                >
                  Refresh
                </button>
              </div>
            </div>

            <div class="flex w-[140px] shrink-0 flex-col gap-1 pt-1 text-[12px]">
              <div class="mb-0.5 text-[11px] font-semibold text-[#A1A1AA]">Mod Loader</div>
              <label
                v-for="l in loaderOptions"
                :key="l"
                class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]"
              >
                <input v-model="selectedLoader" type="radio" :value="l" class="accent-[#10B981]" />
                <img v-if="loaderIconPath(l)" :src="loaderIconPath(l)!" alt="" class="h-3.5 w-3.5 shrink-0 object-contain" />
                <span>{{ l }}</span>
              </label>
            </div>
          </div>
        </template>

        <!-- Modrinth Source -->
        <template v-else-if="activeSource === 'modrinth'">
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">Modrinth</h2>
          <div v-if="sourceError" class="mb-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200">
            {{ sourceError }}
          </div>
          <form class="mb-3 flex flex-wrap gap-2" @submit.prevent="searchModrinth(false)">
            <input
              v-model="modrinthQuery"
              placeholder="Search Modrinth modpacks..."
              class="min-w-[180px] flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <select
              v-model="modrinthLoader"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            >
              <option value="">All Loaders</option>
              <option value="fabric">Fabric</option>
              <option value="quilt">Quilt</option>
              <option value="forge">Forge</option>
              <option value="neoforge">NeoForge</option>
            </select>
            <input
              v-model="modrinthGameVer"
              placeholder="MC ver (e.g. 1.21.1)"
              class="w-32 rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <select
              v-model="modrinthSort"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            >
              <option value="downloads">Downloads</option>
              <option value="relevance">Relevance</option>
              <option value="follows">Follows</option>
              <option value="updated">Updated</option>
              <option value="newest">Newest</option>
            </select>
            <button
              type="submit"
              :disabled="!isTauri || searchingModrinth"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-white disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              {{ searchingModrinth ? 'Searching' : 'Search' }}
            </button>
          </form>
          <div
            v-if="installingModpack && installProgress"
            class="mb-2 rounded-[8px] border border-[#10B981]/35 bg-[#101A16] px-3 py-2 text-[11px]"
          >
            <div class="flex items-center justify-between text-[#D4D4D8]">
              <span class="truncate">{{ installProgress.message }}</span>
              <span class="font-mono text-[#34D399]">{{ installProgress.current }}/{{ installProgress.total }}</span>
            </div>
            <div class="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-[#1E2A25]">
              <div
                class="h-full bg-[#10B981] transition-all"
                :style="{
                  width: `${installProgress.total > 0 ? Math.min(100, Math.round((installProgress.current / installProgress.total) * 100)) : 15}%`,
                }"
              />
            </div>
          </div>
          <div class="flex min-h-0 flex-1 gap-3">
            <div
              class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3"
              @scroll="handleModrinthScroll"
            >
              <div v-if="searchingModrinth && modrinthResults.length === 0" class="py-10 text-center text-xs text-[#71717A]">
                Loading popular modpacks from Modrinth...
              </div>
              <div v-else-if="modrinthResults.length === 0" class="py-10 text-center text-xs text-[#71717A]">
                No modpacks matched your search.
              </div>
              <button
                v-for="hit in modrinthResults"
                :key="hit.project_id"
                type="button"
                class="flex w-full items-start gap-3 rounded-[8px] border px-3 py-2 text-left text-xs transition"
                :class="
                  selectedModrinthHit?.project_id === hit.project_id
                    ? 'border-[#10B981] bg-[#121B18]'
                    : 'border-[#24242F] bg-[#16161D] hover:border-[#363646]'
                "
                @click="selectModrinthProject(hit)"
              >
                <img
                  v-if="hit.icon_url && hit.icon_url.startsWith('https://cdn.modrinth.com/')"
                  :src="hit.icon_url"
                  alt=""
                  class="h-10 w-10 shrink-0 rounded-md border border-[#2A2A35] object-cover"
                />
                <div
                  v-else
                  class="flex h-10 w-10 shrink-0 items-center justify-center rounded-md border border-[#2A2A35] bg-[#1E1E28] text-[10px] font-bold text-[#34D399]"
                >
                  MP
                </div>
                <div class="min-w-0 flex-1">
                  <div class="flex items-center justify-between gap-2">
                    <span class="truncate font-semibold text-[#34D399]">{{ hit.title }}</span>
                    <span class="shrink-0 text-[10px] text-[#71717A]">{{ hit.downloads.toLocaleString() }} dl</span>
                  </div>
                  <div v-if="hit.author" class="text-[10px] text-[#71717A]">by {{ hit.author }}</div>
                  <div class="mt-0.5 line-clamp-2 text-[#A1A1AA]">{{ hit.description }}</div>
                </div>
              </button>
              <div v-if="loadingMoreModrinth" class="py-2 text-center text-[11px] text-[#34D399]">
                Loading more...
              </div>
              <div v-else-if="modrinthResults.length > 0 && !modrinthHasMore" class="py-2 text-center text-[10px] text-[#71717A]">
                End of results
              </div>
            </div>
            <div
              v-if="selectedModrinthHit"
              class="flex w-[260px] shrink-0 flex-col gap-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3 text-xs"
            >
              <div class="font-bold text-[#FAFAFA]">{{ selectedModrinthHit.title }}</div>
              <div v-if="loadingModrinthVersions" class="text-[#71717A]">Loading versions...</div>
              <div v-else-if="modrinthVersions.length === 0" class="text-[#71717A]">No versions found.</div>
              <div
                v-for="v in modrinthVersions.slice(0, 15)"
                :key="v.id"
                class="cursor-pointer rounded-[8px] border p-2 transition"
                :class="
                  selectedModrinthVersionId === v.id
                    ? 'border-[#10B981] bg-[#121B18]'
                    : 'border-[#24242F] bg-[#16161D] hover:border-[#363646]'
                "
                @click="selectedModrinthVersionId = v.id"
              >
                <div class="flex items-center justify-between gap-1.5">
                  <span class="truncate font-semibold text-[#E4E4E7]">{{ v.version_number }}</span>
                  <span
                    class="shrink-0 rounded px-1.5 py-[1px] text-[9px] font-bold uppercase"
                    :class="
                      v.version_type === 'release'
                        ? 'bg-[#10B981]/20 text-[#34D399]'
                        : v.version_type === 'beta'
                          ? 'bg-amber-400/20 text-amber-300'
                          : 'bg-rose-400/20 text-rose-300'
                    "
                  >
                    {{ v.version_type }}
                  </span>
                </div>
                <div class="text-[10px] text-[#71717A]">
                  {{ v.game_versions.slice(0, 3).join(', ') }} · {{ v.loaders.join(', ') }}
                </div>
                <button
                  type="button"
                  :disabled="installingModpack"
                  class="mt-1.5 w-full rounded bg-[#10B981] py-1 text-[11px] font-bold text-white disabled:opacity-40"
                  @click.stop="installSelectedModpack(v.id)"
                >
                  {{ installingModpack ? 'Installing...' : 'Install Modpack' }}
                </button>
              </div>
            </div>
          </div>
        </template>

        <!-- Import Local Archive Source -->
        <template v-else-if="activeSource === 'import'">
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">Import (`.mrpack` / `.zip`)</h2>
          <div v-if="sourceError" class="mb-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200">
            {{ sourceError }}
          </div>
          <form class="max-w-lg space-y-3 rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]" @submit.prevent="submitImportArchive">
            <div>
              <label class="mb-1 block text-[#A1A1AA]">Path to `.mrpack` or `.zip` file</label>
              <div class="flex gap-2">
                <input
                  v-model="importFilePath"
                  required
                  placeholder="C:\Users\...\pack.mrpack"
                  class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
                />
                <button
                  type="button"
                  :disabled="!isTauri"
                  class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
                  @click="browseImportArchive"
                >
                  Browse...
                </button>
              </div>
            </div>
            <div>
              <label class="mb-1 block text-[#A1A1AA]">Minecraft version (used for generic `.zip` only)</label>
              <input
                v-model="importGameVersion"
                class="w-40 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
            </div>
            <button
              type="submit"
              :disabled="!isTauri || importingArchive"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-white disabled:opacity-40"
            >
              {{ importingArchive ? 'Importing...' : 'Import Archive' }}
            </button>
            <p class="text-[11px] text-[#71717A]">
              Archive extraction blocks path traversal (`..`), strips unsafe entries, and verifies SHA-1 for `.mrpack` downloads.
            </p>
          </form>
        </template>

        <!-- CurseForge Source -->
        <template v-else-if="activeSource === 'curseforge'">
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">CurseForge</h2>
          <div v-if="!cfKeyConfigured" class="mb-3 rounded-lg border border-amber-400/35 bg-amber-400/10 px-3 py-2 text-[11px] text-amber-200">
            Configure your CurseForge API key in Settings → Services (stored in OS keyring) or set <code>PRISMFORK_CURSEFORGE_API_KEY</code>.
          </div>
          <div v-if="sourceError" class="mb-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200">
            {{ sourceError }}
          </div>
          <form class="mb-3 flex gap-2" @submit.prevent="searchCurseForge(false)">
            <input
              v-model="cfQuery"
              placeholder="Search CurseForge modpacks..."
              class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || searchingCf || !cfKeyConfigured"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-white disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              {{ searchingCf ? '...' : 'Search' }}
            </button>
          </form>
          <div
            class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3"
            @scroll="handleCfScroll"
          >
            <div v-if="cfResults.length === 0" class="py-10 text-center text-xs text-[#71717A]">
              Search CurseForge modpacks using your API key.
            </div>
            <div
              v-for="hit in cfResults"
              :key="hit.id"
              class="rounded-[8px] border border-[#24242F] bg-[#16161D] px-3 py-2 text-xs"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-semibold text-[#34D399]">{{ hit.name }}</span>
                <span class="text-[10px] text-[#71717A]">{{ hit.downloadCount.toLocaleString() }} dl</span>
              </div>
              <div class="mt-0.5 line-clamp-2 text-[#A1A1AA]">{{ hit.summary }}</div>
            </div>
            <div v-if="loadingMoreCf" class="py-2 text-center text-[11px] text-[#34D399]">
              Loading more...
            </div>
            <div v-else-if="cfResults.length > 0 && !cfHasMore" class="py-2 text-center text-[10px] text-[#71717A]">
              End of results
            </div>
          </div>
        </template>

        <!-- Minecraft Bedrock Source (ported from PrismFork BedrockPage.cpp) -->
        <template v-else-if="activeSource === 'bedrock'">
          <div class="mb-2 flex shrink-0 items-center justify-between gap-3">
            <p class="text-[12px] text-[#D4D4D8]">
              Create a Minecraft: Bedrock Edition instance from an installed package or download a release/preview build.
            </p>
            <button
              type="button"
              :disabled="!isTauri || loadingBedrock || creatingBedrock"
              class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-50"
              @click="refreshBedrockVersions(true)"
            >
              {{ loadingBedrock ? 'Refreshing...' : 'Refresh' }}
            </button>
          </div>

          <div v-if="bedrockError" class="mb-2 shrink-0 whitespace-pre-wrap rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200">
            {{ bedrockError }}
          </div>

          <!-- Filter Row -->
          <div class="mb-2 flex shrink-0 flex-wrap items-center gap-3 text-[12px]">
            <label class="flex items-center gap-1.5 text-[#D4D4D8]">
              <span>Channel:</span>
              <select v-model="bedrockFilterChannel" class="rounded-[7px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA]">
                <option value="">All</option>
                <option value="Release">Release</option>
                <option value="Preview">Preview</option>
                <option value="Beta">Beta</option>
              </select>
            </label>
            <label class="flex items-center gap-1.5 text-[#D4D4D8]">
              <span>Status:</span>
              <select v-model="bedrockFilterStatus" class="rounded-[7px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA]">
                <option value="">All</option>
                <option value="installed">Installed</option>
                <option value="not_installed">Not installed</option>
              </select>
            </label>
            <label class="flex items-center gap-1.5 text-[#D4D4D8]">
              <span>Package:</span>
              <select v-model="bedrockFilterPkg" class="rounded-[7px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA]">
                <option value="">All</option>
                <option value="GDK">GDK</option>
                <option value="UWP">UWP</option>
              </select>
            </label>
          </div>

          <!-- Version Table -->
          <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#111116]">
            <table class="w-full border-collapse text-left text-[12px]">
              <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                <tr class="border-b border-[#24242E]">
                  <th class="px-3 py-1.5 font-semibold">Version</th>
                  <th class="px-3 py-1.5 font-semibold">Type</th>
                  <th class="px-3 py-1.5 font-semibold">Status</th>
                  <th class="px-3 py-1.5 font-semibold">Path</th>
                </tr>
              </thead>
              <tbody>
                <tr v-if="loadingBedrock && bedrockEntries.length === 0">
                  <td colspan="4" class="px-3 py-10 text-center text-[#A1A1AA]">
                    Scanning installed packages and loading Bedrock catalog...
                  </td>
                </tr>
                <tr v-else-if="filteredBedrockEntries.length === 0">
                  <td colspan="4" class="px-3 py-10 text-center text-[#71717A]">
                    No matching Minecraft Bedrock versions found. Clear filters or enter a Package Family below.
                  </td>
                </tr>
                <tr
                  v-for="entry in filteredBedrockEntries"
                  :key="`${entry.channel}:${entry.version}:${entry.isGdk ? 'gdk' : 'uwp'}`"
                  class="cursor-pointer border-b border-[#1C1C24] transition"
                  :class="
                    selectedBedrockEntry?.version === entry.version &&
                    selectedBedrockEntry?.channel === entry.channel &&
                    selectedBedrockEntry?.isGdk === entry.isGdk
                      ? 'bg-[#10B981]/[0.18] text-[#34D399]'
                      : 'text-[#E4E4E7] hover:bg-[#181822]'
                  "
                  @click="selectBedrockEntry(entry)"
                >
                  <td class="px-3 py-1.5 font-medium whitespace-nowrap">
                    <span v-if="entry.recommended" class="mr-1 text-[#34D399]">★</span>{{ entry.version }}
                  </td>
                  <td class="px-3 py-1.5 text-[#A1A1AA] whitespace-nowrap">{{ entry.channel }}</td>
                  <td class="px-3 py-1.5 whitespace-nowrap" :class="entry.isInstalled ? 'text-[#34D399]' : 'text-[#A1A1AA]'">
                    {{ entry.isInstalled ? `Installed (${entry.isGdk ? 'GDK' : 'UWP'})` : `Not installed (${entry.isGdk ? 'GDK' : 'UWP'})` }}
                  </td>
                  <td class="max-w-[260px] truncate px-3 py-1.5 font-mono text-[11px] text-[#71717A]">
                    {{ entry.installLocation || '—' }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <div v-if="bedrockHintText" class="mt-2 shrink-0 text-[11px] text-[#A1A1AA]">
            {{ bedrockHintText }}
          </div>

          <div
            v-if="creatingBedrock && bedrockProgress"
            class="mt-2 shrink-0 rounded-[8px] border border-[#10B981]/35 bg-[#101A16] px-3 py-2 text-[11px]"
          >
            <div class="flex items-center justify-between gap-2 text-[#D4D4D8]">
              <span class="truncate">{{ bedrockProgress.message }}</span>
              <span v-if="bedrockProgress.total > 1" class="shrink-0 font-mono text-[#34D399]">
                {{ Math.round((bedrockProgress.current / bedrockProgress.total) * 100) }}%
              </span>
            </div>
            <div class="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-[#1E2A25]">
              <div
                class="h-full bg-[#10B981] transition-all"
                :style="{
                  width: `${bedrockProgress.total > 0 ? Math.min(100, Math.round((bedrockProgress.current / bedrockProgress.total) * 100)) : 20}%`,
                }"
              />
            </div>
          </div>

          <!-- Package Family & Launch Mode Form -->
          <div class="mt-2.5 grid shrink-0 grid-cols-[110px_1fr] items-center gap-x-3 gap-y-2 text-[12px]">
            <label class="text-right text-[#A1A1AA]">Package Family:</label>
            <input
              v-model="bedrockFamily"
              list="pf-bedrock-families"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <datalist id="pf-bedrock-families">
              <option :value="BEDROCK_RELEASE_FAMILY" />
              <option :value="BEDROCK_PREVIEW_FAMILY" />
            </datalist>

            <label class="text-right text-[#A1A1AA]">Launch Mode:</label>
            <div class="flex items-center gap-4 text-[#E4E4E7]">
              <label class="flex cursor-pointer items-center gap-2">
                <input v-model="bedrockUseUwp" type="checkbox" class="accent-[#10B981]" />
                UWP (AppsFolder)
              </label>
              <label class="flex cursor-pointer items-center gap-2">
                <input v-model="bedrockUseGdk" type="checkbox" class="accent-[#10B981]" />
                GDK
              </label>
            </div>
          </div>
        </template>

        <!-- ATLauncher / FTB / Technic Sources -->
        <template v-else-if="activeSource === 'atlauncher' || activeSource === 'ftb' || activeSource === 'technic'">
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">
            {{ sources.find((s) => s.id === activeSource)?.label }}
          </h2>
          <div v-if="sourceError" class="mb-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200">
            {{ sourceError }}
          </div>
          <form class="mb-3 flex gap-2" @submit.prevent="searchExternalCatalog">
            <input
              v-model="extQuery"
              :placeholder="`Search ${sources.find((s) => s.id === activeSource)?.label} modpacks...`"
              class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || searchingExt"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-white disabled:opacity-40"
            >
              {{ searchingExt ? '...' : 'Search' }}
            </button>
          </form>
          <div class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3">
            <div v-if="extResults.length === 0" class="py-10 text-center text-xs text-[#71717A]">
              Search public modpack catalogs. Downloadable archives can be imported in the Import tab.
            </div>
            <div
              v-for="hit in extResults"
              :key="hit.id"
              class="rounded-[8px] border border-[#24242F] bg-[#16161D] px-3 py-2 text-xs"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-semibold text-[#34D399]">{{ hit.name }}</span>
                <a
                  v-if="hit.url && hit.url.startsWith('https://')"
                  :href="hit.url"
                  target="_blank"
                  rel="noopener noreferrer"
                  class="text-[10px] text-[#38BDF8] hover:underline"
                >
                  Open
                </a>
              </div>
              <div class="mt-0.5 line-clamp-2 text-[#A1A1AA]">{{ hit.description }}</div>
            </div>
          </div>
        </template>

        <!-- FTB Legacy / FTB App Import -->
        <template v-else>
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">
            {{ sources.find((s) => s.id === activeSource)?.label }}
          </h2>
          <div class="flex flex-1 items-center justify-center rounded-[10px] border border-[#24242E] bg-[#111116] p-6 text-center text-xs text-[#A1A1AA]">
            Use the <strong class="mx-1 text-[#34D399]">Import</strong> tab to load exported `.zip` or `.mrpack` archives from FTB App / Legacy packs.
          </div>
        </template>
      </div>
    </div>

    <!-- Bottom Footer Bar -->
    <div class="flex shrink-0 items-center justify-between border-t border-[#22222B] pt-2.5 text-[12px]">
      <label class="flex items-center gap-2 text-[#71717A]">
        <input v-model="useTemplate" type="checkbox" disabled class="accent-[#10B981]" />
        Use instance template
      </label>
      <div class="flex items-center gap-2">
        <button
          type="button"
          :disabled="okDisabled"
          :title="okDisabled && activeSource !== 'custom' && activeSource !== 'bedrock' ? 'Select a version/file or use a direct catalog source' : undefined"
          class="rounded-[8px] bg-[#10B981] px-5 py-1.5 text-[12px] font-bold text-white hover:bg-[#059669] disabled:cursor-not-allowed disabled:bg-[#1E1E28] disabled:text-[#71717A]"
          @click="handleOk"
        >
          {{ okLabel }}
        </button>
        <button
          type="button"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="emit('cancel')"
        >
          Cancel
        </button>
        <button
          type="button"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
          @click="emit('help')"
        >
          Help
        </button>
      </div>
    </div>

    <!-- Full PrismFork Pick Icon Dialog -->
    <IconPickerDialog
      v-if="showIconPicker"
      :is-tauri="isTauri"
      :initial-key="instanceIconKey"
      @select="(k) => { instanceIconKey = k; userPickedIcon = true; showIconPicker = false }"
      @close="showIconPicker = false"
    />
  </div>
</template>
