export type ThemeMode = 'dark' | 'light' | 'system'
export type WallpaperBaseMode = 'none' | 'theme' | 'custom'
export type UiRadiusMode = 'sharp' | 'rounded' | 'soft'

export interface ThemeSettings {
  themeMode: ThemeMode
  accentColor: string
  baseMode: WallpaperBaseMode
  baseCustomColor: string
  compactLayout: boolean
  reduceMotion: boolean
  uiRadius: UiRadiusMode
  wallpaperDataUrl: string
  wallpaperOpacity: number
  wallpaperBlur: number
}

export const PRESET_ACCENTS = [
  { name: 'Emerald', hex: '#10B981' },
  { name: 'Blue', hex: '#3B82F6' },
  { name: 'Violet', hex: '#8B5CF6' },
  { name: 'Amber', hex: '#F59E0B' },
  { name: 'Pink', hex: '#EC4899' },
  { name: 'Cyan', hex: '#06B6D4' },
  { name: 'Gold', hex: '#EAB308' },
  { name: 'Orange', hex: '#F97316' },
  { name: 'Red', hex: '#EF4444' },
  { name: 'Royal', hex: '#2563EB' },
  { name: 'Forest', hex: '#16A34A' },
  { name: 'Indigo', hex: '#6366F1' },
  { name: 'Teal', hex: '#14B8A6' },
  { name: 'Rose', hex: '#F43F5E' },
] as const

export const EXTRA_ACCENTS = [
  '#EA580C', '#C2410C', '#9A3412', '#F87171', '#DC2626', '#E11D48',
  '#BE185D', '#DB2777', '#C026D3', '#9333EA', '#7C3AED', '#6D28D9',
  '#0284C7', '#0891B2', '#0D9488', '#059669', '#22C55E', '#65A30D',
  '#4D7C0F', '#84CC16', '#64748B', '#71717A', '#52525B', '#475569',
] as const

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '')
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return [16, 185, 129]
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ]
}

function lightenHex(hex: string, ratio: number): string {
  const [r, g, b] = hexToRgb(hex)
  const mix = (c: number) => Math.round(c + (255 - c) * ratio)
  return `rgb(${mix(r)}, ${mix(g)}, ${mix(b)})`
}

export function extractThemeSettings(map: Record<string, string>): ThemeSettings {
  const modeRaw = (map.themeMode ?? 'dark').toLowerCase()
  const themeMode: ThemeMode = modeRaw === 'light' || modeRaw === 'system' ? modeRaw : 'dark'
  const baseRaw = (map.wallpaperBaseMode ?? 'none').toLowerCase()
  const baseMode: WallpaperBaseMode = baseRaw === 'theme' || baseRaw === 'custom' ? baseRaw : 'none'
  const radiusRaw = (map.uiRadius ?? 'rounded').toLowerCase()
  const uiRadius: UiRadiusMode = radiusRaw === 'sharp' || radiusRaw === 'soft' ? radiusRaw : 'rounded'
  const accentRaw = (map.accentColor ?? '#10B981').trim()
  const accentColor = /^#[0-9a-fA-F]{6}$/.test(accentRaw) ? accentRaw.toUpperCase() : '#10B981'
  const customRaw = (map.wallpaperBaseCustomColor ?? '#0B0B0F').trim()
  const baseCustomColor = /^#[0-9a-fA-F]{6}$/.test(customRaw) ? customRaw.toUpperCase() : '#0B0B0F'
  const opacity = Number(map.wallpaperOpacity)
  const blur = Number(map.wallpaperBlur)
  const rawWall = map.wallpaperDataUrl ?? ''
  const safeWall =
    rawWall.startsWith('data:image/png;base64,') ||
    rawWall.startsWith('data:image/jpeg;base64,') ||
    rawWall.startsWith('data:image/webp;base64,') ||
    rawWall.startsWith('data:image/gif;base64,')
      ? rawWall
      : ''
  return {
    themeMode,
    accentColor,
    baseMode,
    baseCustomColor,
    compactLayout: map.compactLayout === 'true' || map.themePreset === 'compact',
    reduceMotion: map.reduceMotion === 'true',
    uiRadius,
    wallpaperDataUrl: safeWall,
    wallpaperOpacity: Number.isFinite(opacity) ? Math.max(0, Math.min(100, opacity)) : 28,
    wallpaperBlur: Number.isFinite(blur) ? Math.max(0, Math.min(24, blur)) : 8,
  }
}

export function resolveEffectiveTheme(mode: ThemeMode): 'dark' | 'light' {
  if (mode === 'light' || mode === 'dark') return mode
  if (typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: light)').matches) {
    return 'light'
  }
  return 'dark'
}

export function applyThemeToDocument(theme: ThemeSettings): void {
  if (typeof document === 'undefined') return
  const root = document.documentElement
  const effective = resolveEffectiveTheme(theme.themeMode)
  root.dataset.theme = effective
  root.dataset.density = theme.compactLayout ? 'compact' : 'normal'
  root.dataset.motion = theme.reduceMotion ? 'reduced' : 'normal'
  root.dataset.radius = theme.uiRadius
  root.dataset.wallpaper = theme.wallpaperDataUrl ? '1' : '0'
  root.style.colorScheme = effective

  const isDefaultEmerald = theme.accentColor.toUpperCase() === '#10B981'
  const [r, g, b] = hexToRgb(theme.accentColor)
  root.style.setProperty('--pf-accent', theme.accentColor)
  root.style.setProperty('--pf-accent-rgb', `${r}, ${g}, ${b}`)
  root.style.setProperty(
    '--pf-accent-text',
    effective === 'light'
      ? (isDefaultEmerald ? '#059669' : theme.accentColor)
      : lightenHex(theme.accentColor, 0.25),
  )
  root.style.setProperty('--pf-accent-soft', `rgba(${r}, ${g}, ${b}, ${effective === 'light' ? 0.09 : 0.10})`)
  root.style.setProperty('--pf-accent-border', `rgba(${r}, ${g}, ${b}, ${effective === 'light' ? 0.30 : 0.28})`)
  root.style.setProperty('--pf-radius-card', theme.uiRadius === 'sharp' ? '6px' : theme.uiRadius === 'soft' ? '20px' : '12px')

  root.dataset.customAccent = isDefaultEmerald ? '0' : '1'
}
