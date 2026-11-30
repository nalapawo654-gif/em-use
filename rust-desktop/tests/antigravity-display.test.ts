import assert from 'node:assert/strict'
import { test } from 'node:test'
import { antigravityPresentation, resetTime, selectedAntigravity } from '../src/shared/quotaDisplay.ts'
import { quotaPresentation } from '../src/shared/quotaSource.ts'
import { validateSettings } from '../src/shared/settings.ts'
import { DEFAULT_SETTINGS, type AntigravityState, type AppState } from '../src/shared/types.ts'

const cloud: AppState = {
  settings: { ...DEFAULT_SETTINGS }, account: { id: 'cloud' }, status: 'ready',
  message: '云平台已同步', syncing: false, version: 'test', loginOpen: true, persistentLogin: true,
  quota: { limit: 100, used: 25, remaining: 75, percent: 75, exceeded: false,
    estimatedAt: '2026-01-01T12:00:00', serverAt: '2026-01-01T12:00:00', receivedAt: 1, day: '2026-01-01' },
}
const sample: AntigravityState = {
  account: { name: 'Sample' }, message: '已读取样本', syncing: false, status: 'ready',
  quota: { source: 'antigravity', receivedAt: 2, percent: 0, buckets: [
    { id: 'one', group: 'models', name: 'Sample', percent: 0 },
  ] },
}
const selected = (antigravity?: AntigravityState): AppState => ({
  ...cloud, settings: { ...DEFAULT_SETTINGS, quotaSource: 'antigravity' }, antigravity,
})

test('旧配置与无效来源保留云平台，切换来源不覆盖云平台账户和额度', () => {
  assert.equal(({ ...DEFAULT_SETTINGS, ...validateSettings({}) }).quotaSource, 'eastmoney')
  assert.deepEqual(validateSettings({ quotaSource: 'unknown' }), {})
  assert.deepEqual(validateSettings({ quotaSource: 'antigravity' }), { quotaSource: 'antigravity' })
  const state = selected(sample)
  assert.equal(quotaPresentation(state).percent, 0)
  assert.doesNotMatch(quotaPresentation(state).subtitle, /¥/)
  state.settings.quotaSource = 'eastmoney'
  assert.equal(quotaPresentation(state).percent, 75)
  assert.equal(quotaPresentation(state).subtitle, '¥75.00 / ¥100.00')
})

test('没有样本或分组比例时显示未知，待更新样本保留上次的真实零额', () => {
  const missing = quotaPresentation(selected())
  assert.equal(missing.status, 'signed-out')
  assert.equal(missing.percent, null)
  assert.equal(missing.canRefresh, true)
  assert.equal(quotaPresentation(selected({ ...sample, quota: { ...sample.quota!, percent: null } })).percent, null)
  assert.equal(quotaPresentation(selected({ ...sample, status: 'stale' })).percent, 0)
  for (const status of ['expired', 'signed-out', 'forbidden', 'unavailable'] as const) {
    assert.equal(quotaPresentation(selected({ ...sample, status })).percent, null)
  }
})

test('重置时间只格式化可解析的服务端值', () => {
  assert.equal(resetTime(undefined), null)
  assert.equal(resetTime('invalid'), null)
  assert.ok(resetTime('2026-11-26T13:00:00Z'))
})

test('所选窗口在切号或停用后显示未知，不回退到其他额度', () => {
  const state = selected({ ...sample, quota: { ...sample.quota!, buckets: [
    ...sample.quota!.buckets,
    { id: 'gemini-weekly', group: 'Gemini', name: '每周', percent: 83 },
    { id: 'disabled', group: 'Gemini', name: '停用', percent: 90, disabled: true },
    { id: 'count', group: 'Credits', name: '点数', percent: null, remainingAmount: 200 },
  ] } })
  state.settings.antigravityBucket = 'gemini-weekly'
  assert.equal(quotaPresentation(state).percent, 83)
  assert.equal(antigravityPresentation(state).metric, 'Gemini · 每周')
  for (const choice of ['missing', 'disabled', 'count']) {
    state.settings.antigravityBucket = choice
    assert.equal(antigravityPresentation(state).missing, true)
    assert.equal(quotaPresentation(state).percent, null)
  }
  state.settings.antigravityBucket = 'auto'
  assert.equal(quotaPresentation(state).percent, 0)
})

test('动态额度分组只接受合法 ID', () => {
  for (const id of ['gemini-5h', '3p-weekly', 'future.model_A', 'auto', 'a'.repeat(128)]) {
    assert.deepEqual(validateSettings({ antigravityBucket: id }), { antigravityBucket: id })
  }
  for (const id of ['', 'a'.repeat(129), 'bad/name', 'id\n', null]) {
    assert.deepEqual(validateSettings({ antigravityBucket: id }), {})
  }
})


test('桌面端和 CLI 的配置及账号样本独立，切换来源时丢弃上一来源的快照', () => {
  assert.deepEqual(validateSettings({ quotaSource: 'antigravity-desktop' }), { quotaSource: 'antigravity-desktop' })
  const state = selected(sample)
  state.settings.quotaSource = 'antigravity-desktop'
  assert.equal(selectedAntigravity(state), undefined)
  assert.equal(quotaPresentation(state).percent, null)
  state.antigravity = { ...sample, account: { name: 'Desktop' }, quota: { ...sample.quota!, source: 'antigravity-desktop', percent: 51 } }
  assert.equal(selectedAntigravity(state)?.account?.name, 'Desktop')
  assert.equal(quotaPresentation(state).source, 'Antigravity 桌面端')
  assert.equal(quotaPresentation(state).percent, 51)
  state.antigravity = { ...state.antigravity, status: 'connecting', quota: { ...state.antigravity.quota!, percent: null, buckets: [] } }
  assert.equal(quotaPresentation(state).subtitle, '等待模型额度')
  assert.equal(quotaPresentation(state).percent, null)
  state.settings.quotaSource = 'antigravity'
  assert.equal(selectedAntigravity(state), undefined)
  assert.equal(quotaPresentation(state).percent, null)
  state.antigravity = sample
  assert.equal(quotaPresentation(state).source, 'Antigravity CLI')
  assert.equal(quotaPresentation(state).percent, 0)
})

test('切换四种来源后展示所选数据，保留 Codex 分组和真实零值', () => {
  const state = selected(sample)
  state.settings.codexEnabled = true
  state.codex = { status: 'ready', message: 'Codex', syncing: false, receivedAt: 10, account: null, buckets: [
    { id: 'codex', name: 'Codex', plan: null, windows: [{ id: 'primary', remainingPercent: 17, resetsAt: null, windowDurationMins: 300 }] },
  ] }
  const desktop = { ...sample, quota: { ...sample.quota!, source: 'antigravity-desktop' as const, percent: 13,
    buckets: ['gemini-5h', 'gemini-weekly', '3p-5h', '3p-weekly'].map((id, i) => ({ id, group: 'test', name: id, percent: [88, 35, 77, 13][i]! })) } }
  state.settings.quotaSource = 'antigravity-desktop'
  state.antigravity = desktop
  assert.equal(quotaPresentation(state, 10).percent, 13)
  for (const bucket of desktop.quota.buckets) {
    state.settings.antigravityBucket = bucket.id
    assert.equal(quotaPresentation(state, 10).percent, bucket.percent)
  }
  state.settings.quotaSource = 'codex'
  assert.equal(quotaPresentation(state, 10).percent, 17)
  state.settings.quotaSource = 'eastmoney'
  assert.equal(quotaPresentation(state, 10).percent, 75)
  state.settings.quotaSource = 'antigravity'
  assert.equal(quotaPresentation(state, 10).percent, null)
  state.settings.antigravityBucket = 'auto'
  state.antigravity = sample
  assert.equal(quotaPresentation(state, 10).percent, 0)
})
