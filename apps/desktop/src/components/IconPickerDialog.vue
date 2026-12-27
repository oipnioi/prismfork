<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  buildPickerIconList,
  isCustomIconKey,
  loadCustomIcons,
  type CustomIconRecord,
} from '../icons'

const props = defineProps<{
  isTauri: boolean
  initialKey: string
}>()

const emit = defineEmits<{
  (e: 'select', key: string): void
  (e: 'close'): void
}>()

type CategoryFilter = 'all' | 'modern' | 'legacy' | 'modpacks' | 'custom'

const category = ref<CategoryFilter>('all')
const search = ref('')
const selectedKey = ref(props.initialKey && props.initialKey !== 'default' ? props.initialKey : 'grass')
const busy = ref(false)
const errorMsg = ref<string | null>(null)

const allItems = computed(() => buildPickerIconList())

const filteredItems = computed(() => {
  const q = search.value.trim().toLowerCase()
  return allItems.value.filter((item) => {
    if (category.value !== 'all' && item.category !== category.value) return false
    if (q && !item.label.toLowerCase().includes(q)) return false
    return true
  })
})

const canRemoveSelected = computed(() => isCustomIconKey(selectedKey.value))

async function addIcon() {
  if (!props.isTauri || busy.value) return
  errorMsg.value = null
  busy.value = true
  try {
    const picked = await invoke<string | null>('pick_local_file', { filterExt: 'icon' })
    if (!picked) return
    const added = await invoke<CustomIconRecord>('install_custom_icon', { srcPath: picked })
    await loadCustomIcons(props.isTauri)
    selectedKey.value = added.key
    if (category.value === 'modern' || category.value === 'legacy') {
      category.value = 'all'
    }
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    busy.value = false
  }
}

async function removeIcon() {
  if (!props.isTauri || !canRemoveSelected.value || busy.value) return
  errorMsg.value = null
  busy.value = true
  try {
    await invoke('delete_custom_icon', { key: selectedKey.value })
    await loadCustomIcons(props.isTauri)
    if (!allItems.value.some((i) => i.key.toLowerCase() === selectedKey.value.toLowerCase())) {
      selectedKey.value = 'grass'
    }
  } catch (e) {
    errorMsg.value = String(e)
  } finally {
    busy.value = false
  }
}

async function openIconsFolder() {
  if (!props.isTauri) return
  errorMsg.value = null
  try {
    await invoke('open_data_folder', { subfolder: 'icons' })
  } catch (e) {
    errorMsg.value = String(e)
  }
}

function confirmSelection(key?: string) {
  emit('select', key ?? selectedKey.value)
}

function handleKeydown(ev: KeyboardEvent) {
  const tag = (ev.target as HTMLElement | null)?.tagName
  if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return
  if (ev.key === 'Delete' && canRemoveSelected.value) {
    void removeIcon()
  } else if (ev.key === '+') {
    void addIcon()
  }
}

onMounted(() => {
  void loadCustomIcons(props.isTauri)
})
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
    @click.self="emit('close')"
    @keydown="handleKeydown"
  >
    <div class="flex h-[560px] max-h-[86vh] w-full max-w-[680px] flex-col overflow-hidden rounded-[12px] border border-[#2A2A38] bg-[#14141A] text-[12px] shadow-2xl">
      <!-- Title Bar -->
      <div class="flex shrink-0 items-center justify-between border-b border-[#22222B] bg-[#111116] px-4 py-2.5">
        <span class="font-semibold text-[#FAFAFA]">Pick icon</span>
        <button type="button" class="px-1 text-base text-[#A1A1AA] hover:text-white" @click="emit('close')">×</button>
      </div>

      <!-- Filter + Search Bar -->
      <div class="flex shrink-0 items-center justify-between gap-3 px-4 pt-3">
        <select
          v-model="category"
          aria-label="Icon category"
          class="w-[140px] rounded-[8px] border border-[#262632] bg-[#111116] px-2.5 py-1.5 text-[12px] text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
        >
          <option value="all">All</option>
          <option value="modern">Modern</option>
          <option value="legacy">Legacy</option>
          <option value="modpacks">Modpacks</option>
          <option value="custom">Custom</option>
        </select>

        <input
          v-model="search"
          placeholder="Search Icons..."
          class="w-[240px] max-w-full rounded-[8px] border border-[#262632] bg-[#111116] px-3 py-1.5 text-[12px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
      </div>

      <div
        v-if="errorMsg"
        class="mx-4 mt-2 flex shrink-0 items-center justify-between rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-[11px] text-rose-200"
      >
        <span>{{ errorMsg }}</span>
        <button type="button" @click="errorMsg = null">×</button>
      </div>

      <!-- Icon Grid -->
      <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
        <div v-if="filteredItems.length === 0" class="flex h-full items-center justify-center text-[#71717A]">
          No icons match your filter. Click "Add Icon" to import PNG, SVG, WEBP, JPG, GIF, or ICO.
        </div>
        <div v-else class="grid grid-cols-6 gap-2">
          <button
            v-for="item in filteredItems"
            :key="`${item.isCustom ? 'c' : 'b'}:${item.key}`"
            type="button"
            :title="item.label"
            class="flex flex-col items-center gap-1.5 rounded-[8px] border p-2 transition"
            :class="
              selectedKey.toLowerCase() === item.key.toLowerCase()
                ? 'border-[#10B981] bg-[#10B981]/[0.22] text-[#FAFAFA]'
                : 'border-transparent bg-transparent text-[#D4D4D8] hover:border-[#2E2E3E] hover:bg-[#1A1A24]'
            "
            @click="selectedKey = item.key"
            @dblclick="confirmSelection(item.key)"
          >
            <img :src="item.src" :alt="item.label" class="h-12 w-12 object-contain" />
            <span class="w-full truncate text-center text-[10px]">{{ item.label }}</span>
          </button>
        </div>
      </div>

      <!-- Bottom Button Box (matches PrismFork IconPickerDialog.cpp) -->
      <div class="flex shrink-0 items-center justify-between border-t border-[#22222B] bg-[#111116] px-4 py-2.5">
        <div class="flex items-center gap-2">
          <button
            type="button"
            :disabled="!isTauri || busy"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
            @click="addIcon"
          >
            Add Icon
          </button>
          <button
            type="button"
            :disabled="!isTauri || !canRemoveSelected || busy"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#EF4444]/50 hover:text-[#F87171] disabled:cursor-not-allowed disabled:opacity-40"
            @click="removeIcon"
          >
            Remove Icon
          </button>
          <button
            type="button"
            :disabled="!isTauri"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
            @click="openIconsFolder"
          >
            Open Folder
          </button>
        </div>

        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] hover:bg-[#34D399]"
            @click="confirmSelection()"
          >
            OK
          </button>
          <button
            type="button"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
            @click="emit('close')"
          >
            Cancel
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
