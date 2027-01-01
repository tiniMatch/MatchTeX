<template>
  <div class="admin-page">
    <header class="admin-top">
      <button class="btn btn-outline btn-sm btn-compact" @click="router.push('/')"
        aria-label="返回我的论文" data-tip="返回我的论文">
        <ArrowLeft :size="17" :stroke-width="1.75" />
        <span>返回我的论文</span>
      </button>

      <h1 class="admin-title">系统运行状态</h1>

      <div class="admin-top-right">
        <div ref="themeSwitchEl" class="theme-switch sliding-track" role="group" aria-label="切换主题">
          <span
            class="sliding-pill theme-thumb"
            :class="{ ready: themeIndReady }"
            :style="themeIndStyle"
            aria-hidden="true"
          />
          <button
            class="theme-btn"
            :class="{ active: theme === 'light' }"
            :aria-pressed="theme === 'light'"
            data-tip="纸感浅色"
            aria-label="纸感浅色"
            @click="setTheme('light')"
          >
            <Sun :size="14" :stroke-width="1.75" />
          </button>
          <button
            class="theme-btn"
            :class="{ active: theme === 'dark' }"
            :aria-pressed="theme === 'dark'"
            data-tip="深夜护眼"
            aria-label="深夜护眼"
            @click="setTheme('dark')"
          >
            <Moon :size="14" :stroke-width="1.75" />
          </button>
          <button
            class="theme-btn"
            :class="{ active: theme === 'matchlight' }"
            :aria-pressed="theme === 'matchlight'"
            data-tip="微光暖色"
            aria-label="微光暖色"
            @click="setTheme('matchlight')"
          >
            <Flame :size="14" :stroke-width="1.75" />
          </button>
        </div>

        <button class="btn btn-outline btn-sm btn-compact" :disabled="refreshing" @click="load"
          aria-label="刷新" :data-tip="refreshing ? '刷新中' : '刷新系统状态'">
          <RefreshCw :size="15" :stroke-width="1.75" :class="{ spin: refreshing }" />
          <span>刷新</span>
        </button>
      </div>
    </header>

    <main class="admin-main">
      <div v-if="errorMsg" class="err-box">{{ errorMsg }}</div>
      <div v-else-if="status" class="panel-list">
        <div class="group-heading">编译队列与沙箱</div>
        <div class="kv-card tabular">
          <div class="kv-row"><span>当前运行 / 排队任务</span><strong>{{ status.compiler.running }} / {{ status.compiler.queued }}</strong></div>
          <div class="kv-row"><span>全局并发上限</span><strong>{{ status.compiler.max_concurrency }}</strong></div>
          <div class="kv-row"><span>单任务超时</span><strong>{{ status.compiler.timeout_secs }}s</strong></div>
          <div v-if="status.compiler.max_memory_mb != null" class="kv-row"><span>单任务内存上限</span><strong>{{ status.compiler.max_memory_mb }} MB</strong></div>
          <div class="kv-row"><span>累计编译次数</span><strong>{{ status.compile_jobs_count }}</strong></div>
        </div>

        <div class="group-heading">数据与磁盘占用</div>
        <div class="kv-card tabular">
          <div class="kv-row"><span>项目数</span><strong>{{ status.projects_count }} 个</strong></div>
          <div class="kv-row"><span>项目源码（workspaces）</span><strong>{{ fmt(status.storage.workspaces_bytes) }}</strong></div>
          <div class="kv-row"><span>增量构建缓存（builds）</span><strong>{{ fmt(status.storage.builds_bytes) }}</strong></div>
          <div class="kv-row"><span>PDF 产物（artifacts）</span><strong>{{ fmt(status.storage.artifacts_bytes) }}</strong></div>
          <div class="kv-row"><span>历史快照（snapshots）</span><strong>{{ fmt(status.storage.snapshots_bytes) }}</strong></div>
          <div class="kv-row"><span>总占用空间</span><strong>{{ fmt(status.storage.total_bytes) }}</strong></div>
        </div>
      </div>
    </main>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowLeft, Flame, Moon, RefreshCw, Sun } from 'lucide-vue-next'
import { api } from '../api'
import { useSession } from '../composables/useSession'
import { useSlidingIndicator } from '../composables/useSlidingIndicator'

const router = useRouter()
const { theme, loadMe, setTheme } = useSession()
const status = ref<any>(null)
const errorMsg = ref('')
const refreshing = ref(false)
const themeSwitchEl = ref<HTMLElement | null>(null)

const {
  indicatorStyle: themeIndStyle,
  indicatorReady: themeIndReady,
} = useSlidingIndicator(themeSwitchEl, theme, { mode: 'pill' })

function fmt(b: number) {
  if (b < 1024) return `${b} B`
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`
  return `${(b / 1024 / 1024).toFixed(2)} MB`
}

async function load() {
  errorMsg.value = ''
  refreshing.value = true
  try {
    status.value = await api.adminStatus()
  } catch (e: any) {
    errorMsg.value = e?.message || '加载失败'
  } finally {
    refreshing.value = false
  }
}

onMounted(async () => {
  await loadMe().catch(() => {})
  load()
})
</script>

<style scoped>
.admin-page {
  min-height: 100%;
  background: var(--bg-canvas);
}

.admin-top {
  max-width: 760px;
  margin: 0 auto;
  padding: 18px 20px 8px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.admin-top-right {
  display: flex;
  align-items: center;
  gap: 8px;
}

.theme-switch {
  display: inline-flex;
  padding: 2px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
}

.theme-thumb {
  border-radius: 6px;
  background: var(--bg-surface);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}

.theme-btn {
  position: relative;
  z-index: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 24px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: color var(--dur-fast) var(--ease-out), transform var(--dur-instant) var(--ease-out);
}

.theme-btn:hover {
  color: var(--text-primary);
}

.theme-btn:active {
  transform: scale(0.94);
}

.theme-btn.active {
  color: var(--brand-text);
}

.spin {
  animation: admin-spin 0.8s linear infinite;
}
@keyframes admin-spin {
  to { transform: rotate(360deg); }
}

.kv-card {
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
  animation: admin-card-in var(--dur-page) var(--ease-out) both;
}

@keyframes admin-card-in {
  from {
    opacity: 0;
    transform: translate3d(0, 10px, 0);
  }
  to {
    opacity: 1;
    transform: translate3d(0, 0, 0);
  }
}

.admin-title {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}

@media (max-width: 460px) and (hover: none) {
  .admin-top { flex-wrap: wrap; padding-inline: 12px; }
  .admin-title { order: 1; flex-basis: 100%; }
}

.admin-main {
  max-width: 760px;
  margin: 0 auto;
  padding: 8px 20px 40px;
}

.group-heading {
  margin: 20px 0 8px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.kv-row {
  display: flex;
  justify-content: space-between;
  padding: 12px 16px;
  border-bottom: 1px solid var(--border-hairline);
  font-size: 14px;
}

.kv-row:last-child {
  border-bottom: none;
}

.err-box {
  padding: 16px;
  border-radius: var(--radius-md);
  background: var(--danger-soft);
  color: var(--danger-text);
}
</style>
