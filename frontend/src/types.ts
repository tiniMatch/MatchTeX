export interface EditorPrefs {
  font_size: number
  tab_size: number
  auto_compile: boolean
  word_wrap: boolean
}

export interface MeResponse {
  id: number
  email: string
  display_name: string
  is_admin: boolean
  theme_pref: 'light' | 'dark' | 'matchlight'
  editor_prefs: EditorPrefs
  greeting: string
}

export type MemberRole = 'owner' | 'editor' | 'viewer'

export interface Project {
  translated_title?: string
  paper_title?: string
  id: string
  title: string
  description: string
  owner_id: number
  compiler: 'xelatex' | 'pdflatex' | 'lualatex'
  main_file: string
  template_code: string | null
  storage_bytes: number
  last_build_id: string | null
  is_archived: boolean
  created_at: string
  updated_at: string
  role?: MemberRole
  member_count: number
}


export interface FileNode {
  name: string
  path: string
  kind: 'file' | 'dir'
  size: number
  is_text: boolean
  is_image: boolean
  modified_at: number
  children?: FileNode[]
}

export interface ParsedLogEntry {
  level: 'error' | 'warning' | 'badbox'
  file: string | null
  line: number | null
  message: string
  raw: string
}

export interface CompileJob {
  id: string
  project_id: string
  triggered_by: number
  status: 'queued' | 'running' | 'success' | 'failed' | 'cancelled' | 'timeout'
  compiler: string
  main_file: string
  duration_ms: number
  error_count: number
  warning_count: number
  parsed_logs: ParsedLogEntry[]
  raw_log: string
  pdf_artifact_path: string | null
  synctex_artifact_path: string | null
  created_at: string
  finished_at: string | null
  queue_position: number
}

export interface Snapshot {
  id: string
  project_id: string
  created_by: number
  creator_name: string
  label: string
  trigger_type: 'manual' | 'auto_compile'
  archive_path: string
  size_bytes: number
  created_at: string
}

export interface FileDiff {
  path: string
  status: 'modified' | 'added' | 'deleted' | 'unchanged'
  additions: number
  deletions: number
  lines: Array<{ tag: 'equal' | 'insert' | 'delete'; content: string }>
}

export interface TemplateMeta {
  code: string
  name: string
  category: string
  description: string
  compiler: 'xelatex' | 'pdflatex' | 'lualatex'
  main_file: string
  badge: string
  tags: string[]
}

export interface WordCountResult {
  chinese_chars: number
  english_words: number
  total_words: number
  headers_words: number
  captions_words: number
  math_inline: number
  math_display: number
  method: string
}

export interface SyncTexPdfTarget {
  page: number
  x: number
  y: number
  h: number
  v: number
  w: number
  height: number
}

export interface SyncTexSourceTarget {
  file: string
  line: number
  column: number
}

export interface PeerPresence {
  conn_id: number
  user_id: number
  display_name: string
  file_path: string
}

export type Printed = { citations?: import('./editor/references').CitationNumbers | null; labels: Record<string,string>; headings: [string,string][]; captions?: [string,string,string][] }
export interface MissingGlyph { character: string | null; font: string | null }
export interface PdfEdition {
  missing_glyphs?: MissingGlyph[]
  inputs?:string[]
  risks?:string[]
  printed?: Printed
  referenceNotes?: string[]
  time?: string
  id: string
  current?: boolean | null
  backup?: boolean
  expired?: boolean
}
