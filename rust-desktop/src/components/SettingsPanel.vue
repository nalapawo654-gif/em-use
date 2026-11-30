<script setup lang="ts">
import BasketballPlayer from './BasketballPlayer.vue'
import BasketballWardrobe from './BasketballWardrobe.vue'
import { computed, ref, onMounted, onUnmounted } from 'vue'
import { PhX, PhArrowSquareOut, PhSignOut, PhDesktop, PhSun, PhMoon, PhCircleHalf, PhFish, PhCheck, PhShieldCheck, PhDownloadSimple, PhPalette, PhWaves, PhUserCircle, PhCalendarBlank, PhChatCircleText } from '@phosphor-icons/vue'
import { api, appState as state, desktopAntigravityAvailable, isDesktop } from '../bridge'
import type { Settings } from '../shared/types'
import { bucketLabel, isAntigravitySource, selectedAntigravity } from '../shared/quotaDisplay'
import AntigravityQuotaDetails from './AntigravityQuotaDetails.vue'
import CodexSettings from './CodexSettings.vue'
import MessageSettings from './MessageSettings.vue'
import CalendarSettings from './CalendarSettings.vue'
import DesktopWorldSettings from './DesktopWorldSettings.vue'
import OutfitPicker from './OutfitPicker.vue'
import ScenePicker from './ScenePicker.vue'
import BuddySkinPicker from './BuddySkinPicker.vue'
import BuddySprite from './BuddySprite.vue'
import BeaverSprite from './BeaverSprite.vue'
import BeaverSkinPicker from './BeaverSkinPicker.vue'
import CultivationWardrobe from './CultivationWardrobe.vue'
import CultivationRealmPicker from './CultivationRealmPicker.vue'
import CultivatorSprite from './CultivatorSprite.vue'
import LuckyCatVisual from './LuckyCatVisual.vue'
import LuckyCatWardrobe from './LuckyCatWardrobe.vue'
import { skadiSelectedSkin } from '../shared/types'
import SkadiArmory from './SkadiArmory.vue'
import SkadiVisual from './SkadiVisual.vue'
import SkadiWardrobe from './SkadiWardrobe.vue'
import FoxVisual from './FoxVisual.vue'
import FoxWardrobe from './FoxWardrobe.vue'
import DinosaurVisual from './DinosaurVisual.vue'
import DinosaurWardrobe from './DinosaurWardrobe.vue'
import FeiduduVisual from './FeiduduVisual.vue'
import FeiduduWardrobe from './FeiduduWardrobe.vue'
import HermitWardrobe from './HermitWardrobe.vue'
import HermitVisual from './HermitVisual.vue'
import PotatoWardrobe from './PotatoWardrobe.vue'
import PotatoThumbnail from './PotatoThumbnail.vue'
import PiranhaWardrobe from './PiranhaWardrobe.vue'
import PiranhaVisual from './PiranhaVisual.vue'
import BatteryWardrobe from './BatteryWardrobe.vue'
import BatteryVisual from './BatteryVisual.vue'
import HamsterVisual from './HamsterVisual.vue'
import HamsterSkinPicker from './HamsterSkinPicker.vue'
import { money } from '../shared/quota'
const emit = defineEmits<{ close: [] }>()
const tab = ref(['account', 'updates', 'messages', 'calendar', 'world'].includes(new URLSearchParams(location.search).get('tab') ?? '') ? new URLSearchParams(location.search).get('tab')! : 'appearance'), notice = ref('')
const sourceBusy = ref(false)
const desktopSource = computed(() => state.settings.quotaSource === 'antigravity-desktop')
const provider = computed(() => selectedAntigravity(state))
const selectableBuckets = computed(() => provider.value?.quota?.buckets.filter(bucket => !bucket.disabled && bucket.percent !== null) ?? [])
async function selectSource(source: Settings['quotaSource']) {
  sourceBusy.value = true
  notice.value = ''
  try { await api.settings({ quotaSource: source }) }
  catch (error) { notice.value = typeof error === 'string' ? error : error instanceof Error ? error.message : '额度来源切换失败，请重试。' }
  finally { sourceBusy.value = false }
}
async function readSample() {
  sourceBusy.value = true
  notice.value = ''
  try { await api.refresh() }
  catch (error) { notice.value = typeof error === 'string' ? error : error instanceof Error ? error.message : '读取额度样本失败，请重试。' }
  finally { sourceBusy.value = false }
}
const openAccount = () => { tab.value = 'account' }
onMounted(() => window.addEventListener('open-account', openAccount))
onUnmounted(() => window.removeEventListener('open-account', openAccount))
const openWorld = () => { tab.value = 'world' }
onMounted(() => window.addEventListener('open-world', openWorld))
onUnmounted(() => window.removeEventListener('open-world', openWorld))
const openMessages = () => { tab.value = 'messages' }
onMounted(() => window.addEventListener('open-messages', openMessages))
onUnmounted(() => window.removeEventListener('open-messages', openMessages))
const openUpdates = () => { tab.value = 'updates' }
onMounted(() => window.addEventListener('open-updates', openUpdates))
onUnmounted(() => window.removeEventListener('open-updates', openUpdates))
const updateBusy = computed(() => ['checking', 'downloading', 'installing'].includes(state.update?.status ?? ''))
async function checkUpdate() { try { await api.checkUpdate?.() } catch { /* Native update state includes a readable error. */ } }
async function installUpdate() { try { await api.installUpdate?.() } catch { /* Native update state includes a readable error. */ } }
const connected = computed(() => !!state.quota && !['expired', 'signed-out'].includes(state.status))
const accountTitle = computed(() => connected.value ? (state.account?.name || (state.account?.id ? `账户 ${state.account.id}` : '已连接 AI 云平台')) : state.syncing ? '正在连接账户' : '还没有连接账户')
const loginDescription = computed(() => state.loginMode === 'dongdong' ? '跟随本机咚咚账户 · 登录过期时自动尝试连接' : state.loginMode === 'manual' ? '手动登录 · 不跟随咚咚切换账户' : '自动连接已暂停，选择一种方式重新登录')
let accountAction = 0
async function connect(mode: 'dongdong' | 'manual') {
  const ticket = ++accountAction; notice.value = ''
  try { await api.login(mode) } catch { if (ticket === accountAction) notice.value = '登录暂未完成，请重试或选择另一种登录方式' }
}
async function set<K extends keyof Settings>(key: K, value: Settings[K]) { try { await api.settings({ [key]: value }) } catch { notice.value = '设置暂未保存，请重试' } }
async function disconnect() {
  const ticket = ++accountAction; notice.value = ''
  try { await api.logout(); if (ticket === accountAction) notice.value = '已退出额度账户，咚咚消息不受影响' }
  catch { if (ticket === accountAction) notice.value = '退出状态暂未保存，请重试' }
}
</script>
<template>
  <section class="settings-panel">
    <header class="settings-header"><div><span class="eyebrow">MAKE IT YOURS</span><h1>你的桌面小伙伴</h1><p>把一点可爱，留在桌面上。</p></div><button class="icon-button close-settings" aria-label="关闭设置" @click="emit('close')"><PhX/></button></header>
    <div class="settings-layout">
      <nav class="settings-nav" aria-label="设置分类">
        <button :class="{ active: tab === 'appearance' }" @click="tab = 'appearance'"><PhPalette/>外观与互动</button>
        <button :class="{ active: tab === 'world' }" @click="tab = 'world'"><PhWaves/>桌面世界</button>
        <button :class="{ active: tab === 'desktop' }" @click="tab = 'desktop'"><PhDesktop/>桌面偏好</button>
        <button :class="{ active: tab === 'account' }" @click="tab = 'account'"><PhUserCircle/>账户与额度</button>
        <button :class="{ active: tab === 'calendar' }" @click="tab = 'calendar'"><PhCalendarBlank/>咚咚日程</button>
        <button :class="{ active: tab === 'messages' }" @click="tab = 'messages'"><PhChatCircleText/>咚咚消息</button>
        <button v-if="api.checkUpdate" :class="{ active: tab === 'updates' }" @click="tab = 'updates'"><PhDownloadSimple/>版本更新</button>
        <span class="nav-version">EM Use <small>v{{ state.version }}</small></span>
      </nav>
      <div class="settings-content">
        <template v-if="tab === 'appearance'">
          <h2>陪伴场景</h2><p class="section-description">小鱼、牛马、海狸鼠、仓鼠，陪你修行的小仙人，还有爱健身的电池人、圆滚滚的肥嘟嘟和爱留白的水墨小狐。</p><ScenePicker/>
          <h2>刚刚好的大小</h2><p class="section-description">从一整片小世界，到桌角的一点陪伴。</p>
          <div class="size-options"><button v-for="item in [{ id: 'standard', title: '标准', sub: '看见每个小细节' }, { id: 'compact', title: '紧凑', sub: '小巧，也很可爱' }, { id: 'mini', title: '迷你', sub: '轻轻待在桌角' }]" :key="item.id" :class="{ selected: state.settings.size === item.id }" @click="set('size', item.id as Settings['size'])"><img v-if="state.settings.scene === 'modelmuse'" :src="'./assets/modelmuse/claude.webp'" alt="" :class="item.id"/><BasketballPlayer v-else-if="state.settings.scene === 'basketball'" :skin="state.settings.basketballSkin" gentle style="width:48px;height:64px"/><span v-else-if="state.settings.scene === 'potato'" class="potato-settings-thumb" :class="item.id"><PotatoThumbnail :skin="state.settings.potatoSkin"/></span><span v-else-if="state.settings.scene === 'piranha'" class="piranha-settings-thumb" :class="item.id"><PiranhaVisual :percent="100" :skin="state.settings.piranhaSkin" gentle/></span><BuddySprite v-else-if="state.settings.scene === 'buddy'" :skin="state.settings.buddySkin" class="size-buddy-preview" :class="item.id"/><BeaverSprite v-else-if="state.settings.scene === 'beaver'" class="size-beaver-preview" :class="item.id"/><span v-else-if="state.settings.scene === 'hamster'" class="hamster-settings-thumb" :class="item.id"><HamsterVisual level="full" :skin="state.settings.hamsterSkin" :reduced-motion="true"/></span><span v-else-if="state.settings.scene === 'battery'" class="battery-settings-thumb" :class="item.id"><BatteryVisual :percent="100" :skin="state.settings.batterySkin" :reduced-motion="true"/></span><span v-else-if="state.settings.scene === 'luckycat'" class="luckycat-settings-thumb" :class="item.id"><LuckyCatVisual :percent="100" :skin="state.settings.luckycatSkin" gentle paused/></span><span v-else-if="state.settings.scene === 'skadi'" class="skadi-settings-thumb" :class="item.id"><SkadiVisual :percent="100" :skin="skadiSelectedSkin(state.settings)" :form="state.settings.skadiForm" :weapon="state.settings.skadiWeapon" gentle paused/></span><span v-else-if="state.settings.scene === 'fox'" class="fox-settings-thumb" :class="item.id"><FoxVisual :percent="100" :skin="state.settings.foxSkin" gentle paused/></span><span v-else-if="state.settings.scene === 'dinosaur'" class="dinosaur-settings-thumb" :class="item.id"><DinosaurVisual :percent="100" :skin="state.settings.dinosaurSkin" gentle/></span><span v-else-if="state.settings.scene === 'feidudu'" class="feidudu-settings-thumb" :class="item.id"><FeiduduVisual :percent="100" :skin="state.settings.feiduduSkin" gentle/></span><CultivatorSprite v-else-if="state.settings.scene === 'cultivation'" class="cultivation-settings-thumb" :frame="0" :skin="state.settings.cultivationSkin"/><HermitVisual v-else-if="state.settings.scene === 'hermit'" class="hermit-settings-thumb" :class="item.id" :percent="100" :skin="state.settings.hermitSkin" gentle/><img v-else :src="'./assets/aquarium.webp'" alt="" :class="item.id"/><b>{{ item.title }}</b><small>{{ item.sub }}</small><PhCheck v-if="state.settings.size === item.id" class="selection-check"/></button></div>
          <label class="size-slider"><span>自由缩放 <b>{{ state.settings.windowWidth }} px</b></span><input aria-label="宠物窗口大小" type="range" min="180" max="800" step="10" :value="state.settings.windowWidth" @input="set('windowWidth', Number(($event.target as HTMLInputElement).value))"/><small>拖窗口四角，或按住 Ctrl / ⌘ 滚动鼠标。</small></label>
          <template v-if="state.settings.scene === 'buddy'"><h2>牛马衣橱</h2><p class="section-description">换个装扮，换份好心情。</p><BuddySkinPicker/></template>
          <template v-else-if="state.settings.scene === 'beaver'"><h2>海狸鼠天气装扮</h2><p class="section-description">晴雨雪风，选择今天的出门装扮。</p><BeaverSkinPicker/></template>
          <template v-else-if="state.settings.scene === 'cultivation'"><h2>修仙渡劫事务所</h2><p class="section-description">云海听雨，观星悟道。选择今天的仙境。</p><CultivationRealmPicker/><CultivationWardrobe/></template>
          <template v-else-if="state.settings.scene === 'hamster'"><h2>仓鼠动力机房</h2><p class="section-description">红发带、安全帽、雨衣、夏装、冬装和节日装，挑一套今天的心情。</p><HamsterSkinPicker/></template>
          <template v-else-if="state.settings.scene === 'modelmuse'"><h2>额度变装小人</h2><p>四种形象随当前额度自动切换，不改变模型或账户。</p></template><template v-else-if="state.settings.scene === 'hermit'"><h2>寄居蟹 · 小家与小套件</h2><HermitWardrobe/></template><template v-else-if="state.settings.scene === 'basketball'"><h2>投篮小鸡的装扮</h2><BasketballWardrobe/></template><template v-else-if="state.settings.scene === 'potato'"><h2>土豆战神 · 全装机库</h2><PotatoWardrobe/></template><template v-else-if="state.settings.scene === 'piranha'"><h2>小花的四季衣橱</h2><PiranhaWardrobe/></template><template v-else-if="state.settings.scene === 'battery'"><h2>电池人的运动衣橱</h2><BatteryWardrobe/></template>
          <template v-else-if="state.settings.scene === 'luckycat'"><h2>猫猫的换装衣橱</h2><p class="section-description">金链、唐装、围裙、睡衣，每套都能动起来。</p><LuckyCatWardrobe/></template>
          <template v-else-if="state.settings.scene === 'skadi'"><h2>月汐的衣橱</h2><p class="section-description">御姐与萝莉形态，各有六套衣装。</p><SkadiWardrobe/><h2>月汐的武器库</h2><SkadiArmory/></template>
          <template v-else-if="state.settings.scene === 'fox'"><h2>小狐狸的墨色</h2><p class="section-description">墨分五色，心有留白。</p><FoxWardrobe/></template>
          <template v-else-if="state.settings.scene === 'dinosaur'"><h2>小恐龙的心情衣橱</h2><p class="section-description">背刺还是橘子味，身体换个新颜色。</p><DinosaurWardrobe/></template>
          <template v-else-if="state.settings.scene === 'feidudu'"><h2>肥嘟嘟的甜味衣橱</h2><p class="section-description">换一份圆圆的好心情。</p><FeiduduWardrobe/></template>
          <template v-else><h2>小鱼衣橱</h2><p class="section-description">戴上喜欢的小装饰，一起出发。</p><OutfitPicker/></template>
          <h2>光线与氛围</h2><div class="theme-options"><button v-for="item in [{ id: 'auto', title: '跟随昼夜', icon: PhCircleHalf }, { id: 'day', title: '晴朗白天', icon: PhSun }, { id: 'night', title: '安静夜晚', icon: PhMoon }]" :key="item.id" :class="{ selected: state.settings.theme === item.id }" @click="set('theme', item.id as Settings['theme'])"><component :is="item.icon"/>{{ item.title }}</button></div>
          <label class="setting-row"><span><b>Codex 觉醒动效</b><small>切换来源、桌宠或皮肤时变身，关闭动效仍保留对应造型。轻柔模式使用短淡入。</small></span><select aria-label="Codex 觉醒动效" :value="state.settings.evolutionMotion" @change="set('evolutionMotion', ($event.target as HTMLSelectElement).value as Settings['evolutionMotion'])"><option value="full">完整动效</option><option value="light">轻量动效</option><option value="off">关闭动效</option></select></label>
          <label class="setting-row"><span><b>轻柔模式</b><small>默认关闭。打开后不播放启动变身和日常小动作，减少动画、更省电；不跟随系统的动画设置。</small></span><input type="checkbox" role="switch" :checked="state.settings.reducedMotion" @change="set('reducedMotion', ($event.target as HTMLInputElement).checked)"/></label>
        </template>
        <template v-else-if="tab === 'desktop'">
          <h2>自在待在桌面上</h2><p class="section-description">按自己的习惯，安排小伙伴的位置。</p>
          <label class="setting-row"><span><b>启动变身</b><small>打开 EM Use 时，光球在桌宠位置孵化成当前角色，约 2 秒，点击或 Esc 可跳过。轻柔模式下不播放。</small></span><input type="checkbox" role="switch" aria-label="启动变身" :checked="state.settings.startupHatch" @change="set('startupHatch', ($event.target as HTMLInputElement).checked)"/></label>
          <label class="setting-row"><span><b>Codex 窗口动效</b><small>默认开启。首次切到每个 Codex 桌面窗口时播放开屏，可从托盘重播；不跟随系统动画设置，只在轻柔模式下暂停。</small></span><input type="checkbox" role="switch" aria-label="Codex 窗口动效" :checked="state.settings.codexIntroEnabled" @change="set('codexIntroEnabled', ($event.target as HTMLInputElement).checked)"/></label>
          <label v-if="state.settings.codexIntroEnabled" class="setting-row"><span><b>开屏主题</b></span><select aria-label="开屏主题" :value="state.settings.codexIntroTheme" @change="set('codexIntroTheme', ($event.target as HTMLSelectElement).value as Settings['codexIntroTheme'])"><option value="dragon">紫龙召唤</option><option value="emerald">翡翠觉醒</option></select></label>
          <p v-if="state.settings.codexIntroEnabled && state.codexIntroNotice" class="inline-notice" role="status">{{ state.codexIntroNotice }}</p>
          <label v-for="item in [{ key: 'alwaysOnTop', name: '置顶显示', help: '切换其他应用时，也能看到小伙伴。' }, { key: 'clickThrough', name: '鼠标穿透', help: '点击会落到后方窗口；从系统托盘可随时关闭。' }, { key: 'launchAtLogin', name: '开机启动', help: '登录电脑后自动出现，安装版生效。' }, { key: 'notifications', name: '低额度提醒', help: '当前展示来源剩余不高于 30% 和 10% 时提醒；按账户和额度周期去重。' }]" :key="item.key" class="setting-row"><span><b>{{ item.name }}</b><small>{{ item.help }}</small></span><input type="checkbox" role="switch" :checked="state.settings[item.key as keyof Settings] === true" @change="set(item.key as keyof Settings, ($event.target as HTMLInputElement).checked)"/></label>
          <div class="soft-note">按住场景空白或宠物拖动，轻点仍可互动；玩法使用拖动时优先处理互动。拖动四角调整大小，移开鼠标后操作自动隐去。关闭悬浮窗后，从系统托盘恢复。</div>
        </template>
        <template v-else-if="tab === 'world'"><DesktopWorldSettings/></template>
        <template v-else-if="tab === 'calendar'"><CalendarSettings/></template>
        <template v-else-if="tab === 'messages'"><MessageSettings/></template>
        <template v-else-if="tab === 'updates'">
          <h2>版本更新</h2><p class="section-description">当前版本 v{{ state.version }}，连接内网后可获取新版本。</p>
          <div class="soft-note" role="status">{{ state.update?.message ?? '尚未检查更新' }}<p v-if="state.update?.version">新版本 v{{ state.update.version }}</p><p v-if="state.update?.total">{{ Math.min(100, Math.round((state.update.downloaded ?? 0) / state.update.total * 100)) }}%</p></div>
          <p v-if="state.update?.notes" class="section-description" style="white-space: pre-wrap"><strong>本次更新</strong><br>{{ state.update.notes }}</p>
          <p v-if="state.updateMode === 'manual'" class="section-description">Mac 版由你手动检查和下载安装，不会后台检查、自动安装或重启。</p>
          <div class="account-actions"><button class="primary-button" :disabled="updateBusy" @click="checkUpdate">检查更新</button><button v-if="state.updateMode !== 'manual' && state.update?.status === 'available'" class="primary-button" @click="installUpdate">下载、安装并重启</button><button class="text-button" @click="api.openReleases()">{{ state.updateMode === 'manual' ? '前往下载' : '手动下载' }}<PhArrowSquareOut/></button></div>
        </template>
        <template v-else>
          <h2>桌宠展示的额度来源</h2><p class="section-description">所有桌宠共用。切换展示不会退出账户，也不影响咚咚消息和日程。</p><div class="login-methods" aria-label="桌宠额度来源"><button :aria-pressed="state.settings.quotaSource === 'eastmoney'" :disabled="sourceBusy" @click="selectSource('eastmoney')"><b>AI 云平台</b><span>人民币每日额度</span></button><button :aria-pressed="state.settings.quotaSource === 'codex'" :disabled="sourceBusy" @click="selectSource('codex')"><b>Codex</b><span>各额度窗口的剩余百分比</span></button>
            <button :aria-pressed="desktopSource" :disabled="sourceBusy || !desktopAntigravityAvailable" @click="selectSource('antigravity-desktop')"><b>Antigravity 桌面端</b><span>macOS · 需要辅助功能权限</span><PhCheck v-if="desktopSource"/></button>
            <button :aria-pressed="state.settings.quotaSource === 'antigravity'" :disabled="sourceBusy" @click="selectSource('antigravity')"><b>Antigravity CLI</b><span>读取本机 agy 的额度分组</span><PhCheck v-if="state.settings.quotaSource === 'antigravity'"/></button>
          </div>
          <section v-if="isAntigravitySource(state.settings.quotaSource)" class="source-details">
            <h2>{{ desktopSource ? 'Antigravity 桌面账户与额度' : 'Antigravity CLI 账户与额度' }}</h2>
            <template v-if="desktopSource">
              <p class="section-description">请先登录本机 Antigravity。首次连接时，请在 macOS「系统设置 → 隐私与安全性 → 辅助功能」允许 EM Use 读取桌面界面。</p>
              <p class="privacy-note">空闲时约每两分钟读取一次。在 Antigravity 中工作时会推迟自动读取。手动刷新时会短暂打开其「设置 → Models」读取额度，再恢复原界面。</p>
            </template>
            <p v-else class="section-description">EM Use 会配置本机 Antigravity CLI 的状态导出。请启动或重新打开已登录的 agy，以更新账户和额度样本。</p>
            <p v-if="!isDesktop" class="privacy-note">浏览器预览 · 以下为演示数据</p>
            <label class="setting-row"><span><b>桌宠显示</b></span>
              <select aria-label="桌宠显示的 Antigravity 额度" :value="state.settings.antigravityBucket || 'auto'" @change="set('antigravityBucket', ($event.target as HTMLSelectElement).value)">
                <option value="auto">最低剩余（所有可用分组）</option>
                <option v-if="state.settings.antigravityBucket && state.settings.antigravityBucket !== 'auto' && !selectableBuckets.some(bucket => bucket.id === state.settings.antigravityBucket)" :value="state.settings.antigravityBucket" disabled>{{ state.settings.antigravityBucket }}（暂不可用）</option>
                <option v-for="bucket in selectableBuckets" :key="bucket.id" :value="bucket.id">{{ bucketLabel(bucket) }}</option>
              </select>
            </label>
            <AntigravityQuotaDetails/>
            <div class="account-actions"><button class="primary-button" :disabled="sourceBusy || provider?.syncing" @click="readSample">{{ sourceBusy || provider?.syncing ? '读取中…' : desktopSource ? '刷新桌面端额度' : '读取最新样本' }}</button><button class="text-button" :disabled="sourceBusy" @click="selectSource('eastmoney')">断开并切回 AI 云平台</button></div>
          </section>
          <CodexSettings/>
          <h2>额度账户 · AI 云平台</h2><p class="section-description">用于查询额度；咚咚消息始终跟随本机咚咚账户，可与此账户不同。</p>
          <div class="account-card"><PhShieldCheck weight="duotone"/><div><b>{{ accountTitle }}</b><p>{{ isDesktop ? loginDescription : '浏览器预览 · 未连接真实账户' }}</p><p v-if="state.account?.name && state.account?.id" class="account-id">账户 {{ state.account.id }}</p></div></div>
          <p class="account-status" role="status">{{ state.message }}</p>
          <div class="login-methods" aria-label="登录方式">
            <button :aria-pressed="state.loginMode === 'dongdong'" @click="connect('dongdong')"><b>使用咚咚账户</b><span>{{ state.syncing && state.loginMode === 'dongdong' ? '正在连接，可切换为手动登录' : '跟随本机咚咚，自动连接和同步' }}</span><PhCheck v-if="state.loginMode === 'dongdong'"/></button>
            <button :aria-pressed="state.loginMode === 'manual'" @click="connect('manual')"><b>{{ state.loginMode === 'manual' && connected ? '切换手动账户' : '手动登录其他账户' }}</b><span>通过官方窗口登录，保留你的选择</span><PhCheck v-if="state.loginMode === 'manual'"/></button>
          </div>
          <div v-if="state.quota" class="account-quota"><span>今日已用<b>¥{{ money(state.quota.used) }}</b></span><span>每日额度<b>¥{{ money(state.quota.limit) }}</b></span><span>每日重置<b>00:00 <small>北京时间</small></b></span></div>
          <p class="privacy-note">登录凭据仅保存在此设备；费用可能延迟数分钟，以平台返回的数据为准。{{ connected && !state.persistentLogin && isDesktop ? '当前仅在本次运行中保留登录。' : '' }}</p>
          <div class="account-actions"><button class="text-button" @click="api.openCloudPortal?.()">前往平台<PhArrowSquareOut/></button><button v-if="state.loginMode !== 'signed-out' || connected" class="text-button danger-text" @click="disconnect"><PhSignOut/>{{ connected ? '退出额度账户' : '停止额度连接' }}</button></div>
          <div class="version-note"><span>EM Use v{{ state.version }}</span><button class="text-button" @click="api.openReleases()">下载新版本<PhDownloadSimple/></button></div>
        </template>
        <p v-if="notice" class="inline-notice" role="status">{{ notice }}</p>
      </div>
    </div>
  </section>
</template>
<style scoped>
.account-status{font-size:12px;line-height:1.7;color:#587d93;margin-top:14px;overflow-wrap:anywhere}
.account-id{overflow-wrap:anywhere}
.login-methods{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-top:18px}
.login-methods button{position:relative;text-align:left;border:1px solid #d5e3ec;border-radius:12px;background:#fff;padding:16px 28px 16px 14px;color:#385970;min-width:0}
.login-methods button[aria-pressed=true]{border-color:#69a4c4;background:#edf7fc}
.login-methods button:focus-visible{outline:2px solid #387fa6;outline-offset:3px}
.login-methods b{display:block;font-size:12px;font-weight:600}
.login-methods span{display:block;margin-top:7px;font-size:11px;color:#738fa2;line-height:1.7}
.login-methods svg{position:absolute;right:10px;top:16px;width:14px;height:14px;color:#387fa6}
@media(max-width:600px){.login-methods{grid-template-columns:1fr}}
</style>
