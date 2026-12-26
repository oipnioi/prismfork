<script setup lang="ts">
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface DiscoveredWorld {
  folderName: string
  path: string
  lastModifiedSecs: number | null
}

const props = defineProps<{
  isTauri: boolean
}>()

const savesDirInput = ref('')
const showPathBar = ref(false)
const filterMode = ref<'all' | 'recent'>('all')
const search = ref('')
const worlds = ref<DiscoveredWorld[]>([])
const scanning = ref(false)

const filteredWorlds = computed(() => {
  const q = search.value.trim().toLowerCase()
  const cutoff = Math.floor(Date.now() / 1000) - 7 * 86400
  return worlds.value.filter((w) => {
    if (filterMode.value === 'recent' && (w.lastModifiedSecs ?? 0) < cutoff) return false
    if (q && !w.folderName.toLowerCase().includes(q) && !w.path.toLowerCase().includes(q)) return false
    return true
  })
})

async function handleScan() {
  if (!props.isTauri) return
  if (!savesDirInput.value.trim()) {
    showPathBar.value = true
    return
  }
  scanning.value = true
  try {
    worlds.value = await invoke<DiscoveredWorld[]>('scan_worlds', {
      savesDir: savesDirInput.value.trim(),
    })
  } finally {
    scanning.value = false
  }
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- Top Header Row -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-[18px] font-extrabold tracking-tight text-[#FAFAFA]">Play Hub — Jump Back In</h2>
      <div class="flex items-center gap-2">
        <select
          v-model="filterMode"
          class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
        >
          <option value="all">All Worlds</option>
          <option value="recent">Recent (7 days)</option>
        </select>
        <input
          v-model="search"
          type="search"
          placeholder="Search worlds..."
          class="w-48 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
        <button
          type="button"
          :disabled="!isTauri || scanning"
          class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
          @click="handleScan"
        >
          {{ scanning ? '...' : 'Refresh' }}
        </button>
      </div>
    </div>

    <div class="flex items-center justify-between text-[12px] text-[#A1A1AA]">
      <span>Showing {{ filteredWorlds.length }} world(s).</span>
      <button
        type="button"
        class="text-[11px] text-[#34D399] hover:underline"
        @click="showPathBar = !showPathBar"
      >
        {{ showPathBar ? 'Hide folder path' : 'Set saves/ folder' }}
      </button>
    </div>

    <!-- Optional Collapsible Path Bar -->
    <form v-if="showPathBar" class="flex gap-2" @submit.prevent="handleScan">
      <input
        v-model="savesDirInput"
        placeholder="Path to instance saves/ directory"
        class="flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
      />
      <button
        type="submit"
        :disabled="!isTauri || scanning"
        class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] disabled:bg-[#1E1E28] disabled:text-[#71717A]"
      >
        Scan
      </button>
    </form>

    <!-- Full-Height Dark List Container -->
    <div class="min-h-0 flex-1 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-2">
      <div v-if="filteredWorlds.length === 0" class="flex h-full items-center justify-center text-xs text-[#71717A]">
        No worlds discovered yet. Click "Set saves/ folder" to scan a Java instance.
      </div>
      <div
        v-for="w in filteredWorlds"
        :key="w.path"
        class="flex items-center justify-between rounded-[8px] px-3 py-2 text-[12px] transition hover:bg-[#181822]"
      >
        <div class="min-w-0">
          <div class="truncate font-semibold text-[#FAFAFA]">{{ w.folderName }}</div>
          <div class="truncate font-mono text-[11px] text-[#71717A]">{{ w.path }}</div>
        </div>
        <span class="shrink-0 text-[10px] text-[#71717A]">Quick Play in Part B</span>
      </div>
    </div>
  </div>
</template>
