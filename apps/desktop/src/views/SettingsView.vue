<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'

export interface AccountRecord {
  id: string
  username: string
  accountType: 'msa' | 'offline'
  isDefault: boolean
  createdAt: number
}

export interface DiscoveredJava {
  path: string
  version: string
  arch: string
}

const props = defineProps<{
  isTauri: boolean
  initialCategory: string
  accounts: AccountRecord[]
  javaList: DiscoveredJava[]
}>()

const emit = defineEmits<{
  (e: 'back'): void
  (e: 'refresh-java'): void
  (e: 'add-offline', username: string): void
  (e: 'delete-account', id: string): void
}>()

const { locale } = useI18n()

const categories = [
  { id: 'general', label: 'General' },
  { id: 'language', label: 'Language' },
  { id: 'appearance', label: 'Appearance' },
  { id: 'minecraft', label: 'Minecraft' },
  { id: 'java', label: 'Java' },
  { id: 'accounts', label: 'Accounts' },
  { id: 'services', label: 'Services' },
  { id: 'tools', label: 'Tools' },
  { id: 'proxy', label: 'Proxy' },
] as const

const activeCategory = ref(props.initialCategory || 'general')
watch(() => props.initialCategory, (val) => {
  if (val) activeCategory.value = val
})

// General settings state
const instanceSorting = ref('name')
const instanceRenaming = ref('ask')
const replaceToolbar = ref(false)
const editOnDoubleClick = ref(false)
const folderInstances = ref('instances')
const folderTemplates = ref('templates')
const folderIcons = ref('icons')
const folderMods = ref('mods')
const folderJava = ref('java')
const folderSkins = ref('skins')
const folderDownloads = ref('downloads')

// Accounts state
const selectedAccountId = ref<string | null>(null)
const showOfflineModal = ref(false)
const offlineUsername = ref('')

async function saveSetting(key: string, value: string) {
  if (!props.isTauri) return
  try {
    await invoke('set_setting', { key, value })
  } catch {
    // Non-fatal in preview
  }
}

async function applySettings() {
  await Promise.all([
    saveSetting('locale', locale.value),
    saveSetting('instanceSorting', instanceSorting.value),
    saveSetting('instanceRenaming', instanceRenaming.value),
    saveSetting('replaceToolbar', String(replaceToolbar.value)),
    saveSetting('editOnDoubleClick', String(editOnDoubleClick.value)),
  ])
  emit('back')
}

function submitOfflineAccount() {
  const name = offlineUsername.value.trim()
  if (!name) return
  emit('add-offline', name)
  offlineUsername.value = ''
  showOfflineModal.value = false
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- 2-Column Settings Container -->
    <div class="flex min-h-0 flex-1 gap-3">
      <!-- Left Category Sidebar (~185px) -->
      <aside class="flex w-[185px] shrink-0 flex-col gap-0.5 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-1.5">
        <button
          v-for="cat in categories"
          :key="cat.id"
          type="button"
          class="flex items-center gap-2 rounded-[7px] px-2.5 py-[7px] text-left text-[12px] transition"
          :class="
            activeCategory === cat.id
              ? 'bg-[#10B981]/[0.18] font-semibold text-[#34D399]'
              : 'text-[#D4D4D8] hover:bg-[#181822] hover:text-[#FAFAFA]'
          "
          @click="activeCategory = cat.id"
        >
          <span class="h-2 w-2 shrink-0 rounded-full" :class="activeCategory === cat.id ? 'bg-[#34D399]' : 'bg-[#3A3A4A]'" />
          <span>{{ cat.label }}</span>
        </button>
      </aside>

      <!-- Right Category Content -->
      <div class="min-h-0 min-w-0 flex-1 overflow-y-auto rounded-[10px] border border-[#24242E] bg-[#111116] p-5">
        <!-- General -->
        <div v-if="activeCategory === 'general'" class="max-w-2xl space-y-5 text-[12px]">
          <section class="space-y-2.5">
            <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">User Interface</h3>
            <div class="flex flex-wrap gap-6">
              <div class="space-y-1">
                <div class="text-[11px] font-semibold text-[#A1A1AA]">Instance Sorting</div>
                <label class="flex items-center gap-2 text-[#E4E4E7]">
                  <input v-model="instanceSorting" type="radio" value="name" class="accent-[#10B981]" /> Name
                </label>
                <label class="flex items-center gap-2 text-[#E4E4E7]">
                  <input v-model="instanceSorting" type="radio" value="lastPlayed" class="accent-[#10B981]" /> Last Played
                </label>
              </div>
              <div class="space-y-1">
                <div class="text-[11px] font-semibold text-[#A1A1AA]">Instance Renaming</div>
                <label class="flex items-center gap-2 text-[#E4E4E7]">
                  <input v-model="instanceRenaming" type="radio" value="ask" class="accent-[#10B981]" /> Ask every time
                </label>
                <label class="flex items-center gap-2 text-[#E4E4E7]">
                  <input v-model="instanceRenaming" type="radio" value="always" class="accent-[#10B981]" /> Always rename folder
                </label>
              </div>
            </div>
            <div class="space-y-1.5 pt-1">
              <label class="flex items-center gap-2 text-[#E4E4E7]">
                <input v-model="replaceToolbar" type="checkbox" class="accent-[#10B981]" /> Replace toolbar with menubar
              </label>
              <label class="flex items-center gap-2 text-[#E4E4E7]">
                <input v-model="editOnDoubleClick" type="checkbox" class="accent-[#10B981]" /> Edit instance on double click instead of launching
              </label>
            </div>
          </section>

          <section class="space-y-2">
            <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Folders</h3>
            <div
              v-for="row in [
                { label: 'Instances:', model: folderInstances },
                { label: 'Instance Template:', model: folderTemplates },
                { label: 'Icons:', model: folderIcons },
                { label: 'Mods:', model: folderMods },
                { label: 'Auto Java Download:', model: folderJava },
                { label: 'Skins:', model: folderSkins },
                { label: 'Downloads:', model: folderDownloads },
              ]"
              :key="row.label"
              class="grid grid-cols-[140px_1fr_auto] items-center gap-2"
            >
              <span class="text-[#A1A1AA]">{{ row.label }}</span>
              <input
                :value="row.model"
                readonly
                class="rounded-[8px] border border-[#262632] bg-[#14141A] px-2.5 py-1 text-[#E4E4E7]"
              />
              <button
                type="button"
                disabled
                title="Coming in Part B"
                class="cursor-not-allowed rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-[#71717A]"
              >
                Browse
              </button>
            </div>
          </section>
        </div>

        <!-- Language -->
        <div v-else-if="activeCategory === 'language'" class="max-w-md space-y-3 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Language</h3>
          <select
            v-model="locale"
            class="w-full rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-2 text-[#FAFAFA] focus:border-[#10B981] focus:outline-none"
          >
            <option value="en">English (en)</option>
            <option value="vi">Tiếng Việt (vi)</option>
          </select>
        </div>

        <!-- Java -->
        <div v-else-if="activeCategory === 'java'" class="flex h-full flex-col gap-3 text-[12px]">
          <div class="flex items-center justify-between border-b border-[#22222B] pb-2">
            <h3 class="text-[13px] font-bold text-[#FAFAFA]">Java Runtimes</h3>
            <button
              type="button"
              :disabled="!isTauri"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
              @click="emit('refresh-java')"
            >
              Scan
            </button>
          </div>
          <div v-if="javaList.length === 0" class="text-[#71717A]">No Java runtimes discovered yet.</div>
          <div
            v-for="j in javaList"
            :key="j.path"
            class="rounded-[10px] border border-[#24242F] bg-[#16161D] px-3 py-2"
          >
            <div class="font-semibold text-[#34D399]">Java {{ j.version }} ({{ j.arch }})</div>
            <div class="truncate font-mono text-[11px] text-[#71717A]">{{ j.path }}</div>
          </div>
        </div>

        <!-- Accounts -->
        <div v-else-if="activeCategory === 'accounts'" class="flex h-full min-h-0 gap-3 text-[12px]">
          <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
            <table class="w-full border-collapse text-left">
              <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                <tr class="border-b border-[#24242E]">
                  <th class="px-3 py-1.5 font-semibold">Username</th>
                  <th class="px-3 py-1.5 font-semibold">Type</th>
                  <th class="px-3 py-1.5 font-semibold">Status</th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="acc in accounts"
                  :key="acc.id"
                  class="cursor-pointer border-b border-[#1C1C24]"
                  :class="selectedAccountId === acc.id ? 'bg-[#10B981]/[0.16] text-[#34D399]' : 'text-[#E4E4E7] hover:bg-[#181822]'"
                  @click="selectedAccountId = acc.id"
                >
                  <td class="px-3 py-2 font-medium">{{ acc.username }}</td>
                  <td class="px-3 py-2 uppercase text-[#A1A1AA]">{{ acc.accountType }}</td>
                  <td class="px-3 py-2 text-[#34D399]">Ready</td>
                </tr>
                <tr v-if="accounts.length === 0">
                  <td colspan="3" class="px-3 py-10 text-center text-[#71717A]">No accounts added yet.</td>
                </tr>
              </tbody>
            </table>
          </div>

          <div class="flex w-[148px] shrink-0 flex-col gap-1.5">
            <button
              type="button"
              disabled
              title="Coming in Part B"
              class="cursor-not-allowed rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1.5 text-left text-[#71717A]"
            >
              Add Microsoft
            </button>
            <button
              type="button"
              :disabled="!isTauri"
              class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left font-semibold text-[#FAFAFA] hover:border-[#10B981] disabled:opacity-40"
              @click="showOfflineModal = true"
            >
              Add Offline
            </button>
            <button
              type="button"
              :disabled="!selectedAccountId"
              class="rounded-[8px] border border-[#EF4444]/[0.28] bg-[#16161D] px-3 py-1.5 text-left text-[#F87171] hover:bg-[#EF4444]/[0.12] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
              @click="selectedAccountId && emit('delete-account', selectedAccountId)"
            >
              Remove
            </button>
            <button
              v-for="label in ['Refresh', 'Set Default', 'No Default', 'Move Up', 'Move Down', 'Manage Skins']"
              :key="label"
              type="button"
              disabled
              title="Coming in Part B"
              class="cursor-not-allowed rounded-[8px] border border-[#24242F] bg-[#14141A] px-3 py-1.5 text-left text-[#71717A]"
            >
              {{ label }}
            </button>
          </div>
        </div>

        <!-- Other Categories -->
        <div v-else class="flex h-full items-center justify-center text-xs text-[#71717A]">
          {{ categories.find((c) => c.id === activeCategory)?.label }} settings — Coming in Part B
        </div>
      </div>
    </div>

    <!-- Bottom-Right Footer Bar -->
    <div class="flex shrink-0 items-center justify-end gap-2 border-t border-[#22222B] pt-2.5">
      <button
        type="button"
        class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-[12px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E]"
        @click="emit('back')"
      >
        Back to Instances
      </button>
      <button
        type="button"
        class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[12px] font-bold text-[#022C22] hover:bg-[#34D399]"
        @click="applySettings"
      >
        Apply Settings
      </button>
    </div>

    <!-- Add Offline Modal -->
    <div
      v-if="showOfflineModal"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4"
      @click.self="showOfflineModal = false"
    >
      <form class="w-full max-w-sm rounded-[16px] border border-[#262634] bg-[#14141A] p-5" @submit.prevent="submitOfflineAccount">
        <h3 class="mb-3 text-base font-semibold text-[#FAFAFA]">Add Offline Account</h3>
        <input
          v-model="offlineUsername"
          required
          maxlength="16"
          placeholder="Username (A-Z, 0-9, _)"
          class="w-full rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-2 text-sm text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
        />
        <div class="mt-4 flex justify-end gap-2">
          <button
            type="button"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-xs text-[#FAFAFA]"
            @click="showOfflineModal = false"
          >
            Cancel
          </button>
          <button
            type="submit"
            class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-xs font-bold text-[#022C22]"
          >
            Add
          </button>
        </div>
      </form>
    </div>
  </div>
</template>
