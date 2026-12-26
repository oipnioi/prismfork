export const INSTANCE_ICON_KEYS = [
  'grass',
  'dirt',
  'stone',
  'planks',
  'brick',
  'iron',
  'gold',
  'diamond',
  'tnt',
  'creeper',
  'squarecreeper',
  'enderman',
  'enderpearl',
  'skeleton',
  'herobrine',
  'steve',
  'chicken',
  'bee',
  'fox',
  'meat',
  'netherstar',
  'magitech',
  'fabricmc',
  'quiltmc',
  'neoforged',
  'flame',
  'modrinth',
  'ftb_logo',
  'gear',
  'prismlauncher',
] as const

export type InstanceIconKey = (typeof INSTANCE_ICON_KEYS)[number]

const ICON_SET = new Set<string>(INSTANCE_ICON_KEYS)

export function resolveInstanceIcon(iconKey?: string | null): string {
  const key = (iconKey ?? '').trim().toLowerCase()
  if (key && key !== 'default' && ICON_SET.has(key)) {
    return `/icons/instances/${key}.svg`
  }
  return '/icons/instances/grass.svg'
}
