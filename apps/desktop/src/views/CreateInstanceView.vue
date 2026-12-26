<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface MojangVersionRow {
  id: string
  versionType: string
  releaseTime: string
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
  }): void
  (e: 'imported', inst: unknown): void
  (e: 'cancel'): void
  (e: 'help'): void
}>()

const sources = [
  { id: 'custom', label: 'Custom' },
  { id: 'bedrock', label: 'Minecraft Bedrock' },
  { id: 'import', label: 'Import' },
  { id: 'atlauncher', label: 'ATLauncher' },
  { id: 'curseforge', label: 'CurseForge' },
  { id: 'ftb', label: 'FTB' },
  { id: 'ftb-legacy', label: 'FTB Legacy' },
  { id: 'ftb-app', label: 'FTB App Import' },
  { id: 'modrinth', label: 'Modrinth' },
  { id: 'technic', label: 'Technic' },
] as const

type SourceId = (typeof sources)[number]['id']

const activeSource = ref<SourceId>('custom')
const instanceName = ref('')
const instanceGroup = ref('')
const instanceLocation = ref('Default (instances)')
const useTemplate = ref(false)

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

// Bedrock state
const bedrockVersion = ref('1.21.50')
const bedrockChannel = ref<'release' | 'preview'>('release')

// Modrinth state
const modrinthQuery = ref('')
const modrinthSort = ref<'downloads' | 'relevance' | 'follows' | 'newest' | 'updated'>('downloads')
const modrinthResults = ref<ModrinthProjectHit[]>([])
const modrinthLoadedOnce = ref(false)
const searchingModrinth = ref(false)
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
  extResults.value = []
  if (src === 'curseforge') void refreshCfStatus()
  if (src === 'modrinth' && !modrinthLoadedOnce.value && props.isTauri) {
    void searchModrinth()
  }
})

watch([modrinthQuery, modrinthSort], () => {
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

async function searchCurseForge() {
  if (!props.isTauri || !cfQuery.value.trim()) return
  searchingCf.value = true
  sourceError.value = null
  try {
    cfResults.value = await invoke<CurseForgeModHit[]>('search_curseforge', {
      query: cfQuery.value.trim(),
      classId: 4471,
      gameVersion: null,
      limit: 20,
    })
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    searchingCf.value = false
  }
}

const filteredVersions = computed(() => {
  const q = versionSearch.value.trim().toLowerCase()
  const base = mojangRows.value.length > 0
    ? mojangRows.value
    : [{ id: '1.21.4', versionType: 'release', releaseTime: '2024-12-03' }]
  return base.filter((row) => {
    const type = row.versionType.toLowerCase()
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

const latestReleaseId = computed(
  () => mojangRows.value.find((r) => r.versionType.toLowerCase() === 'release')?.id ?? null,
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
})

async function refreshMojangVersions(forceAll?: boolean) {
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
    })
    mojangRows.value = list
    if (includeSnapshots) hasAllVersionsLoaded.value = true
    if (list.length > 0 && !list.some((r) => r.id === selectedVersion.value)) {
      selectedVersion.value = list.find((r) => r.versionType === 'release')?.id ?? list[0].id
    }
  } catch (e) {
    versionError.value = String(e)
  } finally {
    loadingVersions.value = false
  }
}

async function searchModrinth() {
  if (!props.isTauri) return
  searchingModrinth.value = true
  modrinthLoadedOnce.value = true
  selectedModrinthHit.value = null
  selectedModrinthVersionId.value = null
  modrinthVersions.value = []
  sourceError.value = null
  try {
    modrinthResults.value = await invoke<ModrinthProjectHit[]>('search_modrinth', {
      query: modrinthQuery.value.trim(),
      projectType: 'modpack',
      loader: null,
      gameVersion: null,
      index: modrinthSort.value,
      limit: 24,
    })
  } catch (e) {
    sourceError.value = String(e)
  } finally {
    searchingModrinth.value = false
  }
}

const okDisabled = computed(() => {
  if (!props.isTauri || installingModpack.value || importingArchive.value) return true
  if (activeSource.value === 'custom' || activeSource.value === 'bedrock') return false
  if (activeSource.value === 'modrinth') return !selectedModrinthVersionId.value
  if (activeSource.value === 'import') return !importFilePath.value.trim()
  return true
})

const okLabel = computed(() => {
  if (installingModpack.value) return 'Installing...'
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
  if (activeSource.value !== 'custom' && activeSource.value !== 'bedrock') {
    return
  }
  const edition = activeSource.value === 'bedrock' ? 'bedrock' : 'java'
  const gameVersion = edition === 'bedrock' ? bedrockVersion.value.trim() || '1.21.50' : selectedVersion.value
  const loader = edition === 'bedrock'
    ? bedrockChannel.value
    : selectedLoader.value === 'None'
      ? 'vanilla'
      : selectedLoader.value.toLowerCase()
  const fallbackName = edition === 'bedrock' ? `Bedrock ${gameVersion}` : `${gameVersion}`
  emit('created', {
    name: instanceName.value.trim() || fallbackName,
    edition,
    gameVersion,
    loader,
    loaderVersion:
      edition === 'java' && (loader === 'fabric' || loader === 'quilt')
        ? selectedLoaderVersion.value || null
        : null,
    memoryMb: props.defaultMemoryMb ?? 4096,
    groupName: normalizedGroupName(),
  })
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- Top Metadata Row -->
    <div class="flex shrink-0 items-center gap-4">
      <button
        type="button"
        title="Instance icon"
        class="flex h-[80px] w-[80px] shrink-0 items-center justify-center rounded-[12px] border border-[#262632] bg-[#14141A] text-xl font-bold text-[#34D399]"
      >
        <svg width="34" height="34" viewBox="0 0 32 32" fill="none">
          <path d="M16 3L29 27H3L16 3Z" fill="#10B981" fill-opacity="0.16" stroke="#34D399" stroke-width="2" />
          <path d="M16 11L22.5 23H9.5L16 11Z" fill="#34D399" fill-opacity="0.72" />
        </svg>
      </button>

      <div class="grid flex-1 grid-cols-[72px_1fr] items-center gap-x-3 gap-y-2 text-[12px]">
        <label class="text-right text-[#A1A1AA]">Name:</label>
        <input
          v-model="instanceName"
          placeholder="New Instance"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />

        <label class="text-right text-[#A1A1AA]">Group:</label>
        <input
          v-model="instanceGroup"
          list="pf-existing-groups"
          placeholder="No group"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
        <datalist id="pf-existing-groups">
          <option v-for="g in (existingGroups ?? [])" :key="g" :value="g" />
        </datalist>

        <label class="text-right text-[#A1A1AA]">Location:</label>
        <select
          v-model="instanceLocation"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
        >
          <option>Default (instances)</option>
        </select>
      </div>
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
          <span class="h-2 w-2 shrink-0 rounded-sm" :class="activeSource === s.id ? 'bg-[#34D399]' : 'bg-[#3A3A4A]'" />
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
                      <td class="px-3 py-1.5 text-[#A1A1AA]">{{ row.releaseTime.slice(0, 10) }}</td>
                      <td class="px-3 py-1.5 text-[#A1A1AA]">{{ row.versionType }}</td>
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
                  class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
                  @click="refreshMojangVersions(undefined)"
                >
                  {{ loadingVersions ? '...' : 'Refresh' }}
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
                {{ l }}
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
          <form class="mb-3 flex gap-2" @submit.prevent="searchModrinth">
            <input
              v-model="modrinthQuery"
              placeholder="Search Modrinth modpacks..."
              class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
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
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              {{ searchingModrinth ? '...' : 'Search' }}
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
            <div class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3">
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
                <div class="truncate font-semibold text-[#E4E4E7]">{{ v.version_number }}</div>
                <div class="text-[10px] text-[#71717A]">
                  {{ v.game_versions.slice(0, 3).join(', ') }} · {{ v.loaders.join(', ') }}
                </div>
                <button
                  type="button"
                  :disabled="installingModpack"
                  class="mt-1.5 w-full rounded bg-[#10B981] py-1 text-[11px] font-bold text-[#022C22] disabled:opacity-40"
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
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40"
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
          <form class="mb-3 flex gap-2" @submit.prevent="searchCurseForge">
            <input
              v-model="cfQuery"
              placeholder="Search CurseForge modpacks..."
              class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || searchingCf || !cfKeyConfigured"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              {{ searchingCf ? '...' : 'Search' }}
            </button>
          </form>
          <div class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3">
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
          </div>
        </template>

        <!-- Minecraft Bedrock Source -->
        <template v-else-if="activeSource === 'bedrock'">
          <h2 class="mb-2 text-[15px] font-bold text-[#FAFAFA]">Minecraft Bedrock</h2>
          <div class="max-w-md space-y-3 rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-[12px]">
            <div>
              <label class="mb-1 block text-[#A1A1AA]">Channel</label>
              <select
                v-model="bedrockChannel"
                class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]"
              >
                <option value="release">Release</option>
                <option value="preview">Preview</option>
              </select>
            </div>
            <div>
              <label class="mb-1 block text-[#A1A1AA]">Version</label>
              <input
                v-model="bedrockVersion"
                class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
            </div>
            <p class="text-[11px] text-[#71717A]">
              Creates a Bedrock Edition entry. Launching uses the native Windows runtime, mcpelauncher on Linux, or Wine/CrossOver on macOS when detected.
            </p>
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
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:opacity-40"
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
          class="rounded-[8px] bg-[#10B981] px-5 py-1.5 text-[12px] font-bold text-[#022C22] hover:bg-[#34D399] disabled:cursor-not-allowed disabled:bg-[#1E1E28] disabled:text-[#71717A]"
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
  </div>
</template>
