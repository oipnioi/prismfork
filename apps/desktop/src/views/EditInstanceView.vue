<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'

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
}>()

type TabId =
  | 'version'
  | 'mods'
  | 'resourcepacks'
  | 'shaderpacks'
  | 'datapacks'
  | 'saves'
  | 'screenshots'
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
  },
  { immediate: true },
)

// Loader versions state
const loaderVersions = ref<LoaderVersionEntry[]>([])
const loadingLoaderVersions = ref(false)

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

async function deleteItem(item: ContentItem) {
  if (!props.isTauri) return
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

watch(
  activeTab,
  (tab) => {
    contentSearch.value = ''
    if (isContentTab.value) {
      void loadContent(tab)
      if (tab === 'mods') void refreshBisectStatus()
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
            <input
              v-model="editGameVersion"
              class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
            />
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
                    <button
                      type="button"
                      class="rounded border border-[#EF4444]/30 px-2 py-0.5 text-[11px] text-[#F87171] hover:bg-[#EF4444]/15"
                      @click="deleteItem(item)"
                    >
                      Delete
                    </button>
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

        <!-- Instance Settings Tab -->
        <div v-else-if="activeTab === 'settings'" class="max-w-xl space-y-4">
          <div class="grid grid-cols-[120px_1fr] items-center gap-3">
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
