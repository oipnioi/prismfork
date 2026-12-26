<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

interface InstanceSummary {
  id: string
  name: string
  edition: 'java' | 'bedrock'
}

interface LocalServerRecord {
  id: string
  name: string
  serverType: string
  mcVersion: string
  memoryMb: number
  port: number
  eulaAccepted: boolean
  dir: string
  createdAt: number
}

interface ServerBackupItem {
  fileName: string
  sizeBytes: number
}

const props = defineProps<{
  isTauri: boolean
  instances: InstanceSummary[]
}>()

const emit = defineEmits<{
  (e: 'join-server', payload: { instanceId: string; addr: string }): void
}>()

const servers = ref<LocalServerRecord[]>([])
const selectedId = ref<string | null>(null)
const runningIds = ref<Record<string, boolean>>({})
const serverLogs = ref<Record<string, string[]>>({})
const backups = ref<ServerBackupItem[]>([])
const activeTab = ref<'console' | 'properties' | 'backups'>('console')
const joinInstanceId = ref('')
const consoleCmd = ref('')
const serverPropsRaw = ref('')
const propKey = ref('motd')
const propVal = ref('Welcome to PrismFork Server')
const statusMsg = ref<string | null>(null)
const errorMsg = ref<string | null>(null)

// Create Server Modal
const showCreateModal = ref(false)
const newName = ref('')
const newType = ref<'vanilla' | 'paper' | 'fabric'>('paper')
const newVersion = ref('1.21.4')
const newMemory = ref(2048)
const newPort = ref(25565)
const newEula = ref(false)
const creating = ref(false)

const unlisteners: UnlistenFn[] = []

const selectedServer = computed(
  () => servers.value.find((s) => s.id === selectedId.value) ?? null,
)
const isRunning = computed(() =>
  selectedServer.value ? Boolean(runningIds.value[selectedServer.value.id]) : false,
)
const selectedLogs = computed(() =>
  selectedServer.value ? serverLogs.value[selectedServer.value.id] ?? [] : [],
)

async function refreshServers() {
  if (!props.isTauri) return
  servers.value = await invoke<LocalServerRecord[]>('list_servers')
  const running = await invoke<string[]>('list_running_servers')
  const map: Record<string, boolean> = {}
  for (const id of running) map[id] = true
  runningIds.value = map
  if (!selectedId.value && servers.value.length > 0) {
    selectedId.value = servers.value[0].id
  }
  if (selectedServer.value) {
    await loadServerDetails(selectedServer.value.id)
  }
}

async function loadServerDetails(id: string) {
  if (!props.isTauri) return
  try {
    serverPropsRaw.value = await invoke<string>('read_server_props', { id })
    backups.value = await invoke<ServerBackupItem[]>('list_server_backups', { id })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function selectServer(id: string) {
  selectedId.value = id
  await loadServerDetails(id)
}

async function submitCreateServer() {
  if (!props.isTauri) return
  creating.value = true
  errorMsg.value = null
  statusMsg.value = null
  try {
    const rec = await invoke<LocalServerRecord>('create_server', {
      payload: {
        name: newName.value.trim(),
        serverType: newType.value,
        mcVersion: newVersion.value.trim(),
        memoryMb: Number(newMemory.value) || 2048,
        port: Number(newPort.value) || 25565,
        eulaAccepted: newEula.value,
      },
    })
    servers.value.unshift(rec)
    selectedId.value = rec.id
    showCreateModal.value = false
    newName.value = ''
    statusMsg.value = `Created server '${rec.name}'.`
    await loadServerDetails(rec.id)
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    creating.value = false
  }
}

async function startSelected() {
  if (!selectedServer.value) return
  errorMsg.value = null
  serverLogs.value[selectedServer.value.id] = []
  try {
    await invoke('start_server', { id: selectedServer.value.id })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function stopSelected() {
  if (!selectedServer.value) return
  errorMsg.value = null
  try {
    await invoke('stop_server', { id: selectedServer.value.id })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function killSelected() {
  if (!selectedServer.value) return
  errorMsg.value = null
  try {
    await invoke('kill_server', { id: selectedServer.value.id })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function sendCommand() {
  if (!selectedServer.value || !consoleCmd.value.trim()) return
  try {
    await invoke('send_server_command', {
      id: selectedServer.value.id,
      command: consoleCmd.value.trim(),
    })
    consoleCmd.value = ''
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function backupSelected() {
  if (!selectedServer.value) return
  errorMsg.value = null
  statusMsg.value = null
  try {
    const out = await invoke<string>('backup_server', { id: selectedServer.value.id })
    statusMsg.value = `Backup saved: ${out}`
    backups.value = await invoke<ServerBackupItem[]>('list_server_backups', {
      id: selectedServer.value.id,
    })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function deleteSelected() {
  if (!selectedServer.value) return
  errorMsg.value = null
  try {
    await invoke('delete_server', { id: selectedServer.value.id })
    servers.value = servers.value.filter((s) => s.id !== selectedServer.value?.id)
    selectedId.value = servers.value[0]?.id ?? null
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function applyProperty() {
  if (!props.isTauri || !propKey.value.trim()) return
  serverPropsRaw.value = await invoke<string>('merge_server_properties', {
    existing: serverPropsRaw.value,
    updates: { [propKey.value.trim()]: propVal.value },
  })
}

async function savePropsToDisk() {
  if (!selectedServer.value) return
  errorMsg.value = null
  statusMsg.value = null
  try {
    await invoke('save_server_props', {
      id: selectedServer.value.id,
      content: serverPropsRaw.value,
    })
    statusMsg.value = 'Saved server.properties to disk.'
  } catch (e) {
    errorMsg.value = String(e)
  }
}

async function copyLanAddress() {
  if (!selectedServer.value) return
  try {
    const ip = await invoke<string>('get_lan_address')
    const addr = `${ip}:${selectedServer.value.port}`
    await navigator.clipboard.writeText(addr)
    statusMsg.value = `Copied LAN address: ${addr}`
  } catch (e) {
    errorMsg.value = String(e)
  }
}

function joinLocal() {
  if (!selectedServer.value || !joinInstanceId.value) return
  emit('join-server', {
    instanceId: joinInstanceId.value,
    addr: `127.0.0.1:${selectedServer.value.port}`,
  })
}

onMounted(async () => {
  if (!props.isTauri) return
  await refreshServers()
  unlisteners.push(
    await listen<{ serverId: string; line: string }>('server-log', (e) => {
      const id = e.payload.serverId
      const arr = serverLogs.value[id] ?? []
      arr.push(e.payload.line)
      if (arr.length > 500) arr.splice(0, arr.length - 500)
      serverLogs.value[id] = arr
    }),
    await listen<{ serverId: string; status: string; message: string | null }>('server-state', (e) => {
      if (e.payload.status === 'running') {
        runningIds.value[e.payload.serverId] = true
      } else {
        delete runningIds.value[e.payload.serverId]
        if (e.payload.status === 'crashed' && e.payload.message) {
          errorMsg.value = e.payload.message
        }
      }
    }),
  )
})

onBeforeUnmount(() => {
  for (const u of unlisteners) u()
  unlisteners.length = 0
})
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 gap-3">
    <aside class="flex w-[260px] shrink-0 flex-col gap-2">
      <div class="flex gap-2">
        <button
          type="button"
          :disabled="!isTauri"
          class="flex-1 rounded-[8px] bg-[#10B981] px-3 py-1.5 text-[12px] font-bold text-[#022C22] disabled:opacity-40"
          @click="showCreateModal = true"
        >
          + New Server
        </button>
        <button
          type="button"
          :disabled="!isTauri"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] disabled:opacity-40"
          @click="refreshServers"
        >
          Refresh
        </button>
      </div>
      <div class="min-h-0 flex-1 space-y-1.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-2">
        <div v-if="servers.length === 0" class="flex h-full items-center justify-center p-4 text-center text-xs text-[#71717A]">
          No local servers yet. Click + New Server to download Vanilla, Paper, or Fabric.
        </div>
        <button
          v-for="s in servers"
          :key="s.id"
          type="button"
          class="block w-full rounded-[8px] border px-3 py-2 text-left text-xs transition"
          :class="selectedId === s.id ? 'border-[#10B981] bg-[#121B18]' : 'border-[#24242F] bg-[#16161D] hover:border-[#363646]'"
          @click="selectServer(s.id)"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="truncate font-semibold text-[#FAFAFA]">{{ s.name }}</span>
            <span class="text-[10px] font-semibold" :class="runningIds[s.id] ? 'text-[#34D399]' : 'text-[#71717A]'">
              {{ runningIds[s.id] ? 'Online' : 'Stopped' }}
            </span>
          </div>
          <div class="mt-0.5 text-[10px] uppercase text-[#A1A1AA]">
            {{ s.serverType }} · {{ s.mcVersion }} · :{{ s.port }}
          </div>
        </button>
      </div>
    </aside>

    <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5">
      <div v-if="errorMsg" class="flex items-center justify-between rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-xs text-rose-200">
        <span>{{ errorMsg }}</span>
        <button type="button" @click="errorMsg = null">×</button>
      </div>
      <div v-if="statusMsg" class="flex items-center justify-between rounded-lg border border-[#10B981]/35 bg-[#10B981]/10 px-3 py-1.5 text-xs text-[#34D399]">
        <span class="truncate">{{ statusMsg }}</span>
        <button type="button" @click="statusMsg = null">×</button>
      </div>

      <div class="flex items-center justify-between gap-3">
        <h2 class="truncate text-[16px] font-bold text-[#FAFAFA]">
          {{ selectedServer ? selectedServer.name : 'Select or create a local server' }}
        </h2>
        <span
          class="rounded-[9px] border px-2.5 py-0.5 text-[10px] font-semibold"
          :class="isRunning ? 'border-[#10B981]/40 bg-[#10B981]/15 text-[#34D399]' : 'border-[#2A2A36] bg-[#16161D] text-[#A1A1AA]'"
        >
          {{ isRunning ? 'Running' : 'Stopped' }}
        </span>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button type="button" :disabled="!selectedServer || isRunning" class="rounded-[8px] bg-[#10B981] px-3 py-1.5 text-[12px] font-bold text-[#022C22] disabled:bg-[#14141A] disabled:text-[#71717A]" @click="startSelected">Start</button>
        <button type="button" :disabled="!selectedServer || !isRunning" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] disabled:opacity-40" @click="stopSelected">Stop</button>
        <button type="button" :disabled="!selectedServer || !isRunning" class="rounded-[8px] border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-[12px] font-semibold text-rose-300 disabled:opacity-40" @click="killSelected">Force Kill</button>
        <button type="button" :disabled="!selectedServer" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] disabled:opacity-40" @click="backupSelected">Backup World</button>
        <button type="button" :disabled="!selectedServer || isRunning" class="rounded-[8px] border border-[#EF4444]/30 px-3 py-1.5 text-[12px] text-[#F87171] disabled:opacity-40" @click="deleteSelected">Delete</button>
      </div>

      <div class="flex flex-wrap items-center gap-2 text-[12px]">
        <span class="text-[#A1A1AA]">Join with:</span>
        <select v-model="joinInstanceId" class="min-w-[180px] rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA]">
          <option value="">Select instance...</option>
          <option v-for="inst in instances.filter((i) => i.edition === 'java')" :key="inst.id" :value="inst.id">{{ inst.name }}</option>
        </select>
        <button type="button" :disabled="!selectedServer || !joinInstanceId" class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/15 px-3 py-1 font-semibold text-[#34D399] disabled:opacity-40" @click="joinLocal">Join 127.0.0.1</button>
        <button type="button" :disabled="!selectedServer" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 font-semibold text-[#FAFAFA] disabled:opacity-40" @click="copyLanAddress">Copy LAN Address</button>
      </div>

      <div class="flex items-center gap-1.5 pt-1">
        <button
          v-for="tab in (['console', 'properties', 'backups'] as const)"
          :key="tab"
          type="button"
          class="rounded-[8px] border px-3 py-1 text-[12px] font-semibold"
          :class="activeTab === tab ? 'border-[#10B981]/[0.38] bg-[#10B981]/[0.16] text-[#34D399]' : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA]'"
          @click="activeTab = tab"
        >
          {{ tab === 'properties' ? 'server.properties' : tab === 'backups' ? `Backups (${backups.length})` : 'Console' }}
        </button>
      </div>

      <template v-if="activeTab === 'console'">
        <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3 font-mono text-[12px] text-[#D4D4D8]">
          <div v-if="selectedLogs.length === 0" class="text-[#71717A]">Server console output will appear here when running.</div>
          <div v-for="(line, i) in selectedLogs" :key="i" class="whitespace-pre-wrap break-all">{{ line }}</div>
        </div>
        <form class="flex gap-2" @submit.prevent="sendCommand">
          <input
            v-model="consoleCmd"
            :disabled="!isRunning"
            placeholder="Type server command and press Enter (e.g. whitelist add Steve)..."
            class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[12px] text-[#FAFAFA] placeholder-[#71717A] disabled:opacity-50"
          />
          <button type="submit" :disabled="!isRunning" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:opacity-40">Send</button>
        </form>
      </template>

      <template v-else-if="activeTab === 'properties'">
        <form class="flex flex-wrap gap-2" @submit.prevent="applyProperty">
          <input v-model="propKey" placeholder="Key" class="w-40 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA]" />
          <input v-model="propVal" placeholder="Value" class="min-w-[180px] flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA]" />
          <button type="submit" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA]">Merge</button>
          <button type="button" :disabled="!selectedServer" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:opacity-40" @click="savePropsToDisk">Save</button>
        </form>
        <textarea v-model="serverPropsRaw" class="min-h-0 flex-1 resize-none rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3 font-mono text-[12px] text-[#E4E4E7]" />
      </template>

      <template v-else>
        <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3 text-xs">
          <div v-if="backups.length === 0" class="text-[#71717A]">No backups created yet. Click Backup World to save a snapshot.</div>
          <div v-for="b in backups" :key="b.fileName" class="flex justify-between border-b border-[#1C1C24] py-1.5">
            <span class="font-mono text-[#FAFAFA]">{{ b.fileName }}</span>
            <span class="text-[#A1A1AA]">{{ (b.sizeBytes / 1024).toFixed(1) }} KB</span>
          </div>
        </div>
      </template>
    </div>

    <!-- Create Server Modal -->
    <div v-if="showCreateModal" class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4" @click.self="showCreateModal = false">
      <form class="w-full max-w-md space-y-3 rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-[12px]" @submit.prevent="submitCreateServer">
        <h3 class="text-base font-semibold text-[#FAFAFA]">Create Local Server</h3>
        <input v-model="newName" required placeholder="Server Name" class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]" />
        <div class="grid grid-cols-2 gap-2">
          <select v-model="newType" class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]">
            <option value="paper">PaperMC</option>
            <option value="vanilla">Vanilla</option>
            <option value="fabric">Fabric</option>
          </select>
          <input v-model="newVersion" required placeholder="1.21.4" class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]" />
        </div>
        <div class="grid grid-cols-2 gap-2">
          <input v-model.number="newMemory" type="number" min="512" max="65536" step="256" placeholder="RAM MB" class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]" />
          <input v-model.number="newPort" type="number" min="1024" max="65535" placeholder="Port" class="rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-[#FAFAFA]" />
        </div>
        <label class="flex cursor-pointer items-center gap-2 text-[#D4D4D8]">
          <input v-model="newEula" type="checkbox" class="accent-[#10B981]" />
          I accept the Minecraft EULA (required to start server)
        </label>
        <div class="flex justify-end gap-2 pt-2">
          <button type="button" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[#FAFAFA]" @click="showCreateModal = false">Cancel</button>
          <button type="submit" :disabled="creating" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40">
            {{ creating ? 'Downloading...' : 'Create' }}
          </button>
        </div>
      </form>
    </div>
  </div>
</template>
