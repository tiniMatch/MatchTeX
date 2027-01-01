<template>
  <div class="dash-page">
    <header class="topbar">
      <div class="topbar-inner">
        <div class="brand-area">
          <MatchLogo :size="26" />
          <span class="brand-name">微光排印</span>
          <span class="brand-sub">MatchTeX</span>
        </div>

        <div class="topbar-right">
          <div v-if="!firstPaper" class="search-wrap">
            <Search :size="15" :stroke-width="1.75" class="search-ic" />
            <input
              v-model="keyword"
              class="search-input"
              placeholder="搜索论文…"
              aria-label="搜索论文"
            />
            <Transition name="tail-pop">
              <button
                v-if="keyword"
                type="button"
                class="search-clear"
                aria-label="清空搜索"
                @click="keyword = ''"
              >
                <X :size="13" :stroke-width="2" />
              </button>
            </Transition>
          </div>

          <button
            type="button"
            v-if="!firstPaper" class="btn btn-ghost btn-icon mobile-search-btn"
            :class="{ 'btn-tinted': mobileSearchOpen || !!keyword.trim() }"
            :aria-expanded="mobileSearchOpen"
            data-tip="搜索论文"
            aria-label="搜索论文"
            @click="mobileSearchOpen = !mobileSearchOpen"
          >
            <Search :size="15" :stroke-width="1.75" />
          </button>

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
              <Sun :size="15" :stroke-width="1.75" />
            </button>
            <button
              class="theme-btn"
              :class="{ active: theme === 'dark' }"
              :aria-pressed="theme === 'dark'"
              data-tip="深夜护眼"
              aria-label="深夜护眼"
              @click="setTheme('dark')"
            >
              <Moon :size="15" :stroke-width="1.75" />
            </button>
            <button
              class="theme-btn"
              :class="{ active: theme === 'matchlight' }"
              :aria-pressed="theme === 'matchlight'"
              data-tip="微光暖色"
              aria-label="微光暖色"
              @click="setTheme('matchlight')"
            >
              <Flame :size="15" :stroke-width="1.75" />
            </button>
          </div>

          <button v-if="hosted && me" class="btn btn-ghost btn-sm" data-tip="退出登录" aria-label="退出登录" @click="logout">
            <span class="account-name truncate">{{ me.display_name }}</span>
            <LogOut :size="15" />
          </button>
          <router-link v-if="me?.is_admin" to="/admin" class="btn btn-ghost btn-sm" aria-label="系统运行状态" data-tip="系统运行状态">
            <Activity :size="15" :stroke-width="1.75" />
            <span>状态</span>
          </router-link>

        </div>
      </div>
    </header>

    <main class="dash-main">
      <div class="collapsible mobile-search-collapse" :data-open="mobileSearchOpen" :inert="!mobileSearchOpen">
        <div class="collapsible-inner">
          <div class="mobile-search-bar">
            <Search :size="15" :stroke-width="1.75" class="search-ic" />
            <input
              v-model="keyword"
              class="search-input"
              ref="mobileSearch"
              placeholder="搜索项目名、题目或备注…"
              aria-label="搜索论文"
            />
            <Transition name="tail-pop">
              <button
                v-if="keyword"
                type="button"
                class="search-clear"
                aria-label="清空搜索"
                @click="keyword = ''"
              >
                <X :size="13" :stroke-width="2" />
              </button>
            </Transition>
          </div>
        </div>
      </div>

      <div class="dash-head" :class="{welcome: firstPaper}">
        <div class="head-left">
          <h1 class="dash-title">{{ firstPaper ? '开始第一篇论文' : '我的论文' }}</h1>
          <p v-if="!firstPaper && me?.greeting" class="dash-sub">{{ me.greeting }}</p>
          <div v-show="!firstPaper" ref="filterTabsEl" class="filter-tabs sliding-track" role="tablist">
            <span
              class="sliding-pill filter-pill"
              :class="{ ready: filterIndReady }"
              :style="filterIndStyle"
              aria-hidden="true"
            />
            <button
              v-for="tab in tabs"
              :key="tab.key"
              role="tab"
              :aria-selected="activeTab === tab.key"
              class="tab-btn"
              :class="{ active: activeTab === tab.key }"
              @click="activeTab = tab.key"
            >
              {{ tab.label }}
              <span class="tab-count tabular">{{ tab.count }}</span>
            </button>
          </div>
        </div>

        <div class="head-actions">
          <button class="btn btn-primary" @click="openNewProject">
            <Plus :size="16" :stroke-width="2" />
            新建论文
          </button>

          <button type="button" class="btn btn-secondary" aria-label="导入" data-tip="导入已有论文，或同时选择原稿和模板" :disabled="importing" @click="materialInput?.click()">
            <Upload :size="15" :stroke-width="1.75" />
            {{ importing ? '正在导入…' : firstPaper ? '导入已有论文' : '导入' }}
          </button>
          <input
            ref="materialInput"
            type="file"
            multiple :accept="materialTypes"
            hidden
            @change="chooseFiles($event,false)"
          />

          <button class="btn" :class="firstPaper?'btn-ghost':'btn-secondary'" aria-label="连接 AI" data-tip="连接我的论文库" @click="agentOpen = true">
            <Bot :size="15" :stroke-width="1.75" /> 连接 AI
          </button>

        </div>
      </div>

      <!-- 五态闭环：加载态（150ms 延迟 + 250ms 最短停留） / 错误态 / 初始空态 / 零结果空态 / 正常列表 -->
      <div v-if="!firstPaper" class="list-surface">
        <Transition name="tab-content" mode="out-in">
          <div v-if="showSkeleton" key="skeleton" class="state-box">
            <div v-for="i in 4" :key="i" class="skeleton-row">
              <div class="sk-line sk-w40 skeleton-shimmer" />
              <div class="sk-line sk-w20 skeleton-shimmer" />
            </div>
          </div>

          <div v-else-if="loadError && !projects.length" key="error" class="state-empty">
            <AlertCircle :size="44" :stroke-width="1.4" class="err-ic" />
            <div class="empty-heading">{{ loadError }}</div>
            <button class="btn btn-outline" @click="loadProjects">点击重试</button>
          </div>

          <div v-else-if="!loadedProjects" key="loading" class="state-box" aria-busy="true" aria-label="正在加载论文" />

          <div v-else-if="!filteredProjects.length" key="zero" class="state-empty">
            <SearchX :size="44" :stroke-width="1.4" class="empty-ic" />
            <div class="empty-heading">
              {{ keyword.trim() ? `没有找到包含「${keyword.trim()}」的论文` : '当前分类下暂无论文' }}
            </div>
            <button v-if="keyword.trim()" class="btn btn-outline btn-sm" @click="keyword = ''">
              清空搜索
            </button>
          </div>

          <TransitionGroup
            v-else
            key="list"
            name="list-row"
            :css="!keyword"
            tag="div"
            class="proj-list"
            :class="{ 'stagger-in': initialStagger && !keyword }"
          >
            <div
              v-for="(p, idx) in filteredProjects"
              :key="p.id"
              class="proj-row"
              :style="initialStagger ? { '--stagger-delay': `${Math.min(idx, 6) * 35}ms` } : undefined"
            >
              <RouterLink class="proj-open" :to="'/p/'+p.id">
                <div class="proj-icon">
                  <FileText :size="18" :stroke-width="1.75" />
                </div>

                <div class="proj-info">
                  <div class="proj-title-line">
                    <span class="proj-title truncate" :title="p.title">{{ listTitle(p) }}</span>
                    <span class="badge" v-if="hosted && p.role !== 'owner'">{{ p.role === 'editor' ? '协作' : '只读' }}</span>
                    <span class="badge" v-if="copyLabel(p)">{{ copyLabel(p) }}</span>
                  </div>
                  <div v-if="subtitle(p)" class="proj-desc truncate">{{ subtitle(p) }}</div>
                </div>

                <div class="proj-meta tabular">
                  <span class="meta-cell meta-time">{{ formatRelative(p.updated_at) }}</span>
                </div>
              </RouterLink>

              <div class="proj-actions">
                <button class="btn btn-ghost btn-sm duplicate" @click="duplicate(p)">
                  <Copy :size="15" :stroke-width="1.75" />创建副本
                </button>
                <button class="btn btn-ghost btn-icon" :data-tip="linkLabel" :aria-label="linkLabel" @click="copyProjectLink(p)">
                  <Link2 :size="15" :stroke-width="1.75" />
                </button>
                <a
                  class="btn btn-ghost btn-icon"
                  data-tip="导出当前工程（含全部资料，无成稿 PDF）"
                  aria-label="导出当前工程"
                  :href="`/api/projects/${p.id}/export-zip`"
                >
                  <FileArchive :size="15" :stroke-width="1.75" />
                </a>
                <button
                  v-if="p.role === 'owner'"
                  class="btn btn-ghost btn-icon"
                  :data-tip="p.is_archived ? '取消归档' : '归档论文'"
                  :aria-label="p.is_archived ? '取消归档' : '归档论文'"
                  @click="toggleArchive(p)"
                >
                  <Archive :size="15" :stroke-width="1.75" />
                </button>
                <button
                  v-if="p.role === 'owner'"
                  class="btn btn-ghost btn-icon act-danger"
                  data-tip="删除论文"
                  aria-label="删除论文"
                  @click="removeProject(p)"
                >
                  <Trash2 :size="15" :stroke-width="1.75" />
                </button>
              </div>
            </div>
          </TransitionGroup>
        </Transition>
      </div>
    </main>

    <footer class="dash-foot">
      <span>微光排印 · MatchTeX</span>
    </footer>

    <Transition name="fade">
      <div v-if="materials.length" class="modal-backdrop" @click.self="closeMaterials">
        <div class="modal-panel action-dialog" v-dialog-focus="closeMaterials" role="dialog" aria-modal="true" aria-labelledby="material-title">
          <div class="modal-header">
            <h2 id="material-title" class="modal-title">{{ projectsInSelection.length ? '打开论文' : '保存原始资料' }}</h2>
            <button class="btn btn-ghost btn-icon" aria-label="关闭" :disabled="importing" @click="closeMaterials"><X :size="18" /></button>
          </div>
          <div class="modal-body material-import">
            <div v-for="(file,i) in materials" :key="file.name" class="material-row">
              <label v-if="projectsInSelection.length>1 && isProjectFile(file)">
                <input type="radio" name="main" v-model="chosen" :value="file.name" /> {{ file.name }}
              </label>
              <span v-else>{{ file.name }}</span>
              <button class="btn btn-ghost btn-icon btn-sm" :disabled="importing" :aria-label="'移除 '+file.name" @click="reviewFiles(materials.filter((_,n)=>n!==i))"><X :size="14" /></button>
            </div>
            <input hidden ref="extraInput" type="file" multiple :accept="materialTypes" @change="chooseFiles($event,true)" />
            <button class="btn btn-tinted btn-sm" :disabled="importing" @click="extraInput?.click()"><Plus :size="14" />添加原稿、模板或要求</button>
            <p v-if="!chosen && projectsInSelection.length">选择要打开的主稿或工程。</p>
            <p v-else-if="/\.tex$/i.test(chosen)">同级源文件、图片和 PDF 一起导入工程。有子目录时请打包为 ZIP。</p>
            <p v-else-if="chosen">其余文件保存到「资料」中。</p>
            <p v-else-if="!chosen">保留原件，可请自己的 AI 迁入论文。</p>
          </div>
          <div class="modal-footer">
            <button v-if="projectsInSelection.length" class="btn btn-secondary" :disabled="importing" @click="openArchive()">仅作资料</button>
            <button v-else class="btn btn-secondary" :disabled="importing" @click="closeMaterials">取消</button>
            <button v-if="projectsInSelection.length" class="btn btn-primary" :disabled="importing || !chosen" @click="openArchive(materials.find(f=>f.name===chosen))">直接打开工程</button>
            <button v-else class="btn btn-primary" :disabled="importing" @click="openArchive()">保存到新论文</button>
          </div>
        </div>
      </div>
    </Transition>
    <NewProjectModal
      :open="newProjectOpen"
      :templates="templates"
      @close="newProjectOpen = false"
      @created="onProjectCreated"
    />

    <ActionDialog
      :open="!!pendingDelete"
      mode="confirm"
      title="永久删除论文"
      :description="pendingDelete ? `确定永久删除「${pendingDelete.title}」及其全部文件、编译产物与历史版本？此操作不可撤销。` : ''"
      confirm-text="永久删除"
      :danger="true"
      @cancel="pendingDelete = null"
      @confirm="executeDeleteProject"
    />

    <AgentConnect :open="agentOpen" :projects="projects" @close="agentOpen = false" />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  Activity,
  AlertCircle,
  Archive,
  Bot,
  Copy,
  FileArchive,
  FileText,
  Flame,
  Link2,
  LogOut,
  Moon,
  Plus,
  Search,
  SearchX,
  Sun,
  Trash2,
  Upload,
  X,
} from 'lucide-vue-next'
import { api, hosted } from '../api'
import { useSession } from '../composables/useSession'
import { useSlidingIndicator } from '../composables/useSlidingIndicator'
import { useToast } from '../composables/useToast'
import { isProjectDependency, materialTypes } from '../editor/materials'
import MatchLogo from '../components/MatchLogo.vue'
import AgentConnect from '../components/AgentConnect.vue'
import NewProjectModal from '../components/NewProjectModal.vue'
import ActionDialog from '../components/ActionDialog.vue'
import type { Project, TemplateMeta } from '../types'

const router = useRouter()
const { me, theme, loadMe, setTheme } = useSession()
const toast = useToast()

const projects = ref<Project[]>([])
const templates = ref<TemplateMeta[]>([])
const keyword = ref('')
const activeTab = ref<'all' | 'archived'>('all')
const showSkeleton = ref(false)
const loadedProjects = ref(false)
const initialStagger = ref(false)
const loadError = ref('')
const firstPaper = computed(() => loadedProjects.value && !projects.value.length && !loadError.value)
const agentOpen = ref(router.currentRoute.value.query.agent === '1')
const newProjectOpen = ref(false)
const mobileSearchOpen = ref(false)
const mobileSearch = ref<HTMLInputElement>()
watch(mobileSearchOpen, open => {
  if (open) mobileSearch.value?.focus({preventScroll:true})
}, {flush:'post'})
const importing = ref(false)
const materialInput = ref<HTMLInputElement | null>(null)
const pendingDelete = ref<Project | null>(null)

const themeSwitchEl = ref<HTMLElement | null>(null)
const filterTabsEl = ref<HTMLElement | null>(null)

const {
  indicatorStyle: themeIndStyle,
  indicatorReady: themeIndReady,
} = useSlidingIndicator(themeSwitchEl, theme, { mode: 'pill' })

const {
  indicatorStyle: filterIndStyle,
  indicatorReady: filterIndReady,
  refreshIndicator: refreshFilterIndicator,
} = useSlidingIndicator(filterTabsEl, activeTab, { mode: 'pill' })

watch(() => projects.value.length, () => refreshFilterIndicator())

const tabs = computed(() => {
  const active = projects.value.filter((p) => !p.is_archived)
  return [
    { key: 'all' as const, label: '全部', count: active.length },
    { key: 'archived' as const, label: '已归档', count: projects.value.filter((p) => p.is_archived).length },
  ]
})

const filteredProjects = computed(() => {
  const terms = keyword.value.normalize('NFKC').trim().toLowerCase().split(/\s+/).filter(Boolean)
  return projects.value.filter((p) => {
    if (activeTab.value === 'archived') {
      if (!p.is_archived) return false
    } else {
      if (p.is_archived) return false
    }
    if (!terms.length) return true
    const fields = [p.title, p.paper_title, p.translated_title, p.description].map(text =>
      text?.normalize('NFKC').toLowerCase().replace(/\s/g, ''))
    return terms.every(term => fields.some(text => text?.includes(term)))
  })
})

const linkLabel = hosted ? '复制论文链接' : '复制本机论文链接'
async function logout() {
  if (!hosted) return
  try {
    const { serverApi } = await import('../serverApi')
    await serverApi.logout()
    location.replace('/')
  } catch {
    toast.show('退出失败，请重试', { tone: 'danger' })
  }
}

function copyLabel(p:Project) {
  return p.title.match(/（(副本(?: \d+)?)）$/)?.[1]
}

function listTitle(p:Project) {
  const label=copyLabel(p)
  return label ? p.title.slice(0,-label.length-2) : p.title
}

function subtitle(p: Project) {
  const paper = p.paper_title !== listTitle(p) ? p.paper_title : ''
  return [paper, p.description === '从 ZIP 导入' ? '' : p.description].filter(Boolean).join(' · ')
}

function formatRelative(iso: string) {
  const diff = (Date.now() - new Date(iso).getTime()) / 1000
  if (diff < 60) return '刚刚'
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`
  const d = new Date(iso)
  return `${d.getMonth() + 1}-${String(d.getDate()).padStart(2, '0')}`
}

async function openNewProject() {
  if (!templates.value.length) {
    try {
      templates.value = await api.getTemplates()
    } catch {
      toast.show('未能加载模板，请稍后重试', { tone: 'warning' })
      return
    }
  }
  if (!templates.value.length) {
    toast.show('暂无可用模板，请联系管理员', { tone: 'warning' })
    return
  }
  newProjectOpen.value = true
}

async function loadProjects() {
  loadError.value = ''
  let skeletonShownAt = 0
  const timer = window.setTimeout(() => {
    if (!projects.value.length) {
      showSkeleton.value = true
      skeletonShownAt = Date.now()
    }
  }, 150)
  try {
    await loadMe()
    api.getTemplates().then((list) => (templates.value = list)).catch(() => {})
    const data = await api.listProjects()
    if (skeletonShownAt > 0) {
      const elapsed = Date.now() - skeletonShownAt
      if (elapsed < 250) {
        await new Promise((r) => window.setTimeout(r, 250 - elapsed))
      }
    }
    const wasEmpty = projects.value.length === 0
    projects.value = data
    loadedProjects.value = true
    if (wasEmpty && data.length > 0) {
      initialStagger.value = true
      window.setTimeout(() => {
        initialStagger.value = false
      }, 520)
    }
    refreshFilterIndicator()
  } catch {
    loadError.value = '加载论文失败，请检查网络后重试'
  } finally {
    window.clearTimeout(timer)
    showSkeleton.value = false
  }
}

function openProject(id: string) {
  router.push(`/p/${id}`)
}

function onProjectCreated(p: Project, connect=false) {
  newProjectOpen.value = false
  projects.value.unshift(p)
  if (connect) router.push('/p/'+p.id+'?agent=template')
  else openProject(p.id)
}


const materials=ref<File[]>([])
const chosen=ref('')
const extraInput=ref<HTMLInputElement>()
const isProjectFile=(file:File)=>/\.(zip|tex)$/i.test(file.name)
const projectsInSelection=computed(()=>materials.value.filter(isProjectFile))
function closeMaterials() {
  if (!importing.value) materials.value=[]
}
async function openArchive(entry?:File) {
  if (importing.value) return
  importing.value=true
  try {
    const tex=entry && /\.tex$/i.test(entry.name)
    const attachments=materials.value.filter(f=>f!==entry && !(tex && isProjectDependency(f)))
    const title=(entry || (attachments.length===1 ? attachments[0] : undefined))?.name?.replace(/\.[^.]+$/,'').slice(0,100) || '未命名论文'
    let file=entry
    let mainFile:string | undefined
    if (!file || tex) {
      const {zipSync,strToU8}=await import('fflate')
      const name=file?.name.replace(/\.tex$/i,'.tex') || 'main.tex'
      const content=file ? new Uint8Array(await file.arrayBuffer()) : strToU8((await import('../../../templates/blank-zh/main.tex?raw')).default)
      const sources:Record<string,Uint8Array>={[name]:content}
      if (tex) {
        mainFile=name
        for (const item of materials.value) {
          if (item!==entry && isProjectDependency(item)) sources[item.name]=new Uint8Array(await item.arrayBuffer())
        }
      }
      file=new File([zipSync(sources,{level:0}).slice().buffer],'paper.zip')
    }
    const project=await api.importProjectZip(file,title,attachments,mainFile)
    materials.value=[]
    onProjectCreated(project)
  } catch(e) {
    toast.show((e as Error).message,{tone:'danger'})
  } finally { importing.value=false }
}
async function chooseFiles(ev:Event,append:boolean) {
  const input=ev.target as HTMLInputElement
  const files=Array.from(input.files || [])
  input.value=''
  if (!files.length || importing.value) return
  const file=files[0]
  if (!append && files.length===1 && isProjectFile(file)) return openArchive(file)
  const next=append ? [...materials.value] : []
  for (const item of files) {
    if (next.some(f=>f.name.normalize().toLowerCase()===item.name.normalize().toLowerCase())) toast.show('已附上同名文件，请移除后再添加')
    else next.push(item)
  }
  await reviewFiles(next)
}
function reviewFiles(next:File[]) {
  materials.value=next
  const projects=projectsInSelection.value
  chosen.value=projects.length===1 ? projects[0].name : ''
}

async function copyProjectLink(p: Project) {
  const url = `${window.location.origin}/p/${encodeURIComponent(p.id)}`
  try {
    await navigator.clipboard.writeText(url)
    toast.show('已' + linkLabel, { tone: 'success' })
  } catch {
    toast.show('复制失败，请进入项目后复制地址栏链接')
  }
}

async function duplicate(p: Project) {
  try {
    const copy = await api.duplicateProject(p.id)
    projects.value.unshift(copy)
    toast.show('已创建项目副本', { tone: 'success' })
  } catch (e: any) {
    toast.show(e?.message || '复制失败', { tone: 'danger' })
  }
}

async function toggleArchive(p: Project) {
  const next = !p.is_archived
  p.is_archived = next
  try {
    await api.updateProject(p.id, { is_archived: next })
    toast.show(next ? '已归档论文' : '已取消归档', {
      actionLabel: '撤销',
      onAction: () => toggleArchive(p),
    })
  } catch (e: any) {
    p.is_archived = !next
    toast.show(e?.message || '操作失败', { tone: 'danger' })
  }
}

function removeProject(p: Project) {
  pendingDelete.value = p
}

async function executeDeleteProject() {
  const p = pendingDelete.value
  pendingDelete.value = null
  if (!p) return
  try {
    await api.deleteProject(p.id)
    projects.value = projects.value.filter((x) => x.id !== p.id)
    toast.show('项目已删除')
  } catch (e: any) {
    toast.show(e?.message || '删除失败', { tone: 'danger' })
  }
}

// A local agent can create a document while this tab is in the background.
async function refreshOnReturn() {
  if (loadedProjects.value) {
    try {
      projects.value = await api.listProjects()
    } catch {
      // Keep the current list available on an intermittent connection.
    }
  }
}
onMounted(() => {
  document.title = '我的论文 · 微光排印'
  loadProjects()
  window.addEventListener('focus', refreshOnReturn)
})
onBeforeUnmount(() => window.removeEventListener('focus', refreshOnReturn))
</script>

<style scoped>
.account-name { max-width: min(120px, 20vw) }
.material-import p { margin:16px 0 0; color:var(--text-secondary); line-height:1.65; font-size:14px; }
.material-row { display:flex; align-items:center; justify-content:space-between; gap:12px; margin-bottom:10px; overflow-wrap:anywhere; font-size:14px; }
.material-row button { flex:none; }

.dash-page {
  min-height: 100%;
  display: flex;
  flex-direction: column;
}

.topbar {
  position: sticky;
  top: 0;
  z-index: 20;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-hairline);
}

.topbar-inner {
  max-width: 1120px;
  margin: 0 auto;
  min-height: 52px;
  padding: 6px 20px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.brand-area {
  display: flex;
  align-items: center;
  gap: 9px;
}

.brand-name {
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.brand-sub {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-tertiary);
}

.topbar-right {
  display: flex;
  align-items: center;
  gap: 10px;
}

.search-wrap {
  position: relative;
  width: 210px;
}

.search-ic {
  position: absolute;
  left: 10px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--text-secondary);
  pointer-events: none;
}

.search-input {
  width: 100%;
  min-height: 32px;
  padding: 5px 28px 5px 30px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-subtle);
  color: var(--text-primary);
  font-size: 13px;
  transition:
    background-color var(--dur-fast) var(--ease-out),
    border-color var(--dur-fast) var(--ease-out),
    box-shadow var(--dur-fast) var(--ease-out);
}

.search-clear {
  position: absolute;
  right: 5px;
  top: 50%;
  transform: translateY(-50%);
  width: 20px;
  height: 20px;
  border: none;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-secondary);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: background-color var(--dur-instant) var(--ease-out), color var(--dur-instant) var(--ease-out);
}

.search-clear:hover {
  background: var(--bg-pressed);
  color: var(--text-primary);
}

.search-input::placeholder {
  color: var(--text-on-subtle);
}

.search-input:focus {
  outline: none;
  background: var(--bg-surface);
  border-color: var(--brand-text);
  box-shadow: 0 0 0 1px var(--brand-text);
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
  width: 28px;
  height: 26px;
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

.dash-main {
  flex: 1;
  width: 100%;
  max-width: 1120px;
  margin: 0 auto;
  padding: 24px 20px 32px;
}

.dash-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 16px;
  flex-wrap: wrap;
}

.dash-head.welcome {
  margin: clamp(36px, 14vh, 170px) auto;
  align-items: center;
  flex-direction: column;
  gap: 22px;
}
.welcome::before {
  content: '';
  display: block;
  width: 84px;
  height: 108px;
  border: 1px solid var(--border-hairline);
  border-radius: 5px;
  background:
    linear-gradient(var(--brand-fill) 0 0) center 22% / 44% 4px,
    linear-gradient(var(--border-strong) 0 0) center 32% / 23% 2px,
    repeating-linear-gradient(var(--border-strong) 0 2px, transparent 2px 7px) center 69% / 68% 40px,
    var(--bg-surface);
  background-repeat: no-repeat;
  box-shadow: 0 3px 10px var(--border-hairline), 6px 5px var(--bg-surface), 6px 5px 0 1px var(--border-strong);
  transform: rotate(-6deg);
}
.welcome .dash-title {font-size:clamp(22px, 3vw, 28px);font-weight:600}
.welcome .head-actions {justify-content:center;gap:10px}
@media (max-width: 560px) {
  .welcome .head-actions {width:min(100%,280px);flex-direction:column;align-items:stretch}
}
.dash-title {
  margin: 0 0 4px;
  font-size: 20px;
  font-weight: 600;
  color: var(--text-primary);
}

.dash-sub {
  margin: 0 0 10px;
  font-size: 13px;
  color: var(--text-secondary);
}

.mobile-search-collapse,
.mobile-search-btn {
  display: none;
}

.mobile-search-bar {
  position: relative;
  margin-bottom: 14px;
}

.filter-tabs {
  display: inline-flex;
  gap: 4px;
}

.filter-pill {
  border-radius: var(--radius-sm);
  background: var(--brand-soft);
}

.tab-btn {
  position: relative;
  z-index: 1;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-secondary);
  font-size: 13.5px;
  font-weight: 500;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: color var(--dur-fast) var(--ease-out), background-color var(--dur-instant) var(--ease-out);
}

.tab-btn:hover:not(.active) {
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.tab-btn.active {
  color: var(--brand-text);
  font-weight: 600;
}

.tab-count {
  font-size: 12px;
  opacity: 0.8;
}

.head-actions {
  flex-wrap: wrap;
  display: flex;
  align-items: center;
  gap: 8px;
}

.upload-label {
  position: relative;
  overflow: hidden;
}

.sr-input {
  position: absolute;
  inset: 0;
  opacity: 0;
  cursor: pointer;
}

/* 通栏单层列表容器（禁卡片套娃） */
.list-surface {
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
}

.proj-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 58px;
  padding: 0 16px;
  border-bottom: 1px solid var(--border-hairline);
  -webkit-tap-highlight-color: transparent;
  transition: background-color var(--dur-instant) var(--ease-out);
}

.proj-list.stagger-in .proj-row {
  animation: row-stagger-in var(--dur-page) var(--ease-out) both;
  animation-delay: var(--stagger-delay, 0ms);
}

@keyframes row-stagger-in {
  from {
    opacity: 0;
    transform: translate3d(0, 10px, 0);
  }
  to {
    opacity: 1;
    transform: translate3d(0, 0, 0);
  }
}

.proj-row:last-child {
  border-bottom: none;
}

.proj-row:hover {
  background: var(--bg-subtle);
}

.proj-row:active {
  background: var(--bg-pressed);
}

.proj-open {
  display:flex;
  gap:12px;
  align-items:center;
  flex:1;
  min-width:0;
  padding-block:12px;
  color:inherit;
  text-decoration:none;
}

.proj-open:focus-visible {
  outline: 2px solid var(--brand-text);
  outline-offset: -2px;
  background: var(--bg-subtle);
}

.proj-icon {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-sm);
  background: var(--brand-soft);
  color: var(--brand-text);
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.proj-info {
  flex: 1;
  min-width: 0;
}

.proj-title-line {
  display: flex;
  align-items: center;
  gap: 8px;
}

.proj-title {
  font-size: 15px;
  font-weight: 500;
  color: var(--text-primary);
}

.proj-desc {
  margin-top: 2px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.proj-meta {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 12px;
  font-size: 12.5px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.meta-cell {
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
  white-space: nowrap;
}

.meta-time {
  text-align: right;
}

.proj-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 2px;
  flex-shrink: 0;
}
.proj-actions .duplicate {color:var(--text-secondary);font-size:13px}
@media (hover:hover) and (min-width:769px) {
  .proj-actions .btn-icon { transition:opacity var(--dur-press); }
  .proj-row:not(:hover,:focus-within) .proj-actions .btn-icon {opacity:0}
}

.act-danger:hover {
  color: var(--danger-text);
  background: var(--danger-soft);
}

.state-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 64px 20px;
  text-align: center;
}

.empty-ic {
  color: var(--text-tertiary);
}

.err-ic {
  color: var(--danger-text);
}

.empty-heading {
  font-size: 14.5px;
  font-weight: 500;
  color: var(--text-secondary);
}

.state-box {
  padding: 12px 16px;
}

.skeleton-row {
  display: flex;
  justify-content: space-between;
  padding: 16px 0;
  border-bottom: 1px solid var(--border-hairline);
}

.sk-line {
  height: 14px;
  border-radius: 4px;
  background: var(--bg-subtle);
}

.sk-w40 { width: 38%; }
.sk-w20 { width: 18%; }

.dash-foot {
  max-width: 1120px;
  width: 100%;
  margin: 0 auto;
  padding: 14px 20px 22px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  color: var(--text-tertiary);
}

@media (max-width: 1024px) {
  .search-wrap {
    width: 160px;
  }
  .brand-sub {
    display: none;
  }
}

@media (max-width: 820px) {
  .search-wrap {
    display: none;
  }
  .mobile-search-collapse { display: grid; }
  .mobile-search-btn {
    display: inline-flex;
  }
}

@media (max-width: 600px) {
  .topbar-inner { padding-inline: 12px; gap: 6px; }
  .topbar-right { gap: 3px; }
  .topbar-right > a { padding-inline: 6px; }
  .topbar-right > a span { display: none; }
  .brand-name { white-space: nowrap; }
  .dash-main { padding-inline: 12px; }
  .proj-row { flex-wrap: wrap; row-gap: 0; padding-bottom:8px; }
  .proj-actions { flex-basis: 100%; }
  .proj-meta { font-size:12px;gap:0 }
  .proj-open {padding-bottom:4px}
}
@media (max-width: 360px) {
  .brand-name { display: none; }
  .head-actions { gap: 4px; }
  .head-actions .btn { padding-inline: 8px; }
}
</style>
