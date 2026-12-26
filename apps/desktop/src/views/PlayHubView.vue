<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface DiscoveredWorld {
  instanceId: string
  instanceName: string
  folderName: string
  path: string
  lastModifiedSecs: number | null
}

interface DiscoveredServerEntry {
  instanceId: string
  instanceName: string
  name: string
  ip: string
}

interface ServerPingResult {
  host: string
  port: number
  online: boolean
  latencyMs: number | null
  motd: string | null
  playersOnline: number | null
  playersMax: number | null
  version: string | null
}

const props = defineProps<{
  isTauri: boolean
}>()

const emit = defineEmits<{
  (e: 'quick-play', payload: {
    instanceId: string
    target: { singleplayer: string } | { multiplayer: string }
  }): void
}>()

const activeSection = ref<'worlds' | 'servers'>('worlds')
const filterMode = ref<'all' | 'recent'>('all')
const search = ref('')
const worlds = ref<DiscoveredWorld[]>([])
const servers = ref<DiscoveredServerEntry[]>([])
const pingResults = ref<Record<string, ServerPingResult>>({})
const scanning = ref(false)
const errorMsg = ref<string | null>(null)

const filteredWorlds = computed(() => {
  const q = search.value.trim().toLowerCase()
  const cutoff = Math.floor(Date.now() / 1000) - 7 * 86400
  return worlds.value.filter((w) => {
    if (filterMode.value === 'recent' && (w.lastModifiedSecs ?? 0) < cutoff) return false
    if (
      q &&
      !w.folderName.toLowerCase().includes(q) &&
      !w.instanceName.toLowerCase().includes(q)
    ) {
      return false
    }
    return true
  })
})

const filteredServers = computed(() => {
  const q = search.value.trim().toLowerCase()
  return servers.value.filter(
    (s) =>
      !q ||
      s.name.toLowerCase().includes(q) ||
      s.ip.toLowerCase().includes(q) ||
      s.instanceName.toLowerCase().includes(q),
  )
})

function splitHostPort(rawIp: string): { host: string; port: number } {
  const trimmed = rawIp.trim()
  const idx = trimmed.lastIndexOf(':')
  if (idx > 0 && !trimmed.includes(']')) {
    const p = Number(trimmed.slice(idx + 1))
    if (Number.isInteger(p) && p > 0 && p <= 65535) {
      return { host: trimmed.slice(0, idx), port: p }
    }
  }
  return { host: trimmed, port: 25565 }
}

async function pingServerEntry(entry: DiscoveredServerEntry) {
  if (!props.isTauri) return
  const { host, port } = splitHostPort(entry.ip)
  try {
    pingResults.value[entry.ip] = await invoke<ServerPingResult>('ping_minecraft_server', {
      host,
      port,
    })
  } catch {
    // Non-fatal ping error
  }
}

async function scanAll() {
  if (!props.isTauri) return
  scanning.value = true
  errorMsg.value = null
  try {
    const snap = await invoke<{ worlds: DiscoveredWorld[]; servers: DiscoveredServerEntry[] }>(
      'play_hub_scan',
    )
    worlds.value = snap.worlds
    servers.value = snap.servers
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    scanning.value = false
  }
}

onMounted(() => {
  void scanAll()
})
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-[18px] font-extrabold tracking-tight text-[#FAFAFA]">Play Hub — Jump Back In</h2>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          class="rounded-[8px] border px-3 py-1.5 text-[12px] font-semibold"
          :class="activeSection === 'worlds' ? 'border-[#10B981]/40 bg-[#10B981]/[0.16] text-[#34D399]' : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA]'"
          @click="activeSection = 'worlds'"
        >
          Worlds ({{ worlds.length }})
        </button>
        <button
          type="button"
          class="rounded-[8px] border px-3 py-1.5 text-[12px] font-semibold"
          :class="activeSection === 'servers' ? 'border-[#10B981]/40 bg-[#10B981]/[0.16] text-[#34D399]' : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA]'"
          @click="activeSection = 'servers'"
        >
          Servers ({{ servers.length }})
        </button>
        <select
          v-if="activeSection === 'worlds'"
          v-model="filterMode"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1.5 text-[12px] text-[#FAFAFA]"
        >
          <option value="all">All Worlds</option>
          <option value="recent">Recent (7 days)</option>
        </select>
        <input
          v-model="search"
          type="search"
          placeholder="Search..."
          class="w-44 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A]"
        />
        <button
          type="button"
          :disabled="!isTauri || scanning"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] disabled:opacity-40"
          @click="scanAll"
        >
          {{ scanning ? '...' : 'Refresh' }}
        </button>
      </div>
    </div>

    <div v-if="errorMsg" class="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
      {{ errorMsg }}
    </div>

    <div class="text-[12px] text-[#A1A1AA]">
      Double-click any {{ activeSection === 'worlds' ? 'world' : 'server' }} to Quick Play directly into your Java instance.
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-2">
      <!-- Worlds -->
      <template v-if="activeSection === 'worlds'">
        <div v-if="filteredWorlds.length === 0" class="flex h-full items-center justify-center text-xs text-[#71717A]">
          No singleplayer worlds found across your Java instances.
        </div>
        <button
          v-for="w in filteredWorlds"
          :key="w.path"
          type="button"
          class="flex w-full items-center justify-between gap-3 rounded-[8px] px-3 py-2 text-left text-[12px] transition hover:bg-[#181822]"
          @dblclick="emit('quick-play', { instanceId: w.instanceId, target: { singleplayer: w.folderName } })"
        >
          <div class="min-w-0">
            <div class="truncate font-semibold text-[#FAFAFA]">{{ w.folderName }}</div>
            <div class="truncate text-[11px] text-[#A1A1AA]">{{ w.instanceName }}</div>
          </div>
          <span class="shrink-0 rounded bg-[#10B981]/15 px-2 py-0.5 text-[10px] font-semibold text-[#34D399]">
            Double-click to Play
          </span>
        </button>
      </template>

      <!-- Multiplayer Servers -->
      <template v-else>
        <div v-if="filteredServers.length === 0" class="flex h-full items-center justify-center text-xs text-[#71717A]">
          No saved servers found in any instance's servers.dat.
        </div>
        <div
          v-for="s in filteredServers"
          :key="`${s.instanceId}-${s.ip}`"
          class="flex items-center justify-between gap-3 rounded-[8px] px-3 py-2 text-[12px] transition hover:bg-[#181822]"
          @dblclick="emit('quick-play', { instanceId: s.instanceId, target: { multiplayer: s.ip } })"
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <span class="truncate font-semibold text-[#FAFAFA]">{{ s.name }}</span>
              <span class="font-mono text-[10px] text-[#71717A]">{{ s.ip }}</span>
              <span
                v-if="pingResults[s.ip]"
                class="rounded px-1.5 py-0.5 text-[10px] font-semibold"
                :class="pingResults[s.ip].online ? 'bg-[#10B981]/15 text-[#34D399]' : 'bg-rose-500/15 text-rose-300'"
              >
                {{
                  pingResults[s.ip].online
                    ? `${pingResults[s.ip].latencyMs ?? '?'}ms${pingResults[s.ip].playersOnline !== null ? ` · ${pingResults[s.ip].playersOnline}/${pingResults[s.ip].playersMax ?? '?'}` : ''}`
                    : 'Offline'
                }}
              </span>
            </div>
            <div class="truncate text-[11px] text-[#A1A1AA]">
              {{ s.instanceName }}
              <span v-if="pingResults[s.ip]?.motd"> · {{ pingResults[s.ip].motd }}</span>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="rounded border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[11px] text-[#FAFAFA]"
              @click="pingServerEntry(s)"
            >
              Ping
            </button>
            <button
              type="button"
              class="rounded bg-[#10B981] px-2.5 py-1 text-[11px] font-bold text-[#022C22]"
              @click="emit('quick-play', { instanceId: s.instanceId, target: { multiplayer: s.ip } })"
            >
              Join
            </button>
          </div>
        </div>
      </template>
    </div>
  </div>
</template>
