// Run only against a disposable local instance with a fresh profile.
const { chromium } = require('playwright')
const assert = require('node:assert/strict')
const test = require('node:test')

test('concurrent sample counts, refresh, exact text recovery and main-file moves', async t => {
  const base = new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser = await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(() => browser.close())
  const ctx = await browser.newContext({baseURL:base.origin,viewport:{width:1440,height:960}})
  ctx.setDefaultTimeout(13000)
  // Delay outbound frames to force both changes to start from the same text.
  await ctx.addInitScript(() => {
    const send=WebSocket.prototype.send
    WebSocket.prototype.send=function(frame) {
      setTimeout(()=>{if (this.readyState===1) send.call(this,frame)},300)
    }
  })
  const [p,q]=await Promise.all([ctx.newPage(),ctx.newPage()])
  const errors=[]
  for (const page of [p,q]) page.on('pageerror',err=>errors.push(err.message))
  const saved=page=>page.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  const body=page=>page.locator('.paper-line.body').first()
  const visible=(page,text)=>body(page).filter({hasText:text}).waitFor()
  const button=(page,name)=>page.getByRole('button',{name,exact:true}).first()
  await p.goto('/')
  await button(p,'新建论文').click()
  await p.getByLabel('项目名称').fill('调查初稿')
  await button(p,'创建并进入').click()
  await saved(p)
  await body(p).click()
  await p.keyboard.insertText('有效样本80人。')
  await visible(p,'有效样本80人。')
  await saved(p)
  const url='/api/projects/'+new URL(p.url()).pathname.split('/')[2]
  const get=async(path='')=>(await (await ctx.request.get(url+path)).json()).data
  const read=async(path='main.tex')=>(await get('/file?path='+encodeURIComponent(path))).content
  const original=await read()
  assert.match(original,/有效样本80人。/)
  const updated=(await get()).updated_at
  await q.goto(p.url())
  await saved(q)
  await visible(q,'有效样本80人。')
  await q.waitForTimeout(15500) // cover the periodic resync, not just the first handshake
  assert.equal((await get()).updated_at,updated)
  // Independently typed, identical replacements have different Yjs IDs.
  // Both copies must remain editable and the server must store only one.
  for (const count of ['79','80']) {
    await Promise.all([p,q].map(async page=>{
      await body(page).click()
      await page.keyboard.press('Home')
      await page.keyboard.press('Shift+End')
    }))
    await Promise.all([p,q].map(page=>page.keyboard.insertText('有效样本'+count+'人。')))
    await Promise.all([saved(p),saved(q)])
    assert.equal(await read(),original.replace('80人',count+'人'))
  }
  await Promise.all([p,q].map(async page=>{
    await body(page).click()
    for (const key of ['Home','ArrowRight','ArrowRight','ArrowRight','ArrowRight','Shift+ArrowRight','Shift+ArrowRight'])
      await page.keyboard.press(key)
  }))
  await Promise.all([p.keyboard.insertText('78'),q.keyboard.insertText('79')])
  const conflicted=await Promise.any([p,q].map(async page=>{
    await page.getByText(/保留我的/).waitFor()
    return page
  }))
  const peer=conflicted===q?p:q
  const mine=conflicted===q?'79':'78', theirs=mine==='79'?'78':'79'
  assert.equal(await read(),original.replace('样本80','样本'+theirs))
  await conflicted.reload()
  await button(conflicted,'保留我的「'+mine+'」').click()
  await visible(peer,'样本'+mine)
  await saved(conflicted)
  assert.equal(await read(),original.replace('样本80','样本'+mine))

  await button(peer,'历史版本').click()
  await peer.getByText('找回文字').click()
  const reading=peer.getByLabel('历史正文')
  await reading.getByText('有效样本'+mine+'人。',{exact:false}).first().waitFor()
  assert.doesNotMatch(await reading.textContent(),/documentclass/)
  await button(peer,'看源码').click()
  const previous=button(peer,'上一次')
  const preview=peer.getByLabel('历史原文')
  for (const text of [mine,theirs,'80']) {
    if (text!==mine) await previous.click()
    await peer.waitForFunction(s=>document.querySelector('[aria-label="历史原文"]')?.textContent.includes('有效样本'+s+'人。'),text)
    assert.equal(await preview.textContent(),original.replace('样本80','样本'+text))
  }
  await button(peer,'恢复这份文字').click()
  await button(peer,'确认恢复').click()
  await visible(conflicted,'样本80人')
  assert.equal(await read(),original)
  await peer.getByRole('dialog',{name:'历史版本'}).getByRole('button',{name:'关闭'}).first().click()
  await visible(peer,'样本80人')
  const pages=[p,q]
  for(const [old_path,new_path,entry] of [['main.tex','tmp/draft.tex','tmp/draft.tex'],['tmp','chapters','chapters/draft.tex']]) {
    const reconnect=pages.map(page=>page.waitForEvent('websocket',ws=>new URL(ws.url()).searchParams.get('file')===entry))
    assert.ok((await ctx.request.post(url+'/file/rename',{data:{old_path,new_path}})).ok())
    await Promise.all(reconnect)
    await Promise.all(pages.map(saved))
    assert.equal((await get()).main_file,entry)
    assert.equal(await read(entry),original)
  }
  await body(p).click()
  await p.keyboard.press('End')
  await p.keyboard.insertText('复核完毕。')
  await visible(q,'复核完毕。')
  assert.equal(await read('chapters/draft.tex'),original.replace('80人。','80人。复核完毕。'))
  // Reject the download at browser level. Starting a download never means
  // the user has a copy, even after the tab reopens the saved version.
  const versions=['甲组重新核实了原始样本。'.repeat(8),'乙组加入实验后调整了取值。'.repeat(8)]
  await Promise.all(pages.map(async page=>{
    await body(page).click()
    await page.keyboard.press('Home')
    await page.keyboard.press('Shift+End')
  }))
  await Promise.all(pages.map((page,i)=>page.keyboard.insertText(versions[i])))
  const loser=await Promise.any(pages.map(async page=>{
    await button(page,'查看草稿').waitFor()
    return page
  }))
  const draft=versions[pages.indexOf(loser)]
  const stored=versions[1-pages.indexOf(loser)]
  const devtools=await browser.newBrowserCDPSession()
  const {targetInfo}=await (await ctx.newCDPSession(loser)).send('Target.getTargetInfo')
  await devtools.send('Browser.setDownloadBehavior',{behavior:'deny',browserContextId:targetInfo.browserContextId})
  const event=loser.waitForEvent('download')
  await button(loser,'下载草稿').click()
  assert.equal(await (await event).failure(),'canceled')
  await loser.reload()
  await visible(loser,draft)
  await button(loser,'查看草稿').click()
  const review=loser.getByRole('dialog',{name:'查看草稿'})
  await review.getByText(draft,{exact:true}).waitFor()
  await review.getByText(stored,{exact:true}).waitFor()
  await button(loser,'留存草稿并打开已保存版').click()
  await visible(loser,stored)
  await saved(loser)
  await loser.reload()
  await visible(loser,stored)
  await button(loser,'历史版本').click()
  await loser.getByLabel('历史正文').getByText(draft,{exact:true}).waitFor()
  assert.ok((await read('chapters/draft.tex')).includes(stored))
  assert.deepEqual(errors,[])
})


test('settings, ZIP and text recovery follow the entry file through a rename and path reuse', async t=>{
  const base=new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(()=>browser.close())
  const p=await browser.newPage({baseURL:base.origin,viewport:{width:1440,height:960}})
  p.setDefaultTimeout(13000)
  const click=name=>p.getByRole('button',{name,exact:true}).first().click()
  const saved=()=>p.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  await p.goto('/')
  await click('新建论文')
  await p.getByLabel('项目名称').fill('历史版本')
  await click('创建并进入')
  await saved()
  const url='/api/projects/'+new URL(p.url()).pathname.split('/')[2]
  const get=async path=>(await (await p.request.get(url+path)).json()).data
  await p.locator('.paper-line.body').first().click()
  await p.keyboard.insertText('共 42 份。')
  await saved()
  const records=await get('/writing-history')
  const history='/writing-history?session='+records[0].id+'&index=0'
  const old=await get(history)
  const current=(await get('/file?path=main.tex')).content
  assert.match(current,/共 42 份。/)
  const put=data=>p.request.put(url+'/file',{data})
  assert.ok((await p.request.post(url+'/file/rename',{data:{old_path:'main.tex',new_path:'primary.tex'}})).ok())
  // A hash of the text alone cannot distinguish a namesake with identical contents.
  assert.ok((await put({path:'main.tex',content:current})).ok())
  assert.equal((await put({path:'main.tex',content:old.version.content,base:old.base})).status(),409)
  const moved=await get(history)
  assert.equal(moved.version.path,'primary.tex')
  assert.ok(moved.base)
  await p.reload()
  await saved()
  await click('项目设置')
  await p.locator('#ps-name').fill('匿名评审')
  const zip=url+'/export-zip'
  const previous=(await p.request.get(zip)).headers().etag
  const download=()=>p.request.get(zip,{headers:{'If-None-Match':previous}})
  assert.equal((await download()).status(),304)
  assert.ok((await p.request.patch(url,{data:{main_file:'main.tex'}})).ok())
  const changed=p.waitForResponse(r=>r.request().method()==='PATCH' && r.url()===base.origin+url)
  await click('保存设置')
  assert.deepEqual((await changed).request().postDataJSON(),{title:'匿名评审'})
  assert.equal((await get('')).main_file,'main.tex')
  assert.equal((await download()).status(),200)
  assert.ok((await put({path:moved.version.path,base:moved.base,content:moved.version.content})).ok())
  assert.equal((await get('/file?path=main.tex')).content,current)
  assert.equal((await get('/file?path=primary.tex')).content,old.version.content)
})

test('converting an open table after a remote paragraph edit keeps the preamble anchored', async t=>{
  const base=new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(()=>browser.close())
  const ctx=await browser.newContext({baseURL:base.origin,viewport:{width:1440,height:960}})
  const [a,b]=await Promise.all([ctx.newPage(),ctx.newPage()])
  const {zipSync,strToU8}=require('fflate')
  const original=String.raw`% !TEX program = xelatex
\documentclass{ctexart}
\begin{document}
\section{研究}
原有正文。

\begin{table}[htbp]
\centering
\caption{记录}\label{tab:old}
\begin{tabular*}{\linewidth}{@{\extracolsep{\fill}}p{0.4700\linewidth}@{}p{0.4700\linewidth}@{}}
\hline
样本 & 数值 \\
\hline
试样 & 12 \\
\hline
\end{tabular*}
\end{table}

结论。
\end{document}`
  await a.goto('/')
  await a.locator('input[type=file]').first().setInputFiles({
    name:'original.zip',mimeType:'application/zip',buffer:Buffer.from(zipSync({'main.tex':strToU8(original)}))
  })
  await a.locator('.table-preview td').filter({hasText:'试样'}).first().click()
  const convert=a.getByRole('button',{name:'改为跨页表格'})
  await convert.waitFor()
  await b.goto(a.url())
  await b.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  await b.locator('.paper-line.body').filter({hasText:'原有正文'}).click()
  await b.keyboard.press('Home')
  await b.keyboard.insertText('修订。')
  await a.locator('.paper-line.body').filter({hasText:'修订。原有正文'}).waitFor()
  await convert.click()
  await convert.waitFor({state:'detached'})
  await a.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  const url='/api/projects/'+new URL(a.url()).pathname.split('/')[2]+'/file/raw?path=main.tex'
  const read=async()=>(await a.request.get(url)).text()
  const before=original.replace('原有正文','修订。原有正文')
  const after=await read()
  const pkg='\\usepackage{longtable,array}\n'
  assert.ok(after.includes(pkg+'\\begin{document}'))
  assert.match(after,/\\begin\{longtable\}[\s\S]*试样 & 12/)
  const outside=s=>s.replace(/\\begin\{(?:long)?table\}[\s\S]*?\\end\{(?:long)?table\}/,'')
  assert.equal(outside(after.replace(pkg,'')),outside(before))
  await a.getByRole('button',{name:'撤销',exact:true}).click()
  await a.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  assert.equal(await read(),before)
})

test('diagnose a missing glyph in a caption without guessing whether a byline should print', async t => {
  const base=new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(()=>browser.close())
  const page=await browser.newPage({baseURL:base.origin})
  const {zipSync,strToU8}=require('fflate')
  const source=String.raw`% !TEX program = xelatex
\documentclass{ctexart}
\setmainfont{lmroman10-regular.otf}
\author{王同学}
\renewcommand{\maketitle}{实验记录}
\begin{document}
\maketitle
\begin{table}
\caption{水温（℉）}\label{tab:water}
\begin{tabular}{lr}
样品 & 24 \\
\end{tabular}
\end{table}
\end{document}`
  // A fast first click must not be lost while the workspace connects.
  await page.routeWebSocket(/\/ws\/collab\//,async socket=>{
    await new Promise(resolve=>setTimeout(resolve,600))
    socket.connectToServer()
  })
  await page.goto('/')
  await page.locator('input[type=file]').first().setInputFiles({
    name:'lab.zip',mimeType:'application/zip',buffer:Buffer.from(zipSync({'main.tex':strToU8(source)}))
  })
  const note=page.locator('.proof-note')
  const button=name=>page.getByRole('button',{name,exact:true}).first()
  await button('生成预览').click()
  await page.locator('.edition.current').waitFor({timeout:60000})
  assert.equal(await button('查看首页').count(),0)
  assert.match(await note.innerText(),/未印出/)
  await button('查看问题').click()
  assert.equal(await page.locator('.log-item').filter({hasText:'未确认署名'}).count(),0)
  await page.locator('.log-item').filter({hasText:'未印出「℉」'}).waitFor()
  await button('关闭日志面板').click()
  await page.locator('.meta[data-caption]').filter({hasText:'水温（℉）'}).click()
  await page.keyboard.press('ControlOrMeta+a')
  assert.equal(await page.evaluate(()=>getSelection().toString()),'水温（℉）')
  await page.keyboard.insertText('水温（华氏度）')
  await note.filter({hasText:'未印出'}).waitFor({state:'hidden',timeout:60000})
  await page.locator('.edition.current').waitFor({timeout:60000})
  const project=new URL(page.url()).pathname.split('/')[2]
  const file=await page.request.get('/api/projects/'+project+'/file/raw?path=main.tex')
  assert.equal(await file.text(),source.replace('℉','华氏度'))
})

test('first click in a caption after a late image load edits the clicked character boundary', async t => {
  const base = new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser = await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(()=>browser.close())
  const page = await browser.newPage({baseURL:base.origin,viewport:{width:1366,height:960}})
  const {zipSync,strToU8} = require('fflate')
  const source = String.raw`\documentclass{ctexart}
\usepackage{graphicx}
\begin{document}
\begin{figure}
\includegraphics{plot.png}
\caption{温度图}\label{fig:temp}
\end{figure}
后续正文。
\end{document}`
  await page.goto('/')
  const png = await page.evaluate(()=>document.createElement('canvas').toDataURL().split(',')[1])
  // A short manuscript stays smaller than the viewport even after the image loads.
  const frame = () => page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))
  await page.route(/file\/raw.*plot\.png/, async route=>{
    await frame()
    await route.continue()
  })
  await page.locator('input[type=file]').first().setInputFiles({
    name:'plot.zip',mimeType:'application/zip',
    buffer:Buffer.from(zipSync({'main.tex':strToU8(source),'plot.png':Buffer.from(png,'base64')}))
  })
  await page.locator('.manuscript img.paper-picture').evaluate(img=>img.decode())
  await frame()
  const caption = page.locator('.meta[data-caption]')
  const point = await caption.evaluate(el=>{
    const range = document.createRange()
    range.setStart(el.firstChild,0)
    range.setEnd(el.firstChild,1)
    const rect = range.getBoundingClientRect()
    return {x:rect.right-1,y:rect.top+rect.height/2}
  })
  await page.mouse.click(point.x,point.y)
  await page.keyboard.insertText('湿')
  assert.equal(await caption.textContent(),'温湿度图')
  await page.locator('.sync-pill').filter({hasText:'已保存'}).waitFor()
  const project = new URL(page.url()).pathname.split('/')[2]
  const file = await page.request.get('/api/projects/'+project+'/file/raw?path=main.tex')
  assert.equal(await file.text(),source.replace('温度图','温湿度图'))
})

test('opening a loaded figure needs no second download and has no empty first frame', async t => {
  const base = new URL(process.env.MATCHTEX_TEST_URL)
  assert.ok(['127.0.0.1','localhost','[::1]'].includes(base.hostname))
  const browser = await chromium.launch({channel:process.env.CHROME_CHANNEL})
  t.after(()=>browser.close())
  const page = await browser.newPage({baseURL:base.origin,viewport:{width:1280,height:720}})
  const {zipSync,strToU8} = require('fflate')
  const read = require('node:fs').readFileSync
  const source = ['\\documentclass{article}','\\usepackage{graphicx}','\\begin{document}',
    ...['wide.png','chart.pdf'].map(path=>'\\begin{figure}\n\\includegraphics[width=.5\\linewidth]{'+path+'}\n\\end{figure}'),
    '\\end{document}'].join('\n')
  await page.goto('/')
  await page.locator('input[type=file]').first().setInputFiles({
    name:'figures.zip',mimeType:'application/zip',buffer:Buffer.from(zipSync({
      'main.tex':strToU8(source),
      'wide.png':Buffer.from(await page.evaluate(()=>{
        const c=document.createElement('canvas')
        c.width=1280
        c.height=360
        c.getContext('2d').fillRect(0,0,640,360)
        return c.toDataURL().split(',')[1]
      }),'base64'),
      'chart.pdf':read(__dirname+'/../public/examples/article-en.pdf')
    }))
  })
  await page.locator('.manuscript img.paper-picture').evaluate(img=>img.decode())
  await page.locator('.manuscript canvas.paper-picture').waitFor()
  const extra = []
  await page.route(/file\/raw.*(wide\.png|chart\.pdf)/, route=>{
    extra.push(route.request().url())
    return route.abort()
  })
  const dialog = page.getByRole('dialog',{name:'查看插图'})
  for (const tag of ['canvas','img']) {
    const figure = page.locator('.manuscript '+tag+'.paper-picture')
    const original = await figure.boundingBox()
    await figure.click()
    const first = await dialog.evaluate(el=>[el.offsetWidth,el.offsetHeight])
    assert.ok(first[0]>original.width && first[1]>original.height)
    await dialog.evaluate(el=>Promise.all(el.getAnimations({subtree:true}).map(a=>a.finished)))
    assert.deepEqual(await dialog.evaluate(el=>[el.offsetWidth,el.offsetHeight]),first)
    await page.keyboard.press('Escape')
    await dialog.waitFor({state:'hidden'})
    assert.ok(await figure.isVisible())
  }
  assert.deepEqual(extra,[])
})
