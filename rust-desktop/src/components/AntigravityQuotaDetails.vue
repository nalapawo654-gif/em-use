<script setup lang="ts">
import { computed } from 'vue'
import { appState as state } from '../bridge'
import { antigravityPresentation, bucketLabel, resetTime, selectedAntigravity } from '../shared/quotaDisplay'
const source = computed(() => selectedAntigravity(state))
const quotaDisplay = computed(() => antigravityPresentation(state))
const quota = computed(() => source.value?.quota)
</script>

<template>
  <div class="antigravity-details">
    <p v-if="source?.account">
      <b>{{ source.account.name || source.account.id || 'Antigravity 账户' }}</b>
      <small v-if="source.account.name && source.account.id && source.account.id !== source.account.name">{{ source.account.id }}</small>
      <small v-if="source.account.plan">{{ source.account.plan }}</small>
    </p>
    <p role="status">{{ source?.message ?? (state.settings.quotaSource === 'antigravity-desktop' ? '请打开已登录的 Antigravity 桌面端，再刷新额度。' : '请启动或重新打开已登录的 Antigravity CLI（agy），然后读取最新样本。') }}</p>
    <template v-if="quota">
      <p v-if="quotaDisplay.missing">所选分组 {{ quotaDisplay.metric }} 暂无可用比例，桌宠显示 —。可在设置中更换分组。</p>
      <p v-else-if="state.settings.antigravityBucket && state.settings.antigravityBucket !== 'auto'">桌宠显示 {{ quotaDisplay.metric }} 的剩余比例。</p>
      <p v-else>桌宠显示可用额度分组中最低的剩余比例。</p>
      <ul aria-label="Antigravity 额度分组">
        <li v-for="bucket in quota.buckets" :key="JSON.stringify([bucket.group, bucket.id])">
          <div><b>{{ bucketLabel(bucket) }}</b><strong>{{ bucket.disabled ? '已停用' : bucket.percent === null ? '—' : Math.round(bucket.percent) + '% 剩余' }}</strong></div>
          <small v-if="bucket.remainingAmount != null">剩余数量 {{ bucket.remainingAmount.toLocaleString() }}</small>
          <small v-if="resetTime(bucket.resetAt)">{{ bucket.resetApproximate ? '约 ' : '' }}{{ resetTime(bucket.resetAt) }} 重置</small>
        </li>
      </ul>
      <small>最近读取 {{ new Date(quota.receivedAt).toLocaleString() }}</small>
    </template>
  </div>
</template>

<style scoped>
.antigravity-details { min-width: 0; overflow-wrap: anywhere; }
.antigravity-details p { margin: .6em 0; }
.antigravity-details ul { margin: .7em 0; padding: 0; list-style: none; }
.antigravity-details li { display: block; padding: .5em 0; border-bottom: 1px solid currentColor; border-color: color-mix(in srgb, currentColor 15%, transparent); }
.antigravity-details li > div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .4em; }
.antigravity-details small { display: block; line-height: 1.5; }
</style>
