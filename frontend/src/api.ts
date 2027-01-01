import type {
  CompileJob,
  EditorPrefs,
  FileDiff,
  FileNode,
  MeResponse,
  PeerPresence,
  Project,
  Snapshot,
  SyncTexPdfTarget,
  SyncTexSourceTarget,
  TemplateMeta,
  WordCountResult,
} from './types'

export class ApiError extends Error {
  status: number
  code?: string

  constructor(msg: string, status: number, code?: string, readonly base?:string) {
    super(msg)
    this.status = status
    this.code = code
  }
}

// Only repeat a failed transport for the two read-only chapter requests.
// Conflicts, permissions and writes must reach their normal handlers unchanged.
async function readChapter<T>(url:string) {
  try { return await request<T>(url) }
  catch (error) {
    if (!(error instanceof TypeError) || !navigator.onLine) throw error
    return request<T>(url)
  }
}

export const hosted = import.meta.env.MODE === 'server'

export async function request<T>(
  url: string,
  options: RequestInit = {},
): Promise<T> {
  const headers = new Headers(options.headers)
  if (!(options.body instanceof FormData) && options.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  const res = await fetch(url, {
    ...options,
    headers,
    credentials: 'include',
  })

  const json = await res.json().catch(() => null)
  if (!res.ok || !json?.success) {
    if (hosted && res.status === 401 && url !== '/api/session') {
      window.dispatchEvent(new Event('matchtex-login'))
    }
    throw new ApiError(
      json?.msg || `请求失败（HTTP ${res.status}）`,
      res.status,
      json?.code,
      json?.base
    )
  }
  return json.data as T
}

export interface AgentConnection {
  id: string
  name: string
  project_id: string | null
  created_at: string
  expires_at: string
}

export const api = {
  // User & preferences
  getMe: () =>
    request<MeResponse>('/api/me'),
  updateMe: (payload: { theme_pref?: string; editor_prefs?: EditorPrefs }) =>
    request<MeResponse>('/api/me', { method: 'PATCH', body: JSON.stringify(payload) }),
  getTemplates: () => request<TemplateMeta[]>('/api/templates'),

  // Projects
  listProjects: () => request<Project[]>('/api/projects'),
  createProject: (payload: {
    title: string
    description?: string
    template_code?: string
    compiler?: string
  }) => request<Project>('/api/projects', { method: 'POST', body: JSON.stringify(payload) }),
  importProjectZip: (file: File, title?: string, materials: File[] = [], mainFile?: string) => {
    const fd = new FormData()
    if (title) fd.append('title', title)
    if (mainFile) fd.append('main_file',mainFile)
    fd.append('file', file)
    for (const item of materials) fd.append('material',item,item.name)
    return request<Project>('/api/projects/import-zip', { method: 'POST', body: fd })
  },
  getProject: (id: string) =>
    request<Project>(`/api/projects/${encodeURIComponent(id)}`),
  updateProject: (
    id: string,
    payload: {
      title?: string
      description?: string
      compiler?: string
      main_file?: string
      is_archived?: boolean
      expected?: Pick<Project,'main_file'|'compiler'>
    }
  ) => request<Project>(`/api/projects/${id}`, { method: 'PATCH', body: JSON.stringify(payload) }),
  deleteProject: (id: string) => request<{ deleted: boolean }>(`/api/projects/${id}`, { method: 'DELETE' }),
  duplicateProject: (id: string) =>
    request<Project>(`/api/projects/${id}/duplicate`, { method: 'POST' }),

  // Files
  getFiles: (id: string) =>
    request<{ tree: FileNode[]; storage_bytes: number; quota_bytes: number }>(
      `/api/projects/${id}/files`
    ),
  fileRevision: (id: string, path: string) => {
    const query = new URLSearchParams({ path })
    return readChapter<{ revision: string }>(`/api/projects/${id}/file/revision?${query}`)
  },
  readFile: (id: string, path: string) =>
    readChapter<{ path: string; is_text: boolean; content: string; size?: number }>(
      `/api/projects/${id}/file?path=${encodeURIComponent(path)}`
    ).then(file=>({...file,content:file.content.replace(/\r\n/g,'\n')})),
  saveFile: (id: string, path: string, content: string, base?:string) =>
    request<{ path: string; saved: boolean }>(`/api/projects/${id}/file`, {
      method: 'PUT',
      body: JSON.stringify({ path, content, base }),
    }),
  createEntry: (id: string, path: string, kind: 'file' | 'dir', content = '') =>
    request<{ path: string; kind: string; warning?: string | null }>(`/api/projects/${id}/file`, {
      method: 'POST',
      body: JSON.stringify({ path, kind, content }),
    }),
  deleteEntry: (id: string, path: string) =>
    request<{ deleted: string }>(`/api/projects/${id}/file?path=${encodeURIComponent(path)}`, {
      method: 'DELETE',
    }),
  renameEntry: (id: string, old_path: string, new_path: string) =>
    request<{ old_path: string; new_path: string; warning?: string | null }>(
      `/api/projects/${id}/file/rename`,
      { method: 'POST', body: JSON.stringify({ old_path, new_path }) }
    ),
  uploadFiles: (id: string, files: File[], dir = '', replaceBase?:string) => {
    const fd = new FormData()
    if (dir) fd.append('dir', dir)
    if (replaceBase) fd.append('replace_base',replaceBase)
    for (const f of files) {
      fd.append('file', f, f.name)
    }
    return request<{
      uploaded: string[]
      warnings: Array<{ path: string; warning: string }>
      storage_bytes: number
    }>(`/api/projects/${id}/upload`, { method: 'POST', body: fd })
  },

  // Compilation, SyncTeX, Wordcount, Presence
  compile: (id: string, opts?: { clean?: boolean; compiler?: string; main_file?: string }) =>
    request<CompileJob>(`/api/projects/${id}/compile`, {
      method: 'POST',
      body: JSON.stringify(opts || {}),
    }),
  cancelCompile: (id: string, buildId: string) =>
    request<{ cancelled: boolean }>(`/api/projects/${id}/compile/cancel?build_id=${encodeURIComponent(buildId)}`, { method: 'POST' }),
  listCompileJobs: (id: string) =>
    request<CompileJob[]>(`/api/projects/${id}/compile/jobs`),
  getCompileJob: (id: string, jobId: string) =>
    request<CompileJob>(`/api/projects/${id}/compile/jobs/${encodeURIComponent(jobId)}`),
  buildSource: (id: string, buildId: string, verify=false) =>
    request<{ inputs?:string[]; risks?:string[]; missing_glyphs?:import('./types').MissingGlyph[]; main_file?:string; current: boolean | null; backup: boolean; printed?: import('./types').Printed; reference_notes?: string[]; last_build_id: string | null }>('/api/projects/' + id + '/compile/jobs/' + buildId + '/source'+(verify?'?verify=true':'')),
  proofStatus: (id: string) =>
    request<{ running: boolean; latest: string | null }>('/api/projects/' + id + '/proofs'),
  reviewProof: (id: string, proof: string) =>
    request<{
      title: string
      original_build?: string | null
      reference_notes?: string[]
      changes: { path: string; added: boolean; lines: { before: number | null; after: number | null; text: string; focus?: { a: number; b: number } }[] | null }[]
      issues: { message: string; file: string | null; line: number | null }[]
      warnings: number
      messages: string[]
    }>(`/api/projects/${id}/proofs/${proof}`),
  applyProof: (id: string, proof: string) =>
    request<{ build_id: string }>(`/api/projects/${id}/proofs/${proof}/apply`, { method: 'POST' }),
  synctexForward: (id: string, buildId: string, file: string, line: number, column = 0) =>
    request<SyncTexPdfTarget[]>(
      `/api/projects/${id}/synctex/forward?build_id=${encodeURIComponent(buildId)}&file=${encodeURIComponent(file)}&line=${line}&column=${column}`
    ),
  synctexInverse: (id: string, buildId: string, page: number, x: number, y: number) =>
    request<SyncTexSourceTarget | null>(
      `/api/projects/${id}/synctex/inverse?build_id=${encodeURIComponent(buildId)}&page=${page}&x=${x.toFixed(2)}&y=${y.toFixed(2)}`
    ),
  wordCount: (id: string) =>
    request<WordCountResult>(`/api/projects/${id}/wordcount`),
  presence: (id: string) =>
    request<PeerPresence[]>(`/api/projects/${id}/presence`),

  // Snapshots
  writingSessions: (id:string) => request<{id:string;path:string;at:string}[]>(`/api/projects/${id}/writing-history`),
  savedText: (id:string,session:string,index?:number) => {
    const query=new URLSearchParams({session})
    if(index!==undefined) query.set('index',String(index))
    return request<{version:{path:string;at:number;count:number;index:number;position:number;content:string};base:string|null;identical:boolean}>(
      `/api/projects/${id}/writing-history?${query}`)
  },
  listSnapshots: (id: string) => request<Snapshot[]>(`/api/projects/${id}/snapshots`),
  createSnapshot: (id: string, label: string) =>
    request<Snapshot>(`/api/projects/${id}/snapshots`, {
      method: 'POST',
      body: JSON.stringify({ label }),
    }),
  diffSnapshot: (id: string, snapId: string) =>
    request<FileDiff[]>(`/api/projects/${id}/snapshots/${snapId}/diff`),
  restoreSnapshot: (id: string, snapId: string) =>
    request<{ restored: boolean }>(`/api/projects/${id}/snapshots/${snapId}/restore`, {
      method: 'POST',
    }),
  deleteSnapshot: (id: string, snapId: string) =>
    request<{ deleted: boolean }>(`/api/projects/${id}/snapshots/${snapId}`, {
      method: 'DELETE',
    }),
  inviteAgent: (query: string) => request<{ ticket: string; url: string }>('/api/agent/invitations' + query, { method: 'POST' }),
  agentReady: (id: string) => request<{ code: string | null; reused: boolean }>('/api/agent/invitations/' + id),
  listAgentConnections: () => request<AgentConnection[]>('/api/agent/connections'),
  connectAgent: (code: string, project_id?: string, short_lived = false) =>
    request<AgentConnection>('/api/agent/connections', {
      method: 'POST',
      body: JSON.stringify({ code, project_id, short_lived }),
    }),
  disconnectAgent: (id: string) =>
    request('/api/agent/connections/' + encodeURIComponent(id), { method: 'DELETE' }),

  // Admin
  adminStatus: () => request<any>('/api/admin/status'),
}
