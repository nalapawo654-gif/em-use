import type { AntigravityBucket, AntigravitySource, AppState, CodexWindow } from './types.js'

export function isAntigravitySource(source: unknown): source is AntigravitySource {
  return source === 'antigravity' || source === 'antigravity-desktop'
}
export function selectedAntigravity(state: AppState) {
  const source = state.settings.quotaSource
  if (!isAntigravitySource(source)) return undefined
  const sample = state.antigravity
  return sample?.quota && sample.quota.source !== source ? undefined : sample
}

export function antigravityPresentation(state: AppState) {
  const provider = selectedAntigravity(state)
  const sourceLabel = state.settings.quotaSource === 'antigravity-desktop' ? 'Antigravity 桌面端' : 'Antigravity CLI'
  const selection = state.settings.antigravityBucket || 'auto'
  const automatic = selection === 'auto'
  const bucket = provider?.quota?.buckets.find(item => item.id === selection)
  const bucketPercent = bucket?.disabled ? null : bucket?.percent ?? null
  const missing = !automatic && !!provider?.quota && bucketPercent === null
  const providerStatus = provider?.status ?? 'signed-out'
  const status = missing && (providerStatus === 'ready' || providerStatus === 'stale') ? 'unavailable' : providerStatus
  const samplePercent = automatic ? provider?.quota?.percent ?? null : bucketPercent
  const percent = status === 'ready' || status === 'stale' ? samplePercent : null
  const metric = automatic ? '最低剩余' : bucket ? bucketLabel(bucket) : selection
  const waitingForRows = state.settings.quotaSource === 'antigravity-desktop'
    && status === 'connecting' && !!provider?.account && provider.quota?.percent == null
  const message = missing && status === 'unavailable' ? '所选分组暂无可用比例，请选择其他额度分组' : provider?.message ?? '等待 Antigravity 账户与额度'
  return {
    source: sourceLabel, status, message, syncing: provider?.syncing ?? false, canRefresh: true,
    percent, receivedAt: provider?.quota?.receivedAt ?? null, metric, missing,
    label: automatic ? '最低剩余额度' : metric,
    subtitle: waitingForRows ? '等待模型额度' : status === 'stale' ? '上次记录 · ' + metric : sourceLabel + ' · ' + metric,
    bucket: null, windows: [] as CodexWindow[],
  }
}

export function bucketLabel(bucket: AntigravityBucket) {
  return [bucket.group, bucket.name || bucket.id].filter(Boolean).join(' · ')
}

export function resetTime(value: string | null | undefined) {
  if (!value || !Number.isFinite(Date.parse(value))) return null
  return new Date(value).toLocaleString('zh-CN', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' })
}
