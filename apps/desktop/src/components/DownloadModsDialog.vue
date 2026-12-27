<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface ModrinthHit {
  project_id: string
  slug: string
  title: string
  description: string
  downloads: number
  icon_url?: string | null
  author?: string | null
}

interface ModrinthCategoryTag {
  name: string
  project_type: string
  header: string
}

interface ModrinthVer {
  id: string
  name: string
  version_number: string
  version_type: string
  game_versions: string[]
  loaders: string[]
}

interface ModrinthDetails {
  id: string
  slug: string
  title: string
  description: string
  body: string
  downloads: number
  followers: number
  icon_url?: string | null
  source_url?: string | null
  wiki_url?: string | null
  issues_url?: string | null
  categories: string[]
}

interface CurseForgeCategory {
  id: number
  name: string
}

interface CfHit {
  id: number
  slug: string
  name: string
  summary: string
  downloadCount: number
  logoUrl?: string | null
  homepageUrl?: string | null
  author?: string | null
}

interface CfFile {
  id: number
  displayName: string
  fileName: string
  releaseType: number
  downloadUrl?: string | null
  sha1?: string | null
  gameVersions: string[]
}

interface MojangVerRow {
  id: string
  versionType?: string
  type?: string
}

interface QueuedDownload {
  key: string
  source: 'modrinth' | 'curseforge'
  projectId: string
  title: string
  iconUrl: string | null
  versionId: string
  versionLabel: string
  cfModId?: number
  cfFileId?: number
}

const props = defineProps<{
  isTauri: boolean
  instanceId: string
  instanceName: string
  category: 'mods' | 'resourcepacks' | 'shaderpacks' | 'datapacks'
  loader: string
  gameVersion: string
  installedNames: string[]
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'installed', summary: string): void
}>()

type Source = 'modrinth' | 'curseforge'
const source = ref<Source>('modrinth')
const showFilters = ref(false)
const showMoreLoaders = ref(false)
const showAllMcVersions = ref(false)
const showReview = ref(false)
const showConfirmClose = ref(false)

const PRIMARY_LOADERS = [
  { id: 'neoforge', label: 'NeoForge' },
  { id: 'forge', label: 'Forge' },
  { id: 'fabric', label: 'Fabric' },
  { id: 'quilt', label: 'Quilt' },
] as const

const EXTENDED_LOADERS = [
  { id: 'liteloader', label: 'LiteLoader' },
  { id: 'babric', label: 'Babric' },
  { id: 'bta-babric', label: 'BTA (Babric)' },
  { id: 'legacy-fabric', label: 'Legacy Fabric' },
  { id: 'ornithe', label: 'Ornithe' },
  { id: 'rift', label: 'Rift' },
] as const

const query = ref('')
const sortBy = ref<'relevance' | 'downloads' | 'follows' | 'updated' | 'newest'>('relevance')
// Exact PrismLauncher FlameAPI.cpp sortField IDs (1..=8)
const cfSortField = ref<number>(1)
const installDeps = ref(props.category === 'mods')

// Exact PrismFork ModFilterWidget state
const availableCategories = ref<ModrinthCategoryTag[]>([])
const selectedCategories = ref<string[]>([])
const cfCategories = ref<CurseForgeCategory[]>([])
const selectedCfCategories = ref<number[]>([])
const selectedLoaders = ref<string[]>(
  props.category === 'mods' && props.loader && props.loader.toLowerCase() !== 'vanilla'
    ? [props.loader.toLowerCase()]
    : [],
)
const allMcVersions = ref<MojangVerRow[]>([])
const mcVersionFilterText = ref('')
const selectedGameVersions = ref<string[]>(props.gameVersion ? [props.gameVersion] : [])
const envClient = ref(false)
const envServer = ref(false)
const hideInstalled = ref(false)
const openSourceOnly = ref(false)
const relRelease = ref(true)
const relBeta = ref(true)
const relAlpha = ref(true)

const searching = ref(false)
const loadingMore = ref(false)
const mrHasMore = ref(true)
const cfHasMore = ref(true)
const PAGE_SIZE = 30
const errorMsg = ref<string | null>(null)
const cfKeyConfigured = ref(false)
const cfKeyInput = ref('')
const savingCfKey = ref(false)

// Modrinth state
const mrHits = ref<ModrinthHit[]>([])
const mrSelected = ref<ModrinthHit | null>(null)
const mrDetails = ref<ModrinthDetails | null>(null)
const mrVersions = ref<ModrinthVer[]>([])
const selectedMrVersionId = ref('')
const loadingDetails = ref(false)

// CurseForge state
const cfHits = ref<CfHit[]>([])
const cfSelected = ref<CfHit | null>(null)
const cfDescription = ref('')
const cfFiles = ref<CfFile[]>([])
const selectedCfFileId = ref<number | null>(null)
const loadingCfFiles = ref(false)

// Queue
const queue = ref<QueuedDownload[]>([])
const installing = ref(false)
const installStatusText = ref('')
let searchTimer: number | null = null

const installedLowerSet = computed(() => {
  const s = new Set<string>()
  for (const raw of props.installedNames) {
    const clean = raw.trim().toLowerCase()
    if (clean) s.add(clean)
  }
  return s
})

function isHitInstalled(title: string, slug?: string): boolean {
  const t = title.trim().toLowerCase()
  const sl = (slug ?? '').trim().toLowerCase()
  for (const name of installedLowerSet.value) {
    if (name === t || (sl && name.includes(sl)) || (t.length >= 4 && name.includes(t))) {
      return true
    }
  }
  return false
}

const visibleMrHits = computed(() =>
  hideInstalled.value ? mrHits.value.filter((h) => !isHitInstalled(h.title, h.slug)) : mrHits.value,
)

const visibleCfHits = computed(() =>
  hideInstalled.value ? cfHits.value.filter((h) => !isHitInstalled(h.name, h.slug)) : cfHits.value,
)

const filteredMrVersions = computed(() =>
  mrVersions.value.filter((v) => {
    const t = v.version_type.toLowerCase()
    if (t === 'release') return relRelease.value
    if (t === 'beta') return relBeta.value
    if (t === 'alpha') return relAlpha.value
    return true
  }),
)

const filteredCfFiles = computed(() =>
  cfFiles.value.filter((f) => {
    if (f.releaseType === 1) return relRelease.value
    if (f.releaseType === 2) return relBeta.value
    if (f.releaseType === 3) return relAlpha.value
    return true
  }),
)

const visibleMcVersions = computed(() => {
  const q = mcVersionFilterText.value.trim().toLowerCase()
  return allMcVersions.value
    .filter((v) => {
      const vt = (v.versionType ?? v.type ?? '').toLowerCase()
      return showAllMcVersions.value || vt === 'release'
    })
    .filter((v) => !q || v.id.toLowerCase().includes(q))
    .slice(0, 80)
})

const categoryLabel = computed(() => {
  switch (props.category) {
    case 'resourcepacks':
      return 'resource packs'
    case 'shaderpacks':
      return 'shader packs'
    case 'datapacks':
      return 'data packs'
    default:
      return 'mods'
  }
})

const mrProjectType = computed(() => {
  if (props.category === 'resourcepacks') return 'resourcepack'
  if (props.category === 'shaderpacks') return 'shader'
  if (props.category === 'datapacks') return 'datapack'
  return 'mod'
})

const cfClassId = computed(() => {
  if (props.category === 'resourcepacks') return 12
  if (props.category === 'shaderpacks') return 6552
  if (props.category === 'datapacks') return 6945
  return 6
})

const activeFilterCount = computed(() => {
  let n =
    (source.value === 'curseforge' ? selectedCfCategories.value.length : selectedCategories.value.length) +
    selectedGameVersions.value.length
  if (props.category === 'mods') {
    n +=
      source.value === 'curseforge'
        ? selectedLoaders.value.filter((id) => PRIMARY_LOADERS.some((p) => p.id === id)).length
        : selectedLoaders.value.length
  }
  if (source.value === 'modrinth') {
    if (envClient.value) n++
    if (envServer.value) n++
    if (openSourceOnly.value) n++
  }
  if (hideInstalled.value) n++
  if (!relRelease.value || !relBeta.value || !relAlpha.value) n++
  return n
})

const currentSelectedKey = computed(() => {
  if (source.value === 'modrinth' && mrSelected.value) return `mr:${mrSelected.value.project_id}`
  if (source.value === 'curseforge' && cfSelected.value) return `cf:${cfSelected.value.id}`
  return null
})

const isCurrentQueued = computed(() =>
  currentSelectedKey.value ? queue.value.some((q) => q.key === currentSelectedKey.value) : false,
)

const canQueueCurrent = computed(() => {
  if (source.value === 'modrinth') return Boolean(mrSelected.value && selectedMrVersionId.value)
  return Boolean(cfSelected.value && selectedCfFileId.value !== null)
})

function stripHtmlToText(raw: string): string {
  return raw
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<\/(p|div|li|h[1-6]|tr)>/gi, '\n')
    .replace(/<[^>]+>/g, ' ')
    .replace(/&nbsp;/gi, ' ')
    .replace(/&amp;/gi, '&')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;/gi, "'")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[ \t]{2,}/g, ' ')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
}

const readableBody = computed(() => {
  const raw = mrDetails.value?.body ?? ''
  if (!raw) return mrSelected.value?.description ?? ''
  return stripHtmlToText(raw).replace(/[#>*_`~]+/g, '').trim()
})

const readableCfBody = computed(() => {
  const raw = cfDescription.value
  if (!raw) return cfSelected.value?.summary ?? ''
  return stripHtmlToText(raw) || cfSelected.value?.summary || ''
})

function formatCategoryLabel(raw: string): string {
  return raw.replace(/-/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
}

function toggleArrayItem(arr: string[], value: string): string[] {
  return arr.includes(value) ? arr.filter((x) => x !== value) : [...arr, value]
}

function toggleNumberItem(arr: number[], value: number): number[] {
  return arr.includes(value) ? arr.filter((x) => x !== value) : [...arr, value]
}

async function checkCfKey() {
  if (!props.isTauri) return
  try {
    const st = await invoke<{ configured: boolean }>('curseforge_key_status')
    cfKeyConfigured.value = st.configured
  } catch {
    cfKeyConfigured.value = false
  }
}

async function loadCfCategories() {
  if (!props.isTauri || !cfKeyConfigured.value) return
  try {
    cfCategories.value = await invoke<CurseForgeCategory[]>('fetch_curseforge_categories', {
      classId: cfClassId.value,
    })
  } catch {
    cfCategories.value = []
  }
}

async function saveInlineCfKey() {
  const key = cfKeyInput.value.trim()
  if (!props.isTauri || !key) return
  savingCfKey.value = true
  errorMsg.value = null
  try {
    await invoke('set_curseforge_api_key', { apiKey: key })
    cfKeyInput.value = ''
    await checkCfKey()
    if (cfKeyConfigured.value) {
      void loadCfCategories()
      void runSearch()
    }
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    savingCfKey.value = false
  }
}

async function loadFilterMetadata() {
  if (!props.isTauri) return
  try {
    const [cats, vers] = await Promise.all([
      invoke<ModrinthCategoryTag[]>('fetch_modrinth_categories', {
        projectType: mrProjectType.value,
      }).catch(() => []),
      invoke<MojangVerRow[]>('fetch_mojang_versions', {
        includeSnapshots: true,
        forceRefresh: false,
      }).catch(() => []),
    ])
    availableCategories.value = cats
    allMcVersions.value = vers
  } catch {
    // Non-fatal
  }
}

async function runSearch(append = false) {
  const isAppend = append === true
  if (!props.isTauri) return
  if (isAppend) {
    if (searching.value || loadingMore.value) return
    if (source.value === 'modrinth' && !mrHasMore.value) return
    if (source.value === 'curseforge' && !cfHasMore.value) return
    loadingMore.value = true
  } else {
    searching.value = true
    errorMsg.value = null
  }
  if (source.value === 'modrinth') {
    if (!isAppend) {
      mrSelected.value = null
      mrDetails.value = null
      mrVersions.value = []
      selectedMrVersionId.value = ''
      mrHasMore.value = true
    }
    const offset = isAppend ? mrHits.value.length : 0
    try {
      const batch = await invoke<ModrinthHit[]>('search_modrinth_advanced', {
        filters: {
          query: query.value.trim(),
          projectType: mrProjectType.value,
          loaders: props.category === 'mods' ? selectedLoaders.value : [],
          gameVersions: selectedGameVersions.value,
          categories: selectedCategories.value,
          clientSide: envClient.value,
          serverSide: envServer.value,
          openSource: openSourceOnly.value,
          index: sortBy.value,
          limit: PAGE_SIZE,
          offset,
        },
      })
      if (batch.length < PAGE_SIZE) mrHasMore.value = false
      if (isAppend) {
        const seen = new Set(mrHits.value.map((h) => h.project_id))
        mrHits.value = [...mrHits.value, ...batch.filter((h) => !seen.has(h.project_id))]
      } else {
        mrHits.value = batch
      }
    } catch (e) {
      errorMsg.value = String(e)
    } finally {
      searching.value = false
      loadingMore.value = false
    }
  } else {
    if (!cfKeyConfigured.value) {
      searching.value = false
      loadingMore.value = false
      return
    }
    if (!isAppend) {
      cfSelected.value = null
      cfDescription.value = ''
      cfFiles.value = []
      selectedCfFileId.value = null
      cfHasMore.value = true
    }
    const offset = isAppend ? cfHits.value.length : 0
    try {
      const cfLoaders =
        props.category === 'mods'
          ? selectedLoaders.value.filter((id) => PRIMARY_LOADERS.some((p) => p.id === id))
          : []
      const batch = await invoke<CfHit[]>('search_curseforge', {
        query: query.value.trim(),
        classId: cfClassId.value,
        gameVersion: selectedGameVersions.value[0] ?? null,
        loaders: cfLoaders,
        categoryIds: selectedCfCategories.value,
        sortField: cfSortField.value,
        limit: PAGE_SIZE,
        offset,
      })
      if (batch.length < PAGE_SIZE) cfHasMore.value = false
      if (isAppend) {
        const seen = new Set(cfHits.value.map((h) => h.id))
        cfHits.value = [...cfHits.value, ...batch.filter((h) => !seen.has(h.id))]
      } else {
        cfHits.value = batch
      }
    } catch (e) {
      errorMsg.value = String(e)
    } finally {
      searching.value = false
      loadingMore.value = false
    }
  }
}

function handleResultsScroll(ev: Event) {
  const el = ev.target as HTMLElement | null
  if (!el || searching.value || loadingMore.value) return
  if (el.scrollTop + el.clientHeight >= el.scrollHeight - 140) {
    void runSearch(true)
  }
}

async function selectMrHit(hit: ModrinthHit) {
  mrSelected.value = hit
  mrDetails.value = null
  mrVersions.value = []
  selectedMrVersionId.value = ''
  loadingDetails.value = true
  errorMsg.value = null
  try {
    const primaryLoader = props.category === 'mods' && selectedLoaders.value.length === 1
      ? selectedLoaders.value[0]
      : null
    const primaryVer = selectedGameVersions.value.length === 1 ? selectedGameVersions.value[0] : null
    const [vers, details] = await Promise.all([
      invoke<ModrinthVer[]>('list_modrinth_versions', {
        projectId: hit.project_id,
        loader: primaryLoader,
        gameVersion: primaryVer,
      }),
      invoke<ModrinthDetails>('fetch_modrinth_project', {
        projectId: hit.project_id,
      }).catch(() => null),
    ])
    mrVersions.value = vers
    mrDetails.value = details
    selectedMrVersionId.value = filteredMrVersions.value[0]?.id ?? vers[0]?.id ?? ''
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingDetails.value = false
  }
}

async function selectCfHit(hit: CfHit) {
  cfSelected.value = hit
  cfDescription.value = ''
  cfFiles.value = []
  selectedCfFileId.value = null
  loadingCfFiles.value = true
  errorMsg.value = null
  try {
    const [files, desc] = await Promise.all([
      invoke<CfFile[]>('list_curseforge_files', {
        modId: hit.id,
        gameVersion: selectedGameVersions.value[0] ?? null,
      }),
      invoke<string>('fetch_curseforge_description', {
        modId: hit.id,
      }).catch(() => ''),
    ])
    if (cfSelected.value?.id !== hit.id) return
    cfFiles.value = files
    cfDescription.value = desc
    selectedCfFileId.value = filteredCfFiles.value[0]?.id ?? files[0]?.id ?? null
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    if (cfSelected.value?.id === hit.id) {
      loadingCfFiles.value = false
    }
  }
}

function toggleSelectForDownload() {
  if (!currentSelectedKey.value) return
  const existingIdx = queue.value.findIndex((q) => q.key === currentSelectedKey.value)
  if (existingIdx >= 0) {
    queue.value.splice(existingIdx, 1)
    return
  }
  if (source.value === 'modrinth' && mrSelected.value) {
    const ver = mrVersions.value.find((v) => v.id === selectedMrVersionId.value)
    if (!ver) return
    queue.value.push({
      key: currentSelectedKey.value,
      source: 'modrinth',
      projectId: mrSelected.value.project_id,
      title: mrSelected.value.title,
      iconUrl: mrSelected.value.icon_url ?? null,
      versionId: ver.id,
      versionLabel: ver.version_number,
    })
  } else if (source.value === 'curseforge' && cfSelected.value && selectedCfFileId.value !== null) {
    const file = cfFiles.value.find((f) => f.id === selectedCfFileId.value)
    if (!file) return
    queue.value.push({
      key: currentSelectedKey.value,
      source: 'curseforge',
      projectId: String(cfSelected.value.id),
      title: cfSelected.value.name,
      iconUrl: cfSelected.value.logoUrl ?? null,
      versionId: String(file.id),
      versionLabel: file.displayName,
      cfModId: cfSelected.value.id,
      cfFileId: file.id,
    })
  }
}

function clearAllFilters() {
  selectedCategories.value = []
  selectedCfCategories.value = []
  selectedLoaders.value = []
  selectedGameVersions.value = []
  envClient.value = false
  envServer.value = false
  hideInstalled.value = false
  openSourceOnly.value = false
  relRelease.value = true
  relBeta.value = true
  relAlpha.value = true
}

async function openHomepage(url: string | null | undefined) {
  if (!url || !props.isTauri) return
  try {
    await invoke('open_external_url', { url })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function confirmInstallQueue() {
  if (!props.isTauri || queue.value.length === 0) return
  installing.value = true
  errorMsg.value = null
  const installedFiles: string[] = []
  try {
    for (let i = 0; i < queue.value.length; i++) {
      const item = queue.value[i]
      installStatusText.value = `Installing (${i + 1}/${queue.value.length}): ${item.title}...`
      if (item.source === 'modrinth') {
        const files = await invoke<string[]>('install_modrinth_content', {
          payload: {
            instanceId: props.instanceId,
            category: props.category,
            versionId: item.versionId,
            installDeps: props.category === 'mods' && installDeps.value,
          },
        })
        installedFiles.push(...files)
      } else if (item.cfModId && item.cfFileId) {
        const fname = await invoke<string>('install_curseforge_content', {
          payload: {
            instanceId: props.instanceId,
            category: props.category,
            modId: item.cfModId,
            fileId: item.cfFileId,
          },
        })
        installedFiles.push(fname)
      }
    }
    const summary = `Installed ${installedFiles.length} file(s) from ${queue.value.length} selected item(s).`
    queue.value = []
    emit('installed', summary)
    emit('close')
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    installing.value = false
    installStatusText.value = ''
  }
}

function handleRequestClose() {
  if (installing.value) return
  if (queue.value.length > 0 && !showConfirmClose.value) {
    showConfirmClose.value = true
    return
  }
  emit('close')
}

watch(source, async (src) => {
  errorMsg.value = null
  if (src === 'curseforge') {
    await checkCfKey()
    if (cfKeyConfigured.value && cfCategories.value.length === 0) {
      void loadCfCategories()
    }
  }
  void runSearch()
})

watch([relRelease, relBeta, relAlpha], () => {
  if (source.value === 'modrinth' && !filteredMrVersions.value.some((v) => v.id === selectedMrVersionId.value)) {
    selectedMrVersionId.value = filteredMrVersions.value[0]?.id ?? ''
  } else if (source.value === 'curseforge' && !filteredCfFiles.value.some((f) => f.id === selectedCfFileId.value)) {
    selectedCfFileId.value = filteredCfFiles.value[0]?.id ?? null
  }
})

function scheduleSearch() {
  if (!props.isTauri) return
  if (searchTimer !== null) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    void runSearch()
  }, 350)
}

watch(
  [query, selectedLoaders, selectedGameVersions],
  () => {
    scheduleSearch()
  },
  { deep: true },
)

watch(
  [sortBy, selectedCategories, envClient, envServer, openSourceOnly],
  () => {
    if (source.value === 'modrinth') scheduleSearch()
  },
  { deep: true },
)

watch(
  [cfSortField, selectedCfCategories],
  () => {
    if (source.value === 'curseforge') scheduleSearch()
  },
  { deep: true },
)

onMounted(async () => {
  void loadFilterMetadata()
  await checkCfKey()
  if (cfKeyConfigured.value) {
    void loadCfCategories()
  }
  void runSearch()
})

onBeforeUnmount(() => {
  if (searchTimer !== null) window.clearTimeout(searchTimer)
})
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
    @click.self="handleRequestClose"
  >
    <div class="flex h-[84vh] w-full max-w-6xl flex-col overflow-hidden rounded-[12px] border border-[#2A2A38] bg-[#14141A] text-[12px] shadow-2xl">
      <!-- Title Bar -->
      <div class="flex shrink-0 items-center justify-between border-b border-[#22222B] bg-[#111116] px-4 py-2.5">
        <div class="flex items-center gap-2">
          <img
            :src="source === 'modrinth' ? '/icons/sources/modrinth.svg' : '/icons/sources/curseforge.svg'"
            alt=""
            class="h-4 w-4 object-contain"
          />
          <span class="font-semibold text-[#FAFAFA]">Download {{ categoryLabel }} — {{ instanceName }}</span>
        </div>
        <button type="button" class="px-1 text-base text-[#A1A1AA] hover:text-white" @click="handleRequestClose">×</button>
      </div>

      <div
        v-if="errorMsg"
        class="mx-3 mt-2 flex shrink-0 items-center justify-between rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200"
      >
        <span>{{ errorMsg }}</span>
        <button type="button" @click="errorMsg = null">×</button>
      </div>

      <div
        v-if="showConfirmClose"
        class="mx-3 mt-2 flex shrink-0 items-center justify-between rounded-lg border border-amber-400/40 bg-amber-400/10 px-3 py-2 text-[11px] text-amber-100"
      >
        <span>You have {{ queue.length }} selected item(s). Close without downloading?</span>
        <div class="flex gap-2">
          <button type="button" class="rounded bg-rose-500 px-2.5 py-1 font-bold text-white" @click="emit('close')">Discard & Close</button>
          <button type="button" class="rounded border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[#FAFAFA]" @click="showConfirmClose = false">Keep Editing</button>
        </div>
      </div>

      <!-- Review & Confirm Screen -->
      <div v-if="showReview" class="flex min-h-0 flex-1 flex-col gap-3 p-4">
        <div class="flex items-center justify-between">
          <h3 class="text-[15px] font-bold text-[#FAFAFA]">Review and confirm ({{ queue.length }} selected)</h3>
          <label v-if="category === 'mods'" class="flex items-center gap-2 text-[#E4E4E7]">
            <input v-model="installDeps" type="checkbox" />
            Install required Modrinth dependencies
          </label>
        </div>
        <div class="min-h-0 flex-1 space-y-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3">
          <div
            v-for="item in queue"
            :key="item.key"
            class="flex items-center justify-between gap-3 rounded-[8px] border border-[#24242F] bg-[#16161D] px-3 py-2"
          >
            <div class="flex min-w-0 items-center gap-3">
              <img v-if="item.iconUrl" :src="item.iconUrl" alt="" class="h-8 w-8 shrink-0 rounded object-cover" />
              <div class="min-w-0">
                <div class="truncate font-semibold text-[#FAFAFA]">{{ item.title }}</div>
                <div class="text-[11px] text-[#A1A1AA]">{{ item.source === 'modrinth' ? 'Modrinth' : 'CurseForge' }} · {{ item.versionLabel }}</div>
              </div>
            </div>
            <button
              type="button"
              :disabled="installing"
              class="rounded border border-[#EF4444]/35 px-2.5 py-1 text-[11px] text-[#F87171] hover:bg-[#EF4444]/15 disabled:opacity-40"
              @click="queue = queue.filter((q) => q.key !== item.key)"
            >
              Remove
            </button>
          </div>
          <div v-if="queue.length === 0" class="py-10 text-center text-[#71717A]">No items selected.</div>
        </div>
        <div v-if="installing" class="rounded-[8px] border border-[#10B981]/35 bg-[#101A16] px-3 py-2 text-[11px] text-[#34D399]">
          {{ installStatusText }}
        </div>
      </div>

      <!-- Main PrismFork ResourceDownloadDialog Split -->
      <div v-else class="flex min-h-0 flex-1 gap-3 p-3">
        <!-- Left Provider Sidebar -->
        <aside class="flex w-[144px] shrink-0 flex-col gap-1 rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
          <button
            type="button"
            class="flex items-center gap-2 rounded-[7px] px-2.5 py-2 text-left transition"
            :class="source === 'modrinth' ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]' : 'text-[#D4D4D8] hover:bg-[#181822]'"
            @click="source = 'modrinth'"
          >
            <img src="/icons/sources/modrinth.svg" alt="" class="h-4 w-4 shrink-0 object-contain" />
            <span>Modrinth</span>
          </button>
          <button
            type="button"
            class="flex items-center gap-2 rounded-[7px] px-2.5 py-2 text-left transition"
            :class="source === 'curseforge' ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]' : 'text-[#D4D4D8] hover:bg-[#181822]'"
            @click="source = 'curseforge'"
          >
            <img src="/icons/sources/curseforge.svg" alt="" class="h-4 w-4 shrink-0 object-contain" />
            <span>CurseForge</span>
          </button>
        </aside>

        <!-- Right Provider Workspace -->
        <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2">
          <h3 class="shrink-0 text-[15px] font-bold text-[#FAFAFA]">
            {{ source === 'modrinth' ? 'Modrinth' : 'CurseForge' }}
          </h3>

          <!-- Inline CurseForge API Key Setup Banner (never embeds Prism Launcher's key) -->
          <div
            v-if="source === 'curseforge' && !cfKeyConfigured"
            class="shrink-0 space-y-2 rounded-lg border border-amber-400/35 bg-amber-400/10 px-3 py-2 text-[11px] text-amber-100"
          >
            <div class="flex flex-wrap items-center justify-between gap-2">
              <span>
                CurseForge requires your own API key (their terms prohibit reusing Prism Launcher's key in derivative apps). Stored in OS keyring.
              </span>
              <button
                type="button"
                class="shrink-0 font-semibold text-[#34D399] hover:underline"
                @click="openHomepage('https://console.curseforge.com/')"
              >
                Get API Key ↗
              </button>
            </div>
            <form class="flex gap-2" @submit.prevent="saveInlineCfKey">
              <input
                v-model="cfKeyInput"
                type="password"
                placeholder="Paste your CurseForge API key..."
                class="min-w-0 flex-1 rounded-[7px] border border-amber-400/30 bg-[#0B0B0F] px-2.5 py-1 font-mono text-[11px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="savingCfKey || !cfKeyInput.trim()"
                class="shrink-0 rounded-[7px] bg-[#10B981] px-3 py-1 font-bold text-white disabled:opacity-40"
              >
                {{ savingCfKey ? 'Saving...' : 'Save Key' }}
              </button>
            </form>
          </div>

          <!-- Top Filter options + Search row -->
          <div class="flex shrink-0 items-center gap-2">
            <button
              type="button"
              class="shrink-0 rounded-[8px] border px-3 py-1.5 font-semibold transition"
              :class="
                showFilters
                  ? 'border-[#10B981] bg-[#10B981]/[0.16] text-[#34D399]'
                  : 'border-[#2A2A38] bg-[#181822] text-[#FAFAFA] hover:border-[#3A3A4E]'
              "
              @click="showFilters = !showFilters"
            >
              Filter options<span v-if="activeFilterCount > 0" class="ml-1 text-[10px] opacity-80">({{ activeFilterCount }})</span>
            </button>
            <form class="flex flex-1 gap-2" @submit.prevent="runSearch(false)">
              <input
                v-model="query"
                :placeholder="`Search for ${categoryLabel}...`"
                class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
            </form>
          </div>

          <!-- Center Split: Optional PrismFork ModFilterWidget | Results List | Rich Details -->
          <div class="flex min-h-0 flex-1 gap-2.5 overflow-hidden">
            <!-- Exact PrismFork ModFilterWidget Panel (collapsible) -->
            <aside
              v-if="showFilters"
              class="flex w-[248px] shrink-0 flex-col gap-3 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-3 text-[11px]"
            >
              <div class="flex items-center justify-between border-b border-[#22222B] pb-1.5">
                <span class="font-bold text-[#FAFAFA]">Filter Options</span>
                <button type="button" class="text-[10px] text-[#34D399] hover:underline" @click="clearAllFilters">
                  Reset
                </button>
              </div>

              <!-- Categories (Modrinth dynamic tags or CurseForge FlameAPI categories) -->
              <div v-if="source === 'modrinth' && availableCategories.length > 0" class="space-y-1.5">
                <div class="font-semibold text-[#D4D4D8]">Categories</div>
                <div class="max-h-40 space-y-1 overflow-y-auto pr-1">
                  <label
                    v-for="cat in availableCategories"
                    :key="cat.name"
                    class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]"
                  >
                    <input
                      type="checkbox"
                      :checked="selectedCategories.includes(cat.name)"
                      @change="selectedCategories = toggleArrayItem(selectedCategories, cat.name)"
                    />
                    <span>{{ formatCategoryLabel(cat.name) }}</span>
                  </label>
                </div>
              </div>
              <div v-else-if="source === 'curseforge' && cfCategories.length > 0" class="space-y-1.5">
                <div class="font-semibold text-[#D4D4D8]">Categories</div>
                <div class="max-h-44 space-y-1 overflow-y-auto pr-1">
                  <label
                    v-for="cat in cfCategories"
                    :key="cat.id"
                    class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]"
                  >
                    <input
                      type="checkbox"
                      :checked="selectedCfCategories.includes(cat.id)"
                      @change="selectedCfCategories = toggleNumberItem(selectedCfCategories, cat.id)"
                    />
                    <span>{{ cat.name }}</span>
                  </label>
                </div>
              </div>

              <!-- Loaders -->
              <div v-if="category === 'mods'" class="space-y-1.5 border-t border-[#22222B] pt-2">
                <div class="font-semibold text-[#D4D4D8]">Loaders</div>
                <label v-for="l in PRIMARY_LOADERS" :key="l.id" class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input
                    type="checkbox"
                    :checked="selectedLoaders.includes(l.id)"
                    @change="selectedLoaders = toggleArrayItem(selectedLoaders, l.id)"
                  />
                  <span>{{ l.label }}</span>
                </label>
                <template v-if="source === 'modrinth'">
                  <button
                    type="button"
                    class="mt-0.5 text-left text-[10px] text-[#34D399] hover:underline"
                    @click="showMoreLoaders = !showMoreLoaders"
                  >
                    {{ showMoreLoaders ? 'Show Less' : 'Show More' }}
                  </button>
                  <div v-if="showMoreLoaders" class="space-y-1 pt-0.5">
                    <label v-for="l in EXTENDED_LOADERS" :key="l.id" class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                      <input
                        type="checkbox"
                        :checked="selectedLoaders.includes(l.id)"
                        @change="selectedLoaders = toggleArrayItem(selectedLoaders, l.id)"
                      />
                      <span>{{ l.label }}</span>
                    </label>
                  </div>
                </template>
              </div>

              <!-- Versions -->
              <div class="space-y-1.5 border-t border-[#22222B] pt-2">
                <div class="font-semibold text-[#D4D4D8]">Versions</div>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="showAllMcVersions" type="checkbox" />
                  <span>Show all versions</span>
                </label>
                <input
                  v-model="mcVersionFilterText"
                  placeholder="Filter MC version..."
                  class="w-full rounded border border-[#262632] bg-[#0B0B0F] px-2 py-1 text-[11px] text-[#FAFAFA]"
                />
                <div class="max-h-32 space-y-1 overflow-y-auto rounded border border-[#22222B] bg-[#0E0E13] p-1.5">
                  <label v-for="v in visibleMcVersions" :key="v.id" class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                    <input
                      type="checkbox"
                      :checked="selectedGameVersions.includes(v.id)"
                      @change="selectedGameVersions = toggleArrayItem(selectedGameVersions, v.id)"
                    />
                    <span class="font-mono">{{ v.id }}</span>
                  </label>
                  <div v-if="visibleMcVersions.length === 0" class="py-2 text-center text-[#71717A]">
                    No cached versions.
                  </div>
                </div>
              </div>

              <!-- Environments -->
              <div v-if="source === 'modrinth'" class="space-y-1.5 border-t border-[#22222B] pt-2">
                <div class="font-semibold text-[#D4D4D8]">Environments</div>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="envClient" type="checkbox" />
                  <span>Client</span>
                </label>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="envServer" type="checkbox" />
                  <span>Server</span>
                </label>
              </div>

              <!-- Hide installed & Open source -->
              <div class="space-y-1.5 border-t border-[#22222B] pt-2">
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="hideInstalled" type="checkbox" />
                  <span>Hide installed items</span>
                </label>
                <label v-if="source === 'modrinth'" class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="openSourceOnly" type="checkbox" />
                  <span>Open source only</span>
                </label>
                <label v-if="category === 'mods' && source === 'modrinth'" class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="installDeps" type="checkbox" />
                  <span>Install required deps</span>
                </label>
              </div>

              <!-- Release type -->
              <div class="space-y-1.5 border-t border-[#22222B] pt-2">
                <div class="font-semibold text-[#D4D4D8]">Release type</div>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="relRelease" type="checkbox" />
                  <span>Release</span>
                </label>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="relBeta" type="checkbox" />
                  <span>Beta</span>
                </label>
                <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
                  <input v-model="relAlpha" type="checkbox" />
                  <span>Alpha</span>
                </label>
              </div>
            </aside>

            <!-- Results List (infinite scroll) -->
            <div
              class="flex w-[44%] min-w-0 flex-1 flex-col gap-1.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-2"
              @scroll="handleResultsScroll"
            >
              <div v-if="searching" class="py-10 text-center text-[#A1A1AA]">Searching...</div>

              <!-- Modrinth Results -->
              <template v-else-if="source === 'modrinth'">
                <button
                  v-for="hit in visibleMrHits"
                  :key="hit.project_id"
                  type="button"
                  class="flex w-full items-start gap-2.5 rounded-[8px] border p-2 text-left transition"
                  :class="
                    mrSelected?.project_id === hit.project_id
                      ? 'border-[#10B981] bg-[#121B18]'
                      : 'border-transparent bg-[#14141A] hover:border-[#2C2C3A]'
                  "
                  @click="selectMrHit(hit)"
                >
                  <img
                    v-if="hit.icon_url && hit.icon_url.startsWith('https://cdn.modrinth.com/')"
                    :src="hit.icon_url"
                    alt=""
                    class="h-11 w-11 shrink-0 rounded-md border border-[#24242F] bg-[#0E0E13] object-cover"
                  />
                  <div v-else class="flex h-11 w-11 shrink-0 items-center justify-center rounded-md border border-[#24242F] bg-[#1E1E28] text-[10px] font-bold text-[#34D399]">
                    MR
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5">
                      <span class="truncate font-semibold text-[#FAFAFA]">{{ hit.title }}</span>
                      <span
                        v-if="isHitInstalled(hit.title, hit.slug)"
                        class="shrink-0 rounded bg-[#10B981]/20 px-1.5 py-[1px] text-[9px] font-bold text-[#34D399]"
                      >
                        [installed]
                      </span>
                      <span
                        v-if="queue.some((q) => q.key === `mr:${hit.project_id}`)"
                        class="shrink-0 rounded bg-[#38BDF8]/20 px-1.5 py-[1px] text-[9px] font-bold text-[#38BDF8]"
                      >
                        [selected]
                      </span>
                    </div>
                    <div class="mt-0.5 line-clamp-2 text-[11px] text-[#A1A1AA]">{{ hit.description }}</div>
                    <div class="mt-1 text-[10px] text-[#71717A]">
                      {{ hit.downloads.toLocaleString() }} downloads
                      <span v-if="hit.author"> · {{ hit.author }}</span>
                    </div>
                  </div>
                </button>
                <div v-if="visibleMrHits.length === 0" class="py-10 text-center text-[#71717A]">
                  No results found on Modrinth.
                </div>
                <div v-else-if="loadingMore" class="py-2 text-center text-[11px] text-[#34D399]">
                  Loading more...
                </div>
                <div v-else-if="!mrHasMore" class="py-2 text-center text-[10px] text-[#71717A]">
                  End of results
                </div>
              </template>

              <!-- CurseForge Results -->
              <template v-else>
                <button
                  v-for="hit in visibleCfHits"
                  :key="hit.id"
                  type="button"
                  class="flex w-full items-start gap-2.5 rounded-[8px] border p-2 text-left transition"
                  :class="
                    cfSelected?.id === hit.id
                      ? 'border-[#10B981] bg-[#121B18]'
                      : 'border-transparent bg-[#14141A] hover:border-[#2C2C3A]'
                  "
                  @click="selectCfHit(hit)"
                >
                  <img
                    v-if="hit.logoUrl"
                    :src="hit.logoUrl"
                    alt=""
                    class="h-11 w-11 shrink-0 rounded-md border border-[#24242F] bg-[#0E0E13] object-cover"
                  />
                  <div v-else class="flex h-11 w-11 shrink-0 items-center justify-center rounded-md border border-[#24242F] bg-[#1E1E28] text-[10px] font-bold text-amber-300">
                    CF
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5">
                      <span class="truncate font-semibold text-[#FAFAFA]">{{ hit.name }}</span>
                      <span
                        v-if="isHitInstalled(hit.name, hit.slug)"
                        class="shrink-0 rounded bg-[#10B981]/20 px-1.5 py-[1px] text-[9px] font-bold text-[#34D399]"
                      >
                        [installed]
                      </span>
                      <span
                        v-if="queue.some((q) => q.key === `cf:${hit.id}`)"
                        class="shrink-0 rounded bg-[#38BDF8]/20 px-1.5 py-[1px] text-[9px] font-bold text-[#38BDF8]"
                      >
                        [selected]
                      </span>
                    </div>
                    <div class="mt-0.5 line-clamp-2 text-[11px] text-[#A1A1AA]">{{ hit.summary }}</div>
                    <div class="mt-1 text-[10px] text-[#71717A]">
                      {{ hit.downloadCount.toLocaleString() }} downloads
                      <span v-if="hit.author"> · {{ hit.author }}</span>
                    </div>
                  </div>
                </button>
                <div v-if="visibleCfHits.length === 0" class="py-10 text-center text-[#71717A]">
                  {{ cfKeyConfigured ? 'No results found on CurseForge.' : 'API key required.' }}
                </div>
                <div v-else-if="loadingMore" class="py-2 text-center text-[11px] text-[#34D399]">
                  Loading more...
                </div>
                <div v-else-if="!cfHasMore" class="py-2 text-center text-[10px] text-[#71717A]">
                  End of results
                </div>
              </template>
            </div>

            <!-- Right Details Pane -->
            <div class="flex min-w-0 flex-1 flex-col gap-2 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#0B0B0F] p-3">
              <template v-if="source === 'modrinth' && mrSelected">
                <div class="flex items-start gap-3 border-b border-[#22222B] pb-2.5">
                  <img
                    v-if="mrSelected.icon_url && mrSelected.icon_url.startsWith('https://cdn.modrinth.com/')"
                    :src="mrSelected.icon_url"
                    alt=""
                    class="h-12 w-12 shrink-0 rounded-lg border border-[#24242F] object-cover"
                  />
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[15px] font-bold text-[#FAFAFA]">{{ mrSelected.title }}</div>
                    <div class="text-[11px] text-[#A1A1AA]">
                      <span v-if="mrSelected.author">by {{ mrSelected.author }} · </span>
                      {{ mrSelected.downloads.toLocaleString() }} downloads
                      <span v-if="mrDetails?.followers"> · {{ mrDetails.followers.toLocaleString() }} followers</span>
                    </div>
                    <button
                      type="button"
                      class="mt-1 text-[11px] text-[#34D399] hover:underline"
                      @click="openHomepage(`https://modrinth.com/project/${mrSelected.slug || mrSelected.project_id}`)"
                    >
                      Open Modrinth page ↗
                    </button>
                  </div>
                </div>
                <div v-if="loadingDetails" class="text-[#71717A]">Loading project description & versions...</div>
                <div v-else class="whitespace-pre-wrap text-[12px] leading-relaxed text-[#D4D4D8]">
                  {{ readableBody }}
                </div>
              </template>

              <template v-else-if="source === 'curseforge' && cfSelected">
                <div class="flex items-start gap-3 border-b border-[#22222B] pb-2.5">
                  <img v-if="cfSelected.logoUrl" :src="cfSelected.logoUrl" alt="" class="h-12 w-12 shrink-0 rounded-lg border border-[#24242F] object-cover" />
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-[15px] font-bold text-[#FAFAFA]">{{ cfSelected.name }}</div>
                    <div class="text-[11px] text-[#A1A1AA]">
                      <span v-if="cfSelected.author">by {{ cfSelected.author }} · </span>
                      {{ cfSelected.downloadCount.toLocaleString() }} downloads
                    </div>
                    <button
                      v-if="cfSelected.homepageUrl"
                      type="button"
                      class="mt-1 text-[11px] text-[#34D399] hover:underline"
                      @click="openHomepage(cfSelected.homepageUrl)"
                    >
                      Open CurseForge page ↗
                    </button>
                  </div>
                </div>
                <div v-if="loadingCfFiles" class="text-[#71717A]">Loading CurseForge description & files...</div>
                <div v-else class="whitespace-pre-wrap text-[12px] leading-relaxed text-[#D4D4D8]">{{ readableCfBody }}</div>
              </template>

              <div v-else class="flex h-full items-center justify-center text-[#71717A]">
                Select a project on the left to view details and choose a version.
              </div>
            </div>
          </div>

          <!-- Bottom Control Row: Sort | Version selected | Select mod for download -->
          <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 pt-1">
            <select
              v-if="source === 'modrinth'"
              v-model="sortBy"
              class="rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[12px] text-[#FAFAFA]"
            >
              <option value="relevance">Sort by Relevance</option>
              <option value="downloads">Sort by Downloads</option>
              <option value="follows">Sort by Follows</option>
              <option value="updated">Sort by Last Updated</option>
              <option value="newest">Sort by Newest</option>
            </select>
            <select
              v-else
              v-model.number="cfSortField"
              class="rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[12px] text-[#FAFAFA]"
            >
              <option :value="1">Sort by Featured</option>
              <option :value="2">Sort by Popularity</option>
              <option :value="3">Sort by Last Updated</option>
              <option :value="4">Sort by Name</option>
              <option :value="5">Sort by Author</option>
              <option :value="6">Sort by Downloads</option>
              <option :value="7">Sort by Category</option>
              <option :value="8">Sort by Game Version</option>
            </select>

            <div class="flex min-w-0 flex-1 items-center justify-end gap-2">
              <span class="shrink-0 text-[#A1A1AA]">Version selected:</span>
              <select
                v-if="source === 'modrinth'"
                v-model="selectedMrVersionId"
                :disabled="!mrSelected || filteredMrVersions.length === 0"
                class="min-w-[180px] max-w-[280px] rounded-[8px] border border-[#262632] bg-[#111116] px-2.5 py-1.5 text-[#FAFAFA] disabled:opacity-40"
              >
                <option v-if="filteredMrVersions.length === 0" value="">—</option>
                <option v-for="v in filteredMrVersions" :key="v.id" :value="v.id">
                  {{ v.version_number }} ({{ v.version_type }})
                </option>
              </select>
              <select
                v-else
                v-model="selectedCfFileId"
                :disabled="!cfSelected || filteredCfFiles.length === 0"
                class="min-w-[180px] max-w-[280px] rounded-[8px] border border-[#262632] bg-[#111116] px-2.5 py-1.5 text-[#FAFAFA] disabled:opacity-40"
              >
                <option v-if="filteredCfFiles.length === 0" :value="null">—</option>
                <option v-for="f in filteredCfFiles" :key="f.id" :value="f.id">
                  {{ f.displayName }}
                </option>
              </select>

              <button
                type="button"
                :disabled="!canQueueCurrent"
                class="shrink-0 rounded-[8px] border px-3 py-1.5 font-semibold transition disabled:cursor-not-allowed disabled:opacity-40"
                :class="
                  isCurrentQueued
                    ? 'border-[#10B981] bg-[#10B981]/20 text-[#34D399]'
                    : 'border-[#2A2A38] bg-[#181822] text-[#FAFAFA] hover:border-[#10B981]'
                "
                @click="toggleSelectForDownload"
              >
                {{ isCurrentQueued ? 'Remove from queue' : 'Select mod for download' }}
              </button>
            </div>
          </div>
        </div>
      </div>

      <!-- Footer -->
      <div class="flex shrink-0 items-center justify-between border-t border-[#22222B] bg-[#111116] px-4 py-2.5">
        <div class="text-[11px] text-[#A1A1AA]">
          <span v-if="queue.length > 0" class="font-semibold text-[#34D399]">{{ queue.length }} item(s) selected for download</span>
          <span v-else>Select one or more {{ categoryLabel }}, then click Review and confirm.</span>
        </div>
        <div class="flex items-center gap-2">
          <button
            v-if="showReview"
            type="button"
            :disabled="installing"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3.5 py-1.5 font-semibold text-[#FAFAFA] disabled:opacity-40"
            @click="showReview = false"
          >
            Back
          </button>
          <button
            v-if="!showReview"
            type="button"
            :disabled="queue.length === 0"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-white hover:bg-[#059669] disabled:cursor-not-allowed disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            @click="showReview = true"
          >
            Review and confirm
          </button>
          <button
            v-else
            type="button"
            :disabled="queue.length === 0 || installing"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-white hover:bg-[#059669] disabled:opacity-40"
            @click="confirmInstallQueue"
          >
            {{ installing ? 'Downloading...' : 'Confirm & Download' }}
          </button>
          <button
            type="button"
            :disabled="installing"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
            @click="handleRequestClose"
          >
            Cancel
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
