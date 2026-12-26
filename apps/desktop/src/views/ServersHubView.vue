<script setup lang="ts">
import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface InstanceSummary {
  id: string
  name: string
  edition: 'java' | 'bedrock'
}

const props = defineProps<{
  isTauri: boolean
  instances: InstanceSummary[]
}>()

const activeTab = ref<'console' | 'properties'>('console')
const joinInstanceId = ref('')
const consoleCmd = ref('')

const serverPropsRaw = ref(
  '# Minecraft server properties\nmotd=A PrismFork Server\nserver-port=25565\nonline-mode=true\nmax-players=20\n',
)
const propKey = ref('motd')
const propVal = ref('Welcome to PrismFork-RS')

async function applyProperty() {
  if (!props.isTauri || !propKey.value.trim()) return
  serverPropsRaw.value = await invoke<string>('merge_server_properties', {
    existing: serverPropsRaw.value,
    updates: { [propKey.value.trim()]: propVal.value },
  })
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 gap-3">
    <!-- Left Server List Pane (~260px) -->
    <aside class="flex w-[260px] shrink-0 flex-col gap-2">
      <div class="flex gap-2">
        <button
          type="button"
          disabled
          title="Coming in Part B"
          class="flex-1 cursor-not-allowed rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] font-semibold text-[#71717A]"
        >
          + New Server
        </button>
        <button
          type="button"
          disabled
          title="Coming in Part B"
          class="cursor-not-allowed rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] font-semibold text-[#71717A]"
        >
          Refresh
        </button>
      </div>
      <div class="flex min-h-0 flex-1 items-center justify-center rounded-[10px] border border-[#24242E] bg-[#111116] p-4 text-center text-xs text-[#71717A]">
        No local servers yet. Managed server creation arrives in Part B.
      </div>
    </aside>

    <!-- Right Detail Pane -->
    <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5">
      <!-- Header -->
      <div class="flex items-center justify-between gap-3">
        <h2 class="truncate text-[16px] font-bold text-[#FAFAFA]">Select or create a local server</h2>
        <span class="rounded-[9px] border border-[#2A2A36] bg-[#16161D] px-2.5 py-0.5 text-[10px] font-semibold text-[#A1A1AA]">
          Stopped
        </span>
      </div>

      <!-- Lifecycle Row -->
      <div class="flex flex-wrap items-center gap-2">
        <button
          v-for="label in ['Start', 'Stop', 'Force Kill', 'Backup World']"
          :key="label"
          type="button"
          disabled
          title="Coming in Part B"
          class="cursor-not-allowed rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1.5 text-[12px] font-semibold text-[#71717A]"
        >
          {{ label }}
        </button>
      </div>

      <!-- Join Row -->
      <div class="flex flex-wrap items-center gap-2 text-[12px]">
        <span class="text-[#A1A1AA]">Join with:</span>
        <select
          v-model="joinInstanceId"
          class="min-w-[180px] rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
        >
          <option value="">Select instance...</option>
          <option v-for="inst in instances.filter((i) => i.edition === 'java')" :key="inst.id" :value="inst.id">
            {{ inst.name }}
          </option>
        </select>
        <button
          type="button"
          disabled
          title="Coming in Part B"
          class="cursor-not-allowed rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1 font-semibold text-[#71717A]"
        >
          Join 127.0.0.1
        </button>
        <button
          type="button"
          disabled
          title="Coming in Part B"
          class="cursor-not-allowed rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1 font-semibold text-[#71717A]"
        >
          Copy LAN Address
        </button>
      </div>

      <!-- Tabs -->
      <div class="flex items-center gap-1.5 pt-1">
        <button
          type="button"
          class="rounded-[8px] border px-3 py-1 text-[12px] font-semibold transition"
          :class="
            activeTab === 'console'
              ? 'border-[#10B981]/[0.38] bg-[#10B981]/[0.16] text-[#34D399]'
              : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA] hover:text-[#FAFAFA]'
          "
          @click="activeTab = 'console'"
        >
          Console
        </button>
        <button
          type="button"
          class="rounded-[8px] border px-3 py-1 text-[12px] font-semibold transition"
          :class="
            activeTab === 'properties'
              ? 'border-[#10B981]/[0.38] bg-[#10B981]/[0.16] text-[#34D399]'
              : 'border-[#24242E] bg-[#14141A] text-[#A1A1AA] hover:text-[#FAFAFA]'
          "
          @click="activeTab = 'properties'"
        >
          server.properties
        </button>
      </div>

      <!-- Console Tab -->
      <template v-if="activeTab === 'console'">
        <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3 font-mono text-[12px] text-[#71717A]">
          Server console output will appear here when a managed server is running.
        </div>
        <input
          v-model="consoleCmd"
          disabled
          placeholder="Type server command and press Enter (e.g. whitelist add Steve)..."
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:outline-none"
        />
      </template>

      <!-- server.properties Tab -->
      <template v-else>
        <form class="flex flex-wrap gap-2" @submit.prevent="applyProperty">
          <input
            v-model="propKey"
            placeholder="Key (e.g. motd)"
            class="w-40 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
          />
          <input
            v-model="propVal"
            placeholder="Value"
            class="min-w-[180px] flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
          />
          <button
            type="submit"
            :disabled="!isTauri"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
          >
            Apply
          </button>
        </form>
        <textarea
          v-model="serverPropsRaw"
          class="min-h-0 flex-1 resize-none rounded-[10px] border border-[#24242E] bg-[#0E0E13] p-3 font-mono text-[12px] text-[#E4E4E7] focus:border-[#10B981] focus:outline-none"
        />
      </template>
    </div>
  </div>
</template>
