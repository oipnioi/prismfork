import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

export interface CustomIconRecord {
  key: string
  fileName: string
  category: 'modpacks' | 'custom' | string
  dataUrl: string
}

export interface PickerIconItem {
  key: string
  label: string
  src: string
  category: 'modern' | 'legacy' | 'modpacks' | 'custom'
  isCustom: boolean
}

const BUILTIN_ICON_FILES: Record<string, string> = {
  bedrock: 'bedrock.svg',
  bee: 'bee.svg',
  bee_legacy: 'bee_legacy.svg',
  brick: 'brick.svg',
  brick_legacy: 'brick_legacy.png',
  chicken: 'chicken.svg',
  chicken_legacy: 'chicken_legacy.png',
  creeper: 'creeper.svg',
  creeper_legacy: 'creeper_legacy.png',
  diamond: 'diamond.svg',
  diamond_legacy: 'diamond_legacy.png',
  dirt: 'dirt.svg',
  dirt_legacy: 'dirt_legacy.png',
  enderman: 'enderman.svg',
  enderman_legacy: 'enderman_legacy.png',
  enderpearl: 'enderpearl.svg',
  enderpearl_legacy: 'enderpearl_legacy.png',
  fabricmc: 'fabricmc.svg',
  flame: 'flame.svg',
  flame_legacy: 'flame_legacy.png',
  forge: 'forge.png',
  fox: 'fox.svg',
  fox_legacy: 'fox_legacy.svg',
  ftb_glow: 'ftb_glow.png',
  ftb_logo: 'ftb_logo.svg',
  ftb_logo_legacy: 'ftb_logo_legacy.png',
  gear: 'gear.svg',
  gear_legacy: 'gear_legacy.png',
  gold: 'gold.svg',
  gold_legacy: 'gold_legacy.png',
  grass: 'grass.svg',
  grass_legacy: 'grass_legacy.png',
  herobrine: 'herobrine.svg',
  herobrine_legacy: 'herobrine_legacy.png',
  infinity_legacy: 'infinity_legacy.png',
  iron: 'iron.svg',
  iron_legacy: 'iron_legacy.png',
  liteloader: 'liteloader.png',
  magitech: 'magitech.svg',
  magitech_legacy: 'magitech_legacy.png',
  meat: 'meat.svg',
  meat_legacy: 'meat_legacy.png',
  modrinth: 'modrinth.svg',
  neoforged: 'neoforged.svg',
  netherstar: 'netherstar.svg',
  netherstar_legacy: 'netherstar_legacy.png',
  planks: 'planks.svg',
  planks_legacy: 'planks_legacy.png',
  prismlauncher: 'prismlauncher.svg',
  quiltmc: 'quiltmc.svg',
  skeleton: 'skeleton.svg',
  skeleton_legacy: 'skeleton_legacy.png',
  squarecreeper: 'squarecreeper.svg',
  squarecreeper_legacy: 'squarecreeper_legacy.png',
  steve: 'steve.svg',
  steve_legacy: 'steve_legacy.png',
  stone: 'stone.svg',
  stone_legacy: 'stone_legacy.png',
  tnt: 'tnt.svg',
  tnt_legacy: 'tnt_legacy.png',
}

export const INSTANCE_ICON_KEYS = Object.keys(BUILTIN_ICON_FILES) as readonly string[]

export const customIcons = ref<CustomIconRecord[]>([])

export async function loadCustomIcons(isTauri: boolean): Promise<void> {
  if (!isTauri) return
  try {
    customIcons.value = await invoke<CustomIconRecord[]>('list_custom_icons')
  } catch {
    // Non-fatal
  }
}

export function isCustomIconKey(iconKey?: string | null): boolean {
  const key = (iconKey ?? '').trim().toLowerCase()
  if (!key) return false
  return customIcons.value.some((c) => c.key.toLowerCase() === key)
}

export function resolveInstanceIcon(iconKey?: string | null): string {
  const raw = (iconKey ?? '').trim()
  const key = raw.toLowerCase()
  if (key && key !== 'default') {
    const custom = customIcons.value.find((c) => c.key.toLowerCase() === key)
    if (custom) return custom.dataUrl
    const file = BUILTIN_ICON_FILES[key]
    if (file) return `/icons/instances/${file}`
  }
  return '/icons/instances/grass.svg'
}

export function buildPickerIconList(): PickerIconItem[] {
  const map = new Map<string, PickerIconItem>()
  for (const [key, file] of Object.entries(BUILTIN_ICON_FILES)) {
    const isLegacy = key.endsWith('_legacy')
    map.set(key.toLowerCase(), {
      key,
      label: key,
      src: `/icons/instances/${file}`,
      category: isLegacy ? 'legacy' : 'modern',
      isCustom: false,
    })
  }
  for (const c of customIcons.value) {
    map.set(c.key.toLowerCase(), {
      key: c.key,
      label: c.key,
      src: c.dataUrl,
      category: c.category === 'modpacks' ? 'modpacks' : 'custom',
      isCustom: true,
    })
  }
  return Array.from(map.values()).sort((a, b) => a.key.toLowerCase().localeCompare(b.key.toLowerCase()))
}
