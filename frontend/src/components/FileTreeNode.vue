<template>
  <div
    class="tree-item-wrap"
    :class="{ 'is-folder-drop': isFolderDropTarget }"
    @dragover="onWrapDragOver"
    @drop="onWrapDrop"
  >
    <div
      class="tree-row"
      :class="{
        active: node.path === activePath,
        'is-dir': node.kind === 'dir',
        'is-dragging': draggingPath === node.path,
        'is-drop-target': isFolderDropTarget,
      }"
      :style="{ paddingLeft: `${6 + depth * 14}px` }"
      :draggable="canEdit"
      tabindex="0"
      role="treeitem"
      :aria-selected="node.path === activePath"
      :aria-expanded="node.kind === 'dir' ? expanded : undefined"
      @click="onClick"
      @keydown.enter.self.prevent="onClick"
      @keydown.space.self.prevent="onClick"
      @dragstart="onDragStart"
      @dragend="onDragEnd"
    >
      <span class="active-bar" :class="{ visible: node.path === activePath }" aria-hidden="true" />

      <ChevronRight
        v-if="node.kind === 'dir'"
        :size="14"
        :stroke-width="1.75"
        class="caret"
        :class="{ open: expanded }"
      />
      <span v-else class="caret-spacer" aria-hidden="true" />
      <Folder v-if="node.kind === 'dir' && !expanded" :size="15" :stroke-width="1.75" class="ic-muted" />
      <FolderOpen v-else-if="node.kind === 'dir' && expanded" :size="15" :stroke-width="1.75" class="ic-brand" />
      <ImageIcon v-else-if="node.is_image" :size="15" :stroke-width="1.75" class="ic-muted" />
      <FileCode2 v-else-if="node.name.endsWith('.tex') || node.name.endsWith('.cls') || node.name.endsWith('.sty')" :size="15" :stroke-width="1.75" class="ic-brand" />
      <FileText v-else :size="15" :stroke-width="1.75" class="ic-muted" />

      <span class="tree-name truncate">{{ node.name }}</span>

      <span v-if="node.path === mainFile" class="main-dot" data-tip="编译主文件">主</span>

      <div v-if="canEdit" class="row-actions" @click.stop>
        <button
          v-if="node.kind === 'file' && node.name.endsWith('.tex') && node.path !== mainFile"
          class="act-btn"
          data-tip="设为主文件"
          aria-label="设为主文件"
          @click="$emit('set-main', node.path)"
        >
          <Flag :size="13" :stroke-width="1.8" />
        </button>
        <button class="act-btn" data-tip="重命名" aria-label="重命名" @click="$emit('rename', node)">
          <Pencil :size="13" :stroke-width="1.8" />
        </button>
        <button class="act-btn act-danger" data-tip="删除" aria-label="删除" @click="$emit('delete', node)">
          <Trash2 :size="13" :stroke-width="1.8" />
        </button>
      </div>
    </div>

    <div
      v-if="node.kind === 'dir' && node.children?.length"
      class="collapsible"
      :data-open="expanded"
    >
      <div class="collapsible-inner">
        <FileTreeNode
          v-for="child in node.children"
          :key="child.path"
          :node="child"
          :depth="depth + 1"
          :active-path="activePath"
          :main-file="mainFile"
          :can-edit="canEdit"
          :dragging-path="draggingPath"
          :drop-target-dir="dropTargetDir"
          @select="$emit('select', $event)"
          @rename="$emit('rename', $event)"
          @delete="$emit('delete', $event)"
          @set-main="$emit('set-main', $event)"
          @drag-start-node="$emit('drag-start-node', $event)"
          @drag-end-node="$emit('drag-end-node')"
          @hover-drop-dir="$emit('hover-drop-dir', $event)"
          @move-node="$emit('move-node', $event)"
          @drop-external-files="$emit('drop-external-files', $event)"
        />
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  ChevronRight,
  FileCode2,
  FileText,
  Flag,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  Pencil,
  Trash2,
} from 'lucide-vue-next'
import type { FileNode } from '../types'

const DND_MIME = 'application/x-matchtex-path'

const props = defineProps<{
  node: FileNode
  depth: number
  activePath: string
  mainFile: string
  canEdit: boolean
  draggingPath?: string
  dropTargetDir?: string | null
}>()

const emit = defineEmits<{
  (e: 'select', node: FileNode): void
  (e: 'rename', node: FileNode): void
  (e: 'delete', node: FileNode): void
  (e: 'set-main', path: string): void
  (e: 'drag-start-node', path: string): void
  (e: 'drag-end-node'): void
  (e: 'hover-drop-dir', dir: string | null): void
  (e: 'move-node', payload: { srcPath: string; targetDir: string }): void
  (e: 'drop-external-files', payload: { files: File[]; targetDir: string }): void
}>()

const expanded = ref(true)
let autoExpandTimer: number | null = null

const isFolderDropTarget = computed(
  () => props.node.kind === 'dir' && props.dropTargetDir === props.node.path
)

function parentDirOf(path: string): string {
  const idx = path.lastIndexOf('/')
  return idx === -1 ? '' : path.slice(0, idx)
}

function canAcceptDraggedNode(srcPath: string): boolean {
  if (!srcPath || props.node.kind !== 'dir') return false
  const targetDir = props.node.path
  if (srcPath === targetDir) return false
  if (targetDir.startsWith(`${srcPath}/`)) return false
  if (parentDirOf(srcPath) === targetDir) return false
  return true
}

function isExternalFileDrag(ev: DragEvent): boolean {
  const types = ev.dataTransfer?.types
  if (!types) return false
  return Array.from(types).includes('Files') && !props.draggingPath
}

function onDragStart(ev: DragEvent) {
  if (!props.canEdit || !ev.dataTransfer) return
  ev.dataTransfer.effectAllowed = 'move'
  ev.dataTransfer.setData(DND_MIME, props.node.path)
  ev.dataTransfer.setData('text/plain', props.node.path)
  emit('drag-start-node', props.node.path)
}

function onDragEnd() {
  emit('drag-end-node')
}

function onWrapDragOver(ev: DragEvent) {
  if (!props.canEdit || props.node.kind !== 'dir') return
  const ext = isExternalFileDrag(ev)
  if (!ext && props.draggingPath && (props.draggingPath === props.node.path || parentDirOf(props.draggingPath) === props.node.path || props.node.path.startsWith(`${props.draggingPath}/`))) {
    ev.stopPropagation()
    emit('hover-drop-dir', null)
    return
  }
  const internalOk = !!props.draggingPath && canAcceptDraggedNode(props.draggingPath)
  if (!ext && !internalOk) return
  ev.preventDefault()
  ev.stopPropagation()
  if (ev.dataTransfer) {
    ev.dataTransfer.dropEffect = ext ? 'copy' : 'move'
  }
  emit('hover-drop-dir', props.node.path)
}

function onWrapDrop(ev: DragEvent) {
  if (!props.canEdit || props.node.kind !== 'dir') return
  const dt = ev.dataTransfer
  if (!dt) return

  const srcPath = dt.getData(DND_MIME) || props.draggingPath || ''
  if (srcPath) {
    if (!canAcceptDraggedNode(srcPath)) return
    ev.preventDefault()
    ev.stopPropagation()
    expanded.value = true
    emit('move-node', { srcPath, targetDir: props.node.path })
    emit('drag-end-node')
    return
  }

  const files = dt.files ? Array.from(dt.files) : []
  if (files.length) {
    ev.preventDefault()
    ev.stopPropagation()
    expanded.value = true
    emit('drop-external-files', { files, targetDir: props.node.path })
    emit('drag-end-node')
  }
}

watch(isFolderDropTarget, (targeted) => {
  if (autoExpandTimer) {
    window.clearTimeout(autoExpandTimer)
    autoExpandTimer = null
  }
  if (targeted && props.node.kind === 'dir' && !expanded.value) {
    autoExpandTimer = window.setTimeout(() => {
      expanded.value = true
    }, 400)
  }
})

onBeforeUnmount(() => {
  if (autoExpandTimer) window.clearTimeout(autoExpandTimer)
})

function onClick() {
  if (props.node.kind === 'dir') {
    expanded.value = !expanded.value
  } else {
    emit('select', props.node)
  }
}
</script>

<style scoped>
.tree-item-wrap.is-folder-drop {
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--brand-soft) 45%, transparent);
}

.tree-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 30px;
  padding: 4px 8px 4px 10px;
  cursor: pointer;
  color: var(--text-primary);
  font-size: 13px;
  user-select: none;
  border-radius: var(--radius-xs);
  margin: 1px 6px;
  -webkit-tap-highlight-color: transparent;
  transition:
    background-color var(--dur-instant) var(--ease-out),
    color var(--dur-instant) var(--ease-out),
    opacity var(--dur-instant) var(--ease-out);
}

.tree-row.is-dragging {
  opacity: 0.45;
}

.tree-row.is-drop-target {
  background: var(--brand-soft);
  color: var(--brand-text);
  outline: 1.5px dashed var(--brand-fill);
  outline-offset: -1.5px;
}

.tree-row:hover {
  background: var(--bg-subtle);
}

.tree-row:active {
  background: var(--bg-pressed);
}

.tree-row.active {
  background: var(--brand-soft);
  color: var(--brand-text);
  font-weight: 500;
}

.active-bar {
  position: absolute;
  left: 0;
  top: 5px;
  bottom: 5px;
  width: 2.5px;
  border-radius: 2px;
  background: var(--brand-text);
  opacity: 0;
  transform: scaleY(0.25);
  transition:
    transform var(--dur-fast) var(--ease-out),
    opacity var(--dur-fast) var(--ease-out);
}

.active-bar.visible {
  opacity: 1;
  transform: scaleY(1);
}

.caret {
  color: var(--text-tertiary);
  transition: transform var(--dur-normal) var(--ease-in-out);
  flex-shrink: 0;
}

.caret-spacer {
  width: 14px;
  flex-shrink: 0;
}

.caret.open {
  transform: rotate(90deg);
}

.ic-brand {
  color: var(--brand-text);
  flex-shrink: 0;
}

.ic-muted {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.tree-name {
  flex: 1;
  min-width: 0;
}

.main-dot {
  flex-shrink: 0;
  padding: 1px 6px;
  border-radius: var(--radius-xs);
  background: var(--brand-fill);
  color: var(--on-brand);
  font-size: 10.5px;
  font-weight: 600;
}

.row-actions {
  display: none;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.tree-row:hover .row-actions,
.tree-row:focus-within .row-actions {
  display: inline-flex;
}

.act-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  transition:
    background-color var(--dur-instant) var(--ease-out),
    color var(--dur-instant) var(--ease-out),
    transform var(--dur-instant) var(--ease-out);
}

.act-btn:active {
  transform: scale(0.92);
}

.act-btn:hover {
  background: var(--bg-pressed);
  color: var(--text-primary);
}

.act-btn.act-danger:hover {
  background: var(--danger-soft);
  color: var(--danger-text);
}
</style>
