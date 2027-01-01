// Only expose literal arguments. A shared title is edited in its definition,
// not expanded and copied over each place the class prints it.
const commands:Record<string,string>={studentid:'学号',department:'院系',supervisor:'指导教师',advisor:'指导教师',university:'学校',major:'专业',date:'日期'}
const labels:Record<string,string>={
  studentname:'作者',authorname:'作者',studentid:'学号',collegename:'学院',
  majorname:'专业',advisorname:'指导教师',thesisdate:'年月',
  thesistitleen:'英文标题',papertitleen:'英文标题',
}

// Read literal column names only when a setter can be traced to the same
// storage macro in a form. Never infer a caption from a romanized command.
export function classLabels(cls:string) {
  const names=new Map<string,string>()
  const text=cls.replace(/(?<!\\)%[^\n]*/g,'')
  for (const m of text.matchAll(/\\def\s*\\([A-Za-z]+)\s*#1\s*\{\s*\\g?def\s*\\([@A-Za-z]+)\s*\{#1\}\s*\}/g))
    names.set(m[2],m[1])
  const result=new Map<string,string>()
  for (const m of text.matchAll(/^[ \t]*([\p{L}\d][\p{L}\d \t]{0,23})[：:]?\s*&\s*\\([@A-Za-z]+)\s*\\\\/gmu)) {
    const key=names.get(m[2])
    if (key) result.set(key,m[1].trim())
  }
  return result
}

// A hint belongs to exactly one literal value on the same line. Preserve
// all TeX syntax around that span, including nested setup keys and commas.
export function coverCommand(line:string, printed?:Map<string,string>) {
  const hint=/[ \t]*%\s*填写[：:]\s*([^%]+)$/.exec(line)
  const labelText=hint?.[1].trim().replace(/\s+@\d+$/, '')
  const s=hint ? line.slice(0,hint.index) : line.replace(/(?<!\\)%.*/,'').trimEnd()
  const cmd=/^\\(?:(?:re)?newcommand\*?\s*(?:\{\\([A-Za-z]+)\}|\\([A-Za-z]+))|def\\([A-Za-z]+)|([A-Za-z]+)\*?)\s*\{/.exec(s)
  const key=labelText && /^(?:\\[A-Za-z]+(?:\[[^\]]*\])?\s*\{\s*)?([A-Za-z][\w*/-]*)\s*=\s*\{/.exec(s)
  const prefix=key || cmd
  if (!prefix) return
  const offset=prefix[0].length
  const end=key ? (s.startsWith('\\') ? /\}\s*\}$/ : /\}\s*,?$/) : /\}$/
  const stop=end.exec(s)
  if (!stop) return
  const value=s.slice(offset,stop.index)
  if (!/^(?:[^{}\\%#$^_~&]|\\(?:[%&#_$\\{}]|text(?:asciitilde|asciicircum|backslash)\{\})|\\hspace\{\d+em\})*$/.test(value)) return
  const token=prefix[1]||prefix[2]||prefix[3]||prefix[4]
  const name=token.toLowerCase()
  const direct=!key && cmd?.[4]
  if (!labelText && direct && (name==='date' && !value || /^(?:title|author|timu|(?:cn?|en?|zh)?keywords?)$/.test(name))) return
  const title=/^(?:paper|thesis)?title$/.test(name) || name==='timu' ||
    !!labelText && /^(?:(?:论文|报告|中文)?(?:标题|题目)|title)$/i.test(labelText)
  const label=labelText || (direct ? printed?.get(direct) || commands[name] : title ? '论文标题' : labels[name])
  if (typeof label!=='string') return
  const placeholder=value.includes('\\hspace') && /^[年月日\s]+$/.test(value.replace(/\\hspace\{\d+em\}/g,''))
  // Earlier annotated supervisor keys used a single label for two slots.
  // Keep their shape even while either value is being erased or composed.
  const pair=label.split('|').map(x=>x.trim())
  if (key && /^(supervisor|advisor)$/.test(name) && /^(指导教师|导师|指导老师)$/.test(label)) pair.push('职称')
  const parts=pair.length===2 && pair.every(Boolean) && /^([^,]*?)(\s*,\s*)([^,]*)$/.exec(value)
  const fields=parts ? [{label:pair[0],value:parts[1],offset},
    {label:pair[1],value:parts[3],offset:offset+parts[1].length+parts[2].length}] : [{label,value,offset}]
  return {label,value,placeholder,offset,title,fields,definition:!key && !direct ? token : undefined,
    marked:!!labelText || !!direct && !!printed?.has(direct)}
}

export function hasCoverFields(source:string,printed?:Map<string,string>) {
  if (/\\(?:begin\{(?:document|(?:cn?|en?|zh)?abstract\*?|summary)\}|chapter\b|section\b)/.test(source)) return false
  return source.split('\n').some(l=>coverCommand(l.trim(),printed) || /^\s*\\(?:title|author|timu)\s*\{[^{}\\]*\}/.test(l))
}

// Identify a two-column form by its repeated short labels and blank/ruled
// answer cells. Leave header artwork, rules and macro-valued cells alone.
export function coverRows(block:string) {
  const table=/\\begin\{tabular\}[^\n]*\n([\s\S]*?)\\end\{tabular\}/.exec(block)
  if (!table || /\\caption\b/.test(block)) return []
  const rows=[]
  const start=table.index+table[0].indexOf('\n')+1
  let ruled=false
  for (const row of table[1].matchAll(/^([^\n&]+)&(.*)$/gm)) {
    const label=row[1].replace(/\\(?:quad|qquad|enspace| )|[ \t]/g,'').replace(/[：:]$/,'')
    if (!/^[\p{L}、]{2,16}$/u.test(label)) continue
    const cell=row[2].replace(/\\\\[ \t]*(?:\\(?:cline|hline)\b.*)?$/,'')
    const raw=cell.trim()
    const from=start+row.index!+row[1].length+1+cell.length-cell.trimStart().length
    const blank=/^\\underline\{\\hspace\{([\d.]+(?:mm|cm|em|pt))\}\}$/.exec(raw)
    if (blank) {
      ruled=true
      const inner='\\underline{'.length
      rows.push({label,offset:from+inner,value:raw.slice(inner,-1),width:blank[1]})
      continue
    }
    const box=/^\\underline\{\\makebox\[[\d.]+(?:mm|cm|em|pt)\](?:\[[clr]\])?\{(.*)\}\}$/.exec(raw)
    const value=box ? box[1] : raw
    if (/[&{}#$~^%\\]/.test(value.replace(/\\(?:[&#%_${}]|text(?:asciitilde|asciicircum|backslash)\{\})/g,''))) continue
    if (box || row[0].includes('\\cline')) ruled=true
    rows.push({label,value,offset:from+(box ? raw.length-2-value.length : 0)})
  }
  return rows.length>=2 && ruled ? rows : []
}
