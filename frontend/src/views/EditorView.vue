<template>
  <div class="ide-root">
    <!-- 顶栏 -->
    <header class="ide-topbar">
      <div class="top-left">
        <button class="btn btn-ghost btn-icon" data-tip="返回我的论文" aria-label="返回我的论文" @click="router.push('/')">
          <ArrowLeft :size="17" :stroke-width="1.75" />
        </button>

        <MatchLogo class="editor-logo" :size="20" :boxed="false" :compiling="isCompiling" />

        <button class="paper-name truncate" :disabled="!canEdit" :data-tip="canEdit ? '修改项目名称' : undefined"
          @click="settingsOpen = true">{{ paperName || (accessError ? '无权访问' : '加载中…') }}</button>

        <span v-if="project && !canEdit" class="badge">只读权限</span>

        <div v-if="uniquePeers.length > 1" class="peer-stack">
          <span
            v-for="peer in uniquePeers.slice(0, 4)"
            :key="peer.user_id"
            class="peer-dot"
            :data-tip="`${peer.display_name} · ${peer.file_path}`"
          >
            {{ peer.display_name.slice(0, 1).toUpperCase() }}
          </span>
        </div>
      </div>

      <div class="top-right">
        <button
          v-if="project && (!writing || notes.length || deliveryNote || logsOpen)"
          class="btn btn-ghost btn-sm"
          :class="{ 'btn-tinted': logsOpen, 'has-notice':writing && deliveryNote }"
          :data-tip="writing ? '查看排版问题' : '查看编译日志'"
          :aria-label="writing ? '排版检查' : '编译日志'"
          @click="setLogs(!logsOpen)"
        >
          <AlertTriangle v-if="writing" :size="15" :stroke-width="1.75" />
          <Terminal v-else :size="15" :stroke-width="1.75" />
          <span class="top-label">{{ writing ? '检查' : '日志' }}</span>
          <span v-if="latestJob?.error_count" class="count-pill err tabular">
            {{ latestJob.error_count }}
          </span>
          <span v-else-if="notes.length" class="count-pill warn tabular">
            {{ notes.length }}
          </span>
        </button>

        <button v-if="hosted && project?.role === 'owner'" class="btn btn-ghost btn-sm btn-compact"
          aria-label="协作者" data-tip="协作者" @click="membersOpen = true">
          <Users :size="16" :stroke-width="1.75" />
          <span class="top-label">协作者</span>
        </button>
        <button
          v-if="me && project"
          class="btn btn-ghost btn-sm btn-compact"
          data-tip="历史版本"
          aria-label="历史版本"
          @click="snapshotOpen = true"
        >
          <History :size="16" :stroke-width="1.75" />
          <span class="top-label">历史</span>
        </button>

        <button
          v-if="project"
          class="btn btn-ghost btn-sm btn-compact"
          data-tip="项目设置"
          aria-label="项目设置"
          @click="settingsOpen = true"
        >
          <Settings :size="15" :stroke-width="1.75" />
        </button>

        <button
          v-if="me && project"
          ref="agentButton" class="btn connect-agent" aria-label="让 AI 帮我改"
          aria-haspopup="dialog" :aria-expanded="!!agentAnchor && agentAnchor === agentButton"
          @mousedown.prevent @click="toggleAgent(agentButton)"
        >
          <span class="ai-clue" aria-hidden="true">
            <span class="ai-words"><span>找不到功能？<br>想调整排版？<br>找不到功能？</span></span>
            <svg width="35" height="22" viewBox="0 0 35 22" aria-hidden="true">
              <path d="M1.2 12.5C7.6 14.2 17.8 10.2 16.6 5.8C15.7 2.5 9.6 5 10.9 10.6C12.5 17.4 23.9 15.9 32.0 8.3M25 8.2Q29.9 8.3 32.6 7.5Q31.5 10.4 30.7 14.2" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/>
            </svg>
          </span>
          <span class="ai-cta" :class="{ 'agent-hint': agentFromSelection }"><Bot :size="17" :stroke-width="1.75" />让 AI 帮我改</span>
        </button>

        <span v-if="project" class="tools-divider"></span>
        <div v-if="canEdit" class="compile-group">
          <button
            class="btn btn-sm" :class="writing?'btn-ghost':'btn-primary'" :aria-label="compileBtnLabel"
            :disabled="waitingForSync || isCompiling || submitting"
            :data-tip="writing ? compileShortcutTip.replace('编译文档', '更新 PDF') : compileShortcutTip"
            @click="triggerCompile(false)"
          >
            <Loader2 v-if="isCompiling || submitting" :size="14" :stroke-width="2" class="spin" />
            <RefreshCw v-else-if="writing" :size="14" />
            <Play v-else :size="14" :stroke-width="2" />
            <span :class="{ 'top-label':writing }">{{ compileBtnLabel }}</span>
          </button>
          <button
            v-if="isCompiling"
            class="btn btn-danger-soft btn-sm"
             :data-tip="writing ? '取消排版' : '取消当前编译'"
            :aria-label="writing ? '取消排版' : '取消编译'"
            @click="cancelCompile"
          >
            <Square :size="12" :stroke-width="2.2" />
          </button>
        </div>

        <a
          v-if="downloadId"
          class="btn btn-sm pdf-download" :class="edition?.current && !deliveryNote && !pending ? 'btn-primary':'btn-outline'"
          :href="edition?.current && !deliveryNote && !pending ? pdfDownloadUrl : undefined"
          role="link" tabindex="0" @click.prevent="downloadChecked()" @keydown.enter.prevent="downloadChecked()"
          :data-tip="deliveryNote || (edition?.current === false ? '下载这份 PDF（不含后续修改）' : '下载 PDF')"
          :aria-label="edition?.current == null ? '核对 PDF 版本' : edition?.current === false ? '下载上一版 PDF' : '下载 PDF'"
        >
          <Download :size="14" :stroke-width="1.75" />
          <span v-if="edition?.current == null">核对 PDF</span>
          <span v-else-if="!edition.current">上一版 PDF</span>
          <span v-else-if="deliveryNote">检查 PDF</span>
          <span v-else><span class="full-label">下载 </span>PDF</span>
        </a>
        <button v-if="project" class="btn btn-ghost btn-sm btn-compact focus-mode"
          :aria-label="focused?'显示 PDF 预览':'收起 PDF 预览'" :data-tip="focused?'显示 PDF 预览':'收起 PDF 预览'" @click="focused=!focused">
          <PanelRightClose :size="16" :class="{reopen:focused}"/><span>{{ focused?'显示预览':'收起预览' }}</span>
        </button>
      </div>
    </header>

    <div v-if="deliveryNote" class="proof-note" role="status">
      <span>{{ deliveryNote }}</span>
      <button v-if="writing && glyphs[0]?.character" class="btn btn-ghost btn-sm"
        @click="findGlyph(glyphs[0].character)">查找「{{ glyphs[0].character }}」</button>
      <button v-for="check in pageChecks" :key="check.action" class="btn btn-ghost btn-sm" @click="check.run()">{{ check.action }}</button>
      <button v-if="edition?.risks?.length" class="btn btn-ghost btn-sm" @click="mobilePane='editor';setLogs(true);logTab='parsed'">查看问题</button>
    </div>
    <div v-if="canEdit && proposal" class="proof-note" role="status">
      <Bot :size="15" />
      <span>AI 发来了修改稿，原稿未变</span>
      <a class="btn btn-primary btn-sm" :href="'/p/' + projectId + '/review/' + proposal" target="_blank" rel="noopener">查看修改稿</a>
      <button class="btn btn-ghost btn-icon" aria-label="忽略本次修改" @click="ignoredProof = proposal"><X :size="14" /></button>
    </div>

    <div v-else-if="initialDraft && materials.length && canEdit" class="proof-note" role="status">
      <span>已保存 {{ materials.length }} 份资料，{{ aiLinked ? '可在 AI 对话中提出排版要求' : '连接 AI 后可请它整理原稿' }}。</span>
    </div>

    <!-- 窄屏视图切换栏（仅 <= 768px 展示，底部滑线平滑平移） -->
    <div v-if="!accessError" ref="mobilePaneBarEl" class="mobile-pane-bar sliding-track" role="tablist" aria-label="切换工作区面板">
      <span
        class="sliding-underline"
        :class="{ ready: mobileIndReady }"
        :style="mobileIndStyle"
        aria-hidden="true"
      />
      <button
        type="button"
        role="tab"
        :aria-selected="mobilePane === 'files'"
        class="mobile-pane-btn"
        :class="{ active: mobilePane === 'files' }"
        @click="mobilePane = 'files'"
      >
        {{ writing && sideTab==='outline' ? '大纲' : '文件' }}
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="mobilePane === 'editor'"
        class="mobile-pane-btn"
        :class="{ active: mobilePane === 'editor' }"
        @click="mobilePane = 'editor'"
      >
        {{ writing ? '写作' : '源码' }}
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="mobilePane === 'pdf'"
        class="mobile-pane-btn"
        :class="{ active: mobilePane === 'pdf' }"
        @click="mobilePane = 'pdf'"
      >
        PDF 预览
      </button>
    </div>

    <!-- 无权限 / 加载失败界面 -->
    <div v-if="accessError" class="access-error-wrap">
      <div class="access-error-card">
        <Lock :size="38" :stroke-width="1.5" class="access-error-ic" />
        <h2 class="access-error-title">无法访问该项目</h2>
        <p class="access-error-desc">{{ accessError }}</p>
        <button class="btn btn-primary btn-sm" @click="router.push('/')">返回我的论文</button>
      </div>
    </div>

    <!-- 三栏工作区 -->
    <div v-else class="ide-body" :class="{focused}" :data-mobile-pane="mobilePane">
      <!-- 左栏：文件树 / 大纲 -->
      <aside
        v-show="sidebarOpen"
        class="ide-sidebar"
        :style="{ width: `${sidebarWidth}px` }"
      >
        <div ref="sideTabsEl" class="side-tabs sliding-track" role="tablist">
          <span
            class="sliding-underline"
            :class="{ ready: sideIndReady }"
            :style="sideIndStyle"
            aria-hidden="true"
          />
          <button
            role="tab"
            :aria-selected="sideTab === 'files'"
            class="side-tab"
            :class="{ active: sideTab === 'files' }"
            @click="sideTab = 'files'"
          >
            文件
          </button>
          <button
            role="tab"
            :aria-selected="sideTab === 'outline'"
            class="side-tab"
            :class="{ active: sideTab === 'outline' }"
            @click="sideTab = 'outline'"
          >
            大纲
          </button>
        </div>

        <label v-if="writing && sideTab==='outline'" class="find-prose">
          <Search :size="14" />
          <input ref="searchInput" type="search" aria-label="查找文稿" placeholder="查找文稿" v-model="query" @input="glyphSearch=false"
            @keydown.esc="closeFind"
            @keydown.enter="stepHit" />
        </label>
        <Transition name="tab-content" mode="out-in">
          <div v-if="sideTab === 'files'" key="files" class="side-pane-body">
            <div v-if="canEdit" class="side-toolbar">
              <button type="button" class="btn btn-ghost btn-icon" data-tip="新建文件" aria-label="新建文件" @click="promptCreate('file')">
                <FilePlus :size="15" :stroke-width="1.75" />
              </button>
              <button type="button" class="btn btn-ghost btn-icon" data-tip="新建文件夹" aria-label="新建文件夹" @click="promptCreate('dir')">
                <FolderPlus :size="15" :stroke-width="1.75" />
              </button>
              <button type="button" class="btn btn-ghost btn-icon" data-tip="上传图片 / TeX / Bib" aria-label="上传素材" @click="fileUploadEl?.click()">
                <Upload :size="15" :stroke-width="1.75" />
              </button>
              <input ref="fileUploadEl" type="file" multiple hidden @change="handleUploadFiles" />
              <button type="button" class="btn btn-ghost btn-icon" data-tip="清理构建缓存并重编" aria-label="清理缓存并重编" @click="cleanAndCompile">
                <Eraser :size="15" :stroke-width="1.75" />
              </button>
              <a
                class="btn btn-ghost btn-icon"
                data-tip="导出当前工程（含全部资料，无成稿 PDF）"
                aria-label="导出当前工程"
                :href="`/api/projects/${projectId}/export-zip`"
                @click.prevent="downloadWorkspace"
              >
                <FolderArchive :size="15" :stroke-width="1.75" />
              </a>
            </div>

            <div
              ref="treeScrollEl"
              class="tree-scroll"
              :class="{ 'is-root-drop': dropTargetDir === '' }"
              @dragover="onTreeRootDragOver"
              @dragleave="onTreeRootDragLeave"
              @drop="onTreeRootDrop"
            >
              <FileTreeNode
                v-for="node in fileTree"
                :key="node.path"
                :node="node"
                :depth="0"
                :active-path="activeFile?.path || ''"
                :main-file="project?.main_file || 'main.tex'"
                :can-edit="canEdit"
                :dragging-path="draggingPath"
                :drop-target-dir="dropTargetDir"
                @select="selectFile"
                @rename="promptRename"
                @delete="confirmDeleteNode"
                @set-main="setMainFile"
                @drag-start-node="onTreeDragStart"
                @drag-end-node="onTreeDragEnd"
                @hover-drop-dir="dropTargetDir = $event"
                @move-node="handleMoveNode"
                @drop-external-files="handleDropExternalFiles"
              />
            </div>
          </div>

          <div v-else key="outline" class="side-pane-body">
            <div v-if="writing && query.trim()" class="outline-scroll">
              <div v-if="!hits.length" class="outline-empty">{{ outline.pending.length ? '正在读取章节…' : glyphSearch ? '可编辑文字中没有同字，请检查模板或公式' : '没有找到文字' }}</div>
              <div v-else-if="glyphSearch" class="search-summary">文稿中有 {{ hits.length }} 处同字，需对照 PDF</div>
              <button v-for="(hit,i) in hits" :key="i" class="outline-row search-hit" :aria-current="i===hitIndex ? 'location' : undefined" @click="openHit(hit)">
                <small v-if="hit.title" class="truncate">{{ hit.title }}</small>
                {{ hit.before }}<mark>{{ hit.match }}</mark>{{ hit.after }}
              </button>
            </div>
            <div v-else class="outline-scroll" ref="outlineEl">
              <div v-if="!outline.items.length" class="outline-empty">{{ outline.pending.length ? '正在读取章节…' : '暂无章节标题' }}</div>
              <div v-for="(item,i) in outline.items" :key="`${item.path}:${item.line}`" class="outline-entry">
                <button
                  class="outline-row truncate" :aria-current="currentHeading === i ? 'location' : undefined" :data-tip="item.title"
                  :style="{ paddingLeft: `${10 + (item.level - (book ? 0 : 1)) * 12}px` }"
                  @click="openHeading(item, chapterNumbers[i])"
                >
                  <span v-if="chapterNumbers[i]" class="chapter-number">{{ chapterNumbers[i] }}</span>{{ item.title || '未命名标题' }}
                </button>
                <button v-if="writing && canEdit && activeFile?.path===item.path && editorRef?.sections?.has(item.at)"
                  class="btn btn-ghost btn-icon section-menu" aria-haspopup="menu" aria-expanded="false"
                  :aria-label="'章节操作：'+item.title" data-tip="章节操作"
                  @click="editorRef?.openSection(item.at,$event.currentTarget as HTMLElement)">
                  <Ellipsis :size="16" :stroke-width="1.75" />
                </button>
              </div>
            </div>
          </div>
        </Transition>

        <div class="side-footer">
          <div class="quota-line tabular">
            <span>{{ formatBytes(storageBytes) }} / {{ formatBytes(quotaBytes) }}</span>
          </div>
          <div class="quota-bar">
            <div class="quota-fill" :style="{ width: `${quotaPercent}%` }" />
          </div>
        </div>
      </aside>

      <div
        v-show="sidebarOpen"
        class="resizer"
        @mousedown="startResize('sidebar', $event)"
      />

      <!-- 中栏：编辑器 + 底部日志抽屉 -->
      <section class="ide-center">
        <div class="editor-subbar paper-bar">
          <div class="subbar-left">
            <button
              class="btn btn-ghost btn-icon toggle-sidebar"
              :data-tip="sidebarOpen ? '收起侧栏' : '展开侧栏'"
              :aria-label="sidebarOpen ? '收起侧栏' : '展开侧栏'"
              @click="sidebarOpen = !sidebarOpen"
            >
              <PanelLeft :size="15" :stroke-width="1.75" />
            </button>
            <div v-if="texFile" class="view-switch" role="group" aria-label="编辑方式">
              <button :aria-pressed="writing" @click="setWriting(true)">写作</button>
              <button :aria-pressed="!writing" @click="setWriting(false)">源码</button>
            </div>
            <button v-if="writing && project && activeFile?.path !== project.main_file" class="btn btn-ghost btn-icon"
              data-tip="返回主稿" aria-label="返回主稿" @click="goToSource(project.main_file)">
              <ArrowLeft :size="14" />
            </button>
            <template v-if="writing && canEdit">
              <button class="btn btn-ghost btn-icon edit-step" aria-label="撤销" data-tip="撤销" :disabled="!editorRef?.canUndo"
                @mousedown.prevent @click="editorRef?.undoWriting(false)"><Undo2 :size="15" /></button>
              <button class="btn btn-ghost btn-icon edit-step" aria-label="重做" data-tip="重做" :disabled="!editorRef?.canRedo"
                @mousedown.prevent @click="editorRef?.undoWriting(true)"><Redo2 :size="15" /></button>
            </template>
            <span v-if="!writing" class="active-file-path mono truncate">{{ activeFile?.path || '未选择文件' }}</span>
          </div>

          <div v-if="writing && canEdit" class="subbar-tools" @mousedown.prevent>
            <button v-if="editorRef?.paragraphStyle" class="btn btn-ghost btn-sm paragraph-style" aria-haspopup="menu"
              @click="editorRef?.openStyles($event.currentTarget as HTMLElement)">
              {{ editorRef.paragraphStyle }}<ChevronDown :size="14" />
            </button>
            <button class="btn btn-ghost btn-sm" aria-haspopup="dialog" @click="editorRef?.addSection()"><Plus :size="14" />章节</button>
            <button class="btn btn-ghost btn-sm" @click="editorRef?.image()"><ImagePlus :size="14" />插图</button>
            <button class="btn btn-ghost btn-sm" @click="editorRef?.table()"><Table2 :size="14" />表格</button>
            <button class="btn btn-ghost btn-sm" data-tip="插入公式或将选中文字转为公式 · Alt+=" @click="editorRef?.formula()"><Sigma :size="14" />公式</button>
            <button class="btn btn-ghost btn-sm" data-tip="参考文献、图表与公式引用" @click="editorRef?.cite()"><Quote :size="14" />引用<i v-if="edition?.current && edition.referenceNotes?.length" class="cite-note" data-tip="有待核对的引用" /></button>
            <button v-if="me" ref="layoutButton" class="btn btn-ghost btn-sm layout-agent" aria-label="排版 AI"
              aria-haspopup="dialog" :aria-expanded="!!agentAnchor && agentAnchor === layoutButton" @click="toggleAgent(layoutButton)">
              排版 <b>AI</b><ChevronDown :size="13" />
            </button>
            <button class="btn btn-ghost btn-icon" data-tip="在 PDF 中定位" aria-label="在 PDF 中定位" :disabled="!displayedId" @click="doForwardSync()">
              <Crosshair :size="15" :stroke-width="1.75" />
            </button>
          </div>
          <div v-else-if="activeFile?.is_text && canEdit" class="subbar-tools">
            <button
              type="button"
              class="btn btn-ghost btn-icon"
              data-tip="插入加粗文本"
              aria-label="插入加粗文本"
              @click="editorRef?.wrapSelection('\\textbf{', '}')"
            >
              <Bold :size="15" :stroke-width="1.9" />
            </button>
            <button
              type="button"
              class="btn btn-ghost btn-icon"
              data-tip="插入斜体文本"
              aria-label="插入斜体文本"
              @click="editorRef?.wrapSelection('\\textit{', '}')"
            >
              <Italic :size="15" :stroke-width="1.9" />
            </button>
            <button
              type="button"
              class="btn btn-ghost btn-icon"
              data-tip="插入编号公式"
              aria-label="插入编号公式"
              @click="editorRef?.wrapSelection('\\begin{equation}\n  ', '\n\\end{equation}\n')"
            >
              <SquareFunction :size="15" :stroke-width="1.75" />
            </button>
            <button
              type="button"
              class="btn btn-ghost btn-icon"
              data-tip="插入三线表"
              aria-label="插入三线表"
              @click="insertTableSnippet"
            >
              <Table2 :size="15" :stroke-width="1.75" />
            </button>
            <span class="subbar-divider" aria-hidden="true" />
            <button
              type="button"
              class="btn btn-ghost btn-icon"
              data-tip="在 PDF 中定位"
              aria-label="在 PDF 中定位"
              :disabled="!displayedId"
              @click="doForwardSync()"
            >
              <Crosshair :size="15" :stroke-width="1.75" />
            </button>
          </div>
        </div>

        <div class="editor-stage">
          <LatexEditor
            v-if="activeFile && activeFile.is_text"
            ref="editorRef"
            :writing="writing"
            :fragment="activeFile.path !== project?.main_file"
            @written="schedulePreview"
            @source="setWriting(false)"
            @agent="toggleAgent(agentButton, $event)" @handoff="copyLocation"
            @include="openChapter" @locate="doForwardSync()" @follow="followWriting"
            @main="project && goToSource(project.main_file)"
            :project-id="projectId"
            :file-path="activeFile.path"
            :user-name="me?.display_name || '本机用户'"
            :user-id="me?.id || 0"
            :can-edit="canEdit"
            :font-size="editorPrefs.font_size"
            :word-wrap="editorPrefs.word_wrap"
            :library="library" :reference-notes="edition?.current ? edition.referenceNotes : undefined" :bib-keys="bibKeys"
            @file-invalidated="refreshFiles().catch(() => {})"
            @cursor="cursorPos = $event"
            @sync-status="syncChanged"
            @content-change="rememberOutline(activeFile.path, $event)"
            @modified="markModified"
            @paste-image="handlePasteImage"
          />

          <div v-else-if="activeFile && activeFile.is_image" class="image-viewer">
            <img :src="rawFileUrl(activeFile.path)" :alt="activeFile.name" class="preview-img" />
            <div class="img-meta mono">
              {{ activeFile.path }} · {{ formatBytes(activeFile.size) }}
            </div>
            <button v-if="canEdit" class="btn btn-outline btn-sm" @click="copyImageSnippet(activeFile.path)">
              <Copy :size="14" :stroke-width="1.75" />
              复制插图代码
            </button>
          </div>

          <div v-else-if="activeFile && isPdfFile(activeFile)" class="pdf-file-viewer">
            <div class="pdf-file-bar">
              <span class="pdf-file-meta mono truncate">
                {{ activeFile.path }} · {{ formatBytes(activeFile.size) }}
              </span>
              <div class="pdf-file-actions">
                <button
                  v-if="canEdit"
                  class="btn btn-outline btn-sm"
                  @click="copyImageSnippet(activeFile.path)"
                >
                  <Copy :size="13" :stroke-width="1.75" />
                  复制插图代码
                </button>
                <a
                  class="btn btn-outline btn-sm btn-compact"
                  aria-label="新标签页打开"
                  data-tip="在新标签页打开 PDF"
                  :href="rawFileUrl(activeFile.path)"
                  target="_blank"
                  rel="noopener"
                >
                  <ExternalLink :size="15" :stroke-width="1.75" />
                  <span>新标签页打开</span>
                </a>
                <a
                  class="btn btn-ghost btn-icon"
                  data-tip="下载 PDF 文件"
                  aria-label="下载 PDF 文件"
                  :href="rawFileUrl(activeFile.path, true)"
                >
                  <Download :size="14" :stroke-width="1.75" />
                </a>
              </div>
            </div>
            <iframe
              :src="rawFileUrl(activeFile.path)"
              :title="activeFile.name"
              class="pdf-file-frame"
            />
          </div>

          <div v-else class="editor-placeholder">
            <FileText :size="40" :stroke-width="1.4" class="empty-ic" />
            <div>选择左侧文件开始编辑</div>
          </div>
        </div>

        <!-- 底部折叠日志面板（平滑展收 + 滑动 Tab 胶囊） -->
        <Transition name="log-slide">
          <div v-if="logsOpen" class="log-drawer">
            <div class="log-header">
              <div ref="logTabsEl" class="log-tabs sliding-track" role="tablist">
                <span
                  class="sliding-pill log-tab-pill"
                  :class="{ ready: logIndReady }"
                  :style="logIndStyle"
                  aria-hidden="true"
                />
                <button
                  role="tab"
                  :aria-selected="logTab === 'parsed'"
                  class="log-tab"
                  :class="{ active: logTab === 'parsed' }"
                  @click="logTab = 'parsed'"
                >
                  问题（{{ notes.length }}）
                </button>
                <button
                  role="tab"
                  :aria-selected="logTab === 'raw'"
                  class="log-tab"
                  :class="{ active: logTab === 'raw' }"
                  @click="logTab = 'raw'"
                >
                  原始日志
                </button>
              </div>
              <button class="btn btn-ghost btn-icon" aria-label="关闭日志面板" @click="setLogs(false)">
                <X :size="15" :stroke-width="1.75" />
              </button>
            </div>

            <Transition name="tab-content" mode="out-in">
              <div v-if="logTab === 'parsed'" key="parsed" class="log-list">
                <div v-if="!notes.length" class="log-empty">
                  {{ deliveryNote || (latestJob?.status === 'success' ? '本次排版没有报告问题' : '暂无检查结果') }}
                </div>
                <button
                  v-for="(entry, idx) in notes"
                  :key="idx"
                  class="log-item"
                  :data-level="entry.level"
                  :disabled="!entry.run && !entry.line && !entry.file"
                  @click="jumpToLogEntry(entry)"
                >
                  <AlertCircle v-if="entry.level === 'error'" :size="14" :stroke-width="1.9" class="ic-err" />
                  <AlertTriangle v-else :size="14" :stroke-width="1.9" class="ic-warn" />
                  <span v-if="!writing && entry.file" class="log-loc mono tabular">
                    {{ entry.file || project?.main_file }}{{ entry.line ? `:${entry.line}` : '' }}
                  </span>
                  <span class="log-msg">{{ explainLog(entry.message) }}</span>
                  <span v-if="entry.action" class="log-loc">{{ entry.action }}</span>
                  <span v-else-if="writing && entry.line" class="log-loc">定位</span>
                </button>
              </div>

              <pre v-else key="raw" class="raw-log mono">{{ latestJob?.raw_log || '暂无原始日志' }}</pre>
            </Transition>
          </div>
        </Transition>

        <!-- 底部极细状态栏 -->
        <div class="status-bar tabular">
          <div class="status-left">
            <span v-if="pending" class="sync-pill" :data-state="syncStatus === 'synced' ? 'connecting' : 'offline'">
              {{ syncStatus === 'synced' ? '正在保存…' : '尚未保存 · 请保留此页' }}
            </span>
            <span v-else class="sync-pill" :data-state="syncStatus">
              <Check v-if="syncStatus === 'synced'" :size="12" :stroke-width="2.2" />
              <WifiOff v-else-if="syncStatus === 'offline'" :size="12" :stroke-width="2" />
              <Loader2 v-else :size="12" :stroke-width="2" class="spin" />
              {{ syncStatus === 'synced' ? '已保存' : syncStatus === 'offline' ? '连接断开' : '连接中' }}
            </span>
            <span v-if="activeFile?.is_text && !writing" class="status-sep">
              行 {{ cursorPos.line }} · 列 {{ cursorPos.col }}
            </span>
          </div>

          <div class="status-right">
            <button v-if="project" class="btn btn-ghost btn-xs" data-tip="统计正文与公式字数" aria-label="字数统计" @click="openWordCount">
              <Sigma :size="13" :stroke-width="1.75" /> 字数
            </button>
            <Transition name="tab-content" mode="out-in">
              <span v-if="buildSummaryText" class="status-build">
                {{ buildSummaryText }}
              </span>
            </Transition>
          </div>
        </div>
      </section>

      <div class="resizer" @mousedown="startResize('pdf', $event)" />

      <!-- 右栏：PDF.js 预览 -->
      <aside class="ide-pdf" :style="{ width: `${pdfWidthPct}%` }">
        <PdfPreview
          ref="pdfRef"
          :project-id="projectId"
          :build-id="latestBuildId"
          :edition="edition"
          :writing="writing"
          @displayed="onDisplayed"
          @backup="downloadChecked(true)"
          :can-edit="canEdit && !waitingForSync"
          :compile-error-summary="compileErrorBanner"
          :compiling="isCompiling || submitting"
          @open-logs="setLogs(true)"
          @trigger-compile="triggerCompile(false)"
          @inverse-sync="handleInverseSync"
        />
      </aside>
    </div>

    <!-- 弹窗与抽屉 -->
    <AgentConnect
      v-if="project"
      :open="agentOpen"
      :anchor="agentAnchor"
      :from-selection="agentFromSelection"
      :object-location="agentLocation"
      :adapting="adapting"
      :title="paperName"
      :is-owner="project.role === 'owner'"
      :project-id="projectId"
      :can-edit="canEdit"
      @authorized="aiLinked = $event"
      @close="closeAgent"
    />

    <SnapshotDrawer
      v-if="project"
      :open="snapshotOpen"
      :is-owner="project.role === 'owner'"
      :user-id="me?.id || 0"
      :main-file="project.main_file"
      :project-id="projectId"
      :can-edit="canEdit"
      @close="snapshotOpen = false"
      @restored="reopenWorkspace"
    />

    <ProjectMembers v-if="hosted && membersOpen && project?.role === 'owner'"
      :project="projectId" @close="membersOpen = false" />

    <ProjectSettingsModal
      v-if="project"
      :open="settingsOpen"
      :project="project"
      :tex-files="allTexFiles"
      :editor-prefs="editorPrefs"
      :can-edit="canEdit"
      :is-logged-in="!!me"
      @close="settingsOpen = false"
      @save="saveSettings"
    />

    <!-- 字数统计弹窗 -->
    <Transition name="fade">
      <div v-if="wordCountOpen" class="modal-backdrop" @click.self="wordCountOpen = false">
        <div class="modal-panel" v-dialog-focus="() => wordCountOpen = false" role="dialog" aria-label="字数统计" aria-modal="true">
          <div class="modal-header">
            <h2 class="modal-title">字数统计</h2>
            <button class="btn btn-ghost btn-icon" aria-label="关闭" @click="wordCountOpen = false">
              <X :size="18" :stroke-width="1.75" />
            </button>
          </div>
          <div class="modal-body">
            <div v-if="wordCountLoading" class="wc-loading">正在统计正文与公式...</div>
            <div v-else-if="wordCount" class="wc-grid tabular">
              <div class="wc-row"><span>中文字符</span><strong>{{ wordCount.chinese_chars.toLocaleString() }}</strong></div>
              <div class="wc-row"><span>英文词数</span><strong>{{ wordCount.english_words.toLocaleString() }}</strong></div>
              <div class="wc-row"><span>{{ wordCount.method === 'texcount' ? '合计字数（含标题、图表题注）' : '估算字数（所有 TeX 文件）' }}</span><strong>{{ wordCount.total_words.toLocaleString() }}</strong></div>
              <div class="wc-row"><span>行内公式</span><strong>{{ wordCount.math_inline }}</strong></div>
              <div class="wc-row"><span>独立公式</span><strong>{{ wordCount.math_display }}</strong></div>
            </div>
          </div>
          <div class="modal-footer">
            <button class="btn btn-primary" @click="wordCountOpen = false">完成</button>
          </div>
        </div>
      </div>
    </Transition>

    <ActionDialog
      :open="dialogState.open"
      :mode="dialogState.mode"
      :title="dialogState.title"
      :description="dialogState.description"
      :input-label="dialogState.inputLabel"
      :placeholder="dialogState.placeholder"
      :initial-value="dialogState.initialValue"
      :confirm-text="dialogState.confirmText"
      :danger="dialogState.danger"
      @cancel="dialogState.open = false"
      @confirm="handleDialogConfirm"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute, useRouter } from 'vue-router'
import {
  AlertCircle,
  AlertTriangle,
  ArrowLeft,
  Undo2,
  Redo2,
  Bold,
  Italic,
  Check,
  Copy,
  Crosshair,
  Download,
  Eraser,
  ExternalLink,
  ChevronDown,
  FilePlus,
  FileText,
  FolderArchive,
  FolderPlus,
  History,
  Users,
  ImagePlus,
  Bot,
  Loader2,
  Lock,
  PanelLeft,
  PanelRightClose,
  Ellipsis,
  RefreshCw,
  Plus,
  Quote,
  Play,
  Settings,
  Search,
  Sigma,
  Square,
  SquareFunction,
  Table2,
  Terminal,
  Upload,
  WifiOff,
  X,
} from 'lucide-vue-next'
import { api, ApiError, hosted } from '../api'
import blank from '../../../templates/blank-zh/main.tex?raw'
import { parseOutline, counterPlan, type CounterChange, type Entry, type Heading } from '../editor/structure'
import { readTable, cellField } from '../editor/table'
import { isPicture } from '../editor/materials'
import { fragmentName, writingFields } from '../editor/writing'
import { classLabels, coverCommand, hasCoverFields } from '../editor/cover'
import { englishPaper, type CounterSlot } from '../editor/references'
import { headingLayout, observeNumbers, projectNumbers, type NumberPlan } from '../editor/numbering'
import { bibRecords, databases, texLibrary, usesSuperCites, type Library } from '../editor/references'
import { recoverChapter, onWorkspaceChange, confirmProjectEdits, hasPendingEdits } from '../editor/collabSession'
import { useSession } from '../composables/useSession'
import { useSlidingIndicator } from '../composables/useSlidingIndicator'
import { useToast } from '../composables/useToast'
import MatchLogo from '../components/MatchLogo.vue'
import FileTreeNode from '../components/FileTreeNode.vue'
import LatexEditor from '../components/LatexEditor.vue'
import PdfPreview from '../components/PdfPreview.vue'
import AgentConnect from '../components/AgentConnect.vue'
import SnapshotDrawer from '../components/SnapshotDrawer.vue'
import ProjectSettingsModal from '../components/ProjectSettingsModal.vue'
import ActionDialog from '../components/ActionDialog.vue'
import type {
  PdfEdition,
  CompileJob,
  EditorPrefs,
  MeResponse,
  FileNode,
  ParsedLogEntry,
  PeerPresence,
  Project,
  WordCountResult,
} from '../types'

const isApple = /Mac|iPhone|iPad/.test(navigator.platform)
const compileShortcutTip = isApple
  ? '编译文档（⌘S / ⌘Enter）' : '编译文档（Ctrl+S / Ctrl+Enter）'
const route = useRoute()
const router = useRouter()
const { me, loadMe, updateEditorPrefs } = useSession()
const toast = useToast()

const projectId = computed(() => String(route.params.id))

const project = ref<Project | null>(null)
const accessError = ref('')
const fileTree = ref<FileNode[]>([])
const materials = computed(() => findNode(fileTree.value,'资料')?.children?.filter(f=>f.kind==='file') || [])
const initialDraft = ref(false)
const storageBytes = ref(0)
const quotaBytes = ref(200 * 1024 * 1024)
const activeFile = ref<FileNode | null>(null)


const texFile = computed(() => !!activeFile.value?.path.toLowerCase().endsWith('.tex'))
const prose = ref(false)
const writing = computed(() => texFile.value && prose.value)
const modeKey = 'matchtex.mode.' + projectId.value
function setWriting(value: boolean) {
  if (!value) cancelPreview()
  prose.value = value
  try { localStorage.setItem(modeKey, value ? 'write' : 'source') } catch {}
}
function openChapter(path: string) {
  const dest=outline.value.forms.get(path) || path
  void goToSource(dest.replace(/^\.\//, '').replace(/(?:\.tex)?$/, '.tex'), 'chapter')
}
const sidebarOpen = ref(true)
const sideTab = ref<'files' | 'outline'>('files')
const focused = ref(false)
const mobilePane = ref<'files' | 'editor' | 'pdf'>('editor')
const sidebarWidth = ref(232)
const pdfWidthPct = ref(44)

const sideTabsEl = ref<HTMLElement | null>(null)
const logTabsEl = ref<HTMLElement | null>(null)
const mobilePaneBarEl = ref<HTMLElement | null>(null)

const {
  indicatorStyle: sideIndStyle,
  indicatorReady: sideIndReady,
  refreshIndicator: refreshSideIndicator,
} = useSlidingIndicator(sideTabsEl, sideTab, { mode: 'underline' })

const {
  indicatorStyle: mobileIndStyle,
  indicatorReady: mobileIndReady,
  refreshIndicator: refreshMobileIndicator,
} = useSlidingIndicator(mobilePaneBarEl, mobilePane, { mode: 'underline' })



const latestJob = ref<CompileJob | null>(null)
const latestBuildId = ref<string | null>(null)
const edition = ref<PdfEdition | null>(null)
const displayedId = computed(() => edition.value?.expired ? null : edition.value?.id)
// Only the edition actually rendered in this tab has been reviewed.
const downloadId=displayedId
// These checks belong to the visible PDF and can coexist with compiler warnings.
const pageChecks=computed(()=>{
  const shown=edition.value
  const path=activeFile.value?.path
  const main=project.value?.main_file
  const checks=[]
  if (shown?.current) {
    if (main && path?.endsWith('.tex') && shown.inputs?.length && !shown.inputs.includes(path))
      checks.push({message:'当前编辑的文件没有用于这份 PDF',action:'返回主稿',run:()=>goToSource(main)})
  }
  return checks
})
const deliveryNote=computed(()=>edition.value?.current
  ? [...(edition.value.risks || []),...pageChecks.value.map(c=>c.message)].join('。') : '')

const proposalId = ref<string | null>(null)
const ignoredProof = ref<string | null>(null)
const proposal = computed(() => ignoredProof.value !== proposalId.value ? proposalId.value : null)
let editionCheck = 0
let checkingEdition = false
let editRevision = 0

function onDisplayed(id: string) {
  const job = latestJob.value
  edition.value = { id, current: null, time: job?.id === id && job.finished_at ? new Date(job.finished_at).toLocaleTimeString('zh-CN', { hour12: false }) : undefined }
  void checkEdition()
}

function markModified() {
  ++editRevision
  proposalId.value = null
  if (edition.value) edition.value.current = false
}

// Follow the project's last successful build even if this tab has never
// compiled. PdfPreview keeps the previous edition until the next one renders.
async function checkEdition() {
  if (document.hidden || disposed) return
  const shown = edition.value
  checkingEdition=true
  const seq = ++editionCheck
  const revision = editRevision
  const previous = latestBuildId.value
  const stale = () => disposed || seq !== editionCheck || previous !== latestBuildId.value
  if (canEdit.value) {
    void api.proofStatus(projectId.value).then(status => {
      if (stale()) return
      proposalId.value = revision === editRevision && !hasPendingEdits(projectId.value) ? status.latest : null
    }).catch(() => {
      if (!stale()) proposalId.value = null
    })
  }
  try {
    let latest: string | null
    if (shown && !shown.expired) {
      const state = await api.buildSource(projectId.value, shown.id)
      if (stale()) return
      shown.backup = state.backup
      shown.inputs ??= state.inputs
      shown.risks=state.risks
      shown.missing_glyphs=state.missing_glyphs
      shown.referenceNotes = state.reference_notes
      shown.printed ??= state.printed
      shown.current = revision !== editRevision || hasPendingEdits(projectId.value) ? false : state.current
      latest = state.last_build_id
    } else {
      latest = (await api.getProject(projectId.value)).last_build_id
    }
    if (stale() || !latest || previous === latest || submitting.value || isCompiling.value) return
    const [job, files] = await Promise.all([
      api.getCompileJob(projectId.value, latest), api.getFiles(projectId.value),
    ])
    if (stale() || submitting.value || isCompiling.value) return
    latestJob.value = job
    latestBuildId.value = latest
    toast.show('正在打开最新成稿')
    fileTree.value = files.tree
    storageBytes.value = files.storage_bytes

  } catch (e: any) {
    if (stale() || !shown) return
    if (e?.status === 404 && !shown.expired) {
      shown.expired = true
      void checkEdition()
    } else if (shown.current !== false) shown.current = null
  } finally {
    if (seq===editionCheck) checkingEdition=false
  }
}

const logsOpen = ref(false)
let autoLogs = false
function setLogs(open: boolean) {
  autoLogs = false
  logsOpen.value = open
}
const logTab = ref<'parsed' | 'raw'>('parsed')

const {
  indicatorStyle: logIndStyle,
  indicatorReady: logIndReady,
  refreshIndicator: refreshLogIndicator,
} = useSlidingIndicator(logTabsEl, logTab, { mode: 'pill' })

watch(sidebarOpen, (open) => {
  if (open) refreshSideIndicator()
})
watch(() => latestJob.value?.parsed_logs?.length, () => {
  if (logsOpen.value) refreshLogIndicator()
})

const pending = computed(() => hasPendingEdits(projectId.value))
onBeforeRouteLeave(async () => {
  if (document.querySelector('[role="dialog"][data-unsaved="true"]') &&
      !window.confirm('还没有应用弹窗里的修改，确定离开吗？')) return false
  if (!pending.value) return
  try { await confirmProjectEdits(projectId.value) }
  catch { return window.confirm('仍有文字尚未保存，确定离开吗？') }
})
let reconnecting=false
function syncChanged(state:'connecting'|'synced'|'offline') {
  if (state==='offline') reconnecting=true
  if (state==='synced' && reconnecting) {
    reconnecting=false
    void refreshFiles().catch(()=>toast.show('无法刷新其他章节'))
  }
  syncStatus.value=state
}
const syncStatus = ref<'connecting' | 'synced' | 'offline'>('connecting')
const cursorPos = ref({ line: 1, col: 1 })
const peers = ref<PeerPresence[]>([])

const aiLinked = ref(false)
const adapting = ref(route.query.agent === 'template')
const agentOpen = ref(adapting.value || route.query.agent === '1')
if (agentOpen.value) void router.replace({query: {...route.query, agent: undefined}})
const agentButton = ref<HTMLButtonElement>()
const layoutButton = ref<HTMLButtonElement>()
const agentAnchor = shallowRef<HTMLElement>()
const agentFromSelection = ref(false)
const agentLocation = ref('')
async function copyLocation(location: string) {
  if (!aiLinked.value) {
    toggleAgent(agentButton.value)
    agentLocation.value = location
  }
  try {
    await navigator.clipboard.writeText(location)
    if (aiLinked.value) toast.show('已复制位置，粘贴到自己的 AI 对话中并补充要求')
  } catch { toast.show('未能复制位置，请检查剪贴板权限') }
}
function toggleAgent(anchor: HTMLElement | undefined, fromSelection = false) {
  if (!anchor) return
  if (agentAnchor.value === anchor) return closeAgent()
  agentFromSelection.value = fromSelection
  agentAnchor.value = anchor
  agentOpen.value = true
}
function closeAgent() {
  agentLocation.value = ''
  agentFromSelection.value = false
  agentAnchor.value = undefined
  agentOpen.value = adapting.value = false
}
const treeScrollEl = ref<HTMLElement | null>(null)
const draggingPath = ref('')
const dropTargetDir = ref<string | null>(null)
const snapshotOpen = ref(false)
const ProjectMembers = hosted ? defineAsyncComponent(() => import('../components/ProjectMembers.vue')) : null
const membersOpen = ref(false)
const settingsOpen = ref(false)
const fileUploadEl = ref<HTMLInputElement | null>(null)
const wordCountOpen = ref(false)

const wordCountLoading = ref(false)
const wordCount = ref<WordCountResult | null>(null)

const editorRef = ref<InstanceType<typeof LatexEditor> | null>(null)
const pdfRef = ref<InstanceType<typeof PdfPreview> | null>(null)

let pollTimer: number | null = null
let presenceTimer: number | null = null

const canEdit = computed(() => project.value?.role === 'owner' || project.value?.role === 'editor')

const editorPrefs = computed<EditorPrefs>(
  () =>
    me.value?.editor_prefs || {
      font_size: 14,
      tab_size: 2,
      auto_compile: true,
      word_wrap: true,
    }
)

const submitting = ref(false)
const waitingForSync=computed(()=>activeFile.value?.is_text && syncStatus.value!=='synced')
const isCompiling = computed(
  () => latestJob.value?.status === 'queued' || latestJob.value?.status === 'running'
)

const compileBtnLabel = computed(() => {
  if (submitting.value) return writing.value ? '排版中' : '准备编译'
  if (latestJob.value?.status === 'queued') return '排队中'
  if (writing.value) return isCompiling.value ? '排版中' : '更新预览'
  if (!latestJob.value) return '编译'
  if (latestJob.value.status === 'running') return '编译中'
  return '编译'
})

function explainLog(message: string) {
  if (message.startsWith('Missing character:')) return '字体缺字 · '+message.slice('Missing character:'.length)
  if (/undefined (?:references|citations)/.test(message)) return '有引用未找到目标，请核对文献和图表编号。'
  if (/undefined/.test(message) && /Reference |Citation /.test(message)) return '未找到引用目标：'+(message.match(/(?:Reference|Citation) .([^']+)/)?.[1]||message)
  if (/Undefined control sequence/.test(message)) {
    const source = message.split('Undefined control sequence.').at(1)?.trim()
    return source ? '无法识别命令，请检查 ' + source : '无法识别命令，请检查拼写和所需的宏包。'
  }
  if (/fontspec.*(?:cannot be found|not found)/i.test(message)) return '编译环境找不到指定字体，请检查字体名称和安装情况。' + message
  if (/Missing \$ inserted/.test(message)) return '请检查公式两侧的 $，正文里的下划线请写成 \\_。'
  if (/Extra alignment tab/.test(message)) return '表格列数不符，请检查这一行的 & 分隔符。'
  if (/Some font shapes were not available/.test(message)) return '部分字形使用了替代字体，请核对成稿中的字形和粗细。'
  if (/Underfull \\hbox/.test(message)) return '这一段可能有一行字距过宽。'
  if (/Underfull \\vbox/.test(message)) return '这一页的上下留白可能偏大。'
  if (message.startsWith('LaTeX Warning: Float too large for page')) return '图表超过一页，末尾可能没有印出'
  const overflow = message.match(/Overfull \\([hv])box \(([\d.]+)pt/)
  if (overflow) return (overflow[1] === 'h' ? '内容超宽 ' : '内容超高 ') + overflow[2] + ' pt，请检查成稿。'
  if (/Label .*multiply defined/.test(message)) return '存在同名标签，请为每个图表设置不同的标签。'
  const missing = message.match(/File .(.+?). not found/)
  if (missing && /\.(sty|cls|bst)$/i.test(missing[1])) {
    return '缺少排版依赖 ' + missing[1] + '。请检查模板附件是否齐全，或确认编译环境已安装对应宏包。'
  }
  if (missing) return '找不到文件 ' + missing[1] + '，请检查路径和文件名。'
  return message
}

const compileErrorBanner = computed(() => {
  const j = latestJob.value
  if (!j) return null
  if (submitting.value) return null
  if (j.status === 'timeout') return displayedId.value
    ? '排版超时，仍显示上一版。可重试或查看日志。'
    : '排版超时，可重试或查看日志。'
  if (j.status === 'failed') {
    const first = j.parsed_logs.find((e) => e.level === 'error')
    return first
      ? writing.value ? `排版未完成。${explainLog(first.message)}` : `编译失败（${j.error_count} 错误）：${explainLog(first.message)}`
      : displayedId.value ? '本次排版未完成，已保留上一版预览' : '本次排版未完成，请查看问题'
  }
  return null
})

const buildSummaryText = computed(() => {
  const j = latestJob.value
  if (!j) return ''
  if (writing.value) {
    if (j.status==='cancelled') return '已取消排版'
    if (j.status==='timeout') return '排版超时'
    if (j.status==='failed') return '排版失败'
    return ''
  }
  if (j.status === 'running') return '正在编译...'
  if (j.status === 'queued') return '排队等待编译...'
  if (j.status === 'cancelled') return '已取消编译'
  if (j.status === 'timeout') return '编译超时'
  const sec = (j.duration_ms / 1000).toFixed(2)
  if (j.status === 'success') {
    return `编译通过 ${sec}s · ${j.warning_count} 警告`
  }
  return `编译失败 · ${j.error_count} 错误`
})

const quotaPercent = computed(() =>
  Math.min(100, Math.round((storageBytes.value / Math.max(1, quotaBytes.value)) * 100))
)

const pdfDownloadUrl = computed(() => {
  const qs = new URLSearchParams({ download: 'true' })
  if (downloadId.value) qs.set('build_id', downloadId.value)
  return `/api/projects/${encodeURIComponent(projectId.value)}/pdf?${qs.toString()}`
})

async function downloadChecked(backup=false) {
  const current=edition.value, version=editRevision
  if (!current || pending.value) return toast.show('请先保存当前修改，再下载成稿。')
  const visible=()=>edition.value===current && version===editRevision && !pending.value && !current.expired
  try {
    const state=await api.buildSource(projectId.value,current.id,true)
    if (!visible()) return toast.show('文稿刚刚变化，请核对后再下载。')
    const wasCurrent=current.current
    current.current=state.current
    current.inputs ??= state.inputs
    current.risks=state.risks
    current.missing_glyphs=state.missing_glyphs
    if (state.current==null) return toast.show('无法核实这份 PDF 的版本，请更新预览。')
    if (!state.current && wasCurrent!==false) return toast.show('文稿已修改，请先核对新版。')
    if (backup && !state.backup) return toast.show('这版没有对应的工程备份。')
    const warning=state.current ? deliveryNote.value :
      [backup ? '这份备份不含最新修改' : '这份 PDF 不含最新修改',...(state.risks || [])].join('。')
    const url=backup ? '/api/projects/'+encodeURIComponent(projectId.value)+'/compile/jobs/'+current.id+'/backup' : pdfDownloadUrl.value
    const download=()=>{if(visible()) window.location.assign(url);else toast.show('文稿刚刚变化，请重新核对。')}
    if (!warning) return download()
    dialogState.value={open:true,mode:'confirm',title:backup?'备份前请核对':'下载前请核对',description:warning,confirmText:backup?'仍备份此版':'仍下载此版',
      inputLabel:'',placeholder:'',initialValue:'',danger:false,onConfirm:async()=>download()}
  } catch {
    if (visible()) current.current=null
    toast.show('未能核实这份 PDF，已暂停下载。请重试或更新预览。',{tone:'warning'})
  }
}

const uniquePeers = computed(() => {
  const seen = new Map<number, PeerPresence>()
  for (const p of peers.value) seen.set(p.user_id, p)
  return Array.from(seen.values())
})

const projectFiles = computed(() => {
  const tex:string[]=[], pictures=new Set<string>()
  function walk(nodes: FileNode[]) {
    for (const n of nodes) {
      if (n.children) walk(n.children)
      else if (n.kind==='file') {
        if (n.name.endsWith('.tex')) tex.push(n.path)
        else if (isPicture(n.name)) pictures.add(n.path)
      }
    }
  }
  walk(fileTree.value)
  return {tex:tex.length ? tex : ['main.tex'],pictures}
})
const allTexFiles = computed(()=>projectFiles.value.tex)

// The outline and reference picker follow the same inputs. An old review.tex
// or an unused bibliography in the ZIP must not supply targets for this paper.
type Chapter = Library & { counters?:CounterSlot[]; text?:string; plan?: ReturnType<typeof counterPlan>; entries: Entry[]; databases: string[]; path: string; name?: string }
// A pending read has a null entry. A failed read stays indexed until the file changes.
const chapters = ref(new Map<string, Chapter | null | undefined>())
let firstDocument = true
const formLabels = shallowRef<Map<string,string>>()
const classFile = computed(() => {
  const main = chapters.value.get(project.value?.main_file || '')?.text
  const name = main?.match(/^[ \t]*\\documentclass\s*(?:\[[^\]]*\]\s*)?\{([\w./-]+)\}/m)?.[1]
  if (name) return findNode(fileTree.value,name+'.cls')?.path
})
// A school can load natbib in its local package. Never scan unrelated
// .sty files in a submitted archive for settings.
const styleFiles=computed(()=>{
  const main=chapters.value.get(project.value?.main_file || '')?.text || ''
  const packages=[...main.split('\\begin{document}',1)[0].matchAll(/^[ \t]*\\usepackage\s*(?:\[[^\]]*\]\s*)?\{([^{}]+)\}/gm)]
  return [...new Set(packages.flatMap(m=>m[1].split(',')).map(s=>s.trim()+'.sty')
    .filter(path=>findNode(fileTree.value,path)?.is_text))].join('\n')
})
const templateSuper=ref(false)
const templateImages=ref('')
watch([classFile,styleFiles,fileTree], async ([cls,styles],_,cleanup) => {
  formLabels.value=undefined
  templateSuper.value=false
  templateImages.value=''
  let stale=false
  cleanup(()=>{stale=true})
  for (const path of [cls,...styles.split('\n')]) {
    if (!path) continue
    try {
      const {content}=await api.readFile(projectId.value,path)
      if (stale) return
      if (path===cls) formLabels.value=classLabels(content)
      if (usesSuperCites(content)) templateSuper.value=true
      if (/\\(?:graphicspath|includegraphics)\b/.test(content)) templateImages.value+='\n'+content
    } catch { /* The template may include binary resources. */ }
  }
})

function rememberOutline(path: string, text: string) {
  if (path===classFile.value) formLabels.value=classLabels(text)
  if (path === project.value?.main_file) {
    initialDraft.value = text.trim() === blank.trim()
  }
  const counters:CounterSlot[]=[]
  if (path.endsWith('.tex')) chapters.value.set(path, {
    path, text, english:englishPaper(text), plan:counterPlan(text), entries:parseOutline(text), databases:databases(text), ...texLibrary(text,counters), counters,
    name:path===project.value?.main_file ? undefined : fragmentName(text,chapters.value.get(project.value?.main_file || '')?.english ?? false),
  })
  if (firstDocument && path === project.value?.main_file && text) {
    firstDocument = false
    const entries = chapters.value.get(path)?.entries || []
    if (writing.value && window.innerWidth >= 1120 && (entries.length > 6 || entries.some(item=>'input' in item))) sidebarOpen.value = true
  }
  if (path.endsWith('.bib')) chapters.value.set(path, {
    path, text, entries:[], databases:[], refs:bibRecords(text), targets:[],
  })
}
watch(fileTree, () => {
  const path = activeFile.value?.path
  const active = path && chapters.value.get(path)
  chapters.value = new Map(path && active ? [[path, active]] : [])
})

const outline = computed(() => {
  const items: Array<Heading & { path: string }> = []
  const pending: string[] = []
  const visited = new Set<string>()
  let loading = false, unavailable = ''
  const sources: Chapter[] = []
  const headingPlan: string[] = [classFile.value || '',styleFiles.value]
  const slots:CounterSlot[]=[]
  const changes:CounterChange[]=[]
  const positions: number[] = []
  let book = false, custom = !!classFile.value || !!styleFiles.value
  const settings = new Set<string>()
  const forms = new Map<string,string>()
  function visit(path: string, at = -1) {
    if (visited.has(path)) return
    if (!findNode(fileTree.value, path)?.is_text) {
      unavailable ||= '找不到「'+path+'」'
      return
    }
    visited.add(path)
    const chapter = chapters.value.get(path)
    if (!chapter) {
      if (chapter === undefined && chapters.value.has(path)) unavailable ||= '无法读取「'+path+'」'
      else {
        loading = true
        if (chapter === undefined && path !== activeFile.value?.path) pending.push(path)
      }
      return
    }
    const active = path === activeFile.value?.path
    if (!active) sources.push(chapter)
    if (chapter.plan) {
      if (chapter.plan.book) book = true
      headingPlan.push(path,chapter.plan.headingKey)
      if (chapter.plan.custom || (path === project.value?.main_file && !chapter.plan.standard)) custom = true
    }
    if ((path===project.value?.main_file || settings.has(path)) && chapter.text) {
      const preamble=chapter.text.split('\\begin{document}',1)[0]
      const children:string[]=[]
      for (const m of preamble.matchAll(/^[ \t]*\\input\s*\{([^{}\\]+)\}/gm)) {
        const file=m[1].replace(/^\.\//,'').replace(/(?:\.tex)?$/,'.tex')
        if (!findNode(fileTree.value,file) || visited.has(file)) continue
        settings.add(file)
        visit(file,m.index!)
        if (forms.has(file)) children.push(forms.get(file)!)
      }
      if (settings.has(path)) {
        if (hasCoverFields(preamble,formLabels.value) || children.length>1) forms.set(path,path)
        else if (children.length===1) forms.set(path,children[0])
        return
      }
    }
    const counters=chapter.counters || []
    const rules=chapter.plan?.changes || []
    let cursor=0, rule=0
    function collect(until:number) {
      while (rule<rules.length && rules[rule].at<until)
        changes.push({at:items.length,kind:rules[rule++].kind})
      while (cursor<counters.length && counters[cursor].at<until)
        slots.push({...counters[cursor++],section:items.length})
    }
    for (const entry of chapter.entries) {
      collect(entry.at)
      // An included file sits at its inclusion point in the active file.
      const pos = active ? entry.at : visited.has(activeFile.value?.path || '') && at === -1 ? Infinity : at
      if ('input' in entry) visit(entry.input.endsWith('.tex') ? entry.input : entry.input + '.tex', pos)
      else {
        positions.push(pos)
        items.push({ ...entry, path })
      }
    }
    collect(Infinity)
    for (const bib of chapter.databases) visit(bib)
  }
  if (project.value) visit(project.value.main_file)
  if (activeFile.value?.path.endsWith('.tex')) visit(activeFile.value.path)
  const citeKey = JSON.stringify([...visited].map(path=>{
    const c=chapters.value.get(path)
    return [path,c?.citations,c?.refs.map(r=>[r.key,r.label,path.endsWith('.bib') ? r.text : undefined]),c?.superscript]
  }))
  const owners=[...visited].map(path=>chapters.value.get(path)).filter(c=>c?.refs.length)
  const entries=owners.length===1 && !owners[0]?.path.endsWith('.bib') && owners[0]?.refs
  const manual=entries && entries.every(r=>r.label==null) ? entries.map(r=>r.key) : undefined
  const headingKey = JSON.stringify(headingPlan)
  const incomplete = unavailable || (loading ? '正在读取文稿' : '')
  return {items,citeKey,pending,sources,visited,settings,forms,incomplete,book,positions,headingKey,custom,changes,slots,manual}
})
const book = computed(() => outline.value.book)
function neighbors(pos:number, replacing:boolean) {
  const {items,positions} = outline.value
  let previous: number | undefined
  for (const [i,h] of items.entries()) {
    if (h.toc === undefined) continue
    if (positions[i] < pos) previous = h.level
    else if (!replacing || positions[i] !== pos) return {previous, next:h.level}
  }
  return {previous}
}

// Do not attach the previous PDF to a newer source while saving or compiling.
const confirmed = shallowRef<ReturnType<typeof observeNumbers>>()
const numberingPlan = computed<NumberPlan | undefined>(()=>{
  if (outline.value.incomplete) return
  const {items,book,headingKey,custom,changes,slots,citeKey,manual}=outline.value
  return {items,book,headingKey,custom,slots,citeKey,manual,...headingLayout(items,book,changes)}
})
watch([numberingPlan, () => edition.value?.current && edition.value.printed], ([plan,printed]) => {
  if (plan && printed) confirmed.value=observeNumbers(plan,printed)
})
const numbering=computed(()=>numberingPlan.value && projectNumbers(numberingPlan.value,confirmed.value))
const chapterNumbers=computed(()=>numbering.value?.headings || [])
const localNumbers = computed<Record<number,string>>((previous) => {
  const result: Record<number,string> = {}
  outline.value.items.forEach((h,i) => {
    const n = chapterNumbers.value[i]
    if (h.path === activeFile.value?.path && n) result[h.line] = n
  })
  return previous && Object.keys(previous).length === Object.keys(result).length &&
    Object.entries(result).every(([key,v]) => previous[+key] === v) ? previous : result
})
const currentHeading = computed(() => {
  const items = outline.value.items
  for (let i=items.length-1;i>=0;i--) {
    if (items[i].path === activeFile.value?.path && items[i].line <= cursorPos.value.line) return i
  }
  return -1
})
const searchInput = ref<HTMLInputElement>()
const query = ref('')
function closeFind(event:KeyboardEvent) {
  if (event.isComposing || event.keyCode===229) return
  event.preventDefault()
  query.value=''
  glyphSearch.value=false
  mobilePane.value='editor'
  void nextTick(()=>editorRef.value?.focusWriting())
}
// Index on demand. Check the match again against the live chapter after sync.
const paragraphs = computed(() => {
  const rows: (ReturnType<typeof writingFields>['fields'][number] & {path:string;title:string})[] = []
  for (const path of outline.value.visited) {
    const chapter=chapters.value.get(path)
    if (!chapter?.text || !path.endsWith('.tex')) continue
    let title=chapter.name || ''
    const context = { ...library.value, refs:[...outline.value.visited].filter(p=>p!==path).flatMap(p=>chapters.value.get(p)?.refs||[]),
      preamble:outline.value.settings.has(path),classLabels:formLabels.value }
    for (const f of writingFields(chapter.text,path!==project.value?.main_file,context).fields) {
      if (f.heading) title=f.value
      if (f.value || f.label==='表格') rows.push({...f,path,title})
    }
  }
  return rows
})
const glyphSearch=ref(false)
function showSearch() {
  sidebarOpen.value=true
  sideTab.value='outline'
  if (innerWidth<=768) mobilePane.value='files'
  void nextTick(()=>{
    searchInput.value?.focus()
    searchInput.value?.select()
  })
}
function findGlyph(character:string) {
  setLogs(false)
  glyphSearch.value=true
  query.value=character
  showSearch()
}

type Hit={path:string;title:string;pos:number;match:string;before:string;after:string}
const hits = computed(() => {
  const q=query.value.trim()
  const result:Hit[]=[]
  if (!q) return result
  const pattern=new RegExp(q.replace(/[.*+?^{}$()|[\]\\]/g,'\\$&'),glyphSearch.value ? 'gu' : 'giu')
  for (const f of paragraphs.value) {
    const {path,title,value,offsets,atoms}=f
    const inputs=edition.value?.inputs
    if (glyphSearch.value && inputs?.length && !inputs.includes(path)) continue
    if (f.label==='表格') {
      const grid=readTable(chapters.value.get(path)!.text!,f)
      for (const row of grid || []) for (const c of row) {
        const field=cellField(c,library.value)
        if (!field) continue
        const found=field.value.match(pattern)?.[0]
        if (found) result.push({path,title,pos:c.from,match:found,before:'表格 · ',after:field.value===found?'':' · '+field.value.slice(0,32)})
      }
      continue
    }
    for (const m of value.matchAll(pattern)) {
      const i=m.index!, end=i+m[0].length
      if (offsets[i]<0 || offsets[end]<0) continue
      // At a formatting boundary offsets include the wrapper, e.g. the closing
      // brace of bold text. Match visible text and recheck it when jumping.
      if (glyphSearch.value && atoms.some(a=>a.start<end && a.end>i)) continue
      result.push({path,title,pos:offsets[i],match:m[0],before:value.slice(Math.max(0,i-10),i),after:value.slice(end,end+16)})
    }
  }
  return result
})
const selectedHit=ref<Hit>()
const hitIndex=computed(()=>hits.value.findIndex(h=>h.path===selectedHit.value?.path && h.pos===selectedHit.value.pos))
watch(query,()=>{selectedHit.value=undefined})
function stepHit(event:KeyboardEvent) {
  if (event.isComposing || event.keyCode===229 || !hits.value.length) return
  event.preventDefault()
  if (event.repeat) return
  const n=hits.value.length
  const index=event.shiftKey ? (Math.max(0,hitIndex.value)+n-1)%n : (hitIndex.value+1)%n
  void openHit(hits.value[index])
}
async function openHit(hit:Hit) {
  selectedHit.value=hit
  void nextTick(()=>searchInput.value?.closest('.ide-sidebar')?.querySelector('.search-hit[aria-current]')?.scrollIntoView({block:'nearest'}))
  await goToSource(hit.path)
  if (activeFile.value?.path===hit.path) editorRef.value?.jumpToLine(hit)
}
const outlineEl = ref<HTMLElement>()
watch([currentHeading,outlineEl], () => {
  outlineEl.value?.querySelector('[aria-current]')?.scrollIntoView({block:'nearest'})
}, {flush:'post'})
const otherChapters = computed<Chapter[]>((previous) => {
  const next = outline.value.sources
  return previous && previous.length === next.length && next.every((c,i) => c === previous[i]) ? previous : next
})
const incomplete = computed(() => outline.value.incomplete)
const isSetting = computed(()=>outline.value.settings.has(activeFile.value?.path || ''))
const formFiles = computed<string[]>((previous)=>{
  const paths=[...outline.value.forms.keys()]
  return previous && previous.length===paths.length && previous.every((p,i)=>p===paths[i]) ? previous : paths
})
const paperName = computed(() => project.value?.title || '')
watch(paperName, name => { if (name) document.title = name + ' · 微光排印' })
const currentChapter=computed(()=>chapters.value.get(activeFile.value?.path || ''))
const library = computed<Library>(() => {
  const chapters = otherChapters.value
  const names: Record<string,string> = {}
  const coverDefinitions:string[]=[]
  for (const chapter of chapters) {
    if (chapter.text && formFiles.value.includes(chapter.path)) {
      for (const line of chapter.text.split('\n')) {
        const def=coverCommand(line.trim())?.definition
        if (def) coverDefinitions.push(def)
      }
    }
    const first = chapter.entries[0]
    const name = first && 'title' in first ? first.title : chapter.name || (first ? '正文' : '文稿')
    names[chapter.path] = formFiles.value.includes(chapter.path) ? '论文信息' : name
  }
  const printed=edition.value?.current && edition.value.inputs?.filter(isPicture)
  return {
    pictures:{
      files:projectFiles.value.pictures,
      context:[templateImages.value,...chapters.map(c=>c.text).filter(s=>s && /\\(?:graphicspath|includegraphics)\b/.test(s))].join('\n'),
      printed:printed && printed.length ? new Set(printed) : undefined,
    },
    preamble:isSetting.value, coverDefinitions,
    classLabels:formLabels.value,
    english:chapters.find(c=>c.path===project.value?.main_file)?.english,
    headings:localNumbers.value, chapters:names, incomplete:incomplete.value, book:book.value, neighbors,
    occurrences(key) {
      return paragraphs.value.flatMap(({path,title,value,offsets,atoms})=>
        atoms.filter(a=>a.cite && a.key?.split(',').some(k=>k.trim()===key)).map(({start,end})=>{
          const before=value.slice(Math.max(0,start-22),start),match=value.slice(start,end),after=value.slice(end,end+14)
          return {text:[title,before+match+after].filter(Boolean).join(' · '),
            open:()=>void openHit({path,title,pos:offsets[start],match,before,after})}
        }))
    },
    openReference(key) {
      for (const owner of [currentChapter.value,...chapters]) {
        const at=owner?.refs.find(r=>r.key===key)?.at
        if (!owner?.text || at===undefined) continue
        const line=owner.text.slice(0,at).split('\n').length
        setWriting(false)
        void goToSource(owner.path,line)
        return
      }
    },
    printedCites:edition.value?.current && edition.value.printed?.citations || numbering.value?.cites,
    superscript:templateSuper.value || chapters.some(c=>c.superscript), handwritten:chapters.some(c=>c.handwritten),
    styles:chapters.flatMap(c => c.styles || []), citations:chapters.flatMap(c => c.citations || []),
    links:chapters.flatMap(c => c.links || []),
    equationStyle:chapters.find(c => c.equationStyle)?.equationStyle,
    captions:numbering.value?.captions,
    numbers:numbering.value?.numbers,
    refs:chapters.flatMap(c => c.refs), targets:chapters.flatMap(c => c.targets),
  }
})
const bibKeys = computed(() => [...new Set([...library.value.refs, ...(chapters.value.get(activeFile.value?.path || '')?.refs || [])].map(r => r.key))])

watch(outline, async ({pending}) => {
  const index = chapters.value
  for (const path of pending) index.set(path,null)
  for (const path of pending) {
    if (index !== chapters.value) return
    try {
      const {content} = await api.readFile(projectId.value, path)
      if (index === chapters.value && activeFile.value?.path !== path && index.get(path) === null) rememberOutline(path, content)
    } catch {
      if (index === chapters.value && index.get(path) === null) {
        index.set(path,undefined)
        toast.show('无法读取 ' + path)
      }
    }
  }
})

function formatBytes(b: number) {
  if (b < 1024) return `${b} B`
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(0)} KB`
  return `${(b / 1024 / 1024).toFixed(1)} MB`
}

function isPdfFile(node: FileNode) {
  return node.kind === 'file' && node.name.toLowerCase().endsWith('.pdf')
}

function rawFileUrl(path: string, download = false) {
  const qs = new URLSearchParams({ path })
  if (download) qs.set('download', 'true')
  return `/api/projects/${encodeURIComponent(projectId.value)}/file/raw?${qs.toString()}`
}

function findNode(nodes: FileNode[], path: string): FileNode | null {
  for (const n of nodes) {
    if (n.path === path) return n
    if (n.children) {
      const found = findNode(n.children, path)
      if (found) return found
    }
  }
  return null
}

function findFirstTextFile(nodes: FileNode[]): FileNode | null {
  for (const n of nodes) {
    if (n.kind === 'file' && n.is_text) return n
    if (n.children) {
      const found = findFirstTextFile(n.children)
      if (found) return found
    }
  }
  return null
}

async function loadWorkspace() {
  const [proj, fileRes, jobs] = await Promise.all([
    api.getProject(projectId.value),
    api.getFiles(projectId.value),
    api.listCompileJobs(projectId.value),
  ])
  if (!project.value) {
    let mode: string | null = null
    try { mode = localStorage.getItem(modeKey) } catch {}
    prose.value = mode !== 'source'
    if (prose.value) {
      sidebarOpen.value = false
      sideTab.value = 'outline'
    }
  }
  project.value = proj
  fileTree.value = fileRes.tree
  storageBytes.value = fileRes.storage_bytes
  quotaBytes.value = fileRes.quota_bytes
  if (proj.last_build_id) latestBuildId.value = proj.last_build_id
  if (jobs.length) {
    latestJob.value = jobs[0]
    if (jobs[0].status === 'queued' || jobs[0].status === 'running') {
      pollJobStatus(jobs[0].id)
    }
  }

  // Open main.tex by default
  if (!activeFile.value || !findNode(fileTree.value, activeFile.value.path)) {
    const recover=recoverChapter(projectId.value,me.value?.id || 0)
    activeFile.value = (recover ? findNode(fileTree.value,recover):null) || findNode(fileTree.value, proj.main_file) || findFirstTextFile(fileTree.value)
  }

}

let refreshSeq=0
async function refreshFiles() {
  const seq=++refreshSeq
  void checkEdition()
  const [res,current]=await Promise.all([api.getFiles(projectId.value),api.getProject(projectId.value)])
  if(disposed || seq!==refreshSeq) return
  if (activeFile.value && activeFile.value.path===project.value?.main_file && !pending.value &&
      !findNode(res.tree,activeFile.value.path) && current.main_file!==activeFile.value.path) {
    activeFile.value = findNode(res.tree,current.main_file) ?? activeFile.value
  }
  project.value=current
  fileTree.value = res.tree
  storageBytes.value = res.storage_bytes
  quotaBytes.value = res.quota_bytes
}

const stopWorkspace=onWorkspaceChange(projectId.value,async ({path,moved})=>{
  markModified()
  if (path && !moved && /\.(?:tex|bib)$/i.test(path)) {
    if (activeFile.value?.path!==path && chapters.value.has(path)) {
      const index=new Map(chapters.value)
      for (const [key,chapter] of index) if (!chapter || key===path) index.delete(key)
      chapters.value=index
    }
    return
  }
  if (moved && path && !pending.value) followMovedFile(path,moved)
  try {
    await refreshFiles()
  } catch {toast.show('项目已变化，暂时无法刷新文件列表。')}
})
function selectFile(node: FileNode) {
  activeFile.value = node
  if (window.innerWidth <= 768) {
    mobilePane.value = 'editor'
  }
}

const dialogState = ref<{
  open: boolean
  mode: 'confirm' | 'prompt'
  title: string
  description: string
  inputLabel: string
  placeholder: string
  initialValue: string
  confirmText: string
  danger: boolean
  onConfirm: ((val: string) => Promise<void> | void) | null
}>({
  open: false,
  mode: 'prompt',
  title: '',
  description: '',
  inputLabel: '',
  placeholder: '',
  initialValue: '',
  confirmText: '确定',
  danger: false,
  onConfirm: null,
})

async function handleDialogConfirm(val: string) {
  const fn = dialogState.value.onConfirm
  dialogState.value.open = false
  if (fn) await fn(val)
}

function promptCreate(kind: 'file' | 'dir') {
  dialogState.value = {
    open: true,
    mode: 'prompt',
    title: kind === 'file' ? '新建文件' : '新建文件夹',
    description: '',
    inputLabel: kind === 'file' ? '相对路径（支持子目录）' : '文件夹路径',
    placeholder: kind === 'file' ? 'chapters/03_results.tex' : 'figures',
    initialValue: kind === 'file' ? 'chapters/new.tex' : 'figures',
    confirmText: '创建',
    danger: false,
    onConfirm: async (path) => {
      try {
        const res = await api.createEntry(projectId.value, path, kind)
        await refreshFiles()
        if (res.warning) toast.show(res.warning, { tone: 'warning', duration: 4000 })
        if (kind === 'file') {
          const node = findNode(fileTree.value, res.path)
          if (node) activeFile.value = node
        }
      } catch (e: any) {
        toast.show(e?.message || '创建失败', { tone: 'danger' })
      }
    },
  }
}

function followMovedFile(path: string, dest: string) {
  const active = activeFile.value?.path
  if (active === path || active?.startsWith(path + '/')) {
    // The move receipt can arrive before the refreshed tree, or while
    // another refresh supersedes it. Keep the editor attached in either case.
    const target = dest + active.slice(path.length)
    activeFile.value = { ...activeFile.value!, path:target, name:target.split('/').pop()! }
  }
}

function promptRename(node: FileNode) {
  dialogState.value = {
    open: true,
    mode: 'prompt',
    title: '重命名',
    description: '',
    inputLabel: '新路径或文件名',
    placeholder: node.path,
    initialValue: node.path,
    confirmText: '保存',
    danger: false,
    onConfirm: async (next) => {
      if (next === node.path) return
      try {
        await confirmProjectEdits(projectId.value)
        const res = await api.renameEntry(projectId.value, node.path, next)
        await refreshFiles()
        followMovedFile(node.path, res.new_path)
        if (res.warning) toast.show(res.warning, { tone: 'warning', duration: 4000 })
      } catch (e: any) {
        toast.show(e?.message || '重命名失败', { tone: 'danger' })
      }
    },
  }
}

function confirmDeleteNode(node: FileNode) {
  dialogState.value = {
    open: true,
    mode: 'confirm',
    title: '删除文件',
    description: `确定删除「${node.path}」？${node.kind === 'dir' ? '该目录下的所有子文件也会一并删除。' : '删除前会自动保留原稿。'}`,
    inputLabel: '',
    placeholder: '',
    initialValue: '',
    confirmText: '确认删除',
    danger: true,
    onConfirm: async () => {
      try {
        await confirmProjectEdits(projectId.value)
        await api.deleteEntry(projectId.value, node.path)
        if (activeFile.value?.path === node.path || activeFile.value?.path.startsWith(node.path + '/')) {
          activeFile.value = null
        }
        await refreshFiles()
        if (!activeFile.value) {
          activeFile.value = findFirstTextFile(fileTree.value)
        }
        toast.show('已删除，原稿可从历史恢复')
      } catch (e: any) {
        toast.show(e?.message || '删除失败', { tone: 'danger' })
      }
    },
  }
}

function expectedEntry() {
  const {main_file,compiler}=project.value!
  return {main_file,compiler}
}
async function updateSettings(changes:Partial<Pick<Project,'title'|'compiler'|'main_file'>>, expected?:ReturnType<typeof expectedEntry>) {
  const previous=project.value!.main_file
  const switching=changes.main_file && changes.main_file!==previous
  if (switching) await confirmProjectEdits(projectId.value)
  project.value=await api.updateProject(projectId.value,{...changes,expected})
  if (switching || changes.compiler) markModified()
  if (switching && activeFile.value?.path===previous) await goToSource(project.value.main_file)
  void checkEdition()
}
async function setMainFile(path: string) {
  try {
    await updateSettings({main_file:path},expectedEntry())
    toast.show(`已设为主文件：${path}`, { tone: 'success' })
  } catch (e: any) {
    toast.show(e?.message || '设置失败', { tone: 'danger' })
  }
}

async function uploadFilesToDir(files: File[], targetDir: string,replaceBase?:string):Promise<void> {
  if (!files.length) return
  try {
    await confirmProjectEdits(projectId.value)
    const res = await api.uploadFiles(projectId.value, files, targetDir,replaceBase)
    await refreshFiles()
    if (res.warnings.length) {
      toast.show(res.warnings[0].warning, { tone: 'warning', duration: 4500 })
    } else {
      const destLabel = targetDir ? `到 ${targetDir}/` : ''
      toast.show(`已上传 ${res.uploaded.length} 个文件${destLabel}`, { tone: 'success' })
    }
  } catch (e: any) {
    if (e.code==='REPLACE_FILES' && e.base) {
      dialogState.value={open:true,mode:'confirm',title:replaceBase?'原稿刚刚变化，请重新核对':'替换同名文件？',description:e.message,
        inputLabel:'',placeholder:'',initialValue:'',confirmText:'替换',danger:true,
        onConfirm:()=>uploadFilesToDir(files,targetDir,e.base)}
      return
    }
    toast.show(e?.message || '上传失败', { tone: 'danger' })
  }
}

async function handleUploadFiles(ev: Event) {
  const input = ev.target as HTMLInputElement
  const files = input.files ? Array.from(input.files) : []
  input.value = ''
  await uploadFilesToDir(files, '')
}

function onTreeDragStart(path: string) {
  draggingPath.value = path
}

function onTreeDragEnd() {
  draggingPath.value = ''
  dropTargetDir.value = null
}

function onTreeRootDragOver(ev: DragEvent) {
  if (!canEdit.value) return
  const types = ev.dataTransfer?.types ? Array.from(ev.dataTransfer.types) : []
  const isExt = types.includes('Files') && !draggingPath.value
  const isNestedInternal = !!draggingPath.value && draggingPath.value.includes('/')
  if (!isExt && !isNestedInternal) {
    dropTargetDir.value = null
    return
  }
  ev.preventDefault()
  if (ev.dataTransfer) {
    ev.dataTransfer.dropEffect = isExt ? 'copy' : 'move'
  }
  dropTargetDir.value = ''
}

function onTreeRootDragLeave(ev: DragEvent) {
  const el = treeScrollEl.value
  if (el && ev.relatedTarget && el.contains(ev.relatedTarget as Node)) return
  dropTargetDir.value = null
}

async function onTreeRootDrop(ev: DragEvent) {
  if (!canEdit.value) return
  const dt = ev.dataTransfer
  if (!dt) return
  const srcPath = dt.getData('application/x-matchtex-path') || draggingPath.value
  onTreeDragEnd()
  if (srcPath) {
    if (!srcPath.includes('/')) return
    ev.preventDefault()
    await handleMoveNode({ srcPath, targetDir: '' })
    return
  }
  const files = dt.files ? Array.from(dt.files) : []
  if (files.length) {
    ev.preventDefault()
    await uploadFilesToDir(files, '')
  }
}

async function handleMoveNode(payload: { srcPath: string; targetDir: string }) {
  const { srcPath, targetDir } = payload
  const baseName = srcPath.split('/').pop() || srcPath
  const nextPath = targetDir ? `${targetDir}/${baseName}` : baseName
  if (nextPath === srcPath) return
  if (targetDir === srcPath || targetDir.startsWith(`${srcPath}/`)) return
  try {
    await confirmProjectEdits(projectId.value)
    const res = await api.renameEntry(projectId.value, srcPath, nextPath)
    await refreshFiles()
    followMovedFile(srcPath, res.new_path)
    if (res.warning) {
      toast.show(res.warning, { tone: 'warning', duration: 4000 })
    } else {
      toast.show(`已移动到 ${res.new_path}`, { tone: 'success' })
    }
  } catch (e: any) {
    toast.show(e?.message || '移动失败', { tone: 'danger' })
  }
}

async function handleDropExternalFiles(payload: { files: File[]; targetDir: string }) {
  await uploadFilesToDir(payload.files, payload.targetDir)
}

async function handlePasteImage(file: File, insert: (snippet: string, path: string) => boolean) {
  const ext = file.type.split('/')[1] || 'png'
  const ts = uniqueLabel()
  const renamed = new File([file], `fig_${ts}.${ext}`, { type: file.type })
  try {
    const res = await api.uploadFiles(projectId.value, [renamed], 'figures')
    await refreshFiles()
    const path = res.uploaded[0]
    if (path) {
      const inserted = insert(
        `\n\\begin{figure}[htbp]\n  \\centering\n  \\includegraphics[width=0.78\\textwidth]{${path}}\n  \\caption{图标题}\n  \\label{fig:${ts}}\n\\end{figure}\n`, path
      )
      if (!inserted) {
        toast.show('图片已上传到 ' + path + '，原稿已变化，未插入正文')
        return
      }
      if (!writing.value) toast.show(`已粘贴上传至 ${path}`, { tone: 'success' })
    }
  } catch (e: any) {
    toast.show(e?.message || '粘贴图片上传失败', { tone: 'danger' })
  }
}

async function copyImageSnippet(path: string) {
  const snippet = `\\begin{figure}[htbp]\n  \\centering\n  \\includegraphics[width=0.78\\textwidth]{${path}}\n  \\caption{图标题}\n\\end{figure}`
  try {
    await navigator.clipboard.writeText(snippet)
    toast.show('插图代码已复制', { tone: 'success' })
  } catch {
    toast.show('未能复制，请检查浏览器的剪贴板权限', { tone: 'warning' })
  }
}

function uniqueLabel() {
  return Array.from(crypto.getRandomValues(new Uint32Array(2)), n => n.toString(36)).join('')
}

function insertTableSnippet() {
  editorRef.value?.insertSnippet(
    `\n\\begin{table}[htbp]\n  \\centering\n  \\caption{表标题}\n  \\label{tab:${uniqueLabel()}}\n  \\begin{tabular}{ccc}\n    \\toprule\n    列1 & 列2 & 列3 \\\\\n    \\midrule\n    数据1 & 数据2 & 数据3 \\\\\n    \\bottomrule\n  \\end{tabular}\n\\end{table}\n`
  )
}

let previewTimer = 0
watch(syncStatus, status => {
  if (status === 'synced' && previewTimer && writing.value) schedulePreview()
})
function cancelPreview() {
  window.clearTimeout(previewTimer)
  previewTimer = 0
}
let awaitingPreview = ''
watch(() => edition.value?.current, current => {
  if (!current || !awaitingPreview) return
  if (activeFile.value?.path === awaitingPreview && writing.value) followWriting()
  awaitingPreview = ''
})
function schedulePreview(delay=1900) {
  awaitingPreview = activeFile.value?.path || ''
  cancelPreview()
  previewTimer = window.setTimeout(() => {
    if (disposed || !canEdit.value || !writing.value) return cancelPreview()
    if (submitting.value || isCompiling.value || editorRef.value?.composing()) {
      schedulePreview(450)
      return
    }
    if (syncStatus.value === 'synced') void triggerCompile(false)
  }, delay)
}

async function downloadWorkspace(ev: MouseEvent) {
  const href = (ev.currentTarget as HTMLAnchorElement).href
  try {
    await confirmProjectEdits(projectId.value)
    window.location.assign(href)
  } catch (e: any) {
    toast.show(e?.message || '文稿尚未同步，请稍后重试', { tone: 'warning' })
  }
}

// Capture before CodeMirror handles Mod-Enter as a line break.
function onCompileShortcut(event: KeyboardEvent) {
  if (!(isApple ? event.metaKey : event.ctrlKey) || event.altKey || event.isComposing) return
  if (writing.value && sideTab.value==='outline' && sidebarOpen.value && event.key.toLowerCase()==='g' && event.target instanceof Element &&
    event.target.closest('.manuscript,.find-prose') && !editorRef.value?.composing()) return stepHit(event)
  if (event.shiftKey) return
  if (writing.value && event.key.toLowerCase()==='f' && event.target instanceof Element &&
    event.target.closest('.manuscript,.find-prose') && !editorRef.value?.composing()) {
    event.preventDefault()
    showSearch()
    return
  }
  if (event.key !== 'Enter' && event.key.toLowerCase() !== 's') return
  if (event.key.toLowerCase() === 's' && event.target instanceof Element && event.target.closest('[role="dialog"]')) {
    event.preventDefault()
    return
  }
  if (!canEdit.value || (event.target instanceof Element && event.target.closest('input, textarea:not([data-index]), select, [role="dialog"]'))) return
  event.preventDefault()
  event.stopPropagation()
  if (!event.repeat) void triggerCompile(false)
}

async function triggerCompile(clean: boolean): Promise<boolean> {
  if (!canEdit.value || submitting.value || editorRef.value?.composing()) return false
  if (isCompiling.value) {
    if (writing.value && previewTimer) {
      schedulePreview(450)
      toast.show('本次排版结束后会更新到最新修改')
    } else toast.show('正在排版，请等本次完成后再更新。')
    return false
  }
  cancelPreview()
  submitting.value = true
  try {
    if (activeFile.value?.is_text && !editorRef.value?.canCompile()) {
      throw new Error('请等文稿连接完成后再更新预览')
    }
    if (activeFile.value?.is_text && editorRef.value && !editorRef.value.isEditorAlignedWithDoc()) {
      throw new Error('检测到当前编辑内容与协同文档暂未对齐，请先复制刚修改的内容并刷新页面')
    }
    await confirmProjectEdits(projectId.value)
    const job = await api.compile(projectId.value, { clean })
    latestJob.value = job
    pollJobStatus(job.id)
    return true
  } catch (e: any) {
    toast.show(e?.message || '发起编译失败', { tone: 'danger' })
    return false
  } finally {
    submitting.value = false
  }
}

async function cleanAndCompile() {
  const ok = await triggerCompile(true)
  if (ok) {
    toast.show('已请求清理缓存并重新编译')
  }
}

async function cancelCompile() {
  try {
    const id = latestJob.value?.id
    if (!id) return
    const result = await api.cancelCompile(projectId.value, id)
    if (latestJob.value?.id !== id) return
    if (result.cancelled) toast.show(writing.value ? '正在取消排版' : '正在取消编译')
    pollJobStatus(id)
  } catch (e: any) {
    toast.show(e?.message || '取消编译失败', { tone: 'danger' })
  }
}

let disposed = false
let pollSeq = 0
function pollJobStatus(jobId: string, failures = 0) {
  if (disposed) return
  const seq = ++pollSeq
  if (pollTimer) window.clearTimeout(pollTimer)
  pollTimer = window.setTimeout(async () => {
    try {
      const job = await api.getCompileJob(projectId.value, jobId)
      if (seq !== pollSeq || latestJob.value?.id !== jobId) return
      latestJob.value = job
      if (job.status === 'queued' || job.status === 'running') {
        pollJobStatus(jobId)
        return
      }
      if (job.status === 'success') {
        latestBuildId.value = job.id
        const percent = job.parsed_logs.find(e => e.message.startsWith('数字后的 %'))
        if (percent) {
          toast.show(percent.message, {
            tone: 'warning', actionLabel: '定位', onAction: () => jumpToLogEntry(percent),
          })
        }
        if (autoLogs && !job.warning_count) setLogs(false)
      } else if (job.status === 'failed' || job.status === 'timeout') {
        if (!logsOpen.value && (!writing.value || window.innerWidth <= 768)) {
          autoLogs = true
          logsOpen.value = true
        }
      }
    } catch (e: any) {
      if (seq !== pollSeq) return
      if (failures < 3) pollJobStatus(jobId, failures + 1)
      else {
        latestJob.value = null
        toast.show(e?.message || '暂时无法获取编译结果，请刷新后查看', { tone: 'warning' })
      }
    }
  }, 650 * (failures + 1))
}

async function ensureFullJobLog() {
  const job = latestJob.value
  if (!job || job.raw_log) return
  try {
    const full = await api.getCompileJob(projectId.value, job.id)
    if (latestJob.value?.id === full.id) {
      latestJob.value = full
    }
  } catch {}
}

watch([logsOpen, logTab], ([open, tab]) => {
  if (open) refreshLogIndicator()
  if (open && tab === 'raw') {
    ensureFullJobLog()
  }
})

async function goToSource(path: string, line?: number | 'chapter' | null) {
  const node = findNode(fileTree.value, path)
  if (!node?.is_text) {
    toast.show('当前工程里找不到对应的源文件')
    return
  }
  selectFile(node)
  await nextTick()
  if (line && activeFile.value?.path === path) editorRef.value?.jumpToLine(line)
}

const glyphs=computed(()=>edition.value?.current ? edition.value.missing_glyphs || [] : [])
type Note=ParsedLogEntry & {action?:string;run?:()=>void}
const notes=computed<Note[]>(()=>{
  const logs=latestJob.value?.parsed_logs || []
  const rows=writing.value && latestJob.value?.status==='success' ? logs.filter(row=>{
    if (row.level==='badbox') return Number(/^Overfull .+? \(([\d.]+)pt/.exec(row.message)?.[1])>=10
    return row.level==='error' || /^(Missing character:|数字后的 %|LaTeX Warning: Float too large)|(?:Citation |Reference |citations|references).*undefined|multiply[ -]defined|undefined (?:references|citations)/.test(row.message)
  }) : logs
  if (rows!==logs && logs.some(row=>row.message.startsWith('LaTeX Font Warning:'))) {
    rows.push({level:'warning',file:null,line:null,raw:'',message:'部分字形使用了替代字体，请核对成稿中的字形和粗细。'})
  }
  const checks=pageChecks.value.map((check):Note=>({level:'warning',file:null,line:null,raw:'',...check}))
  const missing=glyphs.value.map(({character,font}):Note=>({
    level:'warning',file:null,line:null,raw:'',
    message:'PDF 未印出「'+(character || '未知字符')+'」'+(font ? ' · '+font : ''),
    ...(writing.value && character?.trim() ? {action:'查找同字',run:()=>findGlyph(character)} : {}),
  }))
  return checks.concat(missing,missing.length && latestJob.value?.id===displayedId.value ?
    rows.filter(row=>!row.message.startsWith('Missing character:')) : rows)
})
function jumpToLogEntry(entry: Note) {
  if (entry.run) return entry.run()
  void goToSource(entry.file || project.value?.main_file || 'main.tex', entry.line)
}

let navigationRequest = 0
async function openHeading(item: Heading & { path: string }, number?: string) {
  clearTimeout(followTimer)
  const request = ++navigationRequest
  await goToSource(item.path, item.line)
  const id = displayedId.value
  if (!id || !writing.value || !edition.value?.current || window.innerWidth <= 768) return
  try {
    const hit = await pdfRef.value?.headingPosition(item.title,number)
      ?? (await api.synctexForward(projectId.value, id, item.path, item.line, 1))[0]
    if (hit && request === navigationRequest && id === displayedId.value && activeFile.value?.path === item.path) {
      pdfRef.value?.scrollToSyncTarget(hit)
    }
  } catch { /* Some templates do not ship SyncTeX. The heading is still editable. */ }
}

// Follow an intentional click, never each keystroke, scroll or inverse jump.
let followTimer = 0
function followWriting() {
  clearTimeout(followTimer)
  if (window.innerWidth <= 768 || !edition.value?.current) return
  const path = activeFile.value?.path
  followTimer = window.setTimeout(() => {
    if (path === activeFile.value?.path && writing.value && edition.value?.current) void doForwardSync(true)
  }, 160)
}
async function doForwardSync(follow = false) {
  if (focused.value) {
    if (follow) return
    focused.value=false
    await nextTick()
  }
  if (!activeFile.value || !editorRef.value) return
  const id = displayedId.value
  if (!id) return
  const path = activeFile.value.path
  const request = ++navigationRequest
  const pos = editorRef.value.getCursorLocation()
  try {
    const targets = await api.synctexForward(
      projectId.value, id,
      activeFile.value.path,
      pos.line,
      pos.col
    )
    if (id !== displayedId.value || request !== navigationRequest || path !== activeFile.value?.path) return
    if (follow && (!edition.value?.current || !targets.length)) return
    if (targets.length) {
      if (window.innerWidth <= 768) {
        mobilePane.value = 'pdf'
        await nextTick()
      }
      pdfRef.value?.scrollToSyncTarget(targets[0], follow)
    } else {
      toast.show('当前行未找到对应的 PDF 位置')
    }
  } catch (e: any) {
    if (!follow) toast.show(e?.message || '定位失败', { tone: 'warning' })
  }
}

async function handleInverseSync(payload: { page: number; x: number; y: number }) {
  const id = displayedId.value
  if (!id) return
  clearTimeout(followTimer)
  const request = ++navigationRequest
  try {
    const target = await api.synctexInverse(
      projectId.value, id,
      payload.page,
      payload.x,
      payload.y
    )
    if (id !== displayedId.value || request !== navigationRequest) return
    if (!target) {
      toast.show('未匹配到对应源码行')
      return
    }
    await goToSource(target.file, target.line)
  } catch (e: any) {
    toast.show(e?.message || '反向定位失败', { tone: 'warning' })
  }
}

async function openWordCount() {
  wordCountOpen.value = true
  if (wordCountLoading.value) return
  wordCount.value = null
  wordCountLoading.value = true
  try {
    if (hasPendingEdits(projectId.value)) await confirmProjectEdits(projectId.value)
    wordCount.value = await api.wordCount(projectId.value)
  } catch (e: any) {
    wordCountOpen.value = false
    toast.show(e?.message || '统计失败', { tone: 'danger' })
  } finally {
    wordCountLoading.value = false
  }
}

async function saveSettings(payload: {
  changes: Partial<Pick<Project,'title'|'compiler'|'main_file'>>
  expected?: Pick<Project,'main_file'|'compiler'>
  editor_prefs: EditorPrefs
  theme_pref: MeResponse['theme_pref']
}) {
  try {
    if (canEdit.value && Object.keys(payload.changes).length) {
      await updateSettings(payload.changes,payload.expected)
    }
    if (me.value) {
      await updateEditorPrefs(payload.editor_prefs, payload.theme_pref)
    }
    settingsOpen.value = false
    toast.show('设置已保存', { tone: 'success' })
  } catch (e: any) {
    toast.show(e?.message || '保存失败', { tone: 'danger' })
  }
}

async function reopenWorkspace(restored=true) {
  markModified()
  const prevPath = !restored && activeFile.value?.path
  activeFile.value = null
  await refreshFiles()
  activeFile.value =
    (prevPath ? findNode(fileTree.value, prevPath) : null) ||
    (project.value?.main_file ? findNode(fileTree.value, project.value.main_file) : null) ||
    findFirstTextFile(fileTree.value)

}

function startResize(target: 'sidebar' | 'pdf', ev: MouseEvent) {
  ev.preventDefault()
  const startX = ev.clientX
  const startSidebar = sidebarWidth.value
  const startPdfPct = pdfWidthPct.value
  const totalW = window.innerWidth

  function onMove(e: MouseEvent) {
    const dx = e.clientX - startX
    if (target === 'sidebar') {
      sidebarWidth.value = Math.max(175, Math.min(360, startSidebar + dx))
    } else {
      const nextPct = startPdfPct - (dx / totalW) * 100
      pdfWidthPct.value = Math.max(24, Math.min(64, nextPct))
    }
  }
  function onUp() {
    window.removeEventListener('mousemove', onMove)
    window.removeEventListener('mouseup', onUp)
    window.removeEventListener('blur', onUp)
  }
  window.addEventListener('mousemove', onMove)
  window.addEventListener('mouseup', onUp)
  window.addEventListener('blur', onUp)
}

async function refreshPresence() {
  try {
    peers.value = await api.presence(projectId.value)
  } catch (e) {
    if (hosted && !disposed && e instanceof ApiError && e.status === 403) {
      if (presenceTimer) window.clearInterval(presenceTimer)
      if (pending.value || document.querySelector('[data-unsaved="true"]')) {
        toast.show('协作权限已取消，请复制尚未保存的内容。', { tone: 'warning' })
        return
      }
      project.value = null
      accessError.value = '你已不在这篇论文的协作者名单中。'
    }
  }
}


const narrow = matchMedia('(max-width: 768px)')
const compact = matchMedia('(min-width: 769px) and (max-width: 1030px)')
function fitWorkspace() {
  if (innerWidth<=768) focused.value=false
  if (compact.matches) sidebarOpen.value=false
}
onMounted(async () => {
  compact.addEventListener('change',fitWorkspace)
  narrow.addEventListener('change',fitWorkspace)
  await loadMe().catch(() => {})
  if (disposed) return
  try {
    await loadWorkspace()
  } catch (e: any) {
    if (disposed || e?.status === 401) return
    accessError.value = e?.message || '你没有访问该项目的权限'
    toast.show(accessError.value, { tone: 'danger' })
    return
  }
  if (disposed) return
  fitWorkspace()
  refreshPresence()
  refreshSideIndicator()
  refreshMobileIndicator()
  document.addEventListener('keydown', onCompileShortcut, true)
  document.addEventListener('visibilitychange', checkEdition)
  presenceTimer = window.setInterval(() => {
    void refreshPresence()
    // Don’t invalidate a slow version check with the next timer tick.
    if (!checkingEdition) void checkEdition()
  }, 5000)
})

onBeforeUnmount(() => {
  compact.removeEventListener('change',fitWorkspace)
  narrow.removeEventListener('change',fitWorkspace)
  clearTimeout(followTimer)
  stopWorkspace()
  disposed = true
  window.clearTimeout(previewTimer)
  ++pollSeq
  document.removeEventListener('keydown', onCompileShortcut, true)
  document.removeEventListener('visibilitychange', checkEdition)
  if (pollTimer) window.clearTimeout(pollTimer)
  if (presenceTimer) window.clearInterval(presenceTimer)
})
</script>

<style scoped>
.cite-note { width:6px; height:6px; border-radius:50%; background:var(--warning-text); }
.proof-note { display:flex; flex-wrap:wrap; padding:3px 12px; align-items:center; justify-content:center; gap:8px; min-height:34px; background:var(--brand-soft); color:var(--brand-text); font-size:13px; }
.proof-note > span {overflow-wrap:anywhere}
.proof-note a { text-decoration:none }
.ide-root {
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-canvas);
}

.access-error-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
}

.access-error-card {
  width: min(420px, 100%);
  padding: 28px 24px;
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  border: 1px solid var(--border-strong);
  box-shadow: var(--shadow-elevated);
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  gap: 12px;
}

.access-error-ic {
  color: var(--brand-text);
}

.access-error-title {
  margin: 0;
  font-size: 17px;
  font-weight: 600;
  color: var(--text-primary);
}

.access-error-desc {
  margin: 0 0 4px;
  font-size: 13.5px;
  line-height: 1.6;
  color: var(--text-secondary);
}

.ide-topbar {
  height: 50px;
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.top-left,
.top-right {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.paper-name:enabled:hover { background:var(--bg-subtle); cursor:pointer }
.paper-name {
  color:inherit;
  font:inherit;
  background:none;
  border:0;
  padding:4px 6px;
  border-radius:var(--radius-sm);
  max-width: 280px;
  font-size: 14.5px;
  font-weight: 600;
}

.peer-stack {
  display: inline-flex;
  margin-left: 4px;
}

.peer-dot {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-pill);
  background: var(--brand-soft);
  color: var(--brand-text);
  border: 1.5px solid var(--bg-surface);
  font-size: 11px;
  font-weight: 600;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  margin-left: -6px;
}

.peer-dot:first-child {
  margin-left: 0;
}

@media (min-width:769px) { .top-right {flex-shrink:0} }
@media (max-width: 1130px) {
  .top-label {
    display: none;
  }
}
@media (hover: hover) and (pointer: fine) {
  .focus-mode {margin-left:2px}
  @media (min-width:961px) { .compile-group .top-label {display:inline} }
}

.pdf-download { text-decoration:none; min-width:100px; }
.top-right {gap:4px}
.connect-agent {padding:0;gap:5px;min-height:32px;border:0;background:transparent;color:var(--brand-text);font-size:13px}
.ai-clue {display:inline-flex;align-items:center;gap:1px;font-weight:500}
[data-theme="light"] .connect-agent:not(:hover,:focus-visible) .ai-clue {color:#315FA6}
.ai-words {height:22px;line-height:22px;overflow:hidden}
@media (prefers-reduced-motion:no-preference) {
  .ai-words > span {display:block;animation:ai-words 6s}
  @keyframes ai-words {
    0%,28% {transform:translateY(0)}
    34%,73% {transform:translateY(-22px)}
    79%,100% {transform:translateY(-44px)}
  }
}
.ai-clue svg {margin-right:1px;flex-shrink:0}
.ai-cta {height:32px;display:flex;align-items:center;gap:6px;padding:0 11px;border-radius:7px;background:color-mix(in srgb,#8cb8f4 17%,transparent);font-weight:600;transition:background-color var(--dur-fast) var(--ease-out)}
.connect-agent:is(:hover,[aria-expanded=true]) .ai-cta {background:color-mix(in srgb,#8cb8f4 30%,transparent)}
.agent-hint {animation:agent-hint 950ms var(--ease-out)}
@keyframes agent-hint {
  25% {box-shadow:0 0 0 4px color-mix(in srgb,var(--brand-text) 26%,transparent)}
}
@media (max-width:960px) { .ai-clue {position:absolute;visibility:hidden} }
.focus-mode .reopen {transform:rotate(180deg)}
.tools-divider,.ai-clue::before {height:18px;border-left:1px solid var(--border-strong);margin-inline:6px}
.ai-clue::before {content:"";margin-right:10px}
.top-right .btn-sm {white-space:nowrap}
@media (min-width:769px) {
  .ide-body.focused {position:relative}
  .focused > .resizer:has(+ .ide-pdf) {display:none}
  .focused .ide-pdf {position:absolute;visibility:hidden;right:0;inset-block:0}
}
@media (max-width:768px) {
  .focus-mode,.tools-divider {display:none}
  .pdf-download {min-width:0}
}

.compile-group {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.compile-group .btn-primary {
  min-width: 72px;
}

.count-pill {
  padding: 0 5px;
  border-radius: var(--radius-pill);
  font-size: 11px;
  font-weight: 600;
}

.count-pill.err {
  background: var(--danger-soft);
  color: var(--danger-text);
}

.count-pill.warn {
  background: var(--warning-soft);
  color: var(--warning-text);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

.ide-body {
  flex: 1;
  display: flex;
  min-height: 0;
  overflow: hidden;
}

/* Leave room for both columns and the two resize handles. */
@media (min-width: 769px) {
  .ide-sidebar { max-width: calc(100% - 528px); }
}

/* 左栏 */
.ide-sidebar {
  display: flex;
  flex-direction: column;
  background: var(--bg-surface);
  border-right: 1px solid var(--border-hairline);
  flex-shrink: 0;
  min-height: 0;
}

.side-tabs {
  display: grid;
  grid-template-columns: 1fr 1fr;
  border-bottom: 1px solid var(--border-hairline);
  flex-shrink: 0;
}

.side-tab {
  position: relative;
  z-index: 1;
  height: 36px;
  border: none;
  background: transparent;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: color var(--dur-fast) var(--ease-out), background-color var(--dur-instant) var(--ease-out);
}

.side-tab:hover:not(.active) {
  color: var(--text-primary);
  background: var(--bg-subtle);
}

.side-tab.active {
  color: var(--brand-text);
  font-weight: 600;
}

.side-pane-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.side-toolbar {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 5px 6px;
  border-bottom: 1px solid var(--border-hairline);
}

.upload-trigger {
  position: relative;
  overflow: hidden;
}

.sr-input {
  position: absolute;
  inset: 0;
  opacity: 0;
  cursor: pointer;
}

.tree-scroll,
.outline-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 6px 0;
}

.tree-scroll.is-root-drop {
  background: color-mix(in srgb, var(--brand-soft) 35%, transparent);
  outline: 1.5px dashed var(--brand-fill);
  outline-offset: -4px;
}

.find-prose { display:flex; align-items:center; gap:7px; padding:8px 11px; color:var(--text-tertiary); border-bottom:1px solid var(--border-hairline); }
.find-prose input { flex:1; min-width:0; background:none; border:0; color:var(--text-primary); outline:none; font-size:13px; }
.find-prose:focus-within { color:var(--brand-text); border-color:var(--brand-text); }
.search-hit { overflow-wrap:anywhere; }
.search-hit small { display:block; color:var(--text-secondary); margin-bottom:2px; }
.search-hit mark { background:var(--brand-soft); color:var(--brand-text); font-weight:600; }

.outline-empty {
  padding: 24px 12px;
  text-align: center;
  font-size: 12.5px;
  color: var(--text-tertiary);
}

.chapter-number { font-variant-numeric:tabular-nums; margin-right:7px; color:var(--text-secondary); }
.outline-entry {position:relative}
.outline-entry:has(.section-menu) .outline-row {padding-right:30px}
.section-menu {position:absolute;inset-block:0;right:3px;margin-block:auto;width:24px;height:24px;padding:0}
@media (hover:hover) {
  .outline-entry:not(:hover,:focus-within,:has([aria-current],[aria-expanded=true])) .section-menu {opacity:0}
}
.outline-row {
  display: block;
  width: 100%;
  text-align: left;
  padding: 6px 10px;
  border: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 13px;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: background-color var(--dur-instant) var(--ease-out), color var(--dur-instant) var(--ease-out);
}


.outline-row[aria-current] { color:var(--brand-text); background:var(--brand-soft); }
.outline-row:hover {
  background: var(--bg-subtle);
  color: var(--brand-text);
}

.outline-row:active {
  background: var(--bg-pressed);
}

.side-footer {
  padding: 8px 12px 10px;
  border-top: 1px solid var(--border-hairline);
}

.quota-line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11.5px;
  color: var(--text-secondary);
  margin-bottom: 5px;
}

.quota-bar {
  height: 4px;
  border-radius: var(--radius-xs);
  background: var(--bg-subtle);
  overflow: hidden;
}

.quota-fill {
  height: 100%;
  background: var(--brand-fill);
  transition: width var(--dur-emphasis) var(--ease-out);
}

/* 拖拽分割线 */
.resizer {
  width: 4px;
  cursor: col-resize;
  background: transparent;
  transition: background var(--dur-press);
  flex-shrink: 0;
}

.resizer:hover {
  background: var(--brand-soft);
}

/* 中栏 */
.ide-center {
  flex: 1;
  min-width: 260px;
  display: flex;
  flex-direction: column;
  background: var(--bg-surface);
  overflow: hidden;
}

.view-switch {
  display:flex; flex-shrink:0; padding:2px; gap:2px; margin-right:5px;
  background:var(--bg-subtle); border-radius:7px;
}
.view-switch button {
  background:none; color:var(--text-secondary); font:500 12px var(--font-sans);
  border:0; padding:3px 10px; border-radius:5px; cursor:pointer;
}
.view-switch button[aria-pressed=true] {
  color:var(--brand-text); background:var(--bg-elevated); box-shadow:0 1px 3px var(--border-hairline);
}
.editor-subbar {
  flex:none;
  min-height: 36px;
  padding: 4px 10px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-bottom: 1px solid var(--border-hairline);
}

.subbar-left,
.subbar-tools {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.subbar-tools { flex-shrink: 0; max-width:100%; }
.subbar-left {max-width:100%;flex-shrink:0}
.subbar-left > :not(.active-file-path) {flex:none}
.subbar-left:has(.active-file-path) {flex:1 1 150px}
.subbar-tools .paragraph-style {min-width:80px;justify-content:space-between}
.layout-agent {color:var(--brand-text);font-weight:550;gap:4px}
.layout-agent b {background:var(--brand-soft);border-radius:4px;padding:0 4px;font-size:11px;line-height:17px;letter-spacing:.05em}
.layout-agent[aria-expanded=true] {color:var(--brand-text);background:var(--brand-soft)}
@media (max-width:760px) {
  .subbar-tools .paragraph-style {min-width:56px}
}
.paper-bar { container-type:inline-size; flex-wrap:wrap; }
@container (max-width: 780px) {
  .paper-bar .subbar-tools .btn-sm { padding-inline:5px; }
  .paper-bar .subbar-tools .paragraph-style {min-width:56px}
  .paper-bar .subbar-tools .btn-sm svg { display:none; }
  .paper-bar .active-file-path { display:none; }
}
@container (max-width: 592px) {
  .paper-bar .edit-step { min-width:24px;width:24px;padding:3px; }
  .paper-bar .view-switch { margin-right:0; }
  .paper-bar .view-switch button { padding-inline:5px; }
  .paper-bar .subbar-tools,.paper-bar .subbar-left { gap:1px; }
  .paper-bar .subbar-tools .btn-sm { padding-inline:3px; }
}
@container (max-width: 440px) {
  .paper-bar .subbar-left { width:100%; }
  .paper-bar .subbar-tools { width:100%; justify-content:space-between; overflow-x:auto; }
}
@container (max-width: 320px) {
  .paper-bar .subbar-tools .btn-sm {padding-inline:2px;font-size:12px}
  .paper-bar .subbar-tools .paragraph-style {min-width:50px}
}

.subbar-divider {
  width: 1px;
  height: 14px;
  margin: 0 2px;
  background: var(--border-hairline);
}

.active-file-path {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.editor-stage {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.pdf-file-viewer {
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-canvas);
}

.pdf-file-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 6px 12px;
  border-bottom: 1px solid var(--border-hairline);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.pdf-file-meta {
  font-size: 12px;
  color: var(--text-secondary);
  min-width: 0;
}

.pdf-file-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.pdf-file-frame {
  flex: 1;
  width: 100%;
  border: none;
  background: var(--bg-canvas);
}

.image-viewer,
.editor-placeholder {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 24px;
  color: var(--text-secondary);
}

.preview-img {
  max-width: 90%;
  max-height: 68%;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
}

.img-meta {
  font-size: 12.5px;
}

/* 日志面板（平滑展开收起 + 滑动 Tab 胶囊） */
.log-drawer {
  height: 210px;
  display: flex;
  flex-direction: column;
  border-top: 1px solid var(--border-strong);
  background: var(--bg-surface);
  flex-shrink: 0;
  overflow: hidden;
  will-change: transform, opacity, height;
}

.log-slide-enter-active {
  transition:
    height var(--dur-normal) var(--ease-out),
    opacity var(--dur-normal) var(--ease-out),
    transform var(--dur-normal) var(--ease-out);
}
.log-slide-leave-active {
  transition:
    height var(--dur-fast) var(--ease-in),
    opacity var(--dur-fast) var(--ease-in),
    transform var(--dur-fast) var(--ease-in);
}
.log-slide-enter-from,
.log-slide-leave-to {
  height: 0;
  opacity: 0;
  transform: translate3d(0, 10px, 0);
}

.log-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 4px 10px;
  border-bottom: 1px solid var(--border-hairline);
}

.log-tabs {
  display: inline-flex;
  gap: 4px;
}

.log-tab-pill {
  border-radius: var(--radius-xs);
  background: var(--brand-soft);
}

.log-tab {
  position: relative;
  z-index: 1;
  padding: 4px 8px;
  border: none;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-secondary);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  transition: color var(--dur-fast) var(--ease-out), background-color var(--dur-instant) var(--ease-out);
}

.log-tab:hover:not(.active) {
  color: var(--text-primary);
  background: var(--bg-subtle);
}

.log-tab.active {
  color: var(--brand-text);
  font-weight: 600;
}

.log-list {
  flex: 1;
  overflow-y: auto;
}

.log-empty {
  padding: 28px;
  text-align: center;
  font-size: 13px;
  color: var(--text-secondary);
}

.log-item {
  width: 100%;
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 12px;
  border: none;
  border-bottom: 1px solid var(--border-hairline);
  background: transparent;
  color: var(--text-primary);
  font-size: 12.5px;
  line-height: 1.45;
  text-align: left;
  cursor: pointer;
}

.log-item:disabled {cursor:default}
.log-item:enabled:hover {
  background: var(--bg-subtle);
}

.ic-err { color: var(--danger-text); flex-shrink: 0; margin-top: 2px; }
.ic-warn { color: var(--warning-text); flex-shrink: 0; margin-top: 2px; }

.log-loc {
  color: var(--brand-text);
  font-size: 12px;
  flex-shrink: 0;
  margin-top: 1px;
}

.search-summary { padding:8px 12px; color:var(--text-secondary); font-size:12px }
.log-msg {
  flex: 1;
  min-width: 0;
  white-space: normal;
  word-break: break-word;
}

.raw-log {
  flex: 1;
  margin: 0;
  padding: 10px 12px;
  overflow: auto;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-secondary);
  white-space: pre-wrap;
  word-break: break-word;
}

/* 极细状态栏 */
.status-bar {
  height: 28px;
  white-space: nowrap;
  gap: 12px;
  overflow: hidden;
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-top: 1px solid var(--border-hairline);
  background: var(--bg-surface);
  font-size: 12px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.status-left,
.status-right {
  display: flex;
  align-items: center;
  gap: 12px;
}

.status-left { flex-shrink: 0; }
.status-right { min-width: 0; }
.status-right > span { overflow: hidden; text-overflow: ellipsis; }

.sync-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-weight: 500;
}

.sync-pill[data-state="synced"] {
  color: var(--success-text);
}

.sync-pill[data-state="offline"] {
  color: var(--danger-text);
}

/* 右栏 */
.ide-pdf {
  min-width: 260px;
  border-left: 1px solid var(--border-hairline);
  overflow: hidden;
}

.wc-grid {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border-hairline);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.wc-row {
  display: flex;
  justify-content: space-between;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-hairline);
}

.wc-row:last-child {
  border-bottom: none;
}

.wc-loading {
  padding: 20px;
  text-align: center;
  color: var(--text-secondary);
}

.mobile-pane-bar {
  display: none;
}

@media (max-width: 768px) {
  .ide-topbar {
    padding: 0 8px;
    gap: 6px;
  }

  .top-left,
  .top-right {
    gap: 3px;
  }

  .top-left {flex: 1 1 0}
  .top-right .has-notice {display:none}
  .top-right .count-pill {display:none}
  .top-left .editor-logo {display:none}

  .top-right {
    flex: 0 1 auto;
    justify-content: flex-start;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .pdf-download {order:-3}
  .top-right .pdf-download {font-size:12px}
  .proof-note .btn-sm {padding-inline:5px}
  .top-right:focus-within .btn:focus-visible {outline-offset:-2px}
  .compile-group {order:-2}
  .compile-group .btn-primary {min-width:0}
  @media (max-width: 420px) {
    .top-right .pdf-download svg {display:none}
    .top-right .connect-agent svg {display:none}
    .top-right .btn-sm {gap:2px}
    .top-right .compile-group .btn-sm:has(+button) {display:none}
    .top-right .compile-group .btn-sm + button {width:28px}
  }
  .connect-agent { order: -1; }
  .ai-cta {padding-inline:6px;gap:4px;font-size:12px}
  .proof-note {gap:4px;padding:3px 6px;font-size:12px}
  .subbar-tools .btn-sm { padding-inline: 5px; }
  .subbar-tools { gap: 2px; }

  .top-right::-webkit-scrollbar {
    display: none;
  }

  .full-label {display:none}
  .top-right .btn-sm {
    padding: 4px 6px;
    flex-shrink: 0;
  }
  @media (max-width: 350px) {
    .top-right .btn-sm {padding-inline:4px}
  }

  .paper-name {
    max-width: 96px;
    font-size: 13.5px;
    padding: 4px 4px;
  }

  .peer-stack {
    display: none;
  }

  .mobile-pane-bar {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    background: var(--bg-surface);
    border-bottom: 1px solid var(--border-hairline);
    flex-shrink: 0;
  }

  .mobile-pane-btn {
    position: relative;
    z-index: 1;
    height: 36px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
    transition: color var(--dur-fast) var(--ease-out);
  }

  .mobile-pane-btn.active {
    color: var(--brand-text);
    font-weight: 600;
  }

  .toggle-sidebar, .resizer {
    display: none;
  }

  .ide-body[data-mobile-pane="files"] .ide-sidebar {
    display: flex !important;
    width: 100% !important;
    border-right: none;
  }
  .ide-body[data-mobile-pane="files"] .ide-center,
  .ide-body[data-mobile-pane="files"] .ide-pdf {
    display: none !important;
  }

  .ide-body[data-mobile-pane="editor"] .ide-center {
    display: flex !important;
    width: 100% !important;
    min-width: 0;
  }
  .ide-body[data-mobile-pane="editor"] .ide-sidebar,
  .ide-body[data-mobile-pane="editor"] .ide-pdf {
    display: none !important;
  }

  .ide-body[data-mobile-pane="pdf"] .ide-pdf {
    display: flex !important;
    flex-direction: column;
    width: 100% !important;
    min-width: 0;
    border-left: none;
  }
  .ide-body[data-mobile-pane="pdf"] .ide-sidebar,
  .ide-body[data-mobile-pane="pdf"] .ide-center {
    display: none !important;
  }
}
</style>
