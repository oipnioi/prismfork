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
const showReview = ref(false)
const showConfirmClose = ref(false)

const query = ref('')
const sortBy = ref<'relevance' | 'downloads' | 'follows' | 'updated' | 'newest'>('relevance')
const filterLoader = ref(props.category === 'mods' ? props.loader : '')
const filterGameVer = ref(props.gameVersion)
const installDeps = ref(props.category === 'mods')

const searching = ref(false)
const errorMsg = ref<string | null>(null)
const cfKeyConfigured = ref(false)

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
const cfFiles = ref<CfFile[]>([])
const selectedCfFileId = ref<number | null>(null)
const loadingCfFiles = ref(false)

// Download queue matching PrismFork "Select mod for download" -> "Review and confirm"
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

const currentSelectedKey = computed(() => {
  if (source.value === 'modrinth' && mrSelected.value) {
    return `mr:${mrSelected.value.project_id}`
  }
  if (source.value === 'curseforge' && cfSelected.value) {
    return `cf:${cfSelected.value.id}`
  }
  return null
})

const isCurrentQueued = computed(() =>
  currentSelectedKey.value ? queue.value.some((q) => q.key === currentSelectedKey.value) : false,
)

const canQueueCurrent = computed(() => {
  if (source.value === 'modrinth') return Boolean(mrSelected.value && selectedMrVersionId.value)
  return Boolean(cfSelected.value && selectedCfFileId.value !== null)
})

const readableBody = computed(() => {
  const raw = mrDetails.value?.body ?? ''
  if (!raw) return mrSelected.value?.description ?? ''
  return raw
    .replace(/<[^>]+>/g, ' ')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[#>*_`~]+/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
})

async function checkCfKey() {
  if (!props.isTauri) return
  try {
    const st = await invoke<{ configured: boolean }>('curseforge_key_status')
    cfKeyConfigured.value = st.configured
  } catch {
    cfKeyConfigured.value = false
  }
}

async function runSearch() {
  if (!props.isTauri) return
  searching.value = true
  errorMsg.value = null
  if (source.value === 'modrinth') {
    mrSelected.value = null
    mrDetails.value = null
    mrVersions.value = []
    selectedMrVersionId.value = ''
    try {
      mrHits.value = await invoke<ModrinthHit[]>('search_modrinth', {
        query: query.value.trim(),
        projectType: mrProjectType.value,
        loader: props.category === 'mods' ? (filterLoader.value || null) : null,
        gameVersion: filterGameVer.value.trim() || null,
        index: sortBy.value,
        limit: 25,
      })
    } catch (e) {
      errorMsg.value = String(e)
    } finally {
      searching.value = false
    }
  } else {
    if (!cfKeyConfigured.value) {
      searching.value = false
      return
    }
    cfSelected.value = null
    cfFiles.value = []
    selectedCfFileId.value = null
    try {
      cfHits.value = await invoke<CfHit[]>('search_curseforge', {
        query: query.value.trim(),
        classId: cfClassId.value,
        gameVersion: filterGameVer.value.trim() || null,
        limit: 25,
      })
    } catch (e) {
      errorMsg.value = String(e)
    } finally {
      searching.value = false
    }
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
    const [vers, details] = await Promise.all([
      invoke<ModrinthVer[]>('list_modrinth_versions', {
        projectId: hit.project_id,
        loader: props.category === 'mods' ? (filterLoader.value || null) : null,
        gameVersion: filterGameVer.value.trim() || null,
      }),
      invoke<ModrinthDetails>('fetch_modrinth_project', {
        projectId: hit.project_id,
      }).catch(() => null),
    ])
    mrVersions.value = vers
    mrDetails.value = details
    selectedMrVersionId.value = vers[0]?.id ?? ''
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingDetails.value = false
  }
}

async function selectCfHit(hit: CfHit) {
  cfSelected.value = hit
  cfFiles.value = []
  selectedCfFileId.value = null
  loadingCfFiles.value = true
  errorMsg.value = null
  try {
    const files = await invoke<CfFile[]>('list_curseforge_files', {
      modId: hit.id,
      gameVersion: filterGameVer.value.trim() || null,
    })
    cfFiles.value = files
    selectedCfFileId.value = files[0]?.id ?? null
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    loadingCfFiles.value = false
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
  }
  void runSearch()
})

watch([query, sortBy, filterLoader, filterGameVer], () => {
  if (!props.isTauri) return
  if (searchTimer !== null) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    void runSearch()
  }, 350)
})

onMounted(() => {
  void checkCfKey()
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
    <div class="flex h-[82vh] w-full max-w-5xl flex-col overflow-hidden rounded-[12px] border border-[#2A2A38] bg-[#14141A] text-[12px] shadow-2xl">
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

      <!-- Review & Confirm Overlay Screen -->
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
        <aside class="flex w-[148px] shrink-0 flex-col gap-1 rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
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

          <div
            v-if="source === 'curseforge' && !cfKeyConfigured"
            class="shrink-0 rounded-lg border border-amber-400/35 bg-amber-400/10 px-3 py-2 text-[11px] text-amber-200"
          >
            Configure your CurseForge API key in Settings → Services (stored in OS keyring) or set <code>PRISMFORK_CURSEFORGE_API_KEY</code>.
          </div>

          <!-- Top Filter options + Search row -->
          <div class="flex shrink-0 items-center gap-2">
            <button
              type="button"
              class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
              @click="showFilters = !showFilters"
            >
              Filter options
            </button>
            <form class="flex flex-1 gap-2" @submit.prevent="runSearch">
              <input
                v-model="query"
                :placeholder="`Search for ${categoryLabel}...`"
                class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
            </form>
          </div>

          <!-- Expandable Filter options -->
          <div
            v-if="showFilters"
            class="flex shrink-0 flex-wrap items-center gap-3 rounded-[8px] border border-[#24242E] bg-[#111116] px-3 py-2 text-[11px]"
          >
            <label v-if="category === 'mods'" class="flex items-center gap-1.5 text-[#A1A1AA]">
              Loader:
              <select v-model="filterLoader" class="rounded border border-[#262632] bg-[#14141A] px-2 py-1 text-[#FAFAFA]">
                <option value="">Any</option>
                <option value="fabric">Fabric</option>
                <option value="quilt">Quilt</option>
                <option value="forge">Forge</option>
                <option value="neoforge">NeoForge</option>
              </select>
            </label>
            <label class="flex items-center gap-1.5 text-[#A1A1AA]">
              MC Version:
              <input
                v-model="filterGameVer"
                placeholder="Any"
                class="w-24 rounded border border-[#262632] bg-[#14141A] px-2 py-1 text-[#FAFAFA]"
              />
            </label>
            <label v-if="category === 'mods' && source === 'modrinth'" class="flex items-center gap-1.5 text-[#E4E4E7]">
              <input v-model="installDeps" type="checkbox" />
              Install required dependencies
            </label>
          </div>

          <!-- Center Split: Project List | Rich Details Pane -->
          <div class="flex min-h-0 flex-1 gap-2.5 overflow-hidden">
            <!-- Results List -->
            <div class="flex w-[48%] min-w-0 flex-col gap-1.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-2">
              <div v-if="searching" class="py-10 text-center text-[#A1A1AA]">Searching...</div>

              <!-- Modrinth Results -->
              <template v-else-if="source === 'modrinth'">
                <button
                  v-for="hit in mrHits"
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
                <div v-if="mrHits.length === 0" class="py-10 text-center text-[#71717A]">
                  No results found on Modrinth.
                </div>
              </template>

              <!-- CurseForge Results -->
              <template v-else>
                <button
                  v-for="hit in cfHits"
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
                <div v-if="cfHits.length === 0" class="py-10 text-center text-[#71717A]">
                  {{ cfKeyConfigured ? 'No results found on CurseForge.' : 'API key required.' }}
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
                <div v-if="loadingCfFiles" class="text-[#71717A]">Loading CurseForge files...</div>
                <div v-else class="text-[12px] leading-relaxed text-[#D4D4D8]">{{ cfSelected.summary }}</div>
              </template>

              <div v-else class="flex h-full items-center justify-center text-[#71717A]">
                Select a project on the left to view details and choose a version.
              </div>
            </div>
          </div>

          <!-- Exact PrismFork Bottom Control Row: Sort | Version selected | Select mod for download -->
          <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 pt-1">
            <select
              v-model="sortBy"
              :disabled="source === 'curseforge'"
              class="rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[12px] text-[#FAFAFA] disabled:opacity-40"
            >
              <option value="relevance">Sort by Relevance</option>
              <option value="downloads">Sort by Downloads</option>
              <option value="follows">Sort by Follows</option>
              <option value="updated">Sort by Last Updated</option>
              <option value="newest">Sort by Newest</option>
            </select>

            <div class="flex min-w-0 flex-1 items-center justify-end gap-2">
              <span class="shrink-0 text-[#A1A1AA]">Version selected:</span>
              <select
                v-if="source === 'modrinth'"
                v-model="selectedMrVersionId"
                :disabled="!mrSelected || mrVersions.length === 0"
                class="min-w-[180px] max-w-[280px] rounded-[8px] border border-[#262632] bg-[#111116] px-2.5 py-1.5 text-[#FAFAFA] disabled:opacity-40"
              >
                <option v-if="mrVersions.length === 0" value="">—</option>
                <option v-for="v in mrVersions" :key="v.id" :value="v.id">
                  {{ v.version_number }} ({{ v.version_type }})
                </option>
              </select>
              <select
                v-else
                v-model="selectedCfFileId"
                :disabled="!cfSelected || cfFiles.length === 0"
                class="min-w-[180px] max-w-[280px] rounded-[8px] border border-[#262632] bg-[#111116] px-2.5 py-1.5 text-[#FAFAFA] disabled:opacity-40"
              >
                <option v-if="cfFiles.length === 0" :value="null">—</option>
                <option v-for="f in cfFiles" :key="f.id" :value="f.id">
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

      <!-- Footer bar matching PrismFork 1.0.2 -->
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
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] hover:bg-[#34D399] disabled:cursor-not-allowed disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            @click="showReview = true"
          >
            Review and confirm
          </button>
          <button
            v-else
            type="button"
            :disabled="queue.length === 0 || installing"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] hover:bg-[#34D399] disabled:opacity-40"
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
