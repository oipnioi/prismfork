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

const { t, locale } = useI18n()

const activeNav = ref<NavKey>('instances')
const editionFilter = ref<EditionFilter>('all')
const searchQuery = ref('')
const sortMode = ref<'name' | 'lastPlayed' | 'playtime'>('name')
const launcherInfo = ref<LauncherInfo | null>(null)
const isTauri = ref(true)

const instances = ref<InstanceRecord[]>([])
const selectedId = ref<string | null>(null)
const accounts = ref<AccountRecord[]>([])
const javaList = ref<DiscoveredJava[]>([])
const playtimeStats = ref<PlaytimeStats | null>(null)
const statusMessage = ref<string | null>(null)

// Create Instance form
const newName = ref('')
const newEdition = ref<'java' | 'bedrock'>('java')
const newVersion = ref('1.21.4')
const newLoader = ref('fabric')
const newMemoryMb = ref(4096)

// Add Offline Account form
const newUsername = ref('')

// Servers Hub — live safe server.properties merger
const serverPropsRaw = ref('# Minecraft server properties\nmotd=A PrismFork Server\nserver-port=25565\nonline-mode=true\n')
const serverPropKey = ref('motd')
const serverPropVal = ref('Welcome to PrismFork-RS')
const mojangVersions = ref<string[]>([])
const loadingVersions = ref(false)

// Play Hub — async world scanner
interface DiscoveredWorld {
  folderName: string
  path: string
  lastModifiedSecs: number | null
}
const savesDirInput = ref('')
const discoveredWorlds = ref<DiscoveredWorld[]>([])
const scanningWorlds = ref(false)

// Modrinth search
interface ModrinthProjectHit {
  project_id: string
  slug: string
  title: string
  description: string
  project_type: string
  downloads: number
}
const modrinthQuery = ref('')
const modrinthResults = ref<ModrinthProjectHit[]>([])
const searchingModrinth = ref(false)

const navItems: { key: NavKey; labelKey: string; badge: string }[] = [
  { key: 'instances', labelKey: 'nav.instances', badge: 'IN' },
  { key: 'playHub', labelKey: 'nav.playHub', badge: 'PH' },
  { key: 'servers', labelKey: 'nav.servers', badge: 'SV' },
  { key: 'create', labelKey: 'nav.create', badge: '+' },
  { key: 'settings', labelKey: 'nav.settings', badge: 'ST' },
  { key: 'accounts', labelKey: 'nav.accounts', badge: 'AC' },
]

const activeNavLabel = computed(() => t(`nav.${activeNav.value}`))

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
  <div class="flex h-screen w-screen overflow-hidden bg-obsidian text-slate-100">
    <!-- Slim Left Navigation Rail -->
    <aside class="flex w-52 shrink-0 flex-col border-r border-borderline bg-[#0e1118] px-3 py-4">
      <div class="mb-6 flex items-center gap-2.5 px-2">
        <svg class="h-7 w-7 shrink-0" viewBox="0 0 32 32" fill="none" aria-hidden="true">
          <path d="M16 3L29 27H3L16 3Z" fill="#10b981" fill-opacity="0.18" stroke="#34d399" stroke-width="2" />
          <path d="M16 10L23 23H9L16 10Z" fill="#10b981" fill-opacity="0.55" />
        </svg>
        <div class="min-w-0">
          <div class="truncate text-sm font-semibold tracking-tight text-slate-100">
            {{ t('brand.name') }}
          </div>
          <div class="truncate text-[11px] text-emeraldAccent/90">
            {{ t('brand.edition') }}
          </div>
        </div>
      </div>

      <nav class="flex flex-1 flex-col gap-1">
        <button
          v-for="item in navItems"
          :key="item.key"
          type="button"
          class="flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-sm transition"
          :class="
            activeNav === item.key
              ? 'bg-emeraldCore/15 font-medium text-emeraldAccent ring-1 ring-emeraldCore/40'
              : 'text-slate-300 hover:bg-surface hover:text-slate-100'
          "
          @click="activeNav = item.key"
        >
          <span
            class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[10px] font-bold"
            :class="activeNav === item.key ? 'bg-emeraldCore text-obsidian' : 'bg-surface text-slate-400'"
          >
            {{ item.badge }}
          </span>
          <span class="truncate">{{ t(item.labelKey) }}</span>
        </button>
      </nav>

      <div class="mt-4 flex items-center justify-between border-t border-borderline pt-3">
        <span class="rounded bg-surface px-2 py-0.5 text-[10px] font-medium text-slate-400">
          Phase 1 Core
        </span>
        <button
          type="button"
          class="rounded border border-borderline bg-surface px-2 py-0.5 text-[11px] font-medium text-slate-200 transition hover:border-emeraldCore/60 hover:text-emeraldAccent"
          @click="toggleLocale"
        >
          {{ locale === 'en' ? 'VI' : 'EN' }}
        </button>
      </div>
    </aside>

    <!-- Main Content -->
    <main class="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-5">
      <div
        v-if="statusMessage"
        class="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
      >
        {{ statusMessage }}
      </div>

      <!-- Instances View -->
      <template v-if="activeNav === 'instances'">
        <section
          class="relative overflow-hidden rounded-2xl border border-borderline bg-gradient-to-br from-[#131d24] via-surface to-surface p-5"
        >
          <div class="pointer-events-none absolute -right-12 -top-12 h-48 w-48 rounded-full bg-emeraldCore/10 blur-3xl" />
          <div class="relative flex flex-wrap items-start justify-between gap-4">
            <div class="min-w-0 max-w-2xl">
              <div class="mb-2 flex items-center gap-2">
                <span class="rounded bg-emeraldCore/15 px-2 py-0.5 text-[10px] font-semibold tracking-wider text-emeraldAccent ring-1 ring-emeraldCore/35">
                  {{ selectedInstance ? selectedInstance.edition.toUpperCase() : 'JAVA' }}
                </span>
                <span class="rounded bg-slate-800/80 px-2 py-0.5 text-[10px] font-semibold tracking-wider text-slate-300 ring-1 ring-borderline">
                  {{ t('hero.statusReady') }}
                </span>
              </div>
              <h1 class="text-xl font-semibold tracking-tight text-slate-50">
                {{ selectedInstance ? selectedInstance.name : t('hero.emptyTitle') }}
              </h1>
              <p class="mt-1 text-sm text-slate-400">
                {{
                  selectedInstance
                    ? `${selectedInstance.gameVersion} · ${selectedInstance.loader} · ${selectedInstance.memoryMb} MB RAM`
                    : t('hero.emptyMeta')
                }}
              </p>
              <div v-if="playtimeStats" class="mt-3 flex flex-wrap gap-2 text-[11px] text-slate-300">
                <span class="rounded-md border border-borderline bg-obsidian/60 px-2 py-0.5">
                  Total: {{ Math.round(playtimeStats.totalSecs / 60) }}m
                </span>
                <span class="rounded-md border border-borderline bg-obsidian/60 px-2 py-0.5">
                  Java: {{ Math.round(playtimeStats.javaSecs / 60) }}m
                </span>
                <span class="rounded-md border border-borderline bg-obsidian/60 px-2 py-0.5">
                  Bedrock: {{ Math.round(playtimeStats.bedrockSecs / 60) }}m
                </span>
              </div>
            </div>

            <div class="flex shrink-0 items-center gap-2">
              <button
                type="button"
                class="rounded-lg bg-emeraldCore px-4 py-2 text-xs font-semibold text-obsidian transition hover:bg-emeraldAccent"
                @click="activeNav = 'create'"
              >
                + {{ t('nav.create') }}
              </button>
            </div>
          </div>
        </section>

        <!-- Edition Filter Pills, Sort, Search -->
        <section class="flex flex-wrap items-center gap-2">
          <div class="flex items-center gap-1 rounded-xl border border-borderline bg-surface p-1">
            <button
              v-for="filter in (['all', 'java', 'bedrock'] as EditionFilter[])"
              :key="filter"
              type="button"
              class="rounded-lg px-3 py-1.5 text-xs font-medium transition"
              :class="
                editionFilter === filter
                  ? 'bg-emeraldCore text-obsidian'
                  : 'text-slate-300 hover:bg-obsidian/60 hover:text-slate-100'
              "
              @click="editionFilter = filter"
            >
              {{ t(`filters.${filter}`) }}
            </button>
          </div>

          <select
            v-model="sortMode"
            class="rounded-lg border border-borderline bg-surface px-2.5 py-1.5 text-xs text-slate-200 focus:border-emeraldAccent focus:outline-none"
          >
            <option value="name">{{ t('filters.sortName') }}</option>
            <option value="lastPlayed">{{ t('filters.sortLastPlayed') }}</option>
            <option value="playtime">{{ t('filters.sortPlaytime') }}</option>
          </select>

          <input
            v-model="searchQuery"
            type="search"
            :placeholder="t('filters.searchPlaceholder')"
            class="min-w-[180px] flex-1 rounded-lg border border-borderline bg-surface px-3 py-1.5 text-xs text-slate-100 placeholder-slate-500 focus:border-emeraldAccent focus:outline-none"
          />
        </section>

        <!-- Instance Grid -->
        <section v-if="filteredInstances.length > 0" class="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
          <button
            v-for="inst in filteredInstances"
            :key="inst.id"
            type="button"
            class="flex flex-col rounded-xl border p-4 text-left transition"
            :class="
              selectedInstance?.id === inst.id
                ? 'border-emeraldCore/60 bg-surface ring-1 ring-emeraldCore/30'
                : 'border-borderline bg-surface/70 hover:border-slate-600'
            "
            @click="selectedId = inst.id"
          >
            <div class="mb-2 flex items-center justify-between">
              <span class="rounded bg-emeraldCore/15 px-2 py-0.5 text-[10px] font-semibold text-emeraldAccent">
                {{ inst.edition.toUpperCase() }}
              </span>
              <span class="text-[11px] text-slate-400">{{ inst.loader }}</span>
            </div>
            <div class="truncate text-sm font-semibold text-slate-100">{{ inst.name }}</div>
            <div class="mt-1 text-xs text-slate-400">{{ inst.gameVersion }} · {{ inst.memoryMb }} MB</div>
          </button>
        </section>

        <section
          v-else
          class="flex flex-1 flex-col items-center justify-center rounded-2xl border border-dashed border-borderline bg-surface/40 p-10 text-center"
        >
          <h2 class="text-base font-medium text-slate-100">{{ t('empty.title') }}</h2>
          <p class="mt-1 max-w-md text-xs text-slate-400">{{ t('empty.subtitle') }}</p>
        </section>
      </template>

      <!-- Create Instance View -->
      <section v-else-if="activeNav === 'create'" class="max-w-lg rounded-2xl border border-borderline bg-surface p-6">
        <h2 class="mb-4 text-lg font-semibold text-slate-100">{{ t('nav.create') }}</h2>
        <form class="space-y-3" @submit.prevent="handleCreateInstance">
          <div>
            <label class="mb-1 block text-xs text-slate-400">Name</label>
            <input
              v-model="newName"
              required
              placeholder="Fabric 1.21.4"
              class="w-full rounded-lg border border-borderline bg-obsidian px-3 py-2 text-sm text-slate-100 focus:border-emeraldAccent focus:outline-none"
            />
          </div>
          <div class="grid grid-cols-2 gap-3">
            <div>
              <label class="mb-1 block text-xs text-slate-400">Edition</label>
              <select
                v-model="newEdition"
                class="w-full rounded-lg border border-borderline bg-obsidian px-3 py-2 text-sm text-slate-100"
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
                  class="min-w-0 flex-1 rounded-lg border border-borderline bg-obsidian px-3 py-2 text-sm text-slate-100"
                />
                <button
                  type="button"
                  :disabled="!isTauri || loadingVersions"
                  class="shrink-0 rounded-lg border border-borderline bg-obsidian px-2.5 text-[11px] text-slate-300 hover:border-emeraldCore/60 disabled:opacity-40"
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
                class="w-full rounded-lg border border-borderline bg-obsidian px-3 py-2 text-sm text-slate-100"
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
                class="w-full rounded-lg border border-borderline bg-obsidian px-3 py-2 text-sm text-slate-100"
              />
            </div>
          </div>
          <button
            type="submit"
            :disabled="!isTauri"
            class="w-full rounded-lg bg-emeraldCore py-2 text-sm font-semibold text-obsidian transition hover:bg-emeraldAccent disabled:cursor-not-allowed disabled:opacity-40"
          >
            Create Instance
          </button>
        </form>

        <div class="mt-6 border-t border-borderline pt-5">
          <h3 class="mb-2 text-sm font-semibold text-slate-100">Modrinth Mod Search</h3>
          <form class="flex gap-2" @submit.prevent="handleSearchModrinth">
            <input
              v-model="modrinthQuery"
              placeholder="Search mods (e.g. sodium, lithium)..."
              class="flex-1 rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-xs text-slate-100 focus:border-emeraldAccent focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || searchingModrinth"
              class="rounded-lg bg-emeraldCore px-4 py-1.5 text-xs font-semibold text-obsidian disabled:opacity-40"
            >
              {{ searchingModrinth ? '...' : 'Search' }}
            </button>
          </form>
          <div class="mt-3 space-y-2">
            <div
              v-for="hit in modrinthResults"
              :key="hit.project_id"
              class="rounded-lg border border-borderline bg-obsidian px-3 py-2 text-xs"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-semibold text-emeraldAccent">{{ hit.title }}</span>
                <span class="text-[10px] text-slate-400">{{ hit.downloads.toLocaleString() }} dl</span>
              </div>
              <div class="mt-0.5 line-clamp-2 text-slate-400">{{ hit.description }}</div>
            </div>
          </div>
        </div>
      </section>

      <!-- Accounts View -->
      <section v-else-if="activeNav === 'accounts'" class="max-w-lg space-y-4">
        <div class="rounded-2xl border border-borderline bg-surface p-5">
          <h2 class="mb-3 text-base font-semibold text-slate-100">{{ t('nav.accounts') }}</h2>
          <form class="flex gap-2" @submit.prevent="handleAddOfflineAccount">
            <input
              v-model="newUsername"
              required
              maxlength="16"
              placeholder="Offline username (A-Z, 0-9, _)"
              class="flex-1 rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-sm text-slate-100 focus:border-emeraldAccent focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri"
              class="rounded-lg bg-emeraldCore px-4 py-1.5 text-xs font-semibold text-obsidian disabled:opacity-40"
            >
              Add
            </button>
          </form>
        </div>

        <div class="space-y-2">
          <div
            v-for="acc in accounts"
            :key="acc.id"
            class="flex items-center justify-between rounded-xl border border-borderline bg-surface px-4 py-3 text-sm"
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
      <section v-else-if="activeNav === 'settings'" class="max-w-2xl space-y-4 rounded-2xl border border-borderline bg-surface p-6">
        <div class="flex items-center justify-between">
          <h2 class="text-base font-semibold text-slate-100">Java Runtimes</h2>
          <button
            type="button"
            :disabled="!isTauri"
            class="rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-xs text-slate-200 hover:border-emeraldCore/60 disabled:opacity-40"
            @click="runDiscoverJava"
          >
            Scan
          </button>
        </div>
        <div v-if="javaList.length === 0" class="text-xs text-slate-400">
          No Java runtimes discovered yet.
        </div>
        <div v-for="j in javaList" :key="j.path" class="rounded-lg border border-borderline bg-obsidian px-3 py-2 text-xs">
          <div class="font-semibold text-emeraldAccent">Java {{ j.version }} ({{ j.arch }})</div>
          <div class="truncate font-mono text-slate-400">{{ j.path }}</div>
        </div>
      </section>

      <!-- Play Hub (async world scanner) -->
      <section v-else-if="activeNav === 'playHub'" class="max-w-2xl space-y-4 rounded-2xl border border-borderline bg-surface p-6">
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
            class="flex-1 rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-xs text-slate-100 focus:border-emeraldAccent focus:outline-none"
          />
          <button
            type="submit"
            :disabled="!isTauri || scanningWorlds"
            class="rounded-lg bg-emeraldCore px-4 py-1.5 text-xs font-semibold text-obsidian disabled:opacity-40"
          >
            {{ scanningWorlds ? 'Scanning...' : 'Scan' }}
          </button>
        </form>
        <div v-if="discoveredWorlds.length === 0" class="text-xs text-slate-400">
          No worlds found yet.
        </div>
        <div
          v-for="w in discoveredWorlds"
          :key="w.path"
          class="rounded-xl border border-borderline bg-obsidian px-4 py-2.5 text-xs"
        >
          <div class="font-semibold text-emeraldAccent">{{ w.folderName }}</div>
          <div class="truncate font-mono text-slate-400">{{ w.path }}</div>
        </div>
      </section>

      <!-- Servers Hub (safe server.properties merger) -->
      <section v-else-if="activeNav === 'servers'" class="max-w-2xl space-y-4 rounded-2xl border border-borderline bg-surface p-6">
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
            class="w-40 rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-xs text-slate-100 focus:border-emeraldAccent focus:outline-none"
          />
          <input
            v-model="serverPropVal"
            placeholder="Value"
            class="min-w-[180px] flex-1 rounded-lg border border-borderline bg-obsidian px-3 py-1.5 text-xs text-slate-100 focus:border-emeraldAccent focus:outline-none"
          />
          <button
            type="submit"
            :disabled="!isTauri"
            class="rounded-lg bg-emeraldCore px-4 py-1.5 text-xs font-semibold text-obsidian disabled:opacity-40"
          >
            Apply
          </button>
        </form>
        <textarea
          v-model="serverPropsRaw"
          rows="8"
          class="w-full rounded-xl border border-borderline bg-obsidian p-3 font-mono text-xs text-slate-200 focus:border-emeraldAccent focus:outline-none"
        />
      </section>

      <!-- Planned Tabs -->
      <section
        v-else
        class="flex flex-1 flex-col items-center justify-center rounded-2xl border border-borderline bg-surface/50 p-10 text-center"
      >
        <h2 class="text-lg font-semibold text-slate-100">
          {{ t('placeholder.title', { section: activeNavLabel }) }}
        </h2>
        <p class="mt-2 max-w-md text-sm text-slate-400">
          {{ t('placeholder.subtitle') }}
        </p>
      </section>
    </main>

    <!-- Right-side Instance Actions Dock -->
    <aside class="hidden w-60 shrink-0 flex-col border-l border-borderline bg-[#0e1118] p-4 lg:flex">
      <div class="mb-3 text-[11px] font-semibold tracking-wider text-slate-400">
        {{ t('dock.heading') }}
      </div>

      <div v-if="selectedInstance" class="space-y-3 rounded-xl border border-borderline bg-surface p-3 text-xs">
        <div>
          <div class="truncate font-semibold text-slate-100">{{ selectedInstance.name }}</div>
          <div class="text-slate-400">{{ selectedInstance.gameVersion }} · {{ selectedInstance.loader }}</div>
        </div>
        <button
          type="button"
          class="w-full rounded-lg border border-rose-500/40 bg-rose-500/10 py-1.5 text-xs font-medium text-rose-300 hover:bg-rose-500/20"
          @click="handleDeleteInstance(selectedInstance.id)"
        >
          Delete Instance
        </button>
      </div>
      <div v-else class="rounded-xl border border-borderline bg-surface p-3 text-xs text-slate-400">
        {{ t('dock.noneSelected') }}
      </div>

      <div class="mt-auto space-y-2 border-t border-borderline pt-4 text-xs">
        <div class="flex items-center justify-between text-slate-400">
          <span>{{ t('dock.engine') }}</span>
          <span class="font-mono text-emeraldAccent">Rust + Tauri v2</span>
        </div>
        <div class="flex items-center justify-between text-slate-400">
          <span>{{ t('dock.platform') }}</span>
          <span class="font-mono text-slate-200">
            {{ launcherInfo ? `${launcherInfo.os}/${launcherInfo.arch}` : '—' }}
          </span>
        </div>
        <div class="flex items-center justify-between text-slate-400">
          <span>{{ t('dock.version') }}</span>
          <span class="font-mono text-slate-200">{{ launcherInfo?.version ?? '0.1.0' }}</span>
        </div>
      </div>
    </aside>
  </div>
</template>
