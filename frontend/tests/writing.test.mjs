import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { writingFields, proseEdit, unlabelledEquations } from '../src/editor/writing.ts'

const read = path => readFileSync(new URL('../../' + path, import.meta.url), 'utf8')
const blank = read('templates/blank-zh/main.tex')
const field = (source, kind, fragment = false) => writingFields(source, fragment).fields.find(f => f.kind === kind)
function edit(source, f, text) {
  const change = proseEdit(f, text)
  assert.ok(change)
  return source.slice(0, change.from) + change.insert + source.slice(change.to)
}

test('empty template supports filling, reloading and clearing each field', () => {
  let source = blank
  for (const kind of ['title', 'author', 'abstract', 'heading', 'body']) {
    for (const text of ['R&D 12% A_B $50 #2 {文本} ~ ^ \\ 𠮷', '12%[1]', '', '中文']) {
      source = edit(source, field(source, kind), text)
      assert.equal(field(source, kind).value, text)
    }
  }
  assert.match(source, /\\title\{中文\}/)
  assert.match(source, /\\section\{中文\}/)
})

test('writing Enter repeatedly preserves paragraphs and does not eat the next command', () => {
  let s = blank
  for (const text of ['一', '一\n', '一\n二', '一\n二\n\n', '一\n二\n\n三', '', '再写一次']) {
    s = edit(s, field(s, 'body'), text)
    assert.equal(field(s, 'body').value, text)
    assert.ok(s.includes('\n\\end{document}'))
  }
})

test('protected citations, inline math and custom commands survive a nearby edit', () => {
  const s = '\\begin{document}\n正文\\refcite{key}，$x^2$ 与 \\special{保留}。\n\\begin{thebibliography}{9}\n\\bibitem{key} 原文\n\\end{thebibliography}\n\\end{document}'
  const f = field(s, 'body')
  assert.equal(f.value, '正文〔原文〕，〈x^2〉 与 〈保留〉。')
  assert.equal(edit(s, f, f.value.replace('正文', '12%')), s.replace('正文', '12\\%'))
  assert.equal(edit(s, f, f.value.replace('〔原文〕', '')), s.replace('\\refcite{key}', ''))
  for (const part of ['原文', 'x', '〈保留〉']) assert.equal(proseEdit(f, f.value.replace(part, '')), null)
})

test('heading spacing from a proof stays in TeX when editing the neighboring words', () => {
  const source = '\\begin{document}\n\\section*{摘\\hspace{1.5em}要}\n正文\n\\end{document}'
  const heading = field(source, 'heading')
  assert.equal(heading.value, '摘　要')
  assert.equal(edit(source, heading, '中文摘　要'), source.replace('摘', '中文摘'))
  assert.equal(edit(source, heading, '摘　要与关键词'), source.replace('要', '要与关键词'))
})

test('real chapter edits a caption without rewriting figure or following table', () => {
  const s = read('backend/tests/fixtures/paper/chapters/results.tex')
  const caption = writingFields(s, true).fields.find(f => f.label === '图题')
  assert.equal(caption.value, '平均用时（分钟）')
  assert.equal(edit(s, caption, '路线 A_B'), s.replace(caption.value, '路线 A\\_B'))
})

test('layout commands do not create a second abstract or expose table cells', () => {
  const s = '\\begin{document}\n\\begin{abstract}\n\\linespread{1.1}\\selectfont\n摘要内容\n\\end{abstract}\n\\begin{table}\n数据 & 数据 \\\\\n\\end{table}\n\\end{document}'
  const fields = writingFields(s).fields
  assert.deepEqual(fields.filter(f => f.kind === 'abstract').map(f => f.value), ['摘要内容'])
  assert.equal(fields.some(f => f.value.includes('数据')), false)
})

test('an empty section immediately before another section accepts text', () => {
  const s = '\\section{一}\n\\section{二}\n正文'
  const changed = edit(s, field(s, 'body', true), '新增')
  assert.equal(changed, '\\section{一}\n新增\n\\section{二}\n正文')
})

test('chapter with no final newline keeps its heading when writing at EOF', () => {
  const s = '\\chapter{绪论}'
  const f = field(s, 'body', true)
  assert.equal(edit(s, f, '第一句'), s + '\n第一句')
})

test('a plain document and a fragment can be written from the first line', () => {
  const blankDoc = '\\begin{document}\n\\end{document}'
  assert.equal(edit(blankDoc, field(blankDoc, 'body'), '正'), '\\begin{document}\n正\n\\end{document}')
  let s = '\\section{方法}\n无换行'
  for (const v of ['末尾\n', '末尾\n下一行']) {
    s = edit(s, field(s, 'body', true), v)
    assert.equal(field(s, 'body', true).value, v)
  }
})

import { followField, followInline, projectPaper, paperChange, applyEdits, toggleMark } from '../src/editor/paper.ts'
import { readTable, tableEdits, tableSource, cellField, cellText, changeCell, cellPaste, validCell, resizableRows, emptyCell } from '../src/editor/table.ts'

test('only change the selected instance in a styled list, preserving labels, inline math and numbering', () => {
  const source = '\\section{测试}\\label{sec:1}\n\\begin{enumerate}[start=3]\n\\item \\textbf{12\\%} 后 12\\% 与 $x$。\n\\item 次项\n\\end{enumerate}'
  const p = projectPaper(source,true)
  assert.deepEqual(p.fields.map(f => f.label), ['章节标题','3.','4.'])
  const a = p.text.indexOf('12%')
  const { edits } = paperChange(p,a,a + 2,'18')
  assert.equal(applyEdits(source, edits), source.replace('12','18'))
  assert.equal(applyEdits(source,[toggleMark(p,a,a+3,'bold')]),source.replace('\\textbf{12\\%}','12\\%'))
  assert.equal(paperChange(p,0,a+2,'误删'),null)
  assert.equal(paperChange(p,a+1,a+5,'截断'),null)
  assert.equal(paperChange(p,a,p.text.length,'删除公式'),null)
})

test('empty list items and keyword commands cannot consume the next word', () => {
  const s = '\\begin{itemize}\n\\item\n\\end{itemize}\n\\noindent\\textbf{Key words:}\\quad'
  assert.equal(edit(s,field(s,'item',true),'English'), s.replace('\\item\n','\\item English\n'))
  assert.equal(edit(s,field(s,'meta',true),'Research'),s + ' Research')
})

test('handover of cover fields, inline abstract and existing includes', () => {
  const s = '\\newcommand{\\StudentName}{} % 填写：姓名\n\\begin{document}\n\\begin{abstract}一行摘要\\end{abstract}\n\\section*{摘要}\n\\input{summary}\n\\begin{center}\\bfseries Abstract\\end{center}\n% 空白\n\n\\par\n\\end{document}'
  const p = projectPaper(s,false)
  assert.deepEqual(p.fields.map(f=>f.kind), ['meta','abstract','heading','include','heading','body'])
  const changed = edit(s,p.fields[0],'R&D')
  assert.equal(field(changed,'meta').value,'R&D')
  assert.equal(edit(s,p.fields.at(-1),'Text.'),s.replace('\n\n\\par','\nText.\n\\par'))
})

test('title updates matching PDF metadata, without changing the same title in the body or a custom expression', () => {
  const s = '\\hypersetup{pdftitle={初稿},pdfauthor={\\myName}}\n\\title{初稿}\n\\author{初稿}\n\\begin{document}\n初稿\n\\end{document}'
  const paper = projectPaper(s,false)
  const { edits } = paperChange(paper,0,2,'课题 A&B')
  assert.equal(applyEdits(s,edits),s.replace('pdftitle={初稿}','pdftitle={课题 A\\&B}').replace('title{初稿}','title{课题 A\\&B}'))
})

test('table cells are positional and complex content remains intact', () => {
  const s = '\\begin{table}\n\\begin{tabularx}{\\linewidth}{XXX}\n\\toprule\n12 & 12 & $x^2$ \\\\\nR\\&D & \\textbf{8} & 9 \\\\\n\\bottomrule\n\\end{tabularx}\n\\end{table}'
  const grid = readTable(s, field(s,'object',true))
  const second=grid[0][1]
  second.raw=changeCell(second,cellField(second),0,2,cellPaste('16%'))
  grid[1][1].raw='7'
  assert.equal(cellField(grid[0][2]).atoms[0].formula,'x^2')
  assert.equal(cellField(grid[1][0]).value,'R&D')
  assert.equal(applyEdits(s, tableEdits(grid)),s.replace('& 12','& 16\\%').replace('{8}','{7}'))
  const merged = s.replace('12 & 12','\\multicolumn{2}{c}{12}')
  const span = readTable(merged,field(merged,'object',true))
  assert.equal(span[0][0].colspan,2)
  span[1][1].raw='17'
  assert.equal(applyEdits(merged,tableEdits(span)),merged.replace('{8}','{17}'))
  const broken = merged.replace('column{2}', 'column{3}')
  assert.equal(readTable(broken,field(broken,'object',true)),null)
})

test('a new table has a native label, editable caption, real reference and no merged paragraphs', () => {
  const table = tableSource('项目\t占比\nR&D\t10%\n合计\t','调查 100%','sample')
  const s = '详见表~\\ref{tab:sample}。' + table + '续文'
  assert.equal(table.startsWith('\n\n'),true)
  assert.equal(readTable(s, field(s,'object',true))[2][1].raw,'')
  const p = projectPaper(s,true)
  assert.equal(p.targets[0].key,'tab:sample')
  assert.match(p.text,/〔调查 100%〕/)
  assert.equal(tableSource('甲\t乙\n丙','表','id'),null)
})

import { texLibrary, databases, bibRecords, citationRange } from '../src/editor/references.ts'

test('reference names survive a changed sort order and search across chapters, without guessing numeric labels', () => {
  const refs = bibRecords('@article{li,\n author={Li, Yue}, title={{AI} and teaching}, year=2025, doi="10.1234/abc"}\n@book{xu, author="Xu", year="2020"}')
  assert.equal(refs[0].url,'https://doi.org/10.1234/abc')
  assert.deepEqual(databases('% \\bibliography{unused}\n\\bibliography{a, b}\n\\addbibresource[location=local]{./lit.bib}'),['a.bib','b.bib','lit.bib'])
  const s = '见\\citep[p. 12]{li}和\\citet{xu}。重复引用\\citep{li}。'
  const p = projectPaper(s,true,{refs,targets:[]})
  assert.equal(p.text,'见〔Li 2025，p. 12〕和〔Xu 2020〕。重复引用〔Li 2025〕。')
  assert.equal(projectPaper(s,true,{refs:refs.toReversed(),targets:[]}).text,p.text)
  const range = citationRange(s,1,'li')
  assert.equal(applyEdits(s,[{...range,insert:'xu'}]), s.replace('{li}','{xu}'))
  assert.equal(citationRange('\\cite{li,xu}',0,'li,xu'),undefined)
  const ambiguous = projectPaper(s,true,{refs:[...refs,refs[0]],targets:[]})
  assert.deepEqual(ambiguous.duplicates,['li'])
  assert.ok(ambiguous.text.includes('〔待核对，p. 12〕'))
})

test('optional author labels and real cross-references keep their own namespaces', () => {
  const lib = texLibrary('\\section{数据}\\label{test}\n\\begin{table}\\caption{对照试验}\n\\label{tab:t}\\end{table}\n\\begin{equation}a=b\\label{eq:e}\\end{equation}\n\\begin{thebibliography}{9}\n\\bibitem[王等(2024)]{test}\n王某等。标题。\n\\end{thebibliography}')
  assert.deepEqual(lib.refs.map(r=>r.text),['王某等。标题。'])
  const p = projectPaper('见\\cite{test}、\\ref{test}、\\ref{tab:t}及\\eqref{eq:e}。',true,lib)
  assert.equal(p.text,'见〔王等(2024)〕、〔数据〕、〔对照试验〕及〔a=b〕。')
  assert.equal(paperChange(p,3,4,'X'),null)
})

test('editing near a comment, a footnote and an agent macro does not flatten them', () => {
  const s = '第一句。 % 导师批注\n第二句\\footnote{附注}。\n\\highlighted{关键结论}：请再确认。'
  const p = projectPaper(s,true)
  for (const text of ['第一句','第二句','再确认']) {
    const start = p.text.indexOf(text)
    assert.ok(start >= 0)
    const {edits} = paperChange(p,start,start+text.length,'A&B')
    assert.equal(applyEdits(s,edits),s.replace(text,'A\\&B'))
  }
})

test('editing a repeated math value preserves the wrapper and multiline headers', () => {
  const s = '\\begin{table}\n\\begin{tabular}{cc}\n\\makecell{两行\\\\标题} & 第二列 \\\\\n$-3.95$ & $-3.95$ \\\\\n\\end{tabular}\n\\end{table}'
  const grid = readTable(s,field(s,'object',true))
  const header=grid[0][0], f=cellField(header)
  assert.equal(f.value,'两行\n标题')
  header.raw=changeCell(header,f,3,5,'第二行')
  assert.ok(grid[1][1].numeric)
  grid[1][1].raw = '-3.96'
  assert.equal(applyEdits(s,tableEdits(grid)),s.replace('& $-3.95$', '& $-3.96$').replace('标题','第二行'))
})

import { citeStyle, citationSource, targetSource, printedCaptions, englishPaper } from '../src/editor/references.ts'


test('a new chapter inherits the superscript citation, never the locator or keys', () => {
  const s = '\\newcommand{\\paperref}{\\cite{a}}\n甲\\textsuperscript{\\cite[42]{b, c}}乙'
  const lib = texLibrary(s)
  assert.deepEqual(lib.citations,['a','b','c'])
  const style = citeStyle(texLibrary('新章节'),lib)
  assert.equal(citationSource(style,'d,e'),'\\textsuperscript{\\cite{d,e}}')
  assert.equal(citeStyle(texLibrary('讨论\\parencite{f}'),lib),'\\parencite')
  const pos = s.indexOf('\\textsuperscript')
  const range = citationRange(s,pos,'b, c',true)
  assert.equal(s.slice(0,range.from)+'d,e'+s.slice(range.to),s.replace('b, c','d,e'))
  assert.equal(s.slice(0,range.outerFrom)+s.slice(range.outerTo),s.slice(0,pos)+'乙')
  assert.equal(citationRange(s.replace('}}乙','}错误'),pos,'b, c',true),undefined)
  assert.equal(field(s.slice(pos-1),'body',true).atoms[0].superscript,true)
})

test('numbered rows and captions outside floats keep individual targets', () => {
  const lib = texLibrary('式（\\ref{f}）\n\\begin{gather}a=b\\label{f}\\\\c=d\\label{g}\\\\x\\notag\\label{h}\\end{gather}\n\\begin{minipage}{.9\\linewidth}\\captionsetup{type=figure}\\caption{图题}\\label{fig:a}\\end{minipage}\n\\captionof{table}{表题}\\label{tab:b}')
  assert.deepEqual(lib.targets.map(t=>[t.kind,t.key]),[['式','f'],['式','g'],['图','fig:a'],['表','tab:b']])
  assert.equal(targetSource('式','g',lib.equationStyle),'式（\\ref{g}）')
  assert.equal(lib.targets[1].text,'c=d')
})

test('math values preserve units, binary signs and neighbouring symbolic formulas', () => {
  const s = '\\begin{table}\n\\begin{tabular}{ccc}\n$3+4$ & $6.491\\text{ }\\mu\\text{g/L}$ & $\\tau_i$ \\\\\n\\end{tabular}\n\\end{table}'
  const grid = readTable(s,field(s,'object',true))
  const [sum,qty,formula] = grid[0]
  const f=cellField(sum)
  assert.equal(f.atoms[0].formula,'3+4')
  sum.raw=changeCell(sum,f,0,1,'$3+5$')
  assert.ok(!validCell({...qty,raw:'无'}))
  assert.equal(qty.unit,' μg/L')
  qty.raw='7.21'
  assert.equal(cellField(formula).atoms[0].formula,'\\tau_i')
  assert.equal(applyEdits(s,tableEdits(grid)),s.replace('3+4','3+5').replace('6.491','7.21'))
})

import { expressions, removableDisplay, mathEdit, unwrapMath, mathIssue, visualLatex } from '../src/editor/math.ts'

test('math paste accepts one expression and leaves currency, unrelated fences and prose alone', () => {
  const tex = '\\frac{a}{b}'
  for (const s of ['$'+tex+'$', '\\('+tex+'\\)', tex])
    assert.deepEqual(unwrapMath(s),{tex,placement:'inline'})
  assert.deepEqual(unwrapMath('\x60\x60\x60latex\n\\['+tex+'\\]\n\x60\x60\x60'),{tex,placement:'display'})
  assert.deepEqual(unwrapMath('$$'+tex+'$$'),{tex,placement:'display'})
  assert.deepEqual(unwrapMath('\\begin{equation}x\\end{equation}'),{tex:'x',placement:'numbered'})
  for (const s of ['价格 $20 与 $30', '$a$ 和 $b$', '正文 \\(x\\)', '\x60\x60\x60\n笔记\n\x60\x60\x60'])
    assert.equal(unwrapMath(s),undefined)
})

test('a numbered formula can be inserted, rediscovered and edited without replacing its reference', () => {
  const s='如下。随后说明。'
  const doc=applyEdits(s,[mathEdit({from:3,to:3},'x^2','numbered','abc')])+'式~\\ref{eq:abc}'
  const row=field(doc,'object',true).equations[0]
  assert.equal(row.key,'eq:abc')
  assert.equal(texLibrary(doc).targets[0].key,row.key)
  const changed=applyEdits(doc,[mathEdit({...row,existing:'display'},'x^3')])
  assert.equal(changed,doc.replace('x^2','x^3'))
  assert.equal(field(changed,'body',true).value,'如下。')
})

test('edit just the second occurrence without touching tags, nested lines, starred breaks or labels', () => {
  const s='前文\n\\begin{gather}\n x+y\\label{one}\\\\*[4pt]\n x+y \\tag{2}\\label{two}\\\\\n\\begin{aligned}a&=b\\\\c&=d\\end{aligned}\\notag\n\\end{gather}\n后文'
  const rows=field(s,'object',true).equations
  assert.deepEqual(rows.map(r=>r.key),['one','two',undefined])
  assert.equal(rows[2].tex,'\\begin{aligned}a&=b\\\\c&=d\\end{aligned}')
  assert.equal(mathIssue(rows[2].tex),undefined)
  assert.equal(applyEdits(s,[mathEdit({...rows[1],existing:'display'},'z')]),s.replace('x+y \\tag','z \\tag'))
  assert.deepEqual(expressions('\\begin{alignat}{2}x&=y &z&=b\\end{alignat}').map(r=>r.tex),['x&=y &z&=b'])
})

test('inline math is atomic, including a literal dollar sign and different delimiters', () => {
  const s='费用 $x+\\$5$ 与 \\(x\\)。'
  const doc=projectPaper(s,true)
  const [a,b]=doc.fields[0].atoms
  assert.deepEqual([a.formula,b.formula],['x+\\$5','x'])
  assert.equal(paperChange(doc,a.start+1,a.end,''),null)
  assert.equal(applyEdits(s,paperChange(doc,a.start,a.end,'').edits),'费用  与 \\(x\\)。')
  assert.equal(applyEdits(s,paperChange(doc,b.start,b.end,'').edits),'费用 $x+\\$5$ 与 。')
})

test('a table formula edit respects wrappers, duplicate symbols and surrounding column separators', () => {
  const s='\\begin{table}\n\\begin{tabular}{cc}\n$x$ & 值\\(x\\) \\\\\n\\end{tabular}\n\\end{table}'
  const grid=readTable(s,field(s,'object',true))
  const c=grid[0][1], f=cellField(c)
  assert.equal(f.atoms[0].formula,'x')
  const tex='\\begin{bmatrix}x&y\\\\z&u\\end{bmatrix}'
  c.raw=changeCell(c,f,1,2,'\\('+tex+'\\)')
  const changed=applyEdits(s,tableEdits(grid))
  assert.equal(changed,s.replace('\\(x\\)','\\('+tex+'\\)'))
  assert.equal(cellField(readTable(changed,field(changed,'object',true))[0][1]).atoms[0].formula,tex)
})

test('incomplete structures are rejected and MathLive must not introduce bm dependencies', () => {
  for (const s of ['\\placeholder{}','x^{','\\label{old}', 'x&y', 'x%','\\begin{cases}a\\end{array}','$x$']) assert.ok(mathIssue(s))
  assert.equal(mathIssue('x&=y',true),undefined)
  assert.equal(mathIssue('5\\%+\\school{x}'),undefined)
  assert.equal(visualLatex('\\bm{x}','\\boldsymbol{x}'),'\\boldsymbol{x}')
  assert.equal(visualLatex('\\bm{x}','\\bm{x}'),'\\bm{x}')
})

test('replacing a single picture changes just the path, while multi-panel figures stay intact', () => {
  const line='\\includegraphics[width=.8\\linewidth]{img/plot.pdf}'
  const s='\\begin{figure}\n'+line+'\n\\caption{实验}\\label{fig:r}\n\\end{figure}'
  const {from,to}=field(s,'object',true).picture
  assert.equal(applyEdits(s,[{from,to,insert:'images/new.png'}]),s.replace('img/plot.pdf','images/new.png'))
  assert.equal(field(s.replace(line,line+'\n'+line),'object',true).picture,undefined)
})


test('only simple standalone displays offer deletion and references are indexed across chapters', () => {
  const block='\\begin{equation}\n x=y \\label{eq:p}\n\\end{equation}'
  assert.deepEqual(removableDisplay(block,0,block.length,expressions(block)[0]),{from:0,to:block.length,key:'eq:p'})
  const tagged=block.replace('x=y','x=y\\tag{3}')
  assert.equal(removableDisplay(tagged,0,tagged.length,expressions(tagged)[0]),undefined)
  assert.deepEqual(texLibrary('% \\ref{ignore}\n式\\eqref{eq:p} 和 \\cref{a, b}').links,['eq:p','a','b'])
})

test('a local numbered equation gets a label on first citation only', () => {
  const eq='\\begin{equation}\n  a=b\n\\end{equation}\n'
  const s=eq+eq.replace('a=b','\\notag a=b')+eq.replaceAll('equation','equation*')+eq+'\\label{external}'
  const options=source=>unlabelledEquations(source,writingFields(source,true).fields)
  assert.deepEqual(options(s),[{at:s.indexOf('a=b'),text:'a=b'}])
  const after=s.replace('a=b','\\label{eq:test}a=b')
  assert.deepEqual(options(after),[])
  assert.equal(texLibrary(after).targets[0].key,'eq:test')
})

import { mixedMath } from '../src/editor/paste.ts'
import { pasteCells, resizableGrid } from '../src/editor/table.ts'

test('adjacent commands and sentences map to exact original ranges', () => {
  const s = '\\begin{document}\\begin{abstract}第一句。\n第二句。\\end{abstract}\n\\section{初稿}\\label{one}首段\\[x\\]末段\n\\eqref{eq:b} remains.\\end{document}'
  const p = projectPaper(s,false,{refs:[],targets:[],headings:{3:'二、'}})
  assert.equal(p.fields.find(f=>f.kind==='heading').number,'二、')
  assert.equal(p.fields[0].value,'第一句。\n第二句。')
  assert.equal(p.fields[2].value,'首段')
  assert.equal(p.fields[3].equations[0].tex,'x')
  const last=p.fields.at(-1)
  assert.equal(last.value,'末段\n〔eq:b〕 remains.')
  assert.equal(edit(s,last,last.value.replace('末段','结论')),s.replace('末段','结论'))
})

test('opaque fragments never swallow adjacent paragraphs or decorate a short placeholder', () => {
  const p=projectPaper('引入。\n\n特殊 $a$ 和未结束的 $b\n\n正文末尾。',true)
  assert.deepEqual(p.fields.map(f=>f.kind),['body','object','body'])
  assert.equal(p.fields[1].atoms.length,0)
  assert.equal(p.fields[2].value,'正文末尾。')
  const display=projectPaper('起始$$\nx^2\n$$尾句\\begin{equation}y\\end{equation}最后。',true)
  assert.deepEqual(display.fields.map(f=>f.equations?.[0]?.tex || f.value),['起始','x^2','尾句','y','最后。'])
})

test('mixed clipboard math escapes prose, preserves punctuation and never runs custom commands',()=>{
  const raw=mixedMath('R&D 10% 中 $x_1$ 和 \\(y^2\\)，得 $$\\frac{x_1}{y^2}$$，记为 $z$。').raw
  assert.ok(raw.startsWith('R\\&D 10\\%'))
  const p=projectPaper(raw,true)
  assert.deepEqual(p.fields.flatMap(f=>f.atoms.map(t=>t.formula)),['x_1','y^2','z'])
  assert.equal(p.fields[1].equations[0].tex,'\\frac{x_1}{y^2}')
  assert.equal(p.text.at(-1),'。')
  assert.deepEqual(mixedMath('价格 $20 与 $30'),{})
  for (const bad of ['\\input{a}','\\def\\x{1}','a^^5c','\\frac{1','10%']) {
    const part=mixedMath('正文 $'+bad+'$ 与 $x$')
    assert.ok(part.notice)
    assert.ok(part.raw.endsWith('与 \\(x\\)'))
    assert.ok(!part.raw.includes(bad))
  }
  assert.ok(mixedMath('外部\\input{a}与 $x$').raw.includes('\\textbackslash{}input\\{a\\}'))
})

test('table rows follow TeX, not physical lines, including multiple rows and a final row without a terminator',()=>{
  const s='\\begin{table}\\begin{tabular}{cc}\\hline 项目 & 数值\\\\ \\hline\nA &\n $12$ \\\\ B & $12$\\end{tabular}\\end{table}'
  const grid=readTable(s,field(s,'object',true))
  assert.equal(grid.length,3)
  assert.equal(pasteCells(grid,1,0,[['B','13'],['C','不能填']]),false)
  assert.deepEqual(tableEdits(grid),[])
  assert.ok(pasteCells(grid,1,0,[['R&D','14'],['C','16']]))
  assert.equal(applyEdits(s,tableEdits(grid)),s.replace('A &','R\\&D &').replace('$12$','$14$').replace('B & $12$','C & $16$'))
  assert.equal(resizableGrid(s,grid),undefined)
})

test('editable grids keep their caption and key and decline to regenerate a customized table',()=>{
  const s=tableSource('列甲\t列乙\n甲\t12','表题','key')
  const grid=readTable(s,field(s,'object',true))
  const resize=resizableGrid(s,grid)
  const next=applyEdits(s,[resize([...grid,grid[1]])])
  assert.equal(next,tableSource('列甲\t列乙\n甲\t12\n甲\t12','表题','key'))
  // Identical data in a later, custom table must never resize the first table.
  const custom=s.replaceAll('tabular*','tabular').replace('{tabular}{\\linewidth}','{tabular}')
  const both=s+custom
  const second=readTable(both,{label:'表格',from:s.length,to:both.length})
  assert.equal(resizableGrid(both,second),undefined)
  const changed=s.replace('0.4700','0.5000')
  assert.equal(resizableGrid(changed,readTable(changed,field(changed,'object',true))),undefined)
})


import { relocateTable } from '../src/editor/table.ts'
import { clipboardText } from '../src/editor/paper.ts'

test('an open sheet follows an unrelated edit, never a changed, duplicated or hidden table',()=>{
  const base=tableSource('项目\t结果\nA\t2','表题','key')
  const f=field(base,'object',true)
  const grid=readTable(base,f)
  grid[1][1].raw='3'
  const move=s=>relocateTable(base,s,f.from,f.to,tableEdits(grid),writingFields(s,true).fields)
  const next='新增一段。\n'+base
  assert.equal(applyEdits(next,move(next)),next.replace('A & 2','A & 3'))
  const global={from:0,to:0,insert:'\\usepackage{longtable}\n'}
  assert.equal(relocateTable(base,next,f.from,f.to,[global,...tableEdits(grid)],writingFields(next,true).fields),undefined)
  assert.equal(move(next.replace('A & 2','A & 4')),undefined)
  assert.equal(move(base+base),undefined)
  assert.equal(move('\\begin{verbatim}\n'+base+'\\end{verbatim}'),undefined)
})

test('copying prose across a long inline and a display exports actual math without duplicate labels',()=>{
  const long='a+'.repeat(48)+'b'
  const doc=projectPaper('设 $'+long+'$。\n\\begin{equation}x=2\\label{eq:test}\\end{equation}\n结论。',true)
  const plain=clipboardText(doc,0,doc.text.length)
  assert.equal(plain,'设 \\('+long+'\\)。\n\\[x=2\\]\n结论。')
  const round=projectPaper(mixedMath(plain).raw,true)
  assert.equal(round.fields[0].atoms[0].formula,long)
  assert.equal(round.fields.find(f=>f.equations).equations[0].tex,'x=2')
})

test('BibTeX writing names use the first family name and publication field',()=>{
  const refs=bibRecords('@book{a,author={Donald E. Knuth and Another, Bob},title={Review of 1980},year=1984}\n@article{b,author={Li, Lei},date={2025-11}}')
  assert.equal(projectPaper('见\\cite{a,b}。',true,{refs,targets:[]}).text,'见〔Knuth 1984, Li 2025〕。')
})

test('follow a unique unchanged paragraph or formula after another author edits a different paragraph', () => {
  const line = '参评答卷为 \\(N\\) 份，每份由 \\(L\\) 位评委评分。'
  const source = '正文。\n\n' + line
  const from = source.indexOf('L')
  const next = '调整后的正文。\n\n' + line
  const moved = projectPaper(next,true)
  const delta = s => followInline(source,projectPaper(s,true),from,from+1)
  assert.equal(delta(next), next.indexOf('L') - from)
  assert.equal(delta(next + '\n\n' + line), undefined)
  assert.equal(delta(next.replace('L','M')), undefined)
  assert.equal(delta('%' + line), undefined)
  const original = projectPaper(source,true)
  assert.equal(followField(original,moved,original.fields[0]), undefined)
  const shifted = projectPaper('\\section{插入标题}\n'+source,true)
  assert.equal(followField(original,shifted,original.fields[0]),shifted.fields.at(-1))
})

import { sectionBreak, decimalNumbers, levelOptions, parseOutline, printedNumbers, counterPlan } from '../src/editor/structure.ts'
import { unlabelledTargets } from '../src/editor/writing.ts'
import { remapPosition } from '../src/editor/paper.ts'

test('levels guard both neighbors, skip starred headings and preserve short titles',()=>{
  const text = '\\documentclass{ctexart}\n\\begin{document}\n\\section{甲}\n\\section*{致谢}\n  \\subsection[短题]{长标题}\\label{s}\n\\section{甲}\n\\end{document}\n\\section{无效}'
  const items = parseOutline(text)
  assert.deepEqual(decimalNumbers(items,false), ['1',undefined,'1.1','2'])
  assert.deepEqual(printedNumbers(items,{headings:[['一','甲'],['一.1','短题'],['二','甲']]}),['一',undefined,'一.1','二'])
  const entry = writingFields(text).fields.find(f=>f.value==='长标题').heading
  assert.equal(entry.at,items[2].at)
  assert.equal(entry.label,'s')
  const first = levelOptions(false,{next:2},1)
  assert.deepEqual(first.choices.map(o=>!o.reason),[true,false,false])
  assert.ok(first.unnumbered)
  assert.ok(levelOptions(false,{previous:1,next:3},2).choices[0].reason)
  assert.equal(levelOptions(true,{previous:0}).choices[1].value,'section')
  assert.deepEqual(decimalNumbers(parseOutline('\\subsubsection{缺少上级}'),false),[undefined])
  assert.equal(counterPlan(text).standard,true)
  assert.equal(counterPlan(text.replace('ctexart','custom')).standard,false)
  assert.ok(counterPlan(text+'\\setcounter{section}{6}').custom)
  assert.equal(parseOutline(text)[2].label,'s')
  assert.equal(parseOutline(text.replace('label{s}', 'label{t}'))[2].label,'t')
})

test('caption follows source order, short caption, comment and label stay outside the editable field',()=>{
  const table='\\begin{table*}\n%\\caption{忽略}\n\\caption[短表题]{实验组}\\label{a}\n\\begin{tabular}{cc}甲 & 乙\\end{tabular}\n\\end{table*}'
  const fig='\\begin{figure}\n\\includegraphics{x.png}\n\\caption{图像 $x$}\n\\end{figure}'
  const source = table+'\n'+fig
  const fields=writingFields(source,true).fields
  const pair=fields.filter(f=>f.caption)
  assert.deepEqual(pair.map(f=>f.label),['表题','表格','插图','图题'])
  assert.equal(pair[0].caption,pair[1].caption)
  assert.equal(pair[3].caption.above,false)
  assert.equal(edit(source,pair[0],'对照组'),source.replace('实验组','对照组'))
  const targets=unlabelledTargets(source,fields)
  assert.equal(targets.length,1)
  assert.equal(targets[0].at,source.indexOf('图像 $x$}')+'图像 $x$}'.length)
  const ambiguous=fig.replace('\\caption','\\caption{局部}\\caption')
  assert.equal(unlabelledTargets(ambiguous,writingFields(ambiguous,true).fields).length,0)
})

test('a label resolving while writing preserves both ends of the selection and editing targets the same source',()=>{
  const source='参考表~\\ref{a}之后的文字。'
  const lib={refs:[],targets:[{kind:'表',text:'很长的表名',key:'a'}]}
  const before=projectPaper(source,true,lib)
  const next=projectPaper(source,true,{...lib,numbers:{a:'7'}})
  assert.equal(next.text,'参考表\u00a07之后的文字。')
  const from=remapPosition(before,next,before.text.indexOf('之后'))
  const to=remapPosition(before,next,before.text.indexOf('。'))
  assert.equal(next.text.slice(from,to),'之后的文字')
  assert.equal(applyEdits(source,paperChange(next,from,to,'调整').edits),'参考表~\\ref{a}调整。')
  assert.equal(next.fields[0].atoms[0].link.key,'a')
})

test('splitting a mark only removes formatting from the selected characters',()=>{
  const source='成本\\textbf{降低12\\%左右}。'
  const paper=projectPaper(source,true)
  const start=paper.text.indexOf('12')
  assert.equal(applyEdits(source,[toggleMark(paper,start,start+3,'bold')]),'成本\\textbf{降低}12\\%\\textbf{左右}。')
  assert.equal(toggleMark(paper,start,start,'bold'),null)
})

import { asParagraph, duplicate, listBoundary, pastePiece, removalIssue, revise, sectionOrObject, selectedPiece, swapNeighbor } from '../src/editor/blocks.ts'

const withTable = [
  '前文', '', '\\section{数据}', '% 从这里开始写作', '见表~\\ref{tab:x}，参照\\cite{tab:x}。',
  '\\begin{table}[htbp]', '\\caption{结果}\\label{tab:x}', '\\begin{tabular}{cc}',
  '甲 & 乙 \\\\', '\\end{tabular}', '\\end{table}', '', '\\section{讨论}', '后文'
].join('\n')

test('copy a section with a float, keep its caption, rekey internal links only',()=>{
  const p = projectPaper(withTable,true)
  const span = sectionOrObject(p,p.fields[1])
  const copy = duplicate(p.source.slice(span.from,span.to),'copy')
  assert.match(copy,/\\ref\{tab:x-copy\}，参照\\cite\{tab:x\}/)
  assert.match(copy,/\\caption\{结果\}\\label\{tab:x-copy\}/)
  assert.ok(copy.endsWith('\\end{table}'))
  const at = p.text.length
  const result = applyEdits(p.source,pastePiece(p,at,at,copy).edits)
  assert.equal(result,withTable+'\n\n'+copy)
  const moved = applyEdits(p.source,swapNeighbor(p,span,1).edits)
  assert.ok(moved.indexOf('后文')<moved.indexOf('数据'))
  assert.equal(moved.match(/\\label/g).length,1)
  const refs = '\\label{a}\\cref{a, b}\\Crefrange{b}{a}\\hyperref[a]{说明}\\href{a}{网址}% \\ref{a}'
  assert.equal(duplicate(refs,'c'),'\\label{a-c}\\cref{a-c, b}\\Crefrange{b}{a-c}\\hyperref[a-c]{说明}\\href{a}{网址}% \\ref{a}')
})

test('moving a cited object preserves its target while deleting it is blocked, also across files',()=>{
  const p = projectPaper(withTable,true)
  const table = sectionOrObject(p,p.fields.find(f=>f.label==='表格'))
  assert.ok(removalIssue(p,table))
  const edits = pastePiece(p,0,0,p.source.slice(table.from,table.to),table).edits
  const result = applyEdits(p.source,edits)
  assert.ok(result.startsWith('\\begin{table}'))
  assert.equal(result.match(/\\label/g).length,1)
  assert.ok(result.includes('\\ref{tab:x}'))
  const section = sectionOrObject(p,p.fields[1])
  assert.ok(!removalIssue(p,section))
  assert.ok(removalIssue({...p,library:{...p.library,links:['tab:x']}},section))
  assert.ok(removalIssue({...p,library:{...p.library,incomplete:'正在读取文稿'}},section))
})

test('replace across paragraphs, headings and a whole object, never a partial float or a hidden command',()=>{
  const p = projectPaper(withTable,true)
  const part = selectedPiece(p,1,p.text.length-1)
  assert.equal(applyEdits(p.source,revise(p,part,'接').edits),'前接文')
  assert.equal(selectedPiece(p,1,p.text.indexOf('结果')+1),undefined)
  assert.equal(selectedPiece(p,p.text.indexOf('表格'),p.text.length),undefined)
  for (const gap of ['\\input{extra}','\\newpage','\\begin{itemize}\n\\item 甲\n\\begin{enumerate}\n\\item 乙\n\\end{enumerate}\n\\item 丙\n\\end{itemize}']) {
    const q = projectPaper('前段\n'+gap+'\n后段',true)
    assert.equal(selectedPiece(q,0,q.text.length),undefined)
  }
})

test('restore heading as prose without losing inline math, dangling labels',()=>{
  const p = projectPaper('\\section{误差 $x$}\\label{s}\n结果',true)
  assert.equal(applyEdits(p.source,asParagraph(p,p.fields[0]).edits),'误差 $x$\n\n结果')
  for (const after of ['见\\ref{s}','\\addcontentsline{toc}{section}{误差}']) {
    const q = projectPaper('\\section{误差}\\label{s}\n'+after,true)
    assert.ok(asParagraph(q,q.fields[0]).error)
  }
})

test('leave last empty list item before a subsection and start prose, backspace joins items',()=>{
  const p = projectPaper('\\begin{enumerate}\n\\item 输入\n\\item \n\\end{enumerate}\n\\subsection{后文}',true)
  const r = listBoundary(p,p.fields[1],true)
  const q = projectPaper(applyEdits(p.source,r.edits),true)
  const i = q.fields.findIndex(f=>f.to>=r.cursor)
  assert.equal(q.fields[i].kind,'body')
  const change = paperChange(q,q.starts[i],q.starts[i],'正文')
  assert.equal(applyEdits(q.source,change.edits),'\\begin{enumerate}\n\\item 输入\n\\end{enumerate}\n正文\n\\subsection{后文}')
  const items = projectPaper('\\begin{itemize}\n\\item 甲\n\\item 乙\n\\end{itemize}',true)
  assert.equal(applyEdits(items.source,listBoundary(items,items.fields[1],false).edits),'\\begin{itemize}\n\\item 甲乙\n\\end{itemize}')
})


test('Contest metadata, title, abstract and keywords are editable in print order',()=>{
  const s=String.raw`\documentclass{ctexart}
\bianhao{} % 填写：队伍编号
\tihao{} % 填写：赛道
\title{}
\begin{document}
\begin{abstract}
\end{abstract}
\keywords{}
\section{示例}
\end{document}`
  const fields=projectPaper(s,false).fields.slice(0,5)
  assert.deepEqual(fields.map(f=>f.label),['队伍编号','赛道','论文标题','摘要','关键词'])
  assert.ok(fields.every(f=>!f.value))
  assert.equal(edit(s,fields[0],'TEST42'),s.replace('\\bianhao{}','\\bianhao{TEST42}'))
  assert.equal(edit(s,fields[1],'B'),s.replace('\\tihao{}','\\tihao{B}'))
  assert.equal(edit(s,fields[2],'路线比较'),s.replace('\\title{}','\\title{路线比较}'))
  const english=read('templates/article-en/main.tex')
  assert.equal(englishPaper(english),true)
  assert.equal(targetSource('表','speed',undefined,true),'Table~\\ref{speed}')
  assert.equal(field(english,'abstract').label,'Abstract')
})

test('an early keyword declaration keeps its true offsets after display reordering',()=>{
  const src='\\documentclass{custom}\n\\title{论文}\n\\keyword{统计}\n\\begin{document}\n\\begin{abstract}\n\\linespread{1.25}\\selectfont 样本\n\\end{abstract}\n\\section{背景}\n正文\n\\end{document}'
  const fields=projectPaper(src,false).fields
  assert.deepEqual(fields.slice(0,3).map(f=>f.value),['论文','样本','统计'])
  assert.equal(fields[1].front,'abstract')
  assert.equal(fields[2].front,'keywords')
  assert.equal(edit(src,fields[2],'抽样'),src.replace('统计','抽样'))
  assert.equal(edit(src,fields[1],'Analysis'),src.replace('样本','Analysis'))
})

test('legacy heading styles survive a keyword edit',()=>{
  const style=String.raw`% MatchTeX layout
\ctexset{section={format=\centering\heiti\zihao{3}}}
\AddToHook{env/abstract/begin}{\renewcommand{\abstractname}{\fontsize{16bp}{20bp}\selectfont 摘\ 要}}
% End MatchTeX layout
`
  const s=blank.replace('\\begin{document}',style+'\\begin{document}')
    .replace('\\end{abstract}',String.raw`\end{abstract}
\noindent\textbf{\fontsize{12bp}{16bp}\selectfont 关\ 键\ 词：}\quad 初稿`)
  const changed=s
  assert.equal(field(changed,'abstract').label,'摘 要')
  const keys=field(changed,'meta')
  assert.equal(keys.label,'关 键 词')
  const revised=edit(changed,keys,'温度；时间')
  assert.equal(revised,s.replace('初稿','温度；时间'))
})

test('unlabelled floats use unique printed short titles within type and leave custom heading counters alone',()=>{
  const src='\\begin{table}\n\\caption[组别]{实验组}\n\\begin{tabular}{c}表内文字\\end{tabular}\n\\end{table}'
  const rows=[['table','3-II','组别'],['figure','5','组别']]
  const number=rows=>writingFields(src,true,{refs:[],targets:[],captions:printedCaptions(rows)}).fields.find(f=>f.kind==='meta').number
  assert.equal(number(rows),'3-II')
  assert.ok(!number([...rows,['table','3-III','组别']]))
  assert.equal(counterPlan(src).headingKey,counterPlan(src.replace('实验组','对照组')).headingKey)
  assert.equal(numberPlan(src).slots[0].caption,numberPlan(src.replace('实验组','对照组')).slots[0].caption)
})

import { captionEdit } from '../src/editor/blocks.ts'
import { classLabels, coverCommand, hasCoverFields } from '../src/editor/cover.ts'

test('editing shared values preserves macro names, placeholders, table rules and column widths',()=>{
  const shared='\\usepackage{xcolor}\n\\newcommand*{\\PaperTitle}{原题}\n\\def\\Name{} % 填写：姓名\n\\AtBeginEnvironment{thebibliography}{参考文献}'
  assert.ok(hasCoverFields(shared))
  const p=projectPaper(shared,true)
  assert.deepEqual(p.fields.map(f=>f.label),['论文标题','姓名'])
  const updated=edit(shared,p.fields[1],'A&B {实验}')
  assert.ok(updated.includes('\\def\\Name{A\\&B \\{实验\\}} % 填写：姓名'))
  assert.equal(projectPaper(updated,true).fields[1].value,'A&B {实验}')

  const form='\\begin{titlepage}\n\\begin{tabular}{ll}\n专\\quad 业 & \\underline{\\hspace{67mm}}\\\\\n学院 & \\\\ \\cline{2-2}\n学号 & \\studentid\\\\\n\\end{tabular}\n\\end{titlepage}'
  const cells=projectPaper(form,true).fields
  assert.deepEqual(cells.map(f=>f.label),['专业','学院'])
  const a=edit(form,cells[0],'A&B')
  const b=edit(a,field(a,'meta',true),'化学')
  assert.equal(b,form.replace('\\hspace{67mm}','\\makebox[67mm][c]{化学}'))
  const c=edit(b,projectPaper(b,true).fields[1],'理学院')
  assert.equal(c,b.replace('学院 & ','学院 & 理学院'))
})

test('bilingual environments and class keywords remain independent without inserting another abstract',()=>{
  const src='\\documentclass{ctexart}\n\\begin{document}\n\\maketitle % keep\n\\begin{cnabstract}初稿\\end{cnabstract}\n\\cnkeywords{实验}\n\\begin{enabstract}\nDraft\n\\end{enabstract}\n\\enkeywords{data}\n\\end{document}'
  const {fields}=projectPaper(src,false)
  assert.deepEqual(fields.slice(0,4).map(f=>f.label),['摘要','关键词','Abstract','Keywords'])
  assert.equal(edit(src,fields[2],'New'),src.replace('Draft','New'))
  assert.ok(fields.slice(0,4).every(f=>f.front))
  const literal='\\textbf{Index Terms:} data'
  assert.equal(edit(literal,field(literal,'meta',true),'research'),'\\textbf{Index Terms:} research')
})

test('edits to abstracts and keywords preserve school templates and keyword commands',()=>{
  const schools=['lnu-cs-2027','nankai-life','xjtu-report'].map(name=>read('templates/'+name+'/main.tex'))
  const snippets=['keywords','keyword'].map(command=>
    '\\documentclass{article}\n\\begin{document}\n\\begin{abstract}\n\\end{abstract}\n\\'+command+'{}\n\\section{Introduction}\n\\end{document}'
  )
  for (const s of [...schools,...snippets]) {
    const key=projectPaper(s,false).fields.find(f=>f.front==='keywords')
    const next=edit(s,key,'First & second')
    assert.equal(next,s.slice(0,key.from)+key.prefix+'First \\& second'+s.slice(key.to))
    const revised=edit(next,field(next,'abstract'),'Draft')
    const a=field(revised,'abstract')
    assert.equal(a.label,field(s,'abstract').label)
    assert.equal(a.value,'Draft')
    assert.ok(edit(revised,a,'').includes('\\end{abstract}'))
  }
  for(const name of ['blank-zh','article-en','lnu-report']) {
    const s=read('templates/'+name+'/main.tex')
    assert.ok(!projectPaper(s,false).fields.some(f=>f.front==='keywords'))
  }
})

test('a literal contents entry follows its own unnumbered heading, and an independent short title stays independent',()=>{
  const s='\\section*{过程}\n\\addcontentsline{toc}{section}{过程}\n说明'
  const p=projectPaper(s,true)
  assert.equal(applyEdits(s,paperChange(p,0,0,'实验').edits),s.replaceAll('过程','实验过程'))
  const span=sectionOrObject(p,p.fields[0])
  assert.ok(!applyEdits(s,revise(p,span).edits).includes('addcontentsline'))
  const paper=projectPaper('\\section*{完整题目}\n\\addcontentsline{toc}{section}{简题}',true)
  assert.equal(paperChange(paper,0,1,'新').edits.length,1)
})

test('manual editing after typesetting retains colour, links, theorem options, mathematics and literal footnotes',()=>{
  const s='\\begin{theorem}[估计]\\label{t}\n\\textcolor{blue}{原文}与\\href{https://example.org}{网页}。\\footnote{说明 5\\%。} $x$\n\\end{theorem}'
  const p=projectPaper(s,true), f=p.fields[0]
  assert.equal(f.label,'定理')
  assert.equal(f.atoms[0].note,'说明 5%。')
  assert.ok(clipboardText(p,0,p.text.length).includes('说明 5%。'))
  const a=edit(s,f,f.value.replace('原文','修订'))
  const b=edit(a,field(a,'body',true),f.value.replace('原文','修订').replace('网页','来源'))
  assert.equal(b,s.replace('原文','修订').replace('网页','来源'))
  const rich=field('文\\footnote{见\\cite{x}}。','body',true)
  assert.equal(rich.atoms[0].note,undefined)
  assert.equal(proseEdit(rich,'文。'),null)
})

test('caption changes stay within an independent float and never orphan a label',()=>{
  for (const name of ['table','figure']) {
    const body=name==='table'?'\\begin{tabular}{l}\na\\\\\n\\end{tabular}':'\\includegraphics{plot.pdf}'
    const s='\\begin{'+name+'}[htbp]\n'+body+'\n\\end{'+name+'}'
    const p=projectPaper(s,true)
    const change=captionEdit(p,p.fields[0])
    const a=applyEdits(s,[change.edit])
    const caption=field(a,'meta',true)
    assert.equal(caption.from,change.cursor)
    const b=edit(a,caption,'现状')
    const q=projectPaper(b,true)
    const remove=captionEdit(q,q.fields.find(f=>f.kind==='object'))
    assert.equal(applyEdits(b,[remove.edit]).replace(/\n+/g,'\n'),s)
    const linked=projectPaper(b.replace('{现状}','{现状}\\label{a}'),true)
    assert.equal(captionEdit(linked,linked.fields.find(f=>f.kind==='object')),undefined)
  }
})

test('entering a paragraph before keywords preserves the break in both languages',()=>{
  const source=String.raw`\documentclass{ctexbook}
\begin{document}
\frontmatter
\chapter*{摘\quad 要}
\addcontentsline{toc}{chapter}{摘要}

\vspace{1em}
\noindent\textbf{关键词：}

\chapter*{Abstract}
\addcontentsline{toc}{chapter}{Abstract}

\vspace{1em}
\noindent\textbf{Keywords:}
\mainmatter
\chapter{绪论}
\end{document}`
  const p=projectPaper(source,false)
  const sections=p.fields.filter(f=>f.front)
  assert.deepEqual(sections.map(f=>f.label),['摘要','关键词','Abstract','Keywords'])
  for(const f of sections.filter(f=>f.kind==='abstract')) {
    const v=edit(source,f,'Sample')
    assert.ok(v.includes('Sample\n\n\\vspace{1em}'))
    assert.equal(edit(v,projectPaper(v,false).fields.find(g=>g.value==='Sample'),'Next'),v.replace('Sample','Next'))
  }
  for (const title of ['\\section{Summary}','\\section*{Summary}','\\chapter*{研究摘要}']) {
    assert.equal(projectPaper(title+'\n原文',true).fields[0].kind,'heading')
  }
})

test('the class may print a different name for a setter; an explicit label wins',()=>{
  const cls='\\def\\tihao#1{\\gdef\\@tihao{#1}}\n赛道 & \\@tihao \\\\\n% 旧名 & \\@tihao \\\\'
  const labels=classLabels(cls)
  assert.equal(coverCommand('\\def\\Student{王} % 填写：姓名 @1').label,'姓名')
  assert.equal(coverCommand('\\def\\Title{Test} % 填写：英文题目 @3').label,'英文题目')
  assert.equal(coverCommand('\\def\\Name{a} % 填写：账号 @club').label,'账号 @club')
  assert.equal(coverCommand('\\tihao{B}',labels).label,'赛道')
  assert.equal(coverCommand('\\def\\Student{王} % 填写：姓名 @1').label,'姓名')
  assert.equal(coverCommand('\\def\\Title{Test} % 填写：英文题目 @3').label,'英文题目')
  assert.equal(coverCommand('\\def\\Name{a} % 填写：账号 @club').label,'账号 @club')
  assert.equal(coverCommand('\\tihao{B} % 填写：方向',labels).label,'方向')
  assert.equal(coverCommand('\\department{} % 填写：培养单位').label,'培养单位')
  assert.equal(coverCommand('\\author{姓名} % 填写：执笔人').label,'执笔人')
  assert.equal(coverCommand('a = {17},'),undefined)
  assert.equal(coverCommand('name = {\\Other}, % 填写：代理值'),undefined)
  assert.equal(coverCommand('name={a}, other={b}, % 填写：多项'),undefined)
})

test('setup values stay literal through clearing, paste, identical values and a new projection',()=>{
  const source='\\Customsetup[info]{\n  title = {原题}, % 填写：题目\n  group = {\n    author = {甲}, % 填写：姓名\n    mentor = {甲}, % 填写：导师\n  },\n  fixed = {甲},\n}'
  const read=s=>projectPaper(s,true,{refs:[],targets:[],preamble:true})
  const p=read(source)
  assert.deepEqual(p.fields.map(f=>[f.kind,f.label]),[['title','题目'],['meta','姓名'],['meta','导师']])
  const blank=edit(source,p.fields[1],'')
  const next=edit(blank,read(blank).fields[1],'R&D 50%_A')
  assert.equal(next,source.replace('author = {甲}','author = {R\\&D 50\\%\\_A}'))
  assert.equal(read(next).fields[1].value,'R&D 50%_A')
  const wrapped='\\someSetup{keywords*={alpha,beta}} % 填写：Keywords'
  assert.equal(edit(wrapped,field(wrapped,'meta',true),'one,two'),wrapped.replace('alpha,beta','one,two'))
})

test('a shared binding has one editor, and a split abstract has no phantom input',()=>{
  const s='\\newcommand{\\MyName}{周同学} % 填写：姓名\n\\author{\\MyName}\n\\begin{document}\n\\begin{abstract}\n\\input{abstract-cn}\n\\end{abstract}\n\\begin{abstract*}\nEnglish.\n\\keywords*{study}\n\\end{abstract*}\n\\end{document}'
  const p=projectPaper(s,false)
  assert.deepEqual(p.fields.map(f=>f.label),['姓名','摘要','Abstract','Keywords'])
  assert.equal(p.fields[1].path,'abstract-cn')
  assert.equal(edit(s,p.fields[0],'孙同学'),s.replace('周同学','孙同学'))
})

test('edit the supervisor and title independently without changing the separator',()=>{
  const source='  supervisor = {赵老师, 教授}, % 填写：指导教师\n\\title{标题,副题} % 填写：论文标题'
  const p=projectPaper(source,true)
  assert.deepEqual(p.fields.map(f=>[f.label,f.value]),[['指导教师','赵老师'],['职称','教授'],['论文标题','标题,副题']])
  const changed=edit(source,p.fields[1],'')
  assert.equal(changed,source.replace('教授',''))
  const explicit=changed.replace('教师','教师|职称')
  assert.equal(edit(explicit,projectPaper(explicit,true).fields[1],'讲师'),explicit.replace('赵老师, ','赵老师, 讲师'))
  assert.equal(edit(source,p.fields[0],'宋老师'),source.replace('赵老师','宋老师'))
})

test('a custom title field and keywords inside a translated abstract keep their role',()=>{
  const s='\\documentclass{ctexart}\n\\newcommand{\\Work}{低醇啤酒} % 填写：报告题目\n\\begin{document}\n\\begin{enabstract}\nText\n\\keywords{beer}\n\\end{enabstract}\n\\end{document}'
  const fields=projectPaper(s).fields
  assert.equal(fields[0].kind,'title')
  assert.equal(fields.find(x=>x.value==='beer').label,'Keywords')
})

test('a citation in a table protects its source without locking the sentence',()=>{
  const s='\\begin{table}\n\\begin{tabular}{ll}\n名称 & 设计依据~\\cite[8]{paper-a,paper-b}，见图\\ref{fig:x} \\\\\n\\end{tabular}\n\\end{table}'
  const grid=readTable(s,field(s,'object',true))
  const c=grid[0][1]
  const f=cellField(c)
  assert.equal(f.atoms.length,2)
  assert.equal(changeCell(c,f,0,f.value.length,'新'),undefined)
  c.raw=changeCell(c,f,0,4,'实测依据')
  assert.equal(applyEdits(s,tableEdits(grid)),s.replace('设计依据','实测依据'))
})

test('new chapters and their text remain before end matter on every bundled template',()=>{
  for (const {code} of JSON.parse(read('templates/manifest.json'))) {
    const src=read('templates/'+code+'/main.tex')
    const level=counterPlan(src).book ? 'chapter' : 'section'
    const append=(source,title,text)=>{
      const pos=projectPaper(source,false).bodyEnd
      const insert='\n\\'+level+'{'+title+'}\n\n'
      source=source.slice(0,pos)+insert+source.slice(pos)
      const {fields}=projectPaper(source,false)
      const first=fields[fields.findIndex(f=>f.value===title)+1]
      assert.equal(first.kind,'body',code)
      return edit(source,first,text)
    }
    let source=append(src,'补充观察','连续记录')
    source=append(source,'复核说明','回访记录')
    assert.match(source,/补充观察\}\s+连续记录\s+\\(?:chapter|section)\{复核说明\}\s+回访记录/,code)
    for(const end of ['\\begin{thebibliography}', '\\section*{致谢}', '\\chapter*{致', '\\appendix','\\section*{附']){
      if (source.includes(end)) assert.ok(source.indexOf('回访记录')<source.indexOf(end),code)
    }
  }
})

test('listings do not own the bibliography or change chapter boundaries',()=>{
  const src='\\begin{document}\n\\begin{lstlisting}\n\\begin{thebibliography}{99}\n\\end{thebibliography}\n\\appendix\n\\end{lstlisting}\n\\section{Real}\n正文\n\\clearpage\n\\section*{Acknowledgements}\n\\end{document}'
  assert.equal(projectPaper(src,false).bodyEnd,src.indexOf('\\clearpage'))
  const pre='\\section{甲}\n甲段\n\\clearpage\n\\section{乙}\n乙段\n\\clearpage\n\\section{丙}\n丙段\n'
  assert.equal(sectionBreak(pre,'section'),'\\clearpage\n')
  assert.equal(sectionBreak(pre.slice(0,pre.indexOf('丙')),'section'),'')
  const paper=projectPaper(pre+'\\clearpage\n\\section*{致谢}\n谢谢',true)
  const third=sectionOrObject(paper,paper.fields.find(f=>f.value==='丙'))
  assert.match(applyEdits(paper.source,swapNeighbor(paper,third,-1).edits),/丙段\s+\\clearpage\s+\\section\{乙\}/)
  assert.ok(swapNeighbor(paper,third,1).error)
})

import { doiIn, sourceUrl, standaloneDoi } from '../src/editor/references.ts'

test('numbered citations use compiled keys only; the note and wrapper remain in the source',()=>{
  const s='正文\\textsuperscript{\\cite[42]{y,x}}，续写。'
  const lib={refs:[{key:'x',text:'张三, 2020'},{key:'y',text:'Li, 2021'}],targets:[],printedCites:{labels:{x:2,y:1},order:['y','x']}}
  const paper=projectPaper(s,true,lib)
  assert.equal(paper.text,'正文[1, 2，42]，续写。')
  assert.equal(paper.fields[0].atoms[0].superscript,true)
  assert.equal(edit(s,paper.fields[0],paper.text.replace('续写','改稿')),s.replace('续写','改稿'))
  assert.ok(!projectPaper(s,true,{...lib,printedCites:undefined}).text.includes('[1'))
  assert.equal(citationRange(s,2,'y,x',true).outerTo,s.indexOf('，'))
})

test('distinguish URLs from DOIs',()=>{
  const d='10.1038/s41467-024-46346-0'
  assert.equal(doiIn('(DOI: '+d+')'),d)
  assert.equal(doiIn('10.1234/x(abc).'),'10.1234/x(abc)')
  assert.equal(sourceUrl('https://example.org/R\\_A.'),'https://example.org/R_A')
  assert.equal(standaloneDoi('https://doi.org/'+d),d)
  assert.equal(standaloneDoi('正文 '+d),undefined)
})

test('templates never hide literal placeholder-like text or invent a caption for a bare table',()=>{
  const s=String.raw`\title{Paper Title}
\author{TBD}
\newcommand{\StudentName}{待填：姓名}
\begin{document}
\end{document}`
  assert.deepEqual(projectPaper(s,false).fields.slice(0,3).map(f=>f.value),['Paper Title','TBD','待填：姓名'])
  const bare=tableSource('甲\t乙\n\t\n10\t20','','test')
  assert.doesNotMatch(bare,/\\(?:caption|label)\b/)
  assert.equal(readTable(bare,field(bare,'object',true)).length,3)
})

import { asHeading, headingSpan } from '../src/editor/blocks.ts'
import { headingLayout, observeNumbers, projectNumbers } from '../src/editor/numbering.ts'

function numberPlan(source) {
  const items=parseOutline(source).filter(h=>'level' in h)
  const slots=[]
  const lib=texLibrary(source,slots)
  const plan=counterPlan(source)
  const changes=plan.changes.map(c=>({...c,at:items.filter(h=>h.at<c.at).length}))
  return {...plan,items,slots,...headingLayout(items,plan.book,changes),
    manual:lib.refs.map(r=>r.key),citeKey:JSON.stringify([lib.citations,lib.refs.map(r=>r.key)])}
}

test('inline styles and math survive paragraph, triple click, title, paragraph',()=>{
  const s='前言\n\n方法 \\emph{一} $x$ 与 50\\%\n\n正文'
  const p=projectPaper(s,true)
  const a=p.text.indexOf('方法'), b=p.text.indexOf('\n',a)
  const span=headingSpan(p,a,b+1)
  assert.deepEqual(headingSpan(p,a+2,a+2),span)
  assert.equal(headingSpan(p,a,b+2),undefined)
  const raised=applyEdits(s,[asHeading(s,span,'section').edit])
  assert.equal(raised,'前言\n\n\\section{方法 \\emph{一} $x$ 与 50\\%}\n\n正文')
  const q=projectPaper(raised,true)
  assert.equal(applyEdits(raised,asParagraph(q,q.fields.find(f=>f.heading)).edits),s)
})

test('infer displayed section series from printed levels, not table resets or old title text',()=>{
  const s='\\documentclass{ctexart}\n\\begin{document}\n\\section{甲}\n\\subsection{乙}\n\\subsection{丙}\n\\setcounter{table}{0}\n\\section{丁}'
  const printed={labels:{},headings:[['一、','甲'],['（一）','乙'],['（二）','丙'],['二、','丁']]}
  const last=observeNumbers(numberPlan(s),printed)
  const promote=numberPlan(s.replace('subsection','section'))
  assert.deepEqual(projectNumbers(promote,last).headings,['一、','二、','（一）','三、'])
  const depth=s.replace('\\begin{document}','\\setcounter{secnumdepth}{3}\n\\begin{document}')
  const observed=observeNumbers(numberPlan(depth),printed)
  assert.deepEqual(projectNumbers(numberPlan(depth.replace('subsection','section')),observed).headings,
    ['一、','二、','（一）','三、'])
  const mixed=observeNumbers(numberPlan(s),{...printed,headings:[...printed.headings.slice(0,3),['附A','丁']]})
  assert.ok(!projectNumbers(promote,mixed).headings[3])
  const reset=s.replace('table','section')
  assert.ok(!projectNumbers(numberPlan(reset.replace('subsection','section')),observeNumbers(numberPlan(reset),printed)).headings[3])
})

test('body and appendix headings update independently, including their references',()=>{
  const body='\\documentclass{ctexart}\n\\begin{document}\n% \\appendix\n\\section{甲}\n\\subsection{乙}\n\\subsection{丙}\n\\section{丁}\\label{d}\n'
  const appendix='\\appendix\n\\section{数据}\\label{a}\n\\subsection{说明}\n\\section{程序}'
  const printed={labels:{d:'2',a:'A'},headings:[['1','甲'],['1.1','乙'],['1.2','丙'],['2','丁'],['A','数据'],['A.1','说明'],['B','程序']]}
  const last=observeNumbers(numberPlan(body+appendix),printed)
  const up=projectNumbers(numberPlan(body.replace('subsection','section')+appendix),last)
  assert.deepEqual(up.headings,['1','2','2.1','3','A','A.1','B'])
  assert.equal(up.numbers.d,'3')
  assert.equal(up.numbers.a,'A')
  const moved=projectNumbers(numberPlan(body+appendix.replace('subsection','section')),last)
  assert.deepEqual(moved.headings,['1','1.1','1.2','2','A','B','C'])
  const opaque=observeNumbers(numberPlan(body+appendix),{...printed,headings:[...printed.headings.slice(0,4),['附录甲','数据'],['附甲一','说明'],['附录乙','程序']]})
  assert.deepEqual(projectNumbers(numberPlan(body.replace('subsection','section')+appendix),opaque).headings,
    ['1','2','2.1','3','附录甲','附甲一','附录乙'])
  assert.deepEqual(projectNumbers(numberPlan(body+appendix.replace('subsection','section')),opaque).headings.slice(4),
    ['附录甲',undefined,undefined])
})

test('caption text edits keep all counters, hidden or starred captions never print a table number',()=>{
  const s=String.raw`\begin{figure}\caption{组甲}\end{figure}
\begin{table}\captionsetup{labelformat=empty}\caption{符号表}\label{hidden}\end{table}
\begin{table}\caption*{未编号}\end{table}
\begin{equation}x=y\label{eq}\end{equation}
\begin{figure}\caption{组乙}\label{b}\end{figure}`
  const last=observeNumbers(numberPlan(s),{labels:{hidden:'1',eq:'2-4',b:'A-2'},headings:[],captions:[['figure','A-1','组甲'],['figure','A-2','组乙'],['table','1','符号表']]})
  const update=s.replace('组甲','甲组').replace('组乙','乙组')
  const n=projectNumbers(numberPlan(update),last)
  const q=projectPaper(update,true,{refs:[],targets:[],...n})
  assert.deepEqual(q.fields.filter(f=>f.caption&&f.kind==='meta').map(f=>f.number),['A-1',undefined,undefined,'A-2'])
  assert.equal(n.numbers.eq,'2-4')
  assert.equal(n.numbers.hidden,'1')
  assert.equal(projectNumbers(numberPlan(update.replace('x=y','x=z')),last).numbers.b,'A-2')
})

test('reordering objects updates references by key, leaves unrelated sequences intact',()=>{
  const a='\\begin{figure}\\caption{甲}\\label{a}\\end{figure}\n'
  const b='\\begin{figure}\\caption{乙}\\label{b}\\end{figure}\n'
  const rest='\\begin{table}\\caption{复核}\\label{t}\\end{table}\n见图\\ref{a}和表\\ref{t}。'
  const last=observeNumbers(numberPlan(a+b+rest),{headings:[],labels:{a:'1',b:'2',t:'特-2'}})
  const n=projectNumbers(numberPlan(b+a+rest),last)
  assert.deepEqual({...n.numbers},{a:'2',b:'1',t:'特-2'})
  assert.ok(projectPaper(b+a+rest,true,{refs:[],targets:[],...n}).text.includes('见图2和表特-2。'))
})

test('demoting and promoting a fully styled title preserves the original wrapper',()=>{
  const s='\\section{\\textbf{重点}}'
  const p=projectPaper(s,true)
  const para=applyEdits(s,asParagraph(p,p.fields.find(f=>f.heading)).edits)
  assert.equal(para,'\\textbf{重点}')
  const q=projectPaper(para,true)
  assert.equal(applyEdits(para,[asHeading(para,headingSpan(q,0,0),'section').edit]),s)
})

test('local appendix designators and table resets survive section changes',()=>{
  const s='\\section{甲}\n\\begin{table}\n\\captionsetup{labelformat=empty}\n\\caption{说明}\\label{s}\n\\end{table}\n\\setcounter{table}{0}\n\\begin{table}\n\\caption{结果}\\label{x}\n\\end{table}\n\\begin{table}\n\\renewcommand{\\thetable}{A1}\n\\caption{核对}\\label{a}\n\\end{table}'
  const printed={headings:[['一、','甲']],labels:{s:'1',x:'1',a:'A1'}}
  const last=observeNumbers(numberPlan(s),printed)
  const now=projectNumbers(numberPlan('\\section{新}\n'+s),last)
  assert.deepEqual({...now.numbers},printed.labels)
})

import { sheetData } from '../src/editor/paste.ts'

test('a cell maps prose, equal neighbouring formulas and a styled line back to independent exact spans',()=>{
  const s='\\begin{table}\n\\begin{tabular}{ll}\n\\makecell[l]{\\textbf{试验 $N_1$}\\\\\\textbf{对照}} & 数量 $N_1$、$N_1$，占 25\\% \\\\\n\\end{tabular}\n\\end{table}'
  const g=readTable(s,field(s,'object',true))
  const [a,b]=g[0]
  let f=cellField(a)
  assert.equal(f.value,'试验 \ufffc\n对照')
  assert.equal(f.atoms[0].formula,'N_1')
  a.raw=changeCell(a,f,3,4,'$N_2$')
  f=cellField(a)
  a.raw=changeCell(a,f,7,7,'组')
  const t=cellField(b)
  assert.equal(cellText(t),'数量 \\(N_1\\)、\\(N_1\\)，占 25%')
  const last=t.atoms[1]
  b.raw=changeCell(b,t,last.start,last.end,'$N_3$')
  assert.equal(applyEdits(s,tableEdits(g)),s.replace('试验 $N_1$','试验 $N_2$').replace('对照','对照组').replace('、$N_1$','、$N_3$'))
})

test('custom data row splice keeps authored rules, spacing, label, widths and wrapped values',()=>{
  const src='\\begin{table}\n\\caption{测试}\\label{tbl:one}\n\\begin{tabularx}{\\linewidth}{X c}\n\\toprule\n对象 & 初值 \\\\\n\\midrule\n  甲  & \\textbf{$1.0$} \\\\\n  乙 & $2.0$ \\\\\n\\bottomrule\n\\end{tabularx}\n\\end{table}'
  const rows=readTable(src,field(src,'object',true))
  const resize=resizableRows(src,rows)
  assert.ok(resize)
  rows[1][1].raw='1.2'
  const other=[emptyCell('丙'),emptyCell(cellPaste('变量 $Z_i$'))]
  const changed=applyEdits(src,resize([rows[0],rows[1],other,rows[2]]))
  assert.equal(changed,src.replace('$1.0$','$1.2$').replace('  乙','丙 & 变量 \\(Z_i\\) \\\\\n  乙'))
  assert.deepEqual(cellField(readTable(changed,field(changed,'object',true))[2][1]).atoms.map(a=>a.formula),['Z_i'])
  const unsafe=src.replace('  乙','\\midrule\n  乙')
  assert.equal(resizableRows(unsafe,readTable(unsafe,field(unsafe,'object',true))),undefined)
})

test('spreadsheet paste, resize and reload keep math, escaped text and all original values on failed paste',()=>{
  const grid=[[emptyCell(),emptyCell()],[emptyCell(),emptyCell()]]
  assert.equal(sheetData('甲\t乙\n丙'),undefined)
  assert.equal(sheetData('甲\t"乙\n丙"\n1\t2'),undefined)
  assert.ok(pasteCells(grid,0,0,sheetData('R&D\t算法\r\n10%\t因素 $z_1$ 与 $z_2$\r\n')))
  const s=tableSource(grid,'测量','ref')
  const rows=readTable(s,field(s,'object',true))
  const resize=resizableGrid(s,rows)
  assert.equal(cellField(rows[1][1]).atoms.length,2)
  assert.equal(pasteCells(rows,0,0,[['X','Y'],['1','2']]),false)
  const notice=[]
  const scratch=[[emptyCell(),emptyCell()]]
  assert.ok(pasteCells(scratch,0,0,[['X','$\\input{x}$']],msg=>notice.push(msg)))
  assert.equal(notice.length,1)
  assert.equal(cellField(scratch[0][1]).value,'$\\input{x}$')
  assert.doesNotMatch(scratch[0][1].raw,/\\input/)
  assert.deepEqual(tableEdits(rows),[])
  assert.equal(applyEdits(s,[resize(rows)]),s)
  assert.equal(cellField(rows[0][0]).value,'R&D')
  assert.equal(cellField(rows[1][0]).value,'10%')
})

test('formula drafts keep the whole user selection separate from literal LaTeX',async()=>{
  const {selectedFormula}=await import('../src/editor/math.ts')
  for (const selection of ['x ∈ ℝ²','x+y ∈ ℝ','α ∈ ℝ','x₁ ∈ ℝ','t ∈ [0,1]','v ∉ Ωⁿ']) {
    assert.deepEqual(selectedFormula(selection),{selection,tex:''})
  }
  const tex=String.raw`\text{试验组}+a^{12}`
  assert.equal(selectedFormula(tex).tex,tex)
  assert.equal(selectedFormula('x+1').tex,'x+1')
})

test('structural titles follow active definitions and abstract environments, not prose',async()=>{
  const {fragmentName}=await import('../src/editor/writing.ts')
  assert.equal(fragmentName('% \\begin{abstract}\n\\thispagestyle{empty}\n按关键词搜索 Key words。',false),undefined)
  assert.equal(fragmentName('\\begin{abstract*}\nX\n\\end{abstract*}',false),'Abstract')
  assert.equal(fragmentName('\\begin{abstract}\nX\n\\end{abstract}',true),'Abstract')
  const template='\\documentclass{article}\n\\renewcommand{\\abstractname}{Overview}\n% \\renewcommand{\\abstractname}{摘要}\n\\begin{document}\n\\begin{abstract}\nA\n\\end{abstract}\n\\end{document}'
  assert.equal(field(template,'abstract').label,'Overview')
  const zh='\\begin{cnabstract}\n\\input{brief}\n\\keywords{控制}\n\\end{cnabstract}'
  const f=writingFields(zh,true,{english:true,refs:[],targets:[]}).fields
  assert.deepEqual(f.filter(x=>x.kind==='include'||x.front==='keywords').map(x=>x.label),['摘要','关键词'])
})

test('numeric columns stay aligned when headings wrap, mixed columns still wrap',()=>{
  const text='出现轻度不适，留观至症状缓解'
  const make=(value,header='记录',first='-0.25')=>tableSource('组别\t'+header+'\nA\t'+first+'\nB\t'+value,'','',true)
  const spec=s=>s.trim().split('\n')[0]
  assert.match(spec(make('1')),/\\centering\\arraybackslash/)
  assert.equal(spec(make('1')),spec(make('1','训练结束后至第二次测量时经过的总时间（秒）')))
  assert.doesNotMatch(spec(make(text)),/\\centering/)
  assert.match(spec(make('0.1234567890123456789012345')),/r@\{\}/)
  assert.match(spec(make('1','训练结束后至第二次测量时经过的总时间（秒）')),/p\{.*p\{/)
  const mixed=make(text)
  assert.equal(spec(mixed),spec(make(text,'记录','无')))
  assert.match(spec(mixed),/p\{.*p\{/)
  const legacy=mixed.replace(spec(mixed),'\\begin{longtable*}{@{}p{0.4400\\linewidth}@{\\hspace{9pt}}r@{}}')
  const read=s=>readTable(s,field(s,'object',true))
  const units=tableSource([['N','记录'],['A','4'],['B','\\(3\\text{ samples}\\)']].map(r=>r.map(emptyCell)),'','',true)
  const reopened=read(units)
  assert.equal(reopened[2][1].raw,'3')
  assert.equal(applyEdits(units,[resizableGrid(units,reopened)(reopened)]),units)
  const grid=read(legacy)
  const resize=resizableGrid(legacy,grid)
  assert.equal(applyEdits(legacy,[resize(grid)]),mixed)
  const custom=legacy.replace('0.4400','0.3250')
  assert.equal(resizableGrid(custom,read(custom)),undefined)
  const doc=projectPaper(legacy,true)
  assert.ok(captionEdit(doc,doc.fields.find(f=>f.label==='表格')))
})

test('native continuation headers stay in sync without duplicating a data row or its caption',async()=>{
  const {tablePreamble,pagedReplacement}=await import('../src/editor/table.ts')
  const data='Sample\tResult\nA\t11.20\nB\t42.00'
  const source=tableSource(data,'Mean','trial',true)
  const f=field(source,'object',true)
  assert.ok(f.caption.above)
  assert.equal(texLibrary(source).targets[0].key,'tab:trial')
  const grid=readTable(source,f)
  assert.equal(grid.length,3)
  const resize=resizableGrid(source,grid)
  grid[0][1].raw='Score'
  grid[2][1].raw='42.07'
  const next=applyEdits(source,tableEdits(grid))
  assert.equal(next.match(/Score/g).length,2)
  assert.equal(next,applyEdits(source,[resize(grid)]))
  assert.equal(next,tableSource('Sample\tScore\nA\t11.20\nB\t42.07','Mean','trial',true))
  const bare=tableSource(data,'','trial',true)
  const draft=projectPaper('\\usepackage{longtable,ltcaption}\n'+bare,true)
  const add=captionEdit(draft,draft.fields.find(f=>f.label==='表格'))
  const numbered=projectPaper(applyEdits(draft.source,[add.edit]),true)
  assert.equal(numbered.fields.find(f=>f.label==='表题').from,add.cursor)
  const remove=captionEdit(numbered,numbered.fields.find(f=>f.label==='表格'))
  assert.equal(applyEdits(numbered.source,[remove.edit]),draft.source)
  const old=tableSource(data,'Mean','trial')
  const prev=field(old,'object',true)
  assert.equal(applyEdits(old,[pagedReplacement(old,prev.from,readTable(old,prev))]),source)
  assert.equal(pagedReplacement(old.replace('htbp','!htb'),prev.from,readTable(old,prev)),undefined)
  assert.equal(tablePreamble('\\documentclass[twocolumn]{article}\n\\begin{document}'),undefined)
  assert.equal(tablePreamble('\\section{Data}'),undefined)
  assert.equal(tablePreamble('\\usepackage{longtable,array}\n\\begin{document}')(true).length,0)
})

test('a paged table inherits its font and keeps a single labelled caption when resized',async()=>{
  const {tablePreamble}=await import('../src/editor/table.ts')
  const data=['项目','样本'].map(s=>Array.from({length:8},(_,i)=>s+i).join('\t')).join('\n')
  const paper=tableSource(data,'实验','key',true,blank)
  assert.doesNotMatch(paper,/\\scriptsize/)
  assert.match(paper,/\\endfirsthead\n\\caption\[\]\{.*（续）/)
  assert.match(tableSource(data,'Test','id',true,read('templates/article-en/main.tex')),/\(continued\)/)
  const custom=paper.replace('（续）','下一页')
  const grid=readTable(custom,field(custom,'object',true))
  assert.equal(grid.length,2)
  const resize=resizableGrid(custom,grid)
  const next=applyEdits(custom,[resize(grid.map(r=>r.slice(1)))])
  assert.match(next,/下一页/)
  assert.equal(next.match(/\\label\b/g).length,1)
  assert.deepEqual(texLibrary(next).targets.map(t=>t.key),['tab:key'])
  assert.equal(readTable(next,field(next,'object',true))[0].length,7)
  assert.doesNotMatch(tableSource(data,'','',true),/\\caption|\\label/)
  const bare=applyEdits(blank,tablePreamble(blank)(false))
  assert.match(bare,/env\/longtable\*\/begin.*\\LTcaptype\{\}/)
  assert.deepEqual(tablePreamble(bare)(false),[])
})

test('editing an older compact table does not migrate its typography or change its key',()=>{
  const spec='>{\\scriptsize}p{\\dimexpr(\\linewidth-24pt)/7\\relax}'
  const prev=['\\begin{longtable}{@{}'+Array(7).fill(spec).join('@{\\hspace{4pt}}')+'@{}}',
    '\\caption{Data}\\label{tab:old}\\\\','\\hline','A & B & C & D & E & F & G \\\\','\\hline','\\endfirsthead',
    '\\hline','A & B & C & D & E & F & G \\\\','\\hline','\\endhead',
    'a & b & c & d & e & f & g \\\\','\\hline','\\end{longtable}'].join('\n')
  const grid=readTable(prev,field(prev,'object',true))
  const resize=resizableGrid(prev,grid)
  grid[1][2].raw='updated'
  assert.equal(applyEdits(prev,[resize(grid)]),prev.replace(' b & c',' b & updated'))
  assert.doesNotMatch(resize(grid.map(r=>r.slice(0,6))).insert,/\\scriptsize/)
})

test('inactive lines retain their exact offsets, with no editable text, included files or phantom references',()=>{
  const hidden=['\\iffalse','\\input{draft}','\\section{Old}','OLD 18','\\iftrue','\\bibliography{old}','\\fi','\\else']
  const s=[...hidden,'\\section{Results}','Final 92','\\fi','\\endinput','Unpublished'].join('\n')
  const {fields,bodyEnd}=writingFields(s,true)
  assert.equal(bodyEnd,s.indexOf('\\endinput'))
  assert.deepEqual(fields.filter(f=>f.value).map(f=>f.value),['Results','Final 92'])
  assert.deepEqual(parseOutline(s).map(e=>e.title),['Results'])
  assert.deepEqual(databases(s),[])
  assert.equal(edit(s,fields.find(f=>f.value==='Final 92'),'Final 93'),s.replace('92','93'))
  const outline=parseOutline('\\defbibheading{long}{\\chapter*{#1}}\n\\chapter{Paper}')
  assert.deepEqual(outline.map(e=>e.title),['Paper'])
})

test('a spacer in a merged header stays outside the editable text',()=>{
  const s='\\begin{tabular}{cc}\n\\rule{0pt}{2ex}\\multirow{2}{*}{Group A} & 5.20 \\\\\n & 5.27 \\\\\n\\end{tabular}'
  const grid=readTable(s,field(s,'object',true))
  assert.equal(grid[0][0].rowspan,2)
  grid[0][0].raw='Group C'
  assert.equal(applyEdits(s,tableEdits(grid)),s.replace('Group A','Group C'))
})

test('literal examples and hidden branches cannot define headings or the end of the manuscript',()=>{
  const examples=['Look \\verb|30% \\section{Ghost} \\end{document}| done.',
    '\\verb*+\\end{document}+ done.', '\\verb1\\end{document}1 done.',
    '\\iffalse \\section{Ghost}\\end{document}\\else done.\\fi',
    '\\iffalse\n\\section{Ghost}\n\\end{document}\n\\fi\ndone.',
    '\\begin{verbatim}\n\\section{Ghost}\n\\end{document}\n\\end{verbatim}\ndone.']
  for (const example of examples) {
    const source=['\\begin{document}','\\section{Start}',example,'\\section{End}','Last.','\\end{document}'].join('\n')
    const {fields,bodyEnd,unclosed}=writingFields(source)
    assert.equal(unclosed,false)
    assert.equal(bodyEnd,source.lastIndexOf('\\end{document}'))
    assert.deepEqual(parseOutline(source).map(h=>h.title),['Start','End'])
    assert.deepEqual(fields.filter(f=>f.heading).map(f=>f.value),['Start','End'])
    const line=fields.find(f=>f.value.includes('done.'))
    assert.equal(edit(source,line,line.value.replace('done.','updated.')),source.replace('done.','updated.'))
    const revised=source.slice(0,bodyEnd)+'\\section{More}\n'+source.slice(bodyEnd)
    assert.deepEqual(parseOutline(revised).map(h=>h.title),['Start','End','More'])
  }
  assert.equal(writingFields('\\begin{document}\nBody.\n\\iffalse\n\\end{document}').unclosed,true)
})

test('a unique graphic resolves without changing the source span, ambiguous images stay in the PDF',()=>{
  const s='\\graphicspath{{plots/}{samples/}}\n\\begin{document}\n\\begin{figure}\n\\includegraphics{curve}\n\\caption{Trial}\\end{figure}\n\\end{document}'
  const files=new Set(['plots/curve.png'])
  const image=(source,printed)=>writingFields(source,false,{refs:[],targets:[],pictures:{files,context:'',printed}}).fields.find(f=>f.kind==='object').picture
  const {path,from,to}=image(s)
  assert.equal(path,'plots/curve.png')
  assert.equal(s.slice(from,to),'curve')
  assert.equal(image(s,new Set(['other.png'])),undefined)
  assert.equal(image(s.replace('\\begin{document}','\\renewcommand{\\includegraphics}[1]{Other}\n\\begin{document}')),undefined)
  files.add('samples/curve.pdf')
  assert.equal(image(s,new Set([...files])),undefined)
  assert.equal(image(s.replace('{curve}','{plots/curve.png}')).path,'plots/curve.png')
})

import { inspect as inspectTemplate } from '../src/editor/inspect.ts'

test('append before the pagination of the first active bibliography, even on a shared line',()=>{
  const prefix=['\\begin{document}','\\section{A}','% \\printbibliography',
    'Text \\\\% \\printbibliography','\\verb|\\printbibliography|','\\begin{verbatim}',
    '\\clearpage \\printbibliography','\\end{verbatim}','\\newcommand{\\Example}{\\printbibliography}',
    '\\iffalse \\printbibliography \\fi','\\printbibliographyExtra','Last paragraph.\n'].join('\n')
  for (const tail of ['\\clearpage \\printbibliography','\\clearpage\n\\printbibliography',
    '  \\cleardoublepage\\phantomsection \\bibliography{refs}','\\newpage % note\n\\phantomsection\\begin{thebibliography}{9}',
    '\\clearpage \\printbibliography[heading=bibintoc]\n\\appendix']) {
    const source=prefix+tail+'\n\\end{document}'
    assert.equal(projectPaper(source,false).bodyEnd,prefix.length,tail)
    assert.equal(inspectTemplate(source).appendBefore.text,tail.split('\n')[0])
  }
  const text=prefix+'\\clearpage Real text. '
  assert.equal(projectPaper(text+'\\printbibliography\n\\end{document}',false).bodyEnd,text.length)
})

test('template handoff distinguishes a hidden tail from ordinary objects and visible end matter',()=>{
  const start='\\begin{document}\n\\section{研究}\n观察内容\n'
  const end='\n\\end{document}'
  const opaque='\\begin{closing}\n内容\n\\end{closing}'
  for (const tail of [opaque,'\\Outputs\n'+opaque,opaque.replace('内容','\\printbibliography')]) {
    assert.equal(inspectTemplate(start+tail+end).appendBefore,null)
  }
  for (const layout of ['\\pagebreak','\\vfill','\\smallskip','\\FloatBarrier','\\CustomSpace{}',opaque]) {
    const src=start+layout+'\n\\printbibliography'+end
    assert.equal(inspectTemplate(src).appendBefore.text,'\\printbibliography')
  }
  const defs='\\newcommand{\\Sources}{\\printbibliography[heading=bibintoc]}\n\\newcommand{\\SourcesExtra}{\\smallskip}\n'
  for (const call of ['\\Sources','\\Sources{}']) {
    const s=defs+start+'\\SourcesExtra\n'+call+end
    assert.equal(inspectTemplate(s).appendBefore.text,call)
    assert.equal(projectPaper(s,false).bodyEnd,s.lastIndexOf(call))
  }
  assert.equal(inspectTemplate('% '+defs+start+'\\Sources'+end).appendBefore.text,'\\end{document}')
  for(const body of [opaque+'\n随后仍有正文', '\\begin{figure}\n\\end{figure}', '\\begin{equation}x=y\\end{equation}']) {
    assert.equal(inspectTemplate(start+body+end).appendBefore.text,'\\end{document}')
  }
  const appendix='\\section*{附录}\n\\addcontentsline{toc}{section}{附录}\n资料\n'
  const closing='\\section*{致谢}\n\\addcontentsline{toc}{section}{致谢}\n\n'
  const s=start+'\\printbibliography[heading=bibintoc]\n'+appendix+closing+end
  const manual=start+'\\clearpage\n\\phantomsection\n\\addcontentsline{toc}{section}{References}\n\\bibliography{refs}'+end
  assert.equal(inspectTemplate(manual).appendBefore.text,'\\clearpage')
  const ack=projectPaper(start+'\\begin{acknowledgements}\nThanks\n\\end{acknowledgements}'+end,false)
  const section=sectionOrObject(ack,ack.fields[0])
  assert.ok(section && section.to<=ack.bodyEnd)
  const report=inspectTemplate(s)
  assert.equal(report.appendBefore.line,4)
  assert.deepEqual(report.fields.filter(f=>f.kind==='heading').map(f=>f.text),['研究','附录','致谢'])
  const p=projectPaper(s,false)
  const piece=sectionOrObject(p,p.fields.find(f=>f.value==='附录'))
  const removed=applyEdits(s,revise(p,piece).edits)
  assert.ok(!removed.includes('附录') && removed.includes(closing))
  for(const {code} of JSON.parse(read('templates/manifest.json')))
    assert.ok(inspectTemplate(read('templates/'+code+'/main.tex')).appendBefore,code)
})
