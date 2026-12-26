<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'

export interface AccountRecord {
  id: string
  username: string
  accountType: 'msa' | 'offline'
  isDefault: boolean
  uuid: string | null
  skinUrl: string | null
  capeUrl: string | null
  ownsMinecraft: boolean
  sortOrder: number
  createdAt: number
}

export interface DiscoveredJava {
  path: string
  version: string
  arch: string
}

interface MsaClientIdStatus {
  configured: boolean
  source: 'env' | 'settings' | 'none'
}

interface MsaDeviceStartView {
  userCode: string
  verificationUri: string
  expiresIn: number
  interval: number
  message: string
}

interface MsaPollView {
  status: 'pending' | 'slowDown' | 'authorized' | 'expired' | 'declined' | 'failed' | 'cancelled'
  intervalSecs: number
  account: AccountRecord | null
  message: string | null
}

const props = defineProps<{
  isTauri: boolean
  initialCategory: string
  accounts: AccountRecord[]
  javaList: DiscoveredJava[]
  savedSettings: Record<string, string>
}>()

const emit = defineEmits<{
  (e: 'back'): void
  (e: 'settings-applied', next: Record<string, string>): void
  (e: 'refresh-java'): void
  (e: 'java-updated', list: DiscoveredJava[]): void
  (e: 'add-offline', username: string): void
  (e: 'delete-account', id: string): void
  (e: 'accounts-changed'): void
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

// General settings state (hydrated from savedSettings)
const instanceSorting = ref('name')
const instanceRenaming = ref('ask')
const replaceToolbar = ref(false)
const editOnDoubleClick = ref(false)
const msaClientIdInput = ref('')
const msaClientStatus = ref<MsaClientIdStatus>({ configured: false, source: 'none' })
const cfKeyInput = ref('')
const cfKeyStatus = ref<MsaClientIdStatus>({ configured: false, source: 'none' })

// Appearance / Minecraft / Proxy / Tools state
const themePreset = ref('emerald')
const defaultMemoryMb = ref(4096)
const defaultWinW = ref(854)
const defaultWinH = ref(480)
const closeOnLaunch = ref(false)
const proxyType = ref('none')
const proxyHost = ref('')
const proxyPort = ref('8080')
const updateResult = ref<{ tag: string; name: string; is_newer: boolean; html_url: string; notes: string } | null>(null)
const checkingUpdate = ref(false)
const folderInstances = ref('instances')
const folderTemplates = ref('templates')
const folderIcons = ref('icons')
const folderMods = ref('mods')
const folderJava = ref('java')
const folderSkins = ref('skins')
const folderDownloads = ref('downloads')

function hydrateSettings(map: Record<string, string>) {
  if (map.instanceSorting) instanceSorting.value = map.instanceSorting
  if (map.instanceRenaming) instanceRenaming.value = map.instanceRenaming
  replaceToolbar.value = map.replaceToolbar === 'true'
  editOnDoubleClick.value = map.editOnDoubleClick === 'true'
  if (typeof map.msaClientId === 'string') msaClientIdInput.value = map.msaClientId
  if (map.themePreset) themePreset.value = map.themePreset
  if (map.defaultMemoryMb) defaultMemoryMb.value = Number(map.defaultMemoryMb) || 4096
  if (map.defaultWinW) defaultWinW.value = Number(map.defaultWinW) || 854
  if (map.defaultWinH) defaultWinH.value = Number(map.defaultWinH) || 480
  closeOnLaunch.value = map.closeOnLaunch === 'true'
  if (map.proxyType) proxyType.value = map.proxyType
  if (typeof map.proxyHost === 'string') proxyHost.value = map.proxyHost
  if (typeof map.proxyPort === 'string') proxyPort.value = map.proxyPort
}

watch(() => props.savedSettings, hydrateSettings, { immediate: true, deep: true })

const javaBusyMajor = ref<number | null>(null)

async function triggerInstallJava(major: number) {
  if (!props.isTauri) return
  accountError.value = null
  accountNotice.value = null
  javaBusyMajor.value = major
  try {
    const list = await invoke<DiscoveredJava[]>('install_java_runtime', { major })
    emit('java-updated', list)
    accountNotice.value = `Installed Temurin JRE ${major}.`
  } catch (e) {
    accountError.value = String(e)
  } finally {
    javaBusyMajor.value = null
  }
}

// Accounts state
const selectedAccountId = ref<string | null>(null)
const selectedAccount = computed(
  () => props.accounts.find((a) => a.id === selectedAccountId.value) ?? null,
)
const accountError = ref<string | null>(null)
const accountNotice = ref<string | null>(null)
const accountBusy = ref(false)
const showOfflineModal = ref(false)
const offlineUsername = ref('')

// Skins & Capes modal state
const showSkinModal = ref(false)
const skinFilePath = ref('')
const skinVariant = ref<'classic' | 'slim'>('classic')
const ownedCapes = ref<{ id: string; state: string; url: string; alias: string }[]>([])
const skinBusy = ref(false)

async function openSkinModal() {
  if (!selectedAccount.value || selectedAccount.value.accountType !== 'msa') return
  showSkinModal.value = true
  ownedCapes.value = []
  accountError.value = null
  try {
    ownedCapes.value = await invoke('list_account_capes', { accountId: selectedAccount.value.id })
  } catch (e) {
    accountError.value = String(e)
  }
}

async function browseSkinPng() {
  if (!props.isTauri) return
  accountError.value = null
  try {
    const picked = await invoke<string | null>('pick_local_file', { filterExt: 'png' })
    if (picked) skinFilePath.value = picked
  } catch (e) {
    accountError.value = String(e)
  }
}

async function submitUploadSkin() {
  if (!selectedAccount.value || !skinFilePath.value.trim()) return
  skinBusy.value = true
  accountError.value = null
  accountNotice.value = null
  try {
    await invoke('upload_account_skin', {
      accountId: selectedAccount.value.id,
      pngPath: skinFilePath.value.trim(),
      variant: skinVariant.value,
    })
    accountNotice.value = 'Skin uploaded successfully.'
    skinFilePath.value = ''
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  } finally {
    skinBusy.value = false
  }
}

async function equipCape(capeId: string) {
  if (!selectedAccount.value) return
  skinBusy.value = true
  accountError.value = null
  try {
    await invoke('set_account_cape', { accountId: selectedAccount.value.id, capeId })
    ownedCapes.value = await invoke('list_account_capes', { accountId: selectedAccount.value.id })
    accountNotice.value = capeId ? 'Cape updated.' : 'Cape hidden.'
  } catch (e) {
    accountError.value = String(e)
  } finally {
    skinBusy.value = false
  }
}

// MSA Device Code modal state
const showMsaModal = ref(false)
const msaDeviceInfo = ref<MsaDeviceStartView | null>(null)
const msaStatusText = ref('')
const msaCopiedField = ref<'code' | 'url' | null>(null)
let msaPollTimer: number | null = null

function clearPollTimer() {
  if (msaPollTimer !== null) {
    window.clearTimeout(msaPollTimer)
    msaPollTimer = null
  }
}

async function refreshMsaClientStatus() {
  if (!props.isTauri) return
  try {
    msaClientStatus.value = await invoke<MsaClientIdStatus>('msa_client_id_status')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function refreshCfKeyStatus() {
  if (!props.isTauri) return
  try {
    cfKeyStatus.value = await invoke<MsaClientIdStatus>('curseforge_key_status')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function saveCfApiKey() {
  accountError.value = null
  accountNotice.value = null
  try {
    await invoke('set_curseforge_api_key', { apiKey: cfKeyInput.value.trim() })
    cfKeyInput.value = ''
    await refreshCfKeyStatus()
    accountNotice.value = cfKeyStatus.value.configured
      ? 'Saved CurseForge API key in OS keyring.'
      : 'Cleared CurseForge API key from OS keyring.'
  } catch (e) {
    accountError.value = String(e)
  }
}

watch(
  activeCategory,
  (cat) => {
    if (cat === 'accounts') {
      void refreshMsaClientStatus()
    } else if (cat === 'services') {
      void refreshCfKeyStatus()
    }
  },
  { immediate: true },
)

async function saveSetting(key: string, value: string) {
  if (!props.isTauri) return
  await invoke('set_setting', { key, value })
}

async function checkUpdateNow() {
  if (!props.isTauri) return
  checkingUpdate.value = true
  accountError.value = null
  try {
    updateResult.value = await invoke('check_launcher_update')
    accountNotice.value = updateResult.value
      ? updateResult.value.is_newer
        ? `Update available: ${updateResult.value.tag}`
        : `You are up to date (${updateResult.value.tag}).`
      : 'No published releases found.'
  } catch (e) {
    accountError.value = String(e)
  } finally {
    checkingUpdate.value = false
  }
}

async function openDataDir() {
  if (!props.isTauri) return
  try {
    await invoke('open_data_folder')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function applySettings() {
  accountError.value = null
  const next: Record<string, string> = {
    locale: locale.value,
    instanceSorting: instanceSorting.value,
    instanceRenaming: instanceRenaming.value,
    replaceToolbar: String(replaceToolbar.value),
    editOnDoubleClick: String(editOnDoubleClick.value),
    themePreset: themePreset.value,
    defaultMemoryMb: String(Math.max(512, Math.min(65536, Number(defaultMemoryMb.value) || 4096))),
    defaultWinW: String(Math.max(320, Number(defaultWinW.value) || 854)),
    defaultWinH: String(Math.max(240, Number(defaultWinH.value) || 480)),
    closeOnLaunch: String(closeOnLaunch.value),
    proxyType: proxyType.value,
    proxyHost: proxyHost.value.trim(),
    proxyPort: proxyPort.value.trim(),
  }
  try {
    await Promise.all(Object.entries(next).map(([k, v]) => saveSetting(k, v)))
    emit('settings-applied', next)
  } catch (e) {
    accountError.value = String(e)
  }
}

async function saveMsaClientId() {
  accountError.value = null
  accountNotice.value = null
  try {
    await saveSetting('msaClientId', msaClientIdInput.value.trim())
    await refreshMsaClientStatus()
    accountNotice.value = msaClientIdInput.value.trim()
      ? 'Saved Microsoft OAuth Client ID.'
      : 'Cleared saved Microsoft OAuth Client ID.'
  } catch (e) {
    accountError.value = String(e)
  }
}

function submitOfflineAccount() {
  const name = offlineUsername.value.trim()
  if (!name) return
  emit('add-offline', name)
  offlineUsername.value = ''
  showOfflineModal.value = false
}

async function copyText(text: string, field: 'code' | 'url') {
  try {
    await navigator.clipboard.writeText(text)
    msaCopiedField.value = field
    window.setTimeout(() => {
      if (msaCopiedField.value === field) msaCopiedField.value = null
    }, 1500)
  } catch {
    accountError.value = 'Could not copy to clipboard.'
  }
}

function scheduleNextPoll(intervalSecs: number) {
  clearPollTimer()
  msaPollTimer = window.setTimeout(() => {
    void pollMsaLogin()
  }, Math.max(2, intervalSecs) * 1000)
}

async function startMsaLogin() {
  if (!props.isTauri) return
  accountError.value = null
  accountNotice.value = null
  accountBusy.value = true
  try {
    const info = await invoke<MsaDeviceStartView>('msa_start_login')
    msaDeviceInfo.value = info
    msaStatusText.value = 'Waiting for you to finish signing in on your browser...'
    showMsaModal.value = true
    scheduleNextPoll(info.interval)
  } catch (e) {
    accountError.value = String(e)
  } finally {
    accountBusy.value = false
  }
}

async function pollMsaLogin() {
  if (!showMsaModal.value) return
  try {
    const res = await invoke<MsaPollView>('msa_poll_login')
    if (res.status === 'pending') {
      scheduleNextPoll(res.intervalSecs)
      return
    }
    if (res.status === 'slowDown') {
      msaStatusText.value = 'Still waiting (polling slowed per Microsoft policy)...'
      scheduleNextPoll(res.intervalSecs)
      return
    }
    clearPollTimer()
    showMsaModal.value = false
    msaDeviceInfo.value = null
    if (res.status === 'authorized' && res.account) {
      accountNotice.value = `Signed in as ${res.account.username}.`
      selectedAccountId.value = res.account.id
      emit('accounts-changed')
    } else if (res.message) {
      accountError.value = res.message
    }
  } catch (e) {
    clearPollTimer()
    showMsaModal.value = false
    msaDeviceInfo.value = null
    accountError.value = String(e)
  }
}

async function cancelMsaLogin() {
  clearPollTimer()
  showMsaModal.value = false
  msaDeviceInfo.value = null
  if (props.isTauri) {
    try {
      await invoke('msa_cancel_login')
    } catch {
      // Ignore cancel cleanup errors
    }
  }
}

async function refreshSelectedAccount() {
  if (!selectedAccount.value || selectedAccount.value.accountType !== 'msa') return
  accountError.value = null
  accountNotice.value = null
  accountBusy.value = true
  try {
    const updated = await invoke<AccountRecord>('msa_refresh_account', { id: selectedAccount.value.id })
    accountNotice.value = `Refreshed ${updated.username}.`
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  } finally {
    accountBusy.value = false
  }
}

async function setDefaultSelected() {
  if (!selectedAccountId.value) return
  accountError.value = null
  try {
    await invoke('set_default_account', { id: selectedAccountId.value })
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function clearDefaultAccount() {
  accountError.value = null
  try {
    await invoke('clear_default_account')
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

async function moveSelected(moveUp: boolean) {
  if (!selectedAccountId.value) return
  accountError.value = null
  try {
    await invoke('move_account', { id: selectedAccountId.value, moveUp })
    emit('accounts-changed')
  } catch (e) {
    accountError.value = String(e)
  }
}

onBeforeUnmount(() => {
  clearPollTimer()
  if (showMsaModal.value && props.isTauri) {
    void invoke('msa_cancel_login')
  }
})
</script>

<template>
  <div class="flex h-full min-h-0 flex-1 flex-col gap-3">
    <!-- Error / Notice Banner -->
    <div
      v-if="accountError"
      class="flex items-center justify-between gap-2 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
    >
      <span>{{ accountError }}</span>
      <button type="button" class="text-rose-300 hover:text-white" @click="accountError = null">×</button>
    </div>
    <div
      v-if="accountNotice"
      class="flex items-center justify-between gap-2 rounded-lg border border-[#10B981]/35 bg-[#10B981]/10 px-3 py-2 text-xs text-[#34D399]"
    >
      <span>{{ accountNotice }}</span>
      <button type="button" class="hover:text-white" @click="accountNotice = null">×</button>
    </div>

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
                <label class="flex items-center gap-2 text-[#E4E4E7]">
                  <input v-model="instanceSorting" type="radio" value="playtime" class="accent-[#10B981]" /> Total Playtime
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
                title="Coming in Slice B6"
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
          <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[#22222B] pb-2">
            <h3 class="text-[13px] font-bold text-[#FAFAFA]">Java Runtimes</h3>
            <div class="flex flex-wrap items-center gap-1.5">
              <button
                v-for="major in [8, 17, 21]"
                :key="major"
                type="button"
                :disabled="!isTauri || javaBusyMajor !== null"
                class="rounded-[8px] border border-[#10B981]/35 bg-[#10B981]/[0.12] px-2.5 py-1 text-[11px] font-semibold text-[#34D399] hover:bg-[#10B981]/[0.2] disabled:opacity-40"
                @click="triggerInstallJava(major)"
              >
                {{ javaBusyMajor === major ? `Installing ${major}...` : `Install JRE ${major}` }}
              </button>
              <button
                type="button"
                :disabled="!isTauri"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1 font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
                @click="emit('refresh-java')"
              >
                Scan
              </button>
            </div>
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
        <div v-else-if="activeCategory === 'accounts'" class="flex h-full min-h-0 flex-col gap-3 text-[12px]">
          <div class="flex min-h-0 flex-1 gap-3">
            <div class="min-h-0 flex-1 overflow-auto rounded-[10px] border border-[#24242E] bg-[#0E0E13]">
              <table class="w-full border-collapse text-left">
                <thead class="sticky top-0 bg-[#16161E] text-[#9CA3AF]">
                  <tr class="border-b border-[#24242E]">
                    <th class="w-8 px-2 py-1.5" />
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
                    <td class="px-2 py-2 text-center font-bold text-[#34D399]">{{ acc.isDefault ? '✓' : '' }}</td>
                    <td class="px-3 py-2 font-medium">
                      <div class="flex items-center gap-2">
                        <img
                          v-if="acc.skinUrl"
                          :src="acc.skinUrl"
                          alt=""
                          class="h-5 w-5 rounded-[4px] border border-[#2A2A35] object-cover"
                        />
                        <span>{{ acc.username }}</span>
                      </div>
                    </td>
                    <td class="px-3 py-2 uppercase text-[#A1A1AA]">{{ acc.accountType }}</td>
                    <td
                      class="px-3 py-2"
                      :class="acc.accountType === 'msa' && !acc.ownsMinecraft ? 'text-amber-300' : 'text-[#34D399]'"
                    >
                      {{ acc.accountType === 'msa' && !acc.ownsMinecraft ? 'No License' : 'Ready' }}
                    </td>
                  </tr>
                  <tr v-if="accounts.length === 0">
                    <td colspan="4" class="px-3 py-10 text-center text-[#71717A]">No accounts added yet.</td>
                  </tr>
                </tbody>
              </table>
            </div>

            <div class="flex w-[156px] shrink-0 flex-col gap-1.5">
              <button
                type="button"
                :disabled="!isTauri || accountBusy"
                class="rounded-[8px] border border-[#10B981]/40 bg-[#10B981]/[0.14] px-3 py-1.5 text-left font-semibold text-[#34D399] hover:bg-[#10B981]/[0.22] disabled:cursor-not-allowed disabled:opacity-40"
                @click="startMsaLogin"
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
                :disabled="!selectedAccount || selectedAccount.accountType !== 'msa' || accountBusy"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#3A3A4E] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="refreshSelectedAccount"
              >
                Refresh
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
                type="button"
                :disabled="!selectedAccountId"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#3A3A4E] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="setDefaultSelected"
              >
                Set Default
              </button>
              <button
                type="button"
                :disabled="accounts.length === 0"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#3A3A4E] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="clearDefaultAccount"
              >
                No Default
              </button>
              <button
                type="button"
                :disabled="!selectedAccountId"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#3A3A4E] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="moveSelected(true)"
              >
                Move Up
              </button>
              <button
                type="button"
                :disabled="!selectedAccountId"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#3A3A4E] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="moveSelected(false)"
              >
                Move Down
              </button>
              <button
                type="button"
                :disabled="!selectedAccount || selectedAccount.accountType !== 'msa' || accountBusy"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-left text-[#FAFAFA] hover:border-[#10B981] disabled:cursor-not-allowed disabled:border-[#1E1E28] disabled:bg-[#121218] disabled:text-[#52525B]"
                @click="openSkinModal"
              >
                Manage Skins
              </button>
            </div>
          </div>

          <!-- MSA Client ID configuration -->
          <div class="shrink-0 rounded-[10px] border border-[#24242F] bg-[#14141A] p-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="font-semibold text-[#E4E4E7]">Microsoft OAuth Client ID</div>
              <span
                class="rounded px-2 py-0.5 text-[10px] font-semibold"
                :class="msaClientStatus.configured ? 'bg-[#10B981]/15 text-[#34D399]' : 'bg-amber-500/15 text-amber-300'"
              >
                {{
                  msaClientStatus.source === 'env'
                    ? 'Configured (env)'
                    : msaClientStatus.source === 'settings'
                      ? 'Configured (settings)'
                      : 'Not configured'
                }}
              </span>
            </div>
            <p class="mt-1 text-[11px] text-[#71717A]">
              Tokens are stored exclusively in your OS keyring (never in SQLite). Env var <code>PRISMFORK_MSA_CLIENT_ID</code> overrides this field.
            </p>
            <form class="mt-2 flex gap-2" @submit.prevent="saveMsaClientId">
              <input
                v-model="msaClientIdInput"
                placeholder="Azure App Client ID (UUID)"
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri"
                class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[11px] font-semibold text-[#FAFAFA] hover:border-[#10B981] disabled:opacity-40"
              >
                Save Client ID
              </button>
            </form>
          </div>
        </div>

        <!-- Appearance -->
        <div v-else-if="activeCategory === 'appearance'" class="max-w-lg space-y-4 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Appearance</h3>
          <div class="space-y-2">
            <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
              <input v-model="themePreset" type="radio" value="emerald" class="accent-[#10B981]" />
              PrismFork Emerald (Default)
            </label>
            <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
              <input v-model="themePreset" type="radio" value="compact" class="accent-[#10B981]" />
              Compact Layout (denser cards & spacing)
            </label>
          </div>
        </div>

        <!-- Minecraft -->
        <div v-else-if="activeCategory === 'minecraft'" class="max-w-lg space-y-4 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Minecraft Defaults</h3>
          <div class="grid grid-cols-[150px_1fr] items-center gap-3">
            <label class="text-[#A1A1AA]">Default Memory (MB)</label>
            <input v-model.number="defaultMemoryMb" type="number" min="512" max="65536" step="256" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]" />
            <label class="text-[#A1A1AA]">Window Width</label>
            <input v-model.number="defaultWinW" type="number" min="320" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]" />
            <label class="text-[#A1A1AA]">Window Height</label>
            <input v-model.number="defaultWinH" type="number" min="240" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]" />
          </div>
          <label class="flex cursor-pointer items-center gap-2 text-[#E4E4E7]">
            <input v-model="closeOnLaunch" type="checkbox" class="accent-[#10B981]" />
            Close launcher after game starts
          </label>
        </div>

        <!-- Tools -->
        <div v-else-if="activeCategory === 'tools'" class="max-w-lg space-y-4 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Tools & Updates</h3>
          <div class="flex flex-wrap gap-2">
            <button type="button" :disabled="!isTauri || checkingUpdate" class="rounded-[8px] bg-[#10B981] px-4 py-1.5 font-bold text-[#022C22] disabled:opacity-40" @click="checkUpdateNow">
              {{ checkingUpdate ? 'Checking...' : 'Check for Updates' }}
            </button>
            <button type="button" :disabled="!isTauri" class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 font-semibold text-[#FAFAFA] disabled:opacity-40" @click="openDataDir">
              Open Data Folder
            </button>
          </div>
          <div v-if="updateResult" class="rounded-[10px] border border-[#24242F] bg-[#14141A] p-3">
            <div class="font-semibold text-[#34D399]">{{ updateResult.name }} ({{ updateResult.tag }})</div>
            <p class="mt-1 whitespace-pre-wrap text-[11px] text-[#A1A1AA]">{{ updateResult.notes.slice(0, 400) }}</p>
            <a v-if="updateResult.html_url.startsWith('https://')" :href="updateResult.html_url" target="_blank" rel="noopener noreferrer" class="mt-2 inline-block text-[11px] text-[#34D399] hover:underline">Open Release Page</a>
          </div>
        </div>

        <!-- Proxy -->
        <div v-else-if="activeCategory === 'proxy'" class="max-w-lg space-y-4 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Proxy</h3>
          <div class="grid grid-cols-[120px_1fr] items-center gap-3">
            <label class="text-[#A1A1AA]">Type</label>
            <select v-model="proxyType" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA]">
              <option value="none">None</option>
              <option value="http">HTTP</option>
              <option value="socks5">SOCKS5</option>
            </select>
            <label class="text-[#A1A1AA]">Host</label>
            <input v-model="proxyHost" :disabled="proxyType === 'none'" placeholder="127.0.0.1" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" />
            <label class="text-[#A1A1AA]">Port</label>
            <input v-model="proxyPort" :disabled="proxyType === 'none'" placeholder="8080" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 text-[#FAFAFA] disabled:opacity-40" />
          </div>
          <p class="text-[11px] text-[#71717A]">Saved to SQLite for future launcher network sessions.</p>
        </div>

        <!-- Services -->
        <div v-else-if="activeCategory === 'services'" class="max-w-xl space-y-4 text-[12px]">
          <h3 class="border-b border-[#22222B] pb-1 text-[13px] font-bold text-[#FAFAFA]">Services & API Keys</h3>
          <div class="rounded-[10px] border border-[#24242F] bg-[#14141A] p-4">
            <div class="flex items-center justify-between gap-2">
              <div class="font-semibold text-[#E4E4E7]">CurseForge API Key</div>
              <span
                class="rounded px-2 py-0.5 text-[10px] font-semibold"
                :class="cfKeyStatus.configured ? 'bg-[#10B981]/15 text-[#34D399]' : 'bg-amber-500/15 text-amber-300'"
              >
                {{
                  cfKeyStatus.source === 'env'
                    ? 'Configured (env)'
                    : cfKeyStatus.source === 'settings'
                      ? 'Configured (keyring)'
                      : 'Not configured'
                }}
              </span>
            </div>
            <p class="mt-1 text-[11px] text-[#71717A]">
              Stored exclusively in your OS keyring (never in SQLite). Env var <code>PRISMFORK_CURSEFORGE_API_KEY</code> overrides this key. Submit empty to clear.
            </p>
            <form class="mt-3 flex gap-2" @submit.prevent="saveCfApiKey">
              <input
                v-model="cfKeyInput"
                type="password"
                placeholder="Paste CurseForge API key..."
                class="flex-1 rounded-[8px] border border-[#262632] bg-[#0B0B0F] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA] placeholder-[#71717A] focus:border-[#10B981] focus:outline-none"
              />
              <button
                type="submit"
                :disabled="!isTauri"
                class="rounded-[8px] bg-[#10B981] px-4 py-1.5 text-[11px] font-bold text-[#022C22] disabled:opacity-40"
              >
                Save Key
              </button>
            </form>
          </div>
        </div>

        <!-- Other Categories -->
        <div v-else class="flex h-full items-center justify-center text-xs text-[#71717A]">
          {{ categories.find((c) => c.id === activeCategory)?.label }} settings — Coming in Slice B6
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

    <!-- Skins & Capes Modal -->
    <div
      v-if="showSkinModal && selectedAccount"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      @click.self="showSkinModal = false"
    >
      <div class="w-full max-w-md space-y-4 rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-[12px]">
        <div class="flex items-center justify-between">
          <h3 class="text-base font-semibold text-[#FAFAFA]">Skins & Capes — {{ selectedAccount.username }}</h3>
          <button type="button" class="text-[#A1A1AA] hover:text-white" @click="showSkinModal = false">×</button>
        </div>

        <form class="space-y-2 rounded-[10px] border border-[#24242F] bg-[#0B0B0F] p-3" @submit.prevent="submitUploadSkin">
          <div class="font-semibold text-[#E4E4E7]">Upload Skin (PNG, &lt; 1 MB)</div>
          <div class="flex gap-2">
            <input
              v-model="skinFilePath"
              required
              placeholder="Path to skin.png"
              class="min-w-0 flex-1 rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1.5 font-mono text-[11px] text-[#FAFAFA]"
            />
            <button
              type="button"
              :disabled="!isTauri"
              class="shrink-0 rounded-[8px] border border-[#2A2A38] bg-[#181822] px-3 py-1.5 text-[11px] font-semibold text-[#FAFAFA] hover:border-[#3A3A4E] disabled:opacity-40"
              @click="browseSkinPng"
            >
              Browse...
            </button>
          </div>
          <div class="flex items-center justify-between gap-2">
            <select v-model="skinVariant" class="rounded-[8px] border border-[#262632] bg-[#14141A] px-3 py-1 text-[#FAFAFA]">
              <option value="classic">Classic (Steve)</option>
              <option value="slim">Slim (Alex)</option>
            </select>
            <button type="submit" :disabled="skinBusy" class="rounded-[8px] bg-[#10B981] px-4 py-1 font-bold text-[#022C22] disabled:opacity-40">
              {{ skinBusy ? 'Uploading...' : 'Upload' }}
            </button>
          </div>
        </form>

        <div class="space-y-2">
          <div class="flex items-center justify-between">
            <span class="font-semibold text-[#E4E4E7]">Owned Capes ({{ ownedCapes.length }})</span>
            <button type="button" :disabled="skinBusy" class="text-[11px] text-[#A1A1AA] hover:text-[#FAFAFA]" @click="equipCape('')">Hide Cape</button>
          </div>
          <div v-if="ownedCapes.length === 0" class="text-[11px] text-[#71717A]">No capes found on this account.</div>
          <div v-for="c in ownedCapes" :key="c.id" class="flex items-center justify-between rounded-[8px] border border-[#24242F] bg-[#0B0B0F] px-3 py-2">
            <div class="flex items-center gap-2">
              <img v-if="c.url" :src="c.url" alt="" class="h-6 w-5 rounded border border-[#2A2A35] object-cover" />
              <span class="text-[#FAFAFA]">{{ c.alias || c.id }}</span>
            </div>
            <button
              type="button"
              :disabled="skinBusy || c.state === 'ACTIVE'"
              class="rounded px-2.5 py-1 text-[11px] font-semibold"
              :class="c.state === 'ACTIVE' ? 'bg-[#10B981]/20 text-[#34D399]' : 'bg-[#181822] text-[#FAFAFA] hover:bg-[#10B981] hover:text-[#022C22]'"
              @click="equipCape(c.id)"
            >
              {{ c.state === 'ACTIVE' ? 'Active' : 'Equip' }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Microsoft Device Code Modal -->
    <div
      v-if="showMsaModal && msaDeviceInfo"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      @click.self="cancelMsaLogin"
    >
      <div class="w-full max-w-md rounded-[16px] border border-[#262634] bg-[#14141A] p-5 text-[12px]">
        <h3 class="text-base font-semibold text-[#FAFAFA]">Sign in with Microsoft</h3>
        <p class="mt-1.5 text-[#A1A1AA]">
          Open the verification page below and enter your one-time code.
        </p>

        <div class="mt-4 space-y-3 rounded-[10px] border border-[#24242F] bg-[#0B0B0F] p-3">
          <div>
            <div class="text-[10px] uppercase tracking-wider text-[#71717A]">Verification URL</div>
            <div class="mt-1 flex items-center justify-between gap-2">
              <a
                :href="msaDeviceInfo.verificationUri"
                target="_blank"
                rel="noopener noreferrer"
                class="truncate font-mono text-[#34D399] hover:underline"
              >
                {{ msaDeviceInfo.verificationUri }}
              </a>
              <button
                type="button"
                class="shrink-0 rounded border border-[#2A2A38] bg-[#181822] px-2.5 py-1 text-[11px] text-[#FAFAFA]"
                @click="copyText(msaDeviceInfo.verificationUri, 'url')"
              >
                {{ msaCopiedField === 'url' ? 'Copied' : 'Copy URL' }}
              </button>
            </div>
          </div>

          <div>
            <div class="text-[10px] uppercase tracking-wider text-[#71717A]">Code</div>
            <div class="mt-1 flex items-center justify-between gap-2">
              <span class="font-mono text-xl font-extrabold tracking-widest text-[#FAFAFA]">
                {{ msaDeviceInfo.userCode }}
              </span>
              <button
                type="button"
                class="shrink-0 rounded bg-[#10B981] px-3 py-1 text-[11px] font-bold text-[#022C22]"
                @click="copyText(msaDeviceInfo.userCode, 'code')"
              >
                {{ msaCopiedField === 'code' ? 'Copied' : 'Copy Code' }}
              </button>
            </div>
          </div>
        </div>

        <p class="mt-3 text-[11px] text-[#A1A1AA]">{{ msaStatusText }}</p>

        <div class="mt-4 flex justify-end">
          <button
            type="button"
            class="rounded-[8px] border border-[#2A2A38] bg-[#181822] px-4 py-1.5 text-xs font-semibold text-[#FAFAFA]"
            @click="cancelMsaLogin"
          >
            Cancel
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
