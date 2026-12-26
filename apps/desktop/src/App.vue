<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'

type NavKey = 'instances' | 'playHub' | 'servers' | 'create' | 'settings' | 'accounts'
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
  memoryMb: number
  lastPlayed: number | null
  totalPlaytimeSecs: number
  createdAt: number
}

interface AccountRecord {
  id: string
  username: string
  accountType: 'msa' | 'offline'
  isDefault: boolean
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

interface DiscoveredWorld {
  folderName: string
  path: string
  lastModifiedSecs: number | null
}

interface ModrinthProjectHit {
  project_id: string
  slug: string
  title: string
  description: string
  project_type: string
  downloads: number
}

const { t, locale } = useI18n()

const activeNav = ref<NavKey>('instances')
const editionFilter = ref<EditionFilter>('all')
const searchQuery = ref('')
const sortMode = ref<'name' | 'lastPlayed' | 'playtime'>('name')
const ungroupedOpen = ref(true)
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

// Co-op modal state
const coopLogPath = ref('')
const coopFoundLink = ref<string | null>(null)
const coopSearched = ref(false)
const scanningCoop = ref(false)

// Create Instance form
const newName = ref('')
const newEdition = ref<'java' | 'bedrock'>('java')
const newVersion = ref('1.21.4')
const newLoader = ref('fabric')
const newMemoryMb = ref(4096)
const mojangVersions = ref<string[]>([])
const loadingVersions = ref(false)

// Add Offline Account form
const newUsername = ref('')

// Servers Hub — live safe server.properties merger
const serverPropsRaw = ref('# Minecraft server properties\nmotd=A PrismFork Server\nserver-port=25565\nonline-mode=true\n')
const serverPropKey = ref('motd')
const serverPropVal = ref('Welcome to PrismFork-RS')

// Play Hub — async world scanner
const savesDirInput = ref('')
const discoveredWorlds = ref<DiscoveredWorld[]>([])
const scanningWorlds = ref(false)

// Modrinth search
const modrinthQuery = ref('')
const modrinthResults = ref<ModrinthProjectHit[]>([])
const searchingModrinth = ref(false)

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

const activeAccount = computed(
  () => accounts.value.find((a) => a.isDefault) ?? accounts.value[0] ?? null,
)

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

async function handleCreateInstance() {
  statusMessage.value = null
  try {
    const created = await invoke<InstanceRecord>('create_instance', {
      name: newName.value,
      edition: newEdition.value,
      gameVersion: newVersion.value,
      loader: newLoader.value,
      memoryMb: newMemoryMb.value,
    })
    instances.value.unshift(created)
    selectedId.value = created.id
    newName.value = ''
    playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
    activeNav.value = 'instances'
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleDeleteInstance(id: string) {
  await invoke('delete_instance', { id })
  instances.value = instances.value.filter((i) => i.id !== id)
  if (selectedId.value === id) {
    selectedId.value = instances.value[0]?.id ?? null
  }
  playtimeStats.value = await invoke<PlaytimeStats>('get_playtime_stats')
}

async function handleAddOfflineAccount() {
  statusMessage.value = null
  try {
    const acc = await invoke<AccountRecord>('add_offline_account', { username: newUsername.value })
    accounts.value.unshift(acc)
    newUsername.value = ''
  } catch (e) {
    statusMessage.value = String(e)
  }
}

async function handleDeleteAccount(id: string) {
  await invoke('delete_account', { id })
  accounts.value = accounts.value.filter((a) => a.id !== id)
}

async function handleLoadMojangVersions() {
  if (!isTauri.value) return
  loadingVersions.value = true
  statusMessage.value = null
  try {
    const list = await invoke<{ id: string }[]>('fetch_mojang_versions', { includeSnapshots: false })
    mojangVersions.value = list.slice(0, 30).map((v) => v.id)
    if (mojangVersions.value.length > 0 && !newVersion.value) {
      newVersion.value = mojangVersions.value[0]
    }
  } catch (e) {
    statusMessage.value = String(e)
  } finally {
    loadingVersions.value = false
  }
}

async function handleMergeServerProp() {
  if (!isTauri.value) return
  const key = serverPropKey.value.trim()
  if (!key) return
  serverPropsRaw.value = await invoke<string>('merge_server_properties', {
    existing: serverPropsRaw.value,
    updates: { [key]: serverPropVal.value },
  })
}

async function handleScanWorlds() {
  if (!isTauri.value) return
  const dir = savesDirInput.value.trim()
  if (!dir) return
  scanningWorlds.value = true
  try {
    discoveredWorlds.value = await invoke<DiscoveredWorld[]>('scan_worlds', { savesDir: dir })
  } finally {
    scanningWorlds.value = false
  }
}

async function handleSearchModrinth() {
  if (!isTauri.value) return
  const q = modrinthQuery.value.trim()
  if (!q) return
  searchingModrinth.value = true
  statusMessage.value = null
  try {
    modrinthResults.value = await invoke<ModrinthProjectHit[]>('search_modrinth', {
      query: q,
      projectType: 'mod',
      limit: 12,
    })
  } catch (e) {
    statusMessage.value = String(e)
  } finally {
    searchingModrinth.value = false
  }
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
    await Promise.all([refreshInstances(), refreshAccounts(), runDiscoverJava()])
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
</script>

<template>
  <div class="flex h-screen w-screen flex-col overflow-hidden bg-[#0b0d12] text-slate-100">
    <!-- 1. Full-Width Top Header Bar (~48px) -->
    <header class="flex h-12 shrink-0 items-center justify-between border-b border-[#252b3d] bg-[#0e1116] px-3">
      <div class="flex items-center gap-3">
        <div class="flex items-center gap-2">
          <svg class="h-6 w-6 shrink-0" viewBox="0 0 32 32" fill="none" aria-hidden="true">
            <path d="M16 3L29 27H3L16 3Z" fill="#10b981" fill-opacity="0.18" stroke="#34d399" stroke-width="2.2" />
            <path d="M16 11L22.5 23H9.5L16 11Z" fill="#34d399" fill-opacity="0.7" />
          </svg>
          <span class="text-sm font-bold tracking-tight text-slate-50">{{ t('brand.name') }}</span>
        </div>
        <span
          class="rounded-md border border-[#10b981]/50 bg-[#10b981]/10 px-2.5 py-0.5 text-[10px] font-semibold tracking-wider text-[#34d399]"
        >
          {{ t('brand.edition') }}
        </span>
      </div>

      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded-full border border-[#252b3d] bg-[#131620] px-3.5 py-1 text-xs font-medium text-slate-100 transition hover:border-[#10b981]/60 hover:text-[#34d399]"
          @click="activeNav = 'create'"
        >
          {{ t('brand.createBtn') }}
        </button>

        <button
          type="button"
          class="flex items-center gap-2 rounded-full border border-[#252b3d] bg-[#131620] py-1 pl-1.5 pr-3 text-xs text-slate-200 transition hover:border-slate-500"
          @click="activeNav = 'accounts'"
        >
          <span
            class="flex h-5 w-5 items-center justify-center rounded-sm bg-rose-500/80 text-[10px] font-bold text-white"
          >
            {{ activeAccount ? activeAccount.username[0].toUpperCase() : '?' }}
          </span>
          <span class="max-w-[110px] truncate">{{ activeAccount ? activeAccount.username : t('brand.noAccount') }}</span>
        </button>

        <button
          type="button"
          class="rounded-md border border-[#252b3d] bg-[#131620] px-2 py-1 text-[11px] font-medium text-slate-300 transition hover:border-[#10b981]/60 hover:text-[#34d399]"
          @click="toggleLocale"
        >
          {{ locale === 'en' ? 'VI' : 'EN' }}
        </button>
      </div>
    </header>

    <!-- Body: 56px Left Rail + Main Content + Right Instance Actions Dock -->
    <div class="flex min-h-0 flex-1 overflow-hidden">
      <!-- 2. 56px Icon-Only Left Navigation Rail -->
      <aside class="flex w-14 shrink-0 flex-col items-center justify-between border-r border-[#252b3d] bg-[#0e1116] py-3">
        <nav class="flex flex-col items-center gap-2">
          <!-- Instances -->
          <button
            type="button"
            :title="t('nav.instances')"
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'instances'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'instances'"
          >
            <svg class="h-4.5 w-4.5" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <rect x="3" y="3" width="7" height="7" rx="1.5" />
              <rect x="14" y="3" width="7" height="7" rx="1.5" />
              <rect x="3" y="14" width="7" height="7" rx="1.5" />
              <rect x="14" y="14" width="7" height="7" rx="1.5" />
            </svg>
          </button>

          <!-- Play Hub -->
          <button
            type="button"
            :title="t('nav.playHub')"
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'playHub'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'playHub'"
          >
            <svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor">
              <path d="M8 5v14l11-7z" />
            </svg>
          </button>

          <!-- Servers Hub -->
          <button
            type="button"
            :title="t('nav.servers')"
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'servers'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'servers'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
            </svg>
          </button>

          <!-- Create / Download -->
          <button
            type="button"
            :title="t('nav.create')"
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'create'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'create'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
              <path d="M12 5v14M5 12h14" />
            </svg>
          </button>

          <!-- Settings -->
          <button
            type="button"
            :title="t('nav.settings')"
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'settings'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'settings'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="12" r="3" />
              <circle cx="12" cy="12" r="9" />
            </svg>
          </button>
        </nav>

        <div class="flex flex-col items-center gap-2">
          <!-- Help / Info -->
          <button
            type="button"
            :title="t('nav.help')"
            class="flex h-9 w-9 items-center justify-center rounded-xl text-slate-400 transition hover:bg-[#131620] hover:text-slate-100"
            @click="showHelpModal = true"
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
            class="flex h-9 w-9 items-center justify-center rounded-xl transition"
            :class="
              activeNav === 'accounts'
                ? 'border border-[#10b981]/70 bg-[#10b981]/15 text-[#34d399]'
                : 'text-slate-400 hover:bg-[#131620] hover:text-slate-100'
            "
            @click="activeNav = 'accounts'"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="8" r="4" />
              <path d="M5 20a7 7 0 0 1 14 0" />
            </svg>
          </button>
        </div>
      </aside>

      <!-- Main Workspace -->
      <main class="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-5">
        <div
          v-if="statusMessage"
          class="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
        >
          {{ statusMessage }}
        </div>

        <!-- Instances View -->
        <template v-if="activeNav === 'instances'">
          <!-- 3. Compact Horizontal Hero Spotlight Card -->
          <section class="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-[#252b3d] bg-[#131620] px-5 py-4">
            <div class="flex min-w-0 flex-1 items-center gap-4">
              <!-- Edition Icon Tile -->
              <div
                class="flex h-14 w-14 shrink-0 items-center justify-center rounded-xl border text-lg font-bold"
                :class="
                  selectedInstance?.edition === 'bedrock'
                    ? 'border-[#10b981]/40 bg-[#10b981]/15 text-[#34d399]'
                    : 'border-sky-500/40 bg-sky-500/15 text-sky-300'
                "
              >
                {{ selectedInstance ? selectedInstance.name.slice(0, 2).toUpperCase() : 'PF' }}
              </div>

              <div class="min-w-0 flex-1">
                <div class="mb-1 flex flex-wrap items-center gap-2">
                  <span
                    class="rounded-full px-2.5 py-0.5 text-[10px] font-semibold tracking-wider"
                    :class="
                      selectedInstance?.edition === 'bedrock'
                        ? 'border border-[#10b981]/40 bg-[#10b981]/15 text-[#34d399]'
                        : 'border border-sky-500/40 bg-sky-500/15 text-sky-300'
                    "
                  >
                    {{ selectedInstance?.edition === 'bedrock' ? t('hero.bedrockEdition') : t('hero.javaEdition') }}
                  </span>
                  <span
                    class="rounded-full border border-[#10b981]/50 bg-[#10b981]/10 px-2.5 py-0.5 text-[10px] font-medium text-[#34d399]"
                  >
                    {{ t('hero.statusReady') }}
                  </span>
                  <button
                    type="button"
                    class="text-[11px] font-medium text-slate-300 transition hover:text-[#34d399]"
                    @click="showStatsModal = true"
                  >
                    {{ t('hero.stats') }}
                  </button>
                </div>

                <h1 class="truncate text-lg font-bold tracking-tight text-slate-50">
                  {{ selectedInstance ? selectedInstance.name : t('hero.emptyTitle') }}
                </h1>
                <p class="truncate text-xs text-slate-400">
                  {{
                    selectedInstance
                      ? `Minecraft ${selectedInstance.gameVersion}, ${selectedInstance.loader}, total played ${formatDuration(selectedInstance.totalPlaytimeSecs)}`
                      : t('hero.emptyMeta')
                  }}
                </p>
              </div>
            </div>

            <!-- Hero Launch / Dropdown / Co-op Controls -->
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                disabled
                :title="t('hero.comingInPartB')"
                class="flex cursor-not-allowed items-center gap-1.5 rounded-lg bg-[#10b981] px-4 py-2 text-xs font-semibold text-[#0b0d12] opacity-85"
              >
                <svg width="11" height="11" viewBox="0 0 24 24" fill="currentColor">
                  <path d="M8 5v14l11-7z" />
                </svg>
                {{ t('hero.launch') }}
              </button>
              <button
                type="button"
                disabled
                :title="t('hero.comingInPartB')"
                class="flex h-[32px] w-7 cursor-not-allowed items-center justify-center rounded-lg bg-[#10b981] text-[#0b0d12] opacity-85"
              >
                ▾
              </button>
              <button
                type="button"
                class="rounded-lg border border-[#252b3d] bg-[#0e1116] px-3 py-2 text-xs font-medium text-slate-200 transition hover:border-[#10b981]/60 hover:text-[#34d399]"
                @click="showCoopModal = true"
              >
                {{ t('hero.coop') }}
              </button>
            </div>
          </section>

          <!-- 4. Clean Single-Row Filter Pills / Sort / Search -->
          <section class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-2">
              <button
                v-for="filter in (['all', 'java', 'bedrock'] as EditionFilter[])"
                :key="filter"
                type="button"
                class="rounded-full border px-3.5 py-1 text-xs font-medium transition"
                :class="
                  editionFilter === filter
                    ? 'border-[#34d399] bg-[#10b981]/15 text-[#34d399]'
                    : 'border-[#252b3d] bg-[#131620] text-slate-300 hover:border-slate-500 hover:text-slate-100'
                "
                @click="editionFilter = filter"
              >
                {{ t(`filters.${filter}`) }}
              </button>
            </div>

            <div class="flex items-center gap-2">
              <select
                v-model="sortMode"
                class="rounded-lg border border-[#252b3d] bg-[#131620] px-2.5 py-1.5 text-xs text-slate-200 focus:border-[#34d399] focus:outline-none"
              >
                <option value="name">{{ t('filters.sortName') }}</option>
                <option value="lastPlayed">{{ t('filters.sortLastPlayed') }}</option>
                <option value="playtime">{{ t('filters.sortPlaytime') }}</option>
              </select>

              <input
                v-model="searchQuery"
                type="search"
                :placeholder="t('filters.searchPlaceholder')"
                class="w-48 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-1.5 text-xs text-slate-100 placeholder-slate-500 focus:border-[#34d399] focus:outline-none sm:w-56"
              />
            </div>
          </section>

          <!-- 5. Collapsible Ungrouped Header + Compact Horizontal Tiles -->
          <section class="flex flex-col gap-3">
            <button
              type="button"
              class="flex items-center gap-2 text-left text-xs font-medium text-slate-300 hover:text-slate-100"
              @click="ungroupedOpen = !ungroupedOpen"
            >
              <span>{{ ungroupedOpen ? '⌄' : '›' }}</span>
              <span>{{ t('filters.ungrouped') }}</span>
              <span class="h-px flex-1 bg-[#252b3d]" />
            </button>

            <template v-if="ungroupedOpen">
              <div v-if="filteredInstances.length > 0" class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
                <button
                  v-for="inst in filteredInstances"
                  :key="inst.id"
                  type="button"
                  class="flex items-center gap-3 rounded-xl border bg-[#131620] px-3.5 py-3 text-left transition"
                  :class="
                    selectedInstance?.id === inst.id
                      ? 'border-[#34d399]'
                      : 'border-[#252b3d] hover:border-slate-500'
                  "
                  @click="selectedId = inst.id"
                >
                  <div
                    class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg text-xs font-bold"
                    :class="
                      inst.edition === 'bedrock'
                        ? 'bg-[#10b981]/15 text-[#34d399]'
                        : 'bg-sky-500/15 text-sky-300'
                    "
                  >
                    {{ inst.name.slice(0, 2).toUpperCase() }}
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="truncate text-sm font-semibold text-slate-100">{{ inst.name }}</div>
                    <div class="mt-0.5 flex items-center gap-1.5 text-[10px]">
                      <span
                        class="rounded px-1.5 py-0.5 font-bold"
                        :class="
                          inst.edition === 'bedrock'
                            ? 'bg-[#10b981]/20 text-[#34d399]'
                            : 'bg-sky-500/20 text-sky-300'
                        "
                      >
                        {{ inst.edition === 'bedrock' ? 'BE' : 'JE' }}
                      </span>
                      <span class="text-slate-400">
                        {{ inst.edition === 'bedrock' ? 'Bedrock' : 'Java' }}
                      </span>
                    </div>
                  </div>
                </button>
              </div>

              <div
                v-else
                class="flex flex-col items-center justify-center rounded-2xl border border-dashed border-[#252b3d] bg-[#131620]/50 p-10 text-center"
              >
                <div class="text-sm font-medium text-slate-200">{{ t('empty.title') }}</div>
                <p class="mt-1 text-xs text-slate-400">{{ t('empty.subtitle') }}</p>
              </div>
            </template>
          </section>
        </template>

        <!-- Create / Download View -->
        <section v-else-if="activeNav === 'create'" class="max-w-lg rounded-2xl border border-[#252b3d] bg-[#131620] p-6">
          <h2 class="mb-4 text-lg font-semibold text-slate-100">{{ t('nav.create') }}</h2>
          <form class="space-y-3" @submit.prevent="handleCreateInstance">
            <div>
              <label class="mb-1 block text-xs text-slate-400">Name</label>
              <input
                v-model="newName"
                required
                placeholder="Fabric 1.21.4"
                class="w-full rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-sm text-slate-100 focus:border-[#34d399] focus:outline-none"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label class="mb-1 block text-xs text-slate-400">Edition</label>
                <select
                  v-model="newEdition"
                  class="w-full rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-sm text-slate-100"
                >
                  <option value="java">Java Edition</option>
                  <option value="bedrock">Bedrock Edition</option>
                </select>
              </div>
              <div>
                <label class="mb-1 block text-xs text-slate-400">Version</label>
                <div class="flex gap-1.5">
                  <input
                    v-model="newVersion"
                    required
                    list="mojang-versions-list"
                    class="min-w-0 flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-sm text-slate-100"
                  />
                  <button
                    type="button"
                    :disabled="!isTauri || loadingVersions"
                    class="shrink-0 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-2.5 text-[11px] text-slate-300 hover:border-[#10b981]/60 disabled:opacity-40"
                    @click="handleLoadMojangVersions"
                  >
                    {{ loadingVersions ? '...' : 'Fetch' }}
                  </button>
                </div>
                <datalist id="mojang-versions-list">
                  <option v-for="v in mojangVersions" :key="v" :value="v" />
                </datalist>
              </div>
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label class="mb-1 block text-xs text-slate-400">Loader</label>
                <select
                  v-model="newLoader"
                  class="w-full rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-sm text-slate-100"
                >
                  <option value="vanilla">Vanilla</option>
                  <option value="fabric">Fabric</option>
                  <option value="quilt">Quilt</option>
                  <option value="forge">Forge</option>
                  <option value="neoforge">NeoForge</option>
                </select>
              </div>
              <div>
                <label class="mb-1 block text-xs text-slate-400">RAM (MB)</label>
                <input
                  v-model.number="newMemoryMb"
                  type="number"
                  min="512"
                  max="65536"
                  step="512"
                  class="w-full rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-sm text-slate-100"
                />
              </div>
            </div>
            <button
              type="submit"
              :disabled="!isTauri"
              class="w-full rounded-lg bg-[#10b981] py-2 text-sm font-semibold text-[#0b0d12] transition hover:bg-[#34d399] disabled:cursor-not-allowed disabled:opacity-40"
            >
              Create Instance
            </button>
          </form>

          <div class="mt-6 border-t border-[#252b3d] pt-5">
            <h3 class="mb-2 text-sm font-semibold text-slate-100">Modrinth Mod Search</h3>
            <form class="flex gap-2" @submit.prevent="handleSearchModrinth">
              <input
                v-model="modrinthQuery"
                placeholder="Search mods (e.g. sodium, lithium)..."
                class="flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-100 focus:border-[#34d399] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri || searchingModrinth"
                class="rounded-lg bg-[#10b981] px-4 py-1.5 text-xs font-semibold text-[#0b0d12] disabled:opacity-40"
              >
                {{ searchingModrinth ? '...' : 'Search' }}
              </button>
            </form>
            <div class="mt-3 space-y-2">
              <div
                v-for="hit in modrinthResults"
                :key="hit.project_id"
                class="rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-xs"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="font-semibold text-[#34d399]">{{ hit.title }}</span>
                  <span class="text-[10px] text-slate-400">{{ hit.downloads.toLocaleString() }} dl</span>
                </div>
                <div class="mt-0.5 line-clamp-2 text-slate-400">{{ hit.description }}</div>
              </div>
            </div>
          </div>
        </section>

        <!-- Play Hub -->
        <section v-else-if="activeNav === 'playHub'" class="max-w-2xl space-y-4 rounded-2xl border border-[#252b3d] bg-[#131620] p-6">
          <div>
            <h2 class="text-base font-semibold text-slate-100">{{ t('nav.playHub') }}</h2>
            <p class="mt-0.5 text-xs text-slate-400">
              Scan a Minecraft <code>saves/</code> folder asynchronously for worlds with <code>level.dat</code>.
            </p>
          </div>
          <form class="flex gap-2" @submit.prevent="handleScanWorlds">
            <input
              v-model="savesDirInput"
              placeholder="Path to instance saves/ directory"
              class="flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-100 focus:border-[#34d399] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || scanningWorlds"
              class="rounded-lg bg-[#10b981] px-4 py-1.5 text-xs font-semibold text-[#0b0d12] disabled:opacity-40"
            >
              {{ scanningWorlds ? 'Scanning...' : 'Scan' }}
            </button>
          </form>
          <div v-if="discoveredWorlds.length === 0" class="text-xs text-slate-400">No worlds found yet.</div>
          <div
            v-for="w in discoveredWorlds"
            :key="w.path"
            class="rounded-xl border border-[#252b3d] bg-[#0b0d12] px-4 py-2.5 text-xs"
          >
            <div class="font-semibold text-[#34d399]">{{ w.folderName }}</div>
            <div class="truncate font-mono text-slate-400">{{ w.path }}</div>
          </div>
        </section>

        <!-- Servers Hub -->
        <section v-else-if="activeNav === 'servers'" class="max-w-2xl space-y-4 rounded-2xl border border-[#252b3d] bg-[#131620] p-6">
          <div>
            <h2 class="text-base font-semibold text-slate-100">{{ t('nav.servers') }}</h2>
            <p class="mt-0.5 text-xs text-slate-400">
              Safe <code>server.properties</code> merger preserving comments and unknown keys.
            </p>
          </div>
          <form class="flex flex-wrap gap-2" @submit.prevent="handleMergeServerProp">
            <input
              v-model="serverPropKey"
              placeholder="Key (e.g. motd)"
              class="w-40 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-100 focus:border-[#34d399] focus:outline-none"
            />
            <input
              v-model="serverPropVal"
              placeholder="Value"
              class="min-w-[180px] flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-100 focus:border-[#34d399] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri"
              class="rounded-lg bg-[#10b981] px-4 py-1.5 text-xs font-semibold text-[#0b0d12] disabled:opacity-40"
            >
              Apply
            </button>
          </form>
          <textarea
            v-model="serverPropsRaw"
            rows="8"
            class="w-full rounded-xl border border-[#252b3d] bg-[#0b0d12] p-3 font-mono text-xs text-slate-200 focus:border-[#34d399] focus:outline-none"
          />
        </section>

        <!-- Accounts View -->
        <section v-else-if="activeNav === 'accounts'" class="max-w-lg space-y-4">
          <div class="rounded-2xl border border-[#252b3d] bg-[#131620] p-5">
            <h2 class="mb-3 text-base font-semibold text-slate-100">{{ t('nav.accounts') }}</h2>
            <form class="flex gap-2" @submit.prevent="handleAddOfflineAccount">
              <input
                v-model="newUsername"
                required
                maxlength="16"
                placeholder="Offline username (A-Z, 0-9, _)"
                class="flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-sm text-slate-100 focus:border-[#34d399] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri"
                class="rounded-lg bg-[#10b981] px-4 py-1.5 text-xs font-semibold text-[#0b0d12] disabled:opacity-40"
              >
                Add
              </button>
            </form>
          </div>
          <div class="space-y-2">
            <div
              v-for="acc in accounts"
              :key="acc.id"
              class="flex items-center justify-between rounded-xl border border-[#252b3d] bg-[#131620] px-4 py-3 text-sm"
            >
              <div>
                <div class="font-medium text-slate-100">{{ acc.username }}</div>
                <div class="text-[11px] uppercase text-slate-400">{{ acc.accountType }}</div>
              </div>
              <button
                type="button"
                class="text-xs text-rose-400 hover:text-rose-300"
                @click="handleDeleteAccount(acc.id)"
              >
                Remove
              </button>
            </div>
          </div>
        </section>

        <!-- Settings / Java Discovery View -->
        <section v-else-if="activeNav === 'settings'" class="max-w-2xl space-y-4 rounded-2xl border border-[#252b3d] bg-[#131620] p-6">
          <div class="flex items-center justify-between">
            <h2 class="text-base font-semibold text-slate-100">Java Runtimes</h2>
            <button
              type="button"
              :disabled="!isTauri"
              class="rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-200 hover:border-[#10b981]/60 disabled:opacity-40"
              @click="runDiscoverJava"
            >
              Scan
            </button>
          </div>
          <div v-if="javaList.length === 0" class="text-xs text-slate-400">No Java runtimes discovered yet.</div>
          <div
            v-for="j in javaList"
            :key="j.path"
            class="rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-xs"
          >
            <div class="font-semibold text-[#34d399]">Java {{ j.version }} ({{ j.arch }})</div>
            <div class="truncate font-mono text-slate-400">{{ j.path }}</div>
          </div>
        </section>
      </main>

      <!-- 6. Right-Side INSTANCE ACTIONS Dock (~230px) -->
      <aside class="hidden w-[232px] shrink-0 flex-col border-l border-[#252b3d] bg-[#0e1116] px-3 py-3 lg:flex">
        <!-- Selected Instance Header -->
        <div
          v-if="selectedInstance"
          class="mb-3 flex items-center gap-2.5 rounded-xl border border-[#252b3d] bg-[#131620] p-2.5"
        >
          <div
            class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-[11px] font-bold"
            :class="
              selectedInstance.edition === 'bedrock'
                ? 'bg-[#10b981]/15 text-[#34d399]'
                : 'bg-sky-500/15 text-sky-300'
            "
          >
            {{ selectedInstance.name.slice(0, 2).toUpperCase() }}
          </div>
          <div class="min-w-0">
            <div class="truncate text-xs font-semibold text-slate-100">{{ selectedInstance.name }}</div>
            <div
              class="text-[10px] font-semibold"
              :class="selectedInstance.edition === 'bedrock' ? 'text-[#34d399]' : 'text-sky-300'"
            >
              {{ selectedInstance.edition.toUpperCase() }}
            </div>
          </div>
        </div>
        <div v-else class="mb-3 rounded-xl border border-[#252b3d] bg-[#131620] p-3 text-xs text-slate-400">
          {{ t('dock.noneSelected') }}
        </div>

        <div class="mb-2 px-1 text-[10px] font-semibold tracking-wider text-slate-400">
          {{ t('dock.heading') }}
        </div>

        <div class="flex flex-col gap-1.5">
          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6" />
            </svg>
            {{ t('dock.edit') }}
          </button>

          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M12 2l9 10-9 10-9-10z" />
            </svg>
            {{ t('dock.changeGroup') }}
          </button>

          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
            </svg>
            {{ t('dock.folder') }}
          </button>

          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M12 3v12M7 8l5-5 5 5M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
            </svg>
            {{ t('dock.export') }}
          </button>

          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <rect x="9" y="9" width="11" height="11" rx="2" />
              <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
            </svg>
            {{ t('dock.copy') }}
          </button>

          <button
            type="button"
            :disabled="!selectedInstance"
            class="flex w-full items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-rose-400 transition hover:border-rose-500/50 hover:bg-rose-500/10 disabled:cursor-not-allowed disabled:opacity-40"
            @click="selectedInstance && handleDeleteInstance(selectedInstance.id)"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M3 6h18M8 6V4h8v2M6 6l1 14a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-14" />
            </svg>
            {{ t('dock.delete') }}
          </button>

          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-lg border border-[#252b3d] bg-[#131620] px-3 py-2 text-xs text-slate-300 opacity-55"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6M15 3h6v6M10 14L21 3" />
            </svg>
            {{ t('dock.createShortcut') }}
          </button>
        </div>

        <!-- Bottom Playtime Footer -->
        <div class="mt-auto flex items-center justify-between border-t border-[#252b3d] pt-3 text-xs">
          <span class="text-slate-400">{{ t('dock.playtime') }}</span>
          <span class="font-medium text-slate-100">
            {{ selectedInstance ? formatDuration(selectedInstance.totalPlaytimeSecs) : '0s' }}
          </span>
        </div>
      </aside>
    </div>

    <!-- Stats Modal -->
    <div
      v-if="showStatsModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4"
      @click.self="showStatsModal = false"
    >
      <div class="w-full max-w-sm rounded-2xl border border-[#252b3d] bg-[#131620] p-5">
        <h3 class="mb-3 text-base font-semibold text-slate-100">{{ t('stats.title') }}</h3>
        <div class="space-y-2 text-xs">
          <div class="flex justify-between">
            <span class="text-slate-400">{{ t('stats.total') }}</span>
            <span class="font-semibold text-[#34d399]">{{ formatDuration(playtimeStats?.totalSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-slate-400">{{ t('stats.java') }}</span>
            <span class="text-slate-200">{{ formatDuration(playtimeStats?.javaSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-slate-400">{{ t('stats.bedrock') }}</span>
            <span class="text-slate-200">{{ formatDuration(playtimeStats?.bedrockSecs ?? 0) }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-slate-400">{{ t('stats.instances') }}</span>
            <span class="text-slate-200">{{ playtimeStats?.instanceCount ?? instances.length }}</span>
          </div>
          <div class="flex justify-between">
            <span class="text-slate-400">{{ t('stats.mostPlayed') }}</span>
            <span class="truncate pl-4 text-slate-200">{{ playtimeStats?.mostPlayedName ?? t('stats.none') }}</span>
          </div>
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-lg border border-[#252b3d] bg-[#0e1116] py-1.5 text-xs text-slate-200 hover:border-[#10b981]/60"
          @click="showStatsModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>

    <!-- Co-op Modal -->
    <div
      v-if="showCoopModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4"
      @click.self="showCoopModal = false"
    >
      <div class="w-full max-w-md rounded-2xl border border-[#252b3d] bg-[#131620] p-5">
        <h3 class="text-base font-semibold text-slate-100">{{ t('coop.title') }}</h3>
        <p class="mt-1 text-xs text-slate-400">{{ t('coop.subtitle') }}</p>
        <form class="mt-3 flex gap-2" @submit.prevent="handleScanCoop">
          <input
            v-model="coopLogPath"
            :placeholder="t('coop.placeholder')"
            class="flex-1 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-1.5 text-xs text-slate-100 focus:border-[#34d399] focus:outline-none"
          />
          <button
            type="submit"
            :disabled="!isTauri || scanningCoop"
            class="rounded-lg bg-[#10b981] px-3 py-1.5 text-xs font-semibold text-[#0b0d12] disabled:opacity-40"
          >
            {{ scanningCoop ? '...' : t('coop.scan') }}
          </button>
        </form>
        <div v-if="coopSearched" class="mt-3 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 text-xs">
          <template v-if="coopFoundLink">
            <div class="text-slate-400">{{ t('coop.found') }}</div>
            <div class="font-mono font-semibold text-[#34d399]">{{ coopFoundLink }}</div>
          </template>
          <div v-else class="text-slate-400">{{ t('coop.notFound') }}</div>
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-lg border border-[#252b3d] bg-[#0e1116] py-1.5 text-xs text-slate-200 hover:border-[#10b981]/60"
          @click="showCoopModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>

    <!-- Help / Info Modal -->
    <div
      v-if="showHelpModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4"
      @click.self="showHelpModal = false"
    >
      <div class="w-full max-w-sm rounded-2xl border border-[#252b3d] bg-[#131620] p-5">
        <h3 class="text-base font-semibold text-slate-100">{{ t('help.title') }}</h3>
        <p class="mt-2 text-xs text-slate-400">{{ t('help.body') }}</p>
        <div v-if="launcherInfo" class="mt-3 rounded-lg border border-[#252b3d] bg-[#0b0d12] px-3 py-2 font-mono text-[11px] text-slate-300">
          v{{ launcherInfo.version }} · {{ launcherInfo.os }}/{{ launcherInfo.arch }}
        </div>
        <button
          type="button"
          class="mt-4 w-full rounded-lg border border-[#252b3d] bg-[#0e1116] py-1.5 text-xs text-slate-200 hover:border-[#10b981]/60"
          @click="showHelpModal = false"
        >
          {{ t('stats.close') }}
        </button>
      </div>
    </div>
  </div>
</template>
