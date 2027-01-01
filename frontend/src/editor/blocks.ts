import { readTable, renderPages, nativePages } from './table.ts'
import { isCard, type Paper } from './paper.ts'
import { levels } from './structure.ts'
import { mapLinks, referenceKeys } from './references.ts'
import { editRange, type Field, type SourceEdit } from './writing.ts'

// a,b are positions on the paper. from,to delimit the complete source,
// including commands not directly editable in the writing surface.
export type Piece = {a:number;b:number;from:number;to:number;field:Field}
export type Revision = {edits:SourceEdit[]; cursor:number} | {error:string}

function blocks(p:Paper) {
  const result:Piece[] = []
  for (let i=0;i<p.fields.length;i++) {
    const f=p.fields[i], a=p.starts[i]
    if (f.kind==='body') {
      let at=0
      for (const line of f.value.split('\n')) {
        const end=at+line.length
        result.push({field:f,a:a+at,b:a+end,from:f.offsets[at],to:f.offsets[end]})
        at=end+1
      }
    } else if (f.caption && !isCard(f)) continue
    else if (f.caption) {
      const j=f.caption.above ? i-1 : i+1
      result.push({field:f,a:p.starts[Math.min(i,j)],
        b:f.caption.above ? a+f.label.length : p.starts[j]+p.fields[j].value.length,
        ...(f.block ?? {from:f.from,to:f.to})})
    } else if (f.list && f.list.to>0) {
      const first=f.list
      while (p.fields[i+1]?.list===first) i++
      result.push({field:f,a,b:p.starts[i]+p.fields[i].value.length,from:first.from,to:first.to})
    } else result.push({field:f,a,b:a+(isCard(f)?f.label:f.value).length,from:f.block?.from??f.from,to:f.block?.to??f.to})
  }
  return result
}

function supported(f:Field) {
  return f.kind==='body' || !!f.block || !!f.list && f.list.to>0
}
function connected(p:Paper, parts:Piece[]) {
  return parts.every(({field,from,to},i)=>{
    if (!supported(field) || from<0 || to<from) return false
    if (!i) return true
    const prev=parts[i-1]
    return prev.to<=from && !p.source.slice(prev.to,from).replace(/^[ \t]*%[^\n]*/gm,'').trim()
  })
}
function join(first:Piece,last:Piece):Piece {
  return {...first,b:last.b,to:last.to}
}

// Don't bridge a hidden command, a different input file, or part of a float.
export function selectedPiece(p:Paper,a:number,b:number) {
  if (a>=b) return
  const parts=blocks(p).filter(x=>x.b>=a && x.a<b)
  if (!parts.length || !connected(p,parts)) return
  const first=parts[0], last=parts[parts.length-1]
  const span=join(first,last)
  if (a>first.a) {
    if (first.field.kind!=='body') return
    const {field,offset}=p.locate(a)
    if (field!==first.field || field.marks.some(m=>m.start<offset && offset<m.end)) return
    span.from=field.offsets[offset]
    span.a=a
  }
  if (b<last.b) {
    if (last.field.kind!=='body') return
    const {field,offset}=p.locate(b)
    if (field!==last.field || field.marks.some(m=>m.start<offset && offset<m.end)) return
    span.to=field.offsets[offset]
    span.b=b
  }
  if (span.from>=0 && span.to>span.from) return span
}

const depth=(f:Field)=>f.heading ? levels.indexOf(f.heading.command) : Infinity

export function sectionOrObject(p:Paper,f:Field) {
  const all=blocks(p)
  const index=all.findIndex(x=>x.field===f)
  if (index<0 || !f.block) return
  const first=all[index]
  if (!f.heading) return first
  let end=index
  while (end+1<all.length) {
    const next=all[end+1]
    if (depth(next.field)<=depth(f) || first.from<p.bodyEnd && next.from>=p.bodyEnd && (next.field.kind!=='body' || next.field.label!=='正文')) break
    if (next.field.label==='参考文献' || /\\(?:appendix|backmatter)\b/.test(p.source.slice(all[end].to,next.from))) break
    if (!connected(p,[all[end],next])) return
    end++
  }
  while (end>index && all[end].from===all[end].to) end--
  return join(first,all[end])
}

export function swapNeighbor(p:Paper,piece:Piece,step:1|-1):Revision {
  const sections=!!piece.field.heading
  const units=blocks(p).filter(x=>x.to>x.from && (!sections || depth(x.field)<=depth(piece.field)))
  const neighbor=units[units.findIndex(x=>x.field===piece.field)+step]
  const error=sections ? '这里没有可交换的同级章节' : '这里没有可交换的相邻段落'
  if (!neighbor || sections && depth(neighbor.field)!==depth(piece.field)) return {error}
  const other=sections ? sectionOrObject(p,neighbor.field) : neighbor
  if (!other || !sections && other.field.kind==='heading') return {error}
  const [left,right]=step<0 ? [other,piece] : [piece,other]
  if (sections) {
    if (left.from<p.bodyEnd && right.from>=p.bodyEnd) return {error}
    // An explicit page break separates the two positions. Keep it there
    // when exchanging chapters, without moving it into either chapter.
    const gap=p.source.slice(left.to,right.from)
    if (gap.replace(/^[ \t]*(?:%.*|\\(?:clear(?:double)?page|newpage)\s*(?:%.*)?)$/gm,'').trim()) return {error}
  } else if (!connected(p,[left,right])) return {error}
  const a=p.source.slice(left.from,left.to), b=p.source.slice(right.from,right.to)
  const gap=p.source.slice(left.to,right.from)
  if (!gap.includes('\n')) return {error}
  const edit=separated(p.source,left.from,right.to,b+gap+a)
  return {edits:[edit],cursor:edit.from+edit.insert.indexOf(b)+(step<0 ? 0 : b.length+gap.length)}
}

const labelToken=/(?<!\\)%[^\n]*|\\label\s*\{([^{}\s]+)\}/g
export function labels(source:string) {
  return Array.from(source.matchAll(labelToken),m=>m[1]).filter(Boolean)
}
export function removalIssue(p:Paper,piece:Piece) {
  const keys=labels(p.source.slice(piece.from,piece.to))
  if (!keys.length) return
  if (p.library.incomplete) return p.library.incomplete+'，暂时无法核对引用'
  const links=new Set([...(p.library.links??[]),...referenceKeys(p.source.slice(0,piece.from)+'\n'+p.source.slice(piece.to))])
  if (keys.some(k=>links.has(k))) return '其他位置还在引用这里，请先更换或移除引用'
}

// Repeated pastes never create duplicate labels. Only references *inside*
// the copy to labels defined *in* the copy are redirected.
export function duplicate(raw:string,id:string) {
  const map=new Map(labels(raw).map(key=>[key,key+'-'+id]))
  if (!map.size) return raw
  const copy=raw.replace(labelToken,(s,key)=>key ? s.replace('{'+key+'}','{'+map.get(key)+'}') : s)
  return mapLinks(copy,k=>map.get(k)??k)
}

// Keep a paragraph break on each side without accumulating blank lines
// after a cut/paste round trip.
function separated(source:string,from:number,to:number,raw:string) {
  const left=source.slice(0,from), right=source.slice(to)
  const before=!left || left.endsWith('\n\n')?'':left.endsWith('\n')?'\n':'\n\n'
  const after=!right || right.startsWith('\n\n')?'':right.startsWith('\n')?'\n':'\n\n'
  return {from,to,insert:before+raw+after}
}
function erase(source:string,from:number,to:number):SourceEdit {
  if (from===0 || source[from-1]==='\n') {
    const left=(!from || source[from-2]==='\n') ? 2 : 1
    const right=source.startsWith('\n\n',to)?2:source[to]==='\n'?1:0
    if (right) to+=Math.max(0,left+right-2)
    else if (to<source.length && left<2) return {from,to,insert:'\n'}
  }
  return {from,to,insert:''}
}
export function revise(p:Paper,piece:Piece,raw=''):Revision {
  const {from,to}=piece
  const error=removalIssue(p,piece)
  if (error) return {error}
  if (raw) {
    // Typing across an intervening block joins the two remaining sentences.
    const inline=piece.field.kind==='body' && p.locate(piece.b).field.kind==='body'
    const edit=inline ? {from,to,insert:raw} : separated(p.source,from,to,raw)
    return {edits:[edit],cursor:from+edit.insert.length}
  }
  return {edits:[erase(p.source,from,to)],cursor:from}
}
// Browser triple-click includes the paragraph separator. It isn't part
// of the title. Keep the source span, including any complete inline marks.
export function headingSpan(p:Paper, from:number, to:number) {
  if (to>from && p.text[to-1]==='\n') to--
  const range=p.range(from,to)
  if (!range || range.field.kind!=='body' || range.field.label!=='正文') return
  const {field}=range
  let {a,b}=range
  if (a===b) {
    a=field.value.slice(0,a).lastIndexOf('\n')+1
    const end=field.value.indexOf('\n',b)
    b=end<0 ? field.value.length : end
  }
  if (field.value.slice(a,b).includes('\n') || field.marks.some(m=>
    m.start<a && a<m.end || m.start<b && b<m.end)) return
  const start=field.offsets[a], end=field.offsets[b]
  if (start<0 || end<0) return
  const raw=p.source.slice(start,end)
  if (/\n|\\(?:footnote|label|par|begin|end)\b/.test(raw)) return
  return {field,from:start,to:end,raw}
}

export function asHeading(source:string, span:NonNullable<ReturnType<typeof headingSpan>>, level:string) {
  const {from,to,raw}=span
  const indent=source.slice(0,from).match(/(?:^|\n)(\\noindent[ \t]*)$/)?.[1]
  const edit=separated(source,from-(indent?.length || 0),to,'\\'+level+'{'+raw+'}')
  return {edit,cursor:edit.from+edit.insert.lastIndexOf('}')}
}

export function asParagraph(p:Paper,f:Field):Revision {
  if (!f.heading || !f.block) return {error:'此标题由模板生成'}
  if (/^(?:\s|%[^\n]*)*(?:\\phantomsection\s*)?\\(?:addcontentsline|label)\b/.test(p.source.slice(f.block.to)))
    return {error:'标题另有关联的目录或标签，请保留标题'}
  const piece=blocks(p).find(x=>x.field===f)!
  const start=f.heading.wrapperFrom
  const raw=start===undefined ? p.source.slice(f.from,f.to) : p.source.slice(start,f.to+1)
  const change=revise(p,piece,raw)
  if ('edits' in change) change.cursor=piece.from+change.edits[0].insert.indexOf(p.source.slice(f.from,f.to))
  return change
}

export function pastePiece(p:Paper,a:number,b:number,raw:string,move?:Piece):Revision {
  const range=p.range(a,b)
  const selected=!range && selectedPiece(p,a,b)
  let target: Pick<SourceEdit,'from'|'to'> | undefined
  if (selected) target=selected
  else if (range) {
    const {field,a,b}=range
    if (field.kind==='body' && !field.marks.some(m=>a<m.end && b>m.start))
      target=editRange(field,a,b,'') ?? undefined
    else if (field.heading && field.block && a===b && (a===0 || a===field.value.length)) {
      const pos=a===0 ? field.block.from : field.block.to
      target={from:pos,to:pos}
    }
  }
  if (!target) return {error:'请在正文或标题的首尾粘贴整段内容'}
  const {from,to}=target
  if (move && from<=move.to && to>=move.from) return {error:'请选择原选区以外的位置'}
  if (selected) {
    const issue=removalIssue(p,selected)
    if (issue) return {error:issue}
  }
  const edit=separated(p.source,from,to,raw)
  const changes=[edit]
  // Keep typing with the pasted content, not inside the next heading.
  let cursor=from+edit.insert.indexOf(raw)+raw.length
  if (move) {
    const cut=erase(p.source,move.from,move.to)
    if (cut.from<from && cut.to>from) cut.to=move.to
    changes.push(cut)
    if (move.to<from) cursor-=cut.to-cut.from-cut.insert.length
  }
  return {edits:changes.sort((a,b)=>a.from-b.from),cursor}
}

// Enter on the last empty item should leave the list. Backspace at an item
// boundary joins it to its predecessor without removing the list environment.
export function listBoundary(p:Paper,f:Field,enter:boolean):Revision|undefined {
  const list=f.list
  if (!list || list.to<0) return
  const index=list.items.filter(pos=>pos<f.from).length-1
  const from=list.items[index]
  if (from===undefined) return
  const prev=p.fields[p.fields.indexOf(f)-1]
  const next=p.fields[p.fields.indexOf(f)+1]
  if (enter && (f.value || index!==list.items.length-1)) return
  if (!enter && index>0 && prev?.list===list && !p.source.slice(prev.to,from).trim()) {
    return {edits:[{from:prev.to,to:f.from,insert:''}],cursor:prev.to}
  }
  const end=p.source.lastIndexOf('\\end{',list.to)
  if (index===list.items.length-1 && !p.source.slice(f.to,end).trim()) {
    if (list.items.length===1) {
      const insert=p.source.slice(f.from,f.to)
      const edit=separated(p.source,list.from,list.to,insert)
      return {edits:[edit],cursor:edit.from+edit.insert.indexOf(insert)}
    }
    if (enter) {
      const edits=[{from,to:end,insert:''}]
      if (next?.kind==='body' && next.value) edits.push({from:list.to,to:list.to,insert:'\n\n'})
      else if (list.to===p.source.length) edits.push({from:list.to,to:list.to,insert:'\n'})
      return {edits,cursor:from+list.to-end}
    }
  }
  if (!enter && index===0 && next?.list===list && !p.source.slice(f.to,list.items[1]).trim()) {
    const insert=p.source.slice(f.from,f.to)+'\n\n'
    return {edits:[{from:list.from,to:list.from,insert},{from,to:list.items[1],insert:''}],cursor:list.from}
  }
}

// Give a float a caption without manufacturing a reference id or changing its
// surroundings. Never detach a caption from a label or a list of subfigures.
export function captionEdit(p:Paper, f:Field) {
  if (!isCard(f) || !f.block) return
  const {from,to}=f.block
  const raw=p.source.slice(from,to)
  if (raw.startsWith('\\begin{longtable')) {
    // An unnumbered longtable* cannot receive a caption in place. Only
    // switch environments for the editor's own reproducible layouts.
    const rows=readTable(p.source,f)
    if (!rows) return
    const pages=nativePages(p.source,rows)
    if (pages?.from!==from || pages.to!==to) return
    if (!f.caption && !pages.caption) {
      const insert=renderPages(rows,'\\caption{}',p.source)
      return {label:'添加表题',edit:{from,to,insert},cursor:from+insert.indexOf('\\caption{')+9}
    }
    if (f.caption?.canLabel && /\\usepackage\{[^}]*\bltcaption\b/.test(p.source)) {
      if (pages.caption) return {label:'移除表题',edit:{from,to,insert:renderPages(rows)},cursor:from}
    }
    return
  }
  const env=/^\\begin\{(figure|table)\*?\}(?:[ \t]*\[[^\]]*\])?/.exec(raw)
  if (!env || /\\(?:label|subcaption|subfloat|captionof)\b|\\begin\{(?:subfigure|subtable|minipage)\}/.test(raw)) return
  const name=env[1]==='figure'?'图题':'表题'
  if (f.caption) {
    const title=p.fields.find(other=>other.caption===f.caption && !isCard(other))
    if (!title || !f.caption.canLabel || !p.source.slice(from,title.from).endsWith('\\caption{')) return
    const start=title.from-'\\caption{'.length
    return {label:'移除'+name,edit:{from:start,to:title.to+1,insert:''},cursor:from}
  }
  if (/\\caption\b/.test(raw)) return
  const before=env[1]==='table'
  const pos=before ? from+env[0].length : from+raw.lastIndexOf('\\end{')
  const prefix=(before ? '\n':'')+'\\caption{'
  return {label:'添加'+name,edit:{from:pos,to:pos,insert:prefix+(p.source[pos]==='\n'?'}':'}\n')},cursor:pos+prefix.length}
}
