import { type EditorView, WidgetType } from '@codemirror/view'
import { getDocument, GlobalWorkerOptions } from 'pdfjs-dist'
import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'

GlobalWorkerOptions.workerSrc = pdfWorkerUrl
const data = import.meta.env.DEV ? '/node_modules/pdfjs-dist/' : '/pdfjs/'

export function openPdf(url:string) {
  return getDocument({
    url, withCredentials:true, cMapUrl:data+'cmaps/', cMapPacked:true, standardFontDataUrl:data+'standard_fonts/',
  })
}

export class Picture extends WidgetType {
  constructor(readonly project: string, readonly path:string) { super() }
  eq(o:Picture) { return o.project === this.project && o.path === this.path }
  ignoreEvent() { return false }
  toDOM(view?: EditorView) {
    const url = '/api/projects/'+encodeURIComponent(this.project)+'/file/raw?path='+encodeURIComponent(this.path.replace(/^\.\//,''))
    const box = document.createElement('span')
    // Mark completion in the widget DOM as well as requesting layout. In short
    // papers the editor's minimum height hides the resize of an individual line.
    box.setAttribute('aria-busy','true')
    const ready = () => {
      box.removeAttribute('aria-busy')
      if (box.isConnected) view?.requestMeasure()
    }
    if (/\.pdf$/i.test(this.path)) {
      box.textContent = '插图'
      void this.thumbnail(box,url).catch(()=>{ box.textContent = '插图 · 见成稿' }).finally(ready)
    } else {
      const img = document.createElement('img')
      img.className = 'paper-picture'
      img.alt = '插图'
      img.loading = 'lazy'
      img.onload = ready
      img.onerror = () => { box.textContent = '插图 · 见成稿'; ready() }
      img.src = url
      box.append(img)
    }
    return box
  }
  private async thumbnail(box:HTMLElement,url:string) {
    const task = openPdf(url)
    try {
      const page = await (await task.promise).getPage(1)
      if (!box.isConnected) return
      const size = page.getViewport({scale:1})
      const viewport = page.getViewport({scale:Math.min(960/size.width,500/size.height)})
      const canvas = document.createElement('canvas')
      canvas.className = 'paper-picture'
      canvas.width = Math.ceil(viewport.width)
      canvas.height = Math.ceil(viewport.height)
      await page.render({canvasContext:canvas.getContext('2d')!,viewport}).promise
      box.replaceChildren(canvas)
    } finally {
      await task.destroy()
    }
  }
}
