import { cellField,cellText } from './table.ts'
import { clipboardText, type Paper } from './paper.ts'

export const clipStorage='matchtex.clip'
export type Clip = {id:string; project:string; text:string; raw:string; block:boolean; cut:boolean}

// Plain text alone turns e.g. a superscript into an extra digit when
// crossing from a cell to the paper or another application.
export function semanticSpan(f:Paper['fields'][number],from=0,to=f.value.length) {
  const marks=f.marks.filter(m=>['sup','sub','strike'].includes(m.style) && m.start<to && m.end>from)
  if (!marks.length) return
  const span=document.createElement('span')
  const edges=[...new Set(marks.flatMap(m=>[m.start,m.end]).filter(x=>x>from && x<to))].sort((a,b)=>a-b)
  for (const end of [...edges,to]) {
    let node:Node=document.createTextNode(cellText(f,from,end))
    for (const m of marks) if (m.start<=from && m.end>=end) {
      const tag=document.createElement(m.style==='strike' ? 's' : m.style)
      tag.append(node)
      node=tag
    }
    span.append(node)
    from=end
  }
  return span
}

// Historical text uses the same clipboard as live writing. Only the
// external text representation and an opaque ID go on the system clipboard.
export async function copyPassage(doc:Paper,i:number,project:string) {
  const field=doc.fields[i]
  const text=clipboardText(doc,doc.starts[i],doc.starts[i]+field.value.length)
  const raw=doc.source.slice(field.offsets[0],field.offsets[field.value.length])
  if (raw===text && !raw.includes('\\')) return navigator.clipboard.writeText(text)
  const el=document.createElement('span')
  const id=crypto.randomUUID()
  el.dataset.matchtex=id
  el.append(semanticSpan(field) || text)
  const clip:Clip={id,project,text,raw,block:false,cut:false}
  await navigator.clipboard.write([new ClipboardItem({
    'text/plain':new Blob([text],{type:'text/plain'}),
    'text/html':new Blob([el.outerHTML],{type:'text/html'}),
  })])
  sessionStorage.setItem(clipStorage,JSON.stringify(clip))
}

// Give other applications actual table cells and the visible image, never
// an authenticated URL or the internal source fragment.
export function writeClipboard(data:DataTransfer, root:HTMLElement, doc:Paper, from:number, to:number, id:string) {
  const media: {start:number;end:number;node:HTMLElement}[]=[]
  const text=clipboardText(doc,from,to,(start,end,i,grid)=>{
    if (grid) {
      const table=document.createElement('table')
      for (const row of grid) {
        const tr=table.insertRow()
        for (const c of row) {
          if (c.covered) continue
          const td=tr.insertCell()
          td.colSpan=c.colspan || 1
          td.rowSpan=c.rowspan || 1
          const f=cellField(c,doc.library)
          if (f) td.append(semanticSpan(f) || cellText(f),c.unit || '')
          else td.textContent=c.raw
        }
      }
      media.push({start,end,node:table})
      return
    }
    const picture=root.querySelector<HTMLImageElement|HTMLCanvasElement>('[data-index="'+i+'"] .paper-picture')
    if (!picture) return
    try {
      const canvas=picture instanceof HTMLCanvasElement ? picture : document.createElement('canvas')
      if (picture instanceof HTMLImageElement) {
        if (!picture.naturalWidth) return
        const scale=Math.min(1,1920/Math.max(picture.naturalWidth,picture.naturalHeight))
        canvas.width=picture.naturalWidth*scale
        canvas.height=picture.naturalHeight*scale
        canvas.getContext('2d')!.drawImage(picture,0,0,canvas.width,canvas.height)
      }
      const image=document.createElement('img')
      image.src=canvas.toDataURL()
      image.alt='插图'
      media.push({start,end,node:image})
    } catch { /* The project-internal clipboard still has the original. */ }
  })
  data.setData('text/plain',text)
  const range=doc.range(from,to)
  if (range) {
    const span=semanticSpan(range.field,range.a,range.b)
    if (span) data.setData('text/html',span.outerHTML)
  } else {
    const container=document.createElement('div')
    container.dataset.matchtex=id
    container.style.whiteSpace='pre-wrap'
    let at=0
    for (const {start,end,node} of media) {
      container.append(text.slice(at,start),node)
      at=end
    }
    container.append(text.slice(at))
    data.setData('text/html',container.outerHTML)
  }
  return text
}
