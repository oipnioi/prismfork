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
  <div class="flex h-screen w-screen flex-col overflow-hidden bg-[#0B0B0F] text-[#FAFAFA]">
    <!-- Top Header Bar (mainToolBar) -->
    <header class="flex h-12 shrink-0 items-center justify-between border-b border-[#22222B] bg-[#111116] px-[14px] py-[6px]">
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
          @click="activeNav = 'accounts'"
        >
          <span class="flex h-5 w-5 items-center justify-center rounded-[4px] bg-[#E11D48]/85 text-[10px] font-bold text-white">
            {{ activeAccount ? activeAccount.username[0].toUpperCase() : '?' }}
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
    <div class="flex min-h-0 flex-1 overflow-hidden">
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

          <!-- 5. Folders (honest disabled matching preview-v2.png) -->
          <button
            type="button"
            disabled
            :title="t('hero.comingInPartB')"
            class="relative flex h-10 w-10 cursor-not-allowed items-center justify-center rounded-[12px] border border-transparent text-[#71717A]"
          >
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
            </svg>
            <span class="absolute bottom-2 right-1.5 text-[8px] leading-none text-[#71717A]">▾</span>
          </button>

          <!-- 6. Settings (proper gear/cog SVG icon) -->
          <button
            type="button"
            :title="t('nav.settings')"
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'settings'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
            "
            @click="activeNav = 'settings'"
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
            class="flex h-10 w-10 items-center justify-center rounded-[12px] border transition"
            :class="
              activeNav === 'accounts'
                ? 'border-[#10B981]/35 border-l-[3px] border-l-[#10B981] bg-[#10B981]/[0.14] text-[#34D399]'
                : 'border-transparent text-[#9CA3AF] hover:bg-[#181822] hover:text-[#FAFAFA]'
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
      <main class="flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto bg-[#0B0B0F] p-5">
        <div
          v-if="statusMessage"
          class="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
        >
          {{ statusMessage }}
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
                class="flex h-[56px] w-[56px] shrink-0 items-center justify-center rounded-xl border text-lg font-bold"
                :class="
                  selectedInstance?.edition === 'bedrock'
                    ? 'border-[#10B981]/35 bg-[#10B981]/15 text-[#34D399]'
                    : 'border-[#38BDF8]/35 bg-[#38BDF8]/15 text-[#38BDF8]'
                "
              >
                {{ selectedInstance ? selectedInstance.name.slice(0, 2).toUpperCase() : 'PF' }}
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
                    class="rounded-[9px] border border-[#10B981]/[0.28] bg-[#10B981]/[0.12] px-[9px] py-[2px] text-[10px] font-semibold text-[#34D399]"
                  >
                    {{ t('hero.statusReady') }}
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
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                disabled
                :title="t('hero.comingInPartB')"
                class="flex h-[42px] cursor-not-allowed items-center gap-1.5 rounded-[14px] bg-[#10B981] px-[22px] text-[13px] font-extrabold text-[#022C22] opacity-90"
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
                class="flex h-[42px] w-[34px] cursor-not-allowed items-center justify-center rounded-[12px] bg-[#059669] text-[11px] font-bold text-[#022C22] opacity-90"
              >
                ▾
              </button>
              <button
                type="button"
                class="h-[42px] rounded-[12px] border border-[#2E2E3B] bg-[#181822] px-[14px] text-[12px] font-semibold text-[#FAFAFA] transition hover:border-[#3F3F52] hover:bg-[#21212E]"
                @click="showCoopModal = true"
              >
                {{ t('hero.coop') }}
              </button>
            </div>
          </section>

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

          <!-- Collapsible Ungrouped Header + Fixed-Feel Horizontal Cards -->
          <section class="flex flex-col gap-3">
            <button
              type="button"
              class="flex items-center gap-2 text-left text-[12px] font-semibold text-[#E4E4E7] hover:text-[#FAFAFA]"
              @click="ungroupedOpen = !ungroupedOpen"
            >
              <span class="text-[#A1A1AA]">{{ ungroupedOpen ? '⌄' : '›' }}</span>
              <span>{{ t('filters.ungrouped') }}</span>
              <span class="h-px flex-1 bg-[#22222B]" />
            </button>

            <template v-if="ungroupedOpen">
              <div
                v-if="filteredInstances.length > 0"
                class="grid gap-3"
                style="grid-template-columns: repeat(auto-fill, minmax(220px, 248px))"
              >
                <button
                  v-for="inst in filteredInstances"
                  :key="inst.id"
                  type="button"
                  class="flex items-center gap-3 rounded-[12px] px-[14px] py-[12px] text-left transition"
                  :class="
                    selectedInstance?.id === inst.id
                      ? 'border-[1.5px] border-[#10B981] bg-[#121B18]'
                      : 'border border-[#24242E] bg-[#111116] hover:border-[#363646]'
                  "
                  @click="selectedId = inst.id"
                >
                  <div
                    class="flex h-[40px] w-[40px] shrink-0 items-center justify-center rounded-lg text-[12px] font-bold"
                    :class="
                      inst.edition === 'bedrock'
                        ? 'bg-[#10B981]/[0.18] text-[#34D399]'
                        : 'bg-[#38BDF8]/[0.18] text-[#38BDF8]'
                    "
                  >
                    {{ inst.name.slice(0, 2).toUpperCase() }}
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

              <div
                v-else
                class="flex flex-col items-center justify-center rounded-[12px] border border-dashed border-[#24242F] bg-[#111116] p-10 text-center"
              >
                <div class="text-sm font-medium text-[#E4E4E7]">{{ t('empty.title') }}</div>
                <p class="mt-1 text-xs text-[#71717A]">{{ t('empty.subtitle') }}</p>
              </div>
            </template>
          </section>
        </template>

        <!-- Create / Download View -->
        <section v-else-if="activeNav === 'create'" class="max-w-lg rounded-[16px] border border-[#24242F] bg-[#14141A] p-6">
          <h2 class="mb-4 text-lg font-semibold text-[#FAFAFA]">{{ t('nav.create') }}</h2>
          <form class="space-y-3" @submit.prevent="handleCreateInstance">
            <div>
              <label class="mb-1 block text-xs text-[#A1A1AA]">Name</label>
              <input
                v-model="newName"
                required
                placeholder="Fabric 1.21.4"
                class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
              />
            </div>
            <div class="grid grid-cols-2 gap-3">
              <div>
                <label class="mb-1 block text-xs text-[#A1A1AA]">Edition</label>
                <select
                  v-model="newEdition"
                  class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA]"
                >
                  <option value="java">Java Edition</option>
                  <option value="bedrock">Bedrock Edition</option>
                </select>
              </div>
              <div>
                <label class="mb-1 block text-xs text-[#A1A1AA]">Version</label>
                <div class="flex gap-1.5">
                  <input
                    v-model="newVersion"
                    required
                    list="mojang-versions-list"
                    class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA]"
                  />
                  <button
                    type="button"
                    :disabled="!isTauri || loadingVersions"
                    class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-2.5 text-[11px] text-[#E4E4E7] hover:border-[#10B981] disabled:opacity-40"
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
                <label class="mb-1 block text-xs text-[#A1A1AA]">Loader</label>
                <select
                  v-model="newLoader"
                  class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA]"
                >
                  <option value="vanilla">Vanilla</option>
                  <option value="fabric">Fabric</option>
                  <option value="quilt">Quilt</option>
                  <option value="forge">Forge</option>
                  <option value="neoforge">NeoForge</option>
                </select>
              </div>
              <div>
                <label class="mb-1 block text-xs text-[#A1A1AA]">RAM (MB)</label>
                <input
                  v-model.number="newMemoryMb"
                  type="number"
                  min="512"
                  max="65536"
                  step="512"
                  class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA]"
                />
              </div>
            </div>
            <button
              type="submit"
              :disabled="!isTauri"
              class="w-full rounded-[8px] bg-[#10B981] py-2 text-sm font-bold text-[#022C22] transition hover:bg-[#34D399] disabled:cursor-not-allowed disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              Create Instance
            </button>
          </form>

          <div class="mt-6 border-t border-[#22222B] pt-5">
            <h3 class="mb-2 text-sm font-semibold text-[#FAFAFA]">Modrinth Mod Search</h3>
            <form class="flex gap-2" @submit.prevent="handleSearchModrinth">
              <input
                v-model="modrinthQuery"
                placeholder="Search mods (e.g. sodium, lithium)..."
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-xs text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri || searchingModrinth"
                class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
              >
                {{ searchingModrinth ? '...' : 'Search' }}
              </button>
            </form>
            <div class="mt-3 space-y-2">
              <div
                v-for="hit in modrinthResults"
                :key="hit.project_id"
                class="rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 text-xs"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="font-semibold text-[#34D399]">{{ hit.title }}</span>
                  <span class="text-[10px] text-[#71717A]">{{ hit.downloads.toLocaleString() }} dl</span>
                </div>
                <div class="mt-0.5 line-clamp-2 text-[#A1A1AA]">{{ hit.description }}</div>
              </div>
            </div>
          </div>
        </section>

        <!-- Play Hub -->
        <section v-else-if="activeNav === 'playHub'" class="max-w-2xl space-y-4 rounded-[16px] border border-[#24242F] bg-[#14141A] p-6">
          <div>
            <h2 class="text-base font-semibold text-[#FAFAFA]">{{ t('nav.playHub') }}</h2>
            <p class="mt-0.5 text-xs text-[#A1A1AA]">
              Scan a Minecraft <code>saves/</code> folder asynchronously for worlds with <code>level.dat</code>.
            </p>
          </div>
          <form class="flex gap-2" @submit.prevent="handleScanWorlds">
            <input
              v-model="savesDirInput"
              placeholder="Path to instance saves/ directory"
              class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-xs text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri || scanningWorlds"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              {{ scanningWorlds ? 'Scanning...' : 'Scan' }}
            </button>
          </form>
          <div v-if="discoveredWorlds.length === 0" class="text-xs text-[#71717A]">No worlds found yet.</div>
          <div
            v-for="w in discoveredWorlds"
            :key="w.path"
            class="rounded-[10px] border border-[#24242F] bg-[#111116] px-4 py-2.5 text-xs"
          >
            <div class="font-semibold text-[#34D399]">{{ w.folderName }}</div>
            <div class="truncate font-mono text-[#71717A]">{{ w.path }}</div>
          </div>
        </section>

        <!-- Servers Hub -->
        <section v-else-if="activeNav === 'servers'" class="max-w-2xl space-y-4 rounded-[16px] border border-[#24242F] bg-[#14141A] p-6">
          <div>
            <h2 class="text-base font-semibold text-[#FAFAFA]">{{ t('nav.servers') }}</h2>
            <p class="mt-0.5 text-xs text-[#A1A1AA]">
              Safe <code>server.properties</code> merger preserving comments and unknown keys.
            </p>
          </div>
          <form class="flex flex-wrap gap-2" @submit.prevent="handleMergeServerProp">
            <input
              v-model="serverPropKey"
              placeholder="Key (e.g. motd)"
              class="w-40 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-xs text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <input
              v-model="serverPropVal"
              placeholder="Value"
              class="min-w-[180px] flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-xs text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
            <button
              type="submit"
              :disabled="!isTauri"
              class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
            >
              Apply
            </button>
          </form>
          <textarea
            v-model="serverPropsRaw"
            rows="8"
            class="w-full rounded-[10px] border border-[#262632] bg-[#0B0B0F] p-3 font-mono text-xs text-[#E4E4E7] focus:border-[#10B981] focus:outline-none"
          />
        </section>

        <!-- Accounts View -->
        <section v-else-if="activeNav === 'accounts'" class="max-w-lg space-y-4">
          <div class="rounded-[16px] border border-[#24242F] bg-[#14141A] p-5">
            <h2 class="mb-3 text-base font-semibold text-[#FAFAFA]">{{ t('nav.accounts') }}</h2>
            <form class="flex gap-2" @submit.prevent="handleAddOfflineAccount">
              <input
                v-model="newUsername"
                required
                maxlength="16"
                placeholder="Offline username (A-Z, 0-9, _)"
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 text-sm text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri"
                class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
              >
                Add
              </button>
            </form>
          </div>
          <div class="space-y-2">
            <div
              v-for="acc in accounts"
              :key="acc.id"
              class="flex items-center justify-between rounded-[12px] border border-[#24242F] bg-[#14141A] px-4 py-3 text-sm"
            >
              <div>
                <div class="font-medium text-[#FAFAFA]">{{ acc.username }}</div>
                <div class="text-[11px] uppercase text-[#71717A]">{{ acc.accountType }}</div>
              </div>
              <button
                type="button"
                class="text-xs text-[#F87171] hover:text-rose-300"
                @click="handleDeleteAccount(acc.id)"
              >
                Remove
              </button>
            </div>
          </div>
        </section>

        <!-- Settings / Java Discovery View -->
        <section v-else-if="activeNav === 'settings'" class="max-w-2xl space-y-4 rounded-[16px] border border-[#24242F] bg-[#14141A] p-6">
          <div class="flex items-center justify-between">
            <h2 class="text-base font-semibold text-[#FAFAFA]">Java Runtimes</h2>
            <button
              type="button"
              :disabled="!isTauri"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-xs font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
              @click="runDiscoverJava"
            >
              Scan
            </button>
          </div>
          <div v-if="javaList.length === 0" class="text-xs text-[#71717A]">No Java runtimes discovered yet.</div>
          <div
            v-for="j in javaList"
            :key="j.path"
            class="rounded-[10px] border border-[#24242F] bg-[#111116] px-3 py-2 text-xs"
          >
            <div class="font-semibold text-[#34D399]">Java {{ j.version }} ({{ j.arch }})</div>
            <div class="truncate font-mono text-[#71717A]">{{ j.path }}</div>
          </div>
        </section>
      </main>

      <!-- Right Dock (instanceToolBar, 228px) -->
      <aside class="hidden w-[228px] shrink-0 flex-col border-l border-[#22222B] bg-[#111116] p-[10px] lg:flex">
        <!-- Subtle Grip Indicator -->
        <div class="mb-2 flex justify-center text-[10px] tracking-[2px] text-[#52525B]" aria-hidden="true">⋮⋮⋮</div>

        <!-- Top Instance Card (pfRightInstCard) -->
        <div
          v-if="selectedInstance"
          class="mb-2.5 flex items-center gap-2.5 rounded-[10px] border border-[#24242F] bg-[#16161D] p-[8px]"
        >
          <div
            class="flex h-[32px] w-[32px] shrink-0 items-center justify-center rounded-[8px] border border-[#2C2C3A] bg-[#1E1E28] text-[10px] font-bold text-[#FAFAFA]"
          >
            {{ selectedInstance.name.slice(0, 2).toUpperCase() }}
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
            disabled
            :title="t('hero.comingInPartB')"
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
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
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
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
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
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
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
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
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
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
            class="flex w-full items-center gap-2.5 rounded-[8px] border px-[10px] py-[6px] text-left text-[12px] transition"
            :class="
              selectedInstance
                ? 'border-[#EF4444]/[0.28] bg-[#16161D] text-[#F87171] hover:border-[#EF4444]/50 hover:bg-[#EF4444]/[0.12]'
                : 'cursor-not-allowed border-[#1E1E28] bg-[#121218] text-[#52525B]'
            "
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
            class="flex w-full cursor-not-allowed items-center gap-2.5 rounded-[8px] border border-[#1E1E28] bg-[#121218] px-[10px] py-[6px] text-left text-[12px] text-[#71717A]"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6M15 3h6v6M10 14L21 3" />
            </svg>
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

    <!-- Help / Info Modal -->
    <div
      v-if="showHelpModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showHelpModal = false"
    >
      <div class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5">
        <h3 class="text-base font-semibold text-[#FAFAFA]">{{ t('help.title') }}</h3>
        <p class="mt-2 text-xs text-[#A1A1AA]">{{ t('help.body') }}</p>
        <div v-if="launcherInfo" class="mt-3 rounded-[8px] border border-[#24242F] bg-[#111116] px-3 py-2 font-mono text-[11px] text-[#E4E4E7]">
          v{{ launcherInfo.version }} · {{ launcherInfo.os }}/{{ launcherInfo.arch }}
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
