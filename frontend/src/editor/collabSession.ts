import * as Y from 'yjs'
import * as encoding from 'lib0/encoding'
import { textDiff } from './paper'
import { ref, shallowReactive } from 'vue'
import { WebsocketProvider } from 'y-websocket'
import { api } from '../api'
import { useToast } from '../composables/useToast'

export interface DocumentAddress {
  projectId: string
  filePath: string
  userId: number
  canEdit: boolean
}

// An offline document keeps its own provider until its edits reach the server.
// Switching files never attaches one file's Y.Doc to another file or revision.
const sessions = shallowReactive(new Map<string, CollabSession>())
// Keep local undo stacks with their original Y.Doc, never an open socket.
// Only recently edited chapters merit a slot. Replaced files get a new revision.
const recent = new Map<string, CollabSession>()
const SAVE=5, RETRY=6, PROJECT=7
type Draft={revision:string; base:string; text:string}
type Change={path?:string; moved?:string}
export function onWorkspaceChange(id:string,fn:(change:Change)=>void) {
  const receive=(e:Event)=>{
    const msg=(e as CustomEvent).detail
    if (msg.id===id) fn(msg)
  }
  window.addEventListener('matchtex-change',receive)
  return ()=>window.removeEventListener('matchtex-change',receive)
}

// Require two separated ranges in the common original, and verify the actual
// Yjs result. Edits to different digits of the same measurement also conflict.
function separate(base:string,local:string,remote:string) {
  const [a,b]=[textDiff(base,local),textDiff(base,remote)].sort((a,b)=>a.from-b.from)
  // A number, its denominator or its unit may be edited separately. Do
  // not synthesize a third result within the same clause or table cell.
  if (a.to>=b.from || !/[\n。！？；，、;!?&]/.test(base.slice(a.to,b.from))) return
  return base.slice(0,a.from)+a.insert+base.slice(a.to,b.from)+b.insert+base.slice(b.to)
}

export class CollabSession {
  readonly doc = new Y.Doc()
  readonly text = this.doc.getText('codemirror')
  readonly history = new Y.UndoManager(this.text)
  // The transport only ever sees committed documents. A local edit must
  // survive a reconnect without being replayed as an unconditional sync.
  private wire = new Y.Doc()
  private remote = this.wire.getText('codemirror')
  readonly provider: WebsocketProvider
  private base = ''
  private initialized = false
  private remember = false
  attached = true
  private issue=ref('')
  private competing=ref('')
  get conflict(){return this.issue.value}
  private disposed = false
  private changes = ref(0)
  private acknowledged = ref(0)
  private timer?: ReturnType<typeof setTimeout>
  private sent?: {version:number; update:Uint8Array; text:string}
  private waiters: Array<{version:number; accept:()=>void; reject:(reason:Error)=>void}>=[]
  private storageKey:string

  constructor(readonly address: DocumentAddress, readonly key: string, readonly revision: string) {
    this.storageKey='matchtex:draft:'+key
    const params: Record<string, string> = { file: address.filePath, revision }
    const scheme = location.protocol === 'https:' ? 'wss:' : 'ws:'
    this.provider = new WebsocketProvider(scheme + '//' + location.host + '/ws/collab', address.projectId, this.wire,
      { params, disableBc: true, connect: false, resyncInterval: 15000 })
    this.provider.messageHandlers[SAVE]=()=>this.reply(true)
    this.provider.messageHandlers[RETRY]=()=>this.reply(false)
    this.provider.messageHandlers[PROJECT]=(_,decoder)=>{
      const change=JSON.parse(new TextDecoder().decode(decoder.arr.subarray(decoder.pos)))
      window.dispatchEvent(new CustomEvent('matchtex-change',{detail:{...change,id:address.projectId}}))
    }
    this.doc.on('update', (_bytes: Uint8Array, origin: unknown) => {
      if (origin === this.provider) return
      this.changes.value++
      if (origin==='draft') return
      this.stash()
      this.scheduleAcknowledgement()
    })
    this.wire.on('update',()=>{
      if (this.conflict) this.competing.value=this.remote.toString()
      else if (!this.sent && this.provider.synced) this.receive()
    })
    this.provider.on('sync', synced => {
      if (!synced) return
      this.receive()
      if (!this.initialized) {
        this.initialized=true
        this.restoreDraft()
      }
      if (this.dirty) this.scheduleAcknowledgement()
    })
    this.provider.on('connection-close', event => {
      this.sent=undefined
      clearTimeout(this.timer)
      this.timer=undefined
      this.rejectWaiters()
      if (event?.code !== 4404 && event?.code !== 4409) return
      this.provider.shouldConnect = false
      this.issue.value = event.code === 4404 ? '文件已移动或删除' : '文件已被替换或恢复'
      if (!this.attached && this.dirty) {
        useToast().show(this.address.filePath + '：' + this.conflict, {
          tone: 'warning', actionLabel: '下载未同步草稿', onAction: () => this.downloadDraft(),
        })
      }
    })
    this.provider.connect()
  }

  get dirty() { return this.changes.value > this.acknowledged.value }
  private stash(base=this.base) {
    try {
      if (!this.dirty) sessionStorage.removeItem(this.storageKey)
      else sessionStorage.setItem(this.storageKey,JSON.stringify({revision:this.revision,base,text:this.text.toString()}))
    } catch { return false }
    return true
  }
  private restoreDraft() {
    if (!this.address.canEdit) return
    let draft:Draft
    try { draft=JSON.parse(sessionStorage.getItem(this.storageKey)||'null') } catch {return}
    if (!draft || typeof draft.text!=='string' || typeof draft.base!=='string') return
    const current=this.base
    if (draft.text===current) {this.stash();return}
    this.base=draft.base
    const edit=textDiff(current,draft.text)
    this.doc.transact(()=>{
      if (edit.to>edit.from) this.text.delete(edit.from,edit.to-edit.from)
      if (edit.insert) this.text.insert(edit.from,edit.insert)
    },'draft')
    if (current!==draft.base || draft.revision!==this.revision) this.stopForConflict()
    else useToast().show('已找回上次未保存的文字')
  }

  private receive() {
    if (this.conflict || this.disposed) return
    const remote=this.remote.toString()
    const delta=Y.encodeStateAsUpdate(this.wire,Y.encodeStateVector(this.doc))
    if (this.dirty && remote!==this.base) {
      const local=this.text.toString()
      if (local===remote) {
        // Both replicas independently inserted the same text. Integrate the
        // clocks and remove duplicate inserts in one invisible transaction.
        this.doc.transact(()=>{
          Y.applyUpdate(this.doc,delta,this.provider)
          const fix=textDiff(this.text.toString(),remote)
          if (fix.to>fix.from) this.text.delete(fix.from,fix.to-fix.from)
          if (fix.insert) this.text.insert(fix.from,fix.insert)
        },this.provider)
        this.history.clear()
        this.base=remote
        this.stash()
        return
      }
      const expected=separate(this.base,local,remote)
      if (expected===undefined) return this.stopForConflict()
      const trial=new Y.Doc()
      Y.applyUpdate(trial,Y.encodeStateAsUpdate(this.doc))
      Y.applyUpdate(trial,delta)
      const matches=trial.getText('codemirror').toString()===expected
      trial.destroy()
      if (!matches) return this.stopForConflict()
    }
    Y.applyUpdate(this.doc,delta,this.provider)
    this.base=remote
    if(this.dirty) this.stash()
  }

  private stopForConflict() {
    this.competing.value=this.remote.toString()
    this.issue.value='同一处有两份修改，已暂停保存'
    this.rejectWaiters()
    clearTimeout(this.timer)
  }
  get comparison() {
    const mine=this.text.toString()
    const other=this.provider.synced ? this.competing.value : undefined
    return {mine,other,position:textDiff(this.base,mine).from}
  }
  get choices() {
    if (!this.conflict || !this.dirty || !this.provider.synced) return
    const mine=textDiff(this.base,this.text.toString()), other=textDiff(this.base,this.competing.value)
    let from=Math.min(mine.from,other.from), to=Math.max(mine.to,other.to)
    if (to-from<=50 && !this.base.slice(from,to).includes('\n')) {
      while (from>0 && /[\d.,+−-]/.test(this.base[from-1])) from--
      while (to<this.base.length && /[\d.,%]/.test(this.base[to])) to++
    } else if (mine.from!==other.from || mine.to!==other.to) return
    const display=(edit:typeof mine)=>this.base.slice(from,edit.from)+edit.insert+this.base.slice(edit.to,to)
    const a=display(mine), b=display(other)
    if (a===b) return
    if (Math.max(a.length,b.length)>50) {
      // A multi-paragraph replacement can include unrelated edits on either
      // side. Do not offer wholesale overwrite as a paragraph-level choice.
      if (a.includes('\n') || b.includes('\n') || this.base.slice(from,to).includes('\n')) return
      return {long:true} as const
    }
    return {long:false,mine:a || '删除',other:b || '删除'} as const
  }
  resolve(mine=false) {
    if(mine) {
      if (!this.choices || this.competing.value!==this.remote.toString()) return false
      if (!this.stash(this.competing.value)) {
        useToast().show('浏览器暂时无法保留草稿，请先下载。')
        return false
      }
    } else if (this.dirty) {
      // A download can be declined by the browser. Only release a live
      // draft after keeping a separate, readable copy in this tab's history.
      const {projectId,userId,filePath}=this.address
      const {mine,position}=this.comparison
      try {
        const at=Date.now()
        const key=keptPrefix(projectId,userId)+at
        sessionStorage.setItem(key,JSON.stringify({path:filePath,content:mine,at,position}))
        sessionStorage.removeItem(this.storageKey)
      } catch {
        useToast().show('浏览器空间不足，草稿仍留在这里。请先复制需要的文字。',{tone:'warning'})
        return false
      }
      useToast().show('已将草稿留在此标签页的历史版本中')
    }
    return true
  }
  private scheduleAcknowledgement() {
    if (!this.provider.synced || this.sent || this.conflict || this.timer) return
    this.timer=setTimeout(()=>this.submit(),180)
  }
  private submit() {
    if (!this.dirty || this.sent || this.conflict || !this.provider.synced) return
    const ws=this.provider.ws
    if (!ws || ws.readyState!==WebSocket.OPEN) return
    const update=Y.encodeStateAsUpdate(this.doc,Y.encodeStateVector(this.wire))
    const enc=encoding.createEncoder()
    encoding.writeVarUint(enc,SAVE)
    encoding.writeVarUint8Array(enc,Y.encodeSnapshot(Y.snapshot(this.wire)))
    encoding.writeVarUint8Array(enc,update)
    this.sent={update,version:this.changes.value,text:this.text.toString()}
    clearTimeout(this.timer)
    this.timer=setTimeout(()=>ws.close(),10000)
    ws.send(encoding.toUint8Array(enc))
  }
  private reply(ok:boolean) {
    const sent=this.sent
    if (!sent) return
    clearTimeout(this.timer)
    this.timer=undefined
    if (ok) {
      Y.applyUpdate(this.wire,sent.update,this.provider)
      this.base=sent.text
      this.acknowledged.value=sent.version
    }
    this.sent=undefined
    this.receive()
    this.stash()
    while(this.waiters.length && this.waiters[0].version<=this.acknowledged.value) this.waiters.shift()!.accept()
    if(this.dirty) this.submit()
    else if(!this.attached) this.retire()
  }

  async barrier() {
    if (this.conflict || !this.provider.synced || this.provider.ws?.readyState!==WebSocket.OPEN)
      throw new Error(this.address.filePath+' 尚未同步，请在恢复连接后重试')
    if (!this.dirty) return
    await new Promise<void>((accept,reject)=>{
      this.waiters.push({version:this.changes.value,accept,reject})
      this.submit()
    })
  }

  private rejectWaiters() {
    for (const w of this.waiters.splice(0)) w.reject(new Error(this.address.filePath + ' 的同步确认中断'))
  }

  private retire() {
    if (!this.remember || this.conflict || !(this.history.canUndo() || this.history.canRedo())) return this.destroy()
    sessions.delete(this.key)
    clearTimeout(this.timer)
    this.provider.disconnect()
    recent.set(this.key,this)
    if (recent.size>3) recent.values().next().value?.destroy()
  }

  release(remember=false) {
    this.remember = remember
    this.attached = false
    if (!this.dirty && !this.waiters.length) this.retire()
    else if (this.dirty) this.scheduleAcknowledgement()
  }

  downloadDraft() {
    const url = URL.createObjectURL(new Blob([this.text.toString()], { type: 'text/plain;charset=utf-8' }))
    const a = document.createElement('a')
    a.href = url
    a.download = '未同步草稿-' + this.address.filePath.split('/').pop()
    a.click()
    setTimeout(() => URL.revokeObjectURL(url), 1000)
  }

  destroy() {
    if (this.disposed) return
    this.disposed = true
    if (recent.get(this.key) === this) recent.delete(this.key)
    if (sessions.get(this.key) === this) sessions.delete(this.key)
    clearTimeout(this.timer)
    this.rejectWaiters()
    this.history.destroy()
    this.provider.destroy()
    this.wire.destroy()
    this.doc.destroy()
  }
}

export async function openCollabSession(address: DocumentAddress, stillOpen: () => boolean) {
  const key = JSON.stringify([address.projectId, address.filePath, address.userId, address.canEdit])
  const held = sessions.get(key)
  if (held) {
    held.attached = true
    return held
  }
  const { revision } = await api.fileRevision(address.projectId, address.filePath)
  if (!stillOpen()) return null
  const saved = recent.get(key)
  if (saved?.revision === revision) {
    recent.delete(key)
    saved.attached = true
    saved.provider.connect()
    sessions.set(key,saved)
    return saved
  }
  saved?.destroy()
  const session = new CollabSession(address, key, revision)
  sessions.set(key, session)
  return session
}

export function hasPendingEdits(projectId: string) {
  return [...sessions.values()].some(s => s.address.projectId === projectId && s.dirty)
}

export async function confirmProjectEdits(projectId: string) {
  const pending = [...sessions.values()].filter(session => session.address.projectId === projectId &&
    session.address.canEdit && (session.attached || session.dirty))
  await Promise.all(pending.map(session => session.barrier()))
  if (hasPendingEdits(projectId)) throw new Error('还有新的修改正在保存，请稍后重试')
}

const keptPrefix=(project:string,user:number)=>'matchtex:kept:'+JSON.stringify([project,user])+':'
export function keptDrafts(project:string,user:number) {
  const result:{path:string;content:string;at:number;position:number}[]=[]
  try {
    for (const key of Object.keys(sessionStorage)) {
      if (key.startsWith(keptPrefix(project,user))) result.push(JSON.parse(sessionStorage.getItem(key)!))
    }
  } catch { /* tab storage is unavailable */ }
  return result.sort((a,b)=>b.at-a.at)
}

export function recoverChapter(project:string,user:number) {
  try {
    for (let i=0;i<sessionStorage.length;i++){
      const key=sessionStorage.key(i)!
      const prefix=['matchtex:draft:','matchtex:table:'].find(s=>key.startsWith(s))
      if(!prefix) continue
      const [id,path,uid]=JSON.parse(key.slice(prefix.length))
      if (id===project && uid===user) return path as string
    }
  } catch { /* no tab recovery */ }
}

window.addEventListener('beforeunload', event => {
  if (document.querySelector('[role="dialog"][data-unsaved="true"]') || [...sessions.values()].some(session => session.dirty)) {
    event.preventDefault()
    event.returnValue = ''
  }
})
