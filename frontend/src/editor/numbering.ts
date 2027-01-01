import { decimalNumbers, printedNumbers, type CounterChange, type Heading } from './structure.ts'
import { printedCaptions, type CounterSlot } from './references.ts'
import type { Printed } from '../types'

// Only keep observations from one matching build. Names, prose and caption
// text are not counter events. A label's reference can differ from its caption.
export type NumberPlan = ReturnType<typeof headingLayout> & {
  items: Heading[]; book:boolean; headingKey:string; custom:boolean
  slots:CounterSlot[]; citeKey:string; manual?:string[]
}

// Counter boundaries here are heading indices in the expanded outline.
// An appendix starts a fresh sequence. Arbitrary counter edits do not.
export function headingLayout(items:Heading[], book:boolean, changes:CounterChange[]) {
  const starts:CounterChange[]=[{at:0,kind:'main'},...changes]
  const paths:(string|undefined)[]=[]
  const runs=starts.map(({at,kind},r)=>{
    const group=items.slice(at,starts[r+1]?.at)
    const shape=group.map(h=>h.toc===undefined?'*':h.level).join('')
    for (const path of decimalNumbers(group,book)) {
      if (!path || kind==='unknown') paths.push(undefined)
      else if (kind==='appendix') {
        const [root,...rest]=path.split('.')
        paths.push(+root<=26 ? [String.fromCharCode(64+Number(root)),...rest].join('.') : undefined)
      } else paths.push(path)
    }
    return {at,kind,shape}
  })
  return {runs,paths}
}

function chinese(n:number) {
  const digits='零一二三四五六七八九'
  if (n<10) return digits[n]
  if (n<100) return (n<20?'':digits[Math.floor(n/10)])+'十'+(n%10?digits[n%10]:'')
}
function roman(n:number) {
  if (n>99) return
  let s=''
  for (const [k,v] of [[90,'XC'],[50,'L'],[40,'XL'],[10,'X'],[9,'IX'],[5,'V'],[4,'IV'],[1,'I']] as const)
    while (n>=k) { n-=k; s+=v }
  return s
}

// Learn punctuation and numeral form from a whole level. Never extrapolate
// a single "1.1" as a flat 1, or a mixed series as a uniform counter.
function series(samples:[string,string][]) {
  if (!samples.length) return
  if (samples.every(([path,n])=>path===n)) return (path:string)=>path
  const [,first]=samples[0]
  const tokens=/^([第（(【\[]?)([0-9]+|[一二三四五六七八九十零]+|[ivxlcIVXLC]+)([章篇节、.．）)】\]]?)$/.exec(first)
  if (!tokens) return
  const digits=tokens[2]
  const format=/^\d/.test(digits) ? String : /^[ivxlc]/.test(digits) ? (n:number)=>roman(n)?.toLowerCase() : /^[IVXLC]/.test(digits) ? roman : chinese
  const render=(path:string)=>{
    const part=format(Number(path.split('.').at(-1)))
    if (part) return tokens[1]+part+tokens[3]
  }
  if (samples.every(([path,n])=>render(path)===n)) return render
}

export function observeNumbers(plan:NumberPlan, printed:Printed) {
  const headings=printedNumbers(plan.items,printed)
  const levels=plan.runs.map(({at,shape})=>[0,1,2,3].map(level=>{
    const samples:[string,string][]=[]
    for (let i=at;i<at+shape.length;i++) {
      const h=plan.items[i]
      if (h.level!==level || h.toc===undefined) continue
      const path=plan.paths[i], value=headings[i]
      if (!path || !value) return
      samples.push([path,value])
    }
    return series(samples)
  }))
  const captions=printedCaptions(printed.captions || [])
  const manual=plan.manual?.length && plan.manual.every((k,i)=>printed.citations?.labels[k]===i+1)
  return {plan,printed,headings,levels,captions,manual}
}

type Observation = ReturnType<typeof observeNumbers>
function headingProjection(now:NumberPlan, last?:Observation) {
  const compatible=last && now.headingKey===last.plan.headingKey && now.book===last.plan.book
  let unchanged=!!compatible
  const headings:(string|undefined)[]=[]
  for (const [r,{at,kind,shape}] of now.runs.entries()) {
    const old=compatible && last.plan.runs[r]
    const match=old && old.kind===kind && (unchanged || kind!=='unknown')
    let prefix=0
    if (match) {
      while (prefix<shape.length && shape[prefix]===old.shape[prefix]) prefix++
      headings.push(...last.headings.slice(old.at,old.at+prefix))
    }
    unchanged=!!(unchanged && match && old.shape===shape)
    // Unseen levels are safe only for an ordinary class whose printed
    // numbers in this sequence agree with its default counters.
    const standard=!now.custom && (!old || !match || last.headings.slice(old.at,old.at+old.shape.length)
      .every((n,j)=>n===last.plan.paths[old.at+j]))
    for (let i=at+prefix;i<at+shape.length;i++) {
      const format=match && last.levels[r][now.items[i].level]
      const path=now.paths[i]
      headings.push(path && format ? format(path) : standard ? path : undefined)
    }
  }
  return {headings,unchanged:unchanged && now.runs.length===last?.plan.runs.length}
}

// A simple running sequence can be updated before the next PDF. Unknown
// schemes keep their confirmed positions only while their structure is intact.
function running(slots:CounterSlot[]) {
  let n=0, known=true
  return slots.map(slot=>{
    if (!slot.rule) {
      ++n
      return slot.literal ?? (known ? String(n) : undefined)
    }
    const reset=/^\\setcounter\s*\{\w+\}\s*\{(\d+)\}/.exec(slot.rule)
    if (reset) n=+reset[1]
    else known=false
    return undefined
  })
}

export function projectNumbers(now:NumberPlan,last?:Observation) {
  const {headings,unchanged}=headingProjection(now,last)
  const numbers:Record<string,string>=Object.create(null)
  const captions=new Map<string,string>()
  const printed=last?.printed
  let cites=now.citeKey===last?.plan.citeKey ? printed?.citations ?? undefined : undefined
  // In a plain numbered thebibliography, the order of the items determines
  // the labels. Never assume that for an author/year style or external .bib.
  if (!cites && last?.manual && now.manual && new Set(now.manual).size===now.manual.length)
    cites={labels:Object.fromEntries(now.manual.map((key,i)=>[key,i+1])),order:[]}
  if (unchanged && printed) Object.assign(numbers,printed.labels)
  const decimal=now.paths
  const oldLabels=new Map<string,number>()
  last?.plan.items.forEach((h,i)=>{ if (h.label) oldLabels.set(h.label,i) })
  for (const [i,h] of now.items.entries()) {
    if (!h.label || !headings[i]) continue
    const old=oldLabels.get(h.label) ?? -1
    const value=printed?.labels[h.label]
    if (old!==i || !unchanged) {
      delete numbers[h.label]
      if (value && value===last?.headings[old]) numbers[h.label]=headings[i]!
      else if (decimal[i] && (value ? value===last?.plan.paths[old] : headings[i]===decimal[i])) numbers[h.label]=decimal[i]!
    }
  }
  for (const type of ['figure','table','equation'] as const) {
    const before=last?.plan.slots.filter(s=>s.type===type) || []
    const after=now.slots.filter(s=>s.type===type)
    const values=before.map(s=>s.key ? printed?.labels[s.key] : s.caption ? last?.captions.get(s.caption) : undefined)
    const same=before.length===after.length && before.every((s,i)=>s.rule===after[i].rule &&
      s.key===after[i].key && s.literal===after[i].literal && s.section===after[i].section)
    const oldRun=running(before)
    const simple=!now.book && (before.length ? oldRun.every((n,i)=>!n || values[i]===n) : !now.custom)
    const next=simple ? running(after) : []
    for (const slot of before) if (slot.key) delete numbers[slot.key]
    for (const [i,s] of after.entries()) {
      if (s.rule) continue
      const value=same && unchanged ? values[i] : next[i]
      if (!value) continue
      if (s.key) numbers[s.key]=value
      if (s.caption) captions.set(s.caption,captions.has(s.caption)?'':value)
    }
  }
  return {headings,numbers,captions,cites}
}
