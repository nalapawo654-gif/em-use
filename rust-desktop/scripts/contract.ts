// Compile the existing shared validator into data consumed by Rust, avoiding a second settings rulebook.
import { writeFileSync } from 'node:fs'
import { DEFAULT_SETTINGS, SCENE_LABELS } from '../src/shared/types'
import { PRESET_WIDTHS } from '../src/shared/windowGeometry'
import { ANTIGRAVITY_BUCKET_PATTERN, SETTINGS_ENUMS, SETTINGS_STRINGS, validateSettings } from '../src/shared/settings'
const patterns = { antigravityBucket: ANTIGRAVITY_BUCKET_PATTERN.source }
const strings = Object.values(SETTINGS_ENUMS).flat()
const enums: Record<string, string[]> = {}
for (const [key, value] of Object.entries(DEFAULT_SETTINGS)) if (typeof value === 'string' && !(key in SETTINGS_STRINGS) && !(key in patterns)) {
  enums[key] = [...new Set(strings.filter(candidate => key in validateSettings({ [key]: candidate })))]
  if (!enums[key].includes(value)) throw new Error(`Missing default: ${key}`)
}
const data = { defaults: DEFAULT_SETTINGS, enums, patterns, strings: SETTINGS_STRINGS, labels: SCENE_LABELS, presets: PRESET_WIDTHS }
writeFileSync(new URL('../src-tauri/src/settings-contract.json', import.meta.url), JSON.stringify(data, null, 2) + '\n')
