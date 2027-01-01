const images=['.pdf','.png','.jpg','.jpeg']
const dependencies=['.tex','.cls','.sty','.bib','.bst',...images]
export const materialTypes=[...dependencies,'.docx','.doc','.dotx','.zip','.txt','.md'].join(',')
export const isProjectDependency=(file:File)=>dependencies.some(ext=>file.name.toLowerCase().endsWith(ext))

export type Pictures = { files:Set<string>; context:string; printed?:Set<string> }
export function isPicture(path:string) {
  return images.some(ext=>path.toLowerCase().endsWith(ext))
}

// Keep the typed argument for editing. Only the thumbnail uses the resolved
// filename. A recorder identifies inputs, never the command that used one.
export function pictureResolver(source:string, project?:Pictures) {
  const code=((project?.context || '')+'\n'+source).replace(/(?<!\\)%.*/g,'')
  const custom=/\\(?:[a-zA-Z]*command\*?|def|let)\s*\{?\s*\\includegraphics\b/.test(code)
  const dirs=new Set([''])
  for (const arg of code.matchAll(/\\graphicspath\s*\{((?:\s*\{[^{}\\]*\}\s*)+)\}/g)) {
    for (const m of arg[1].matchAll(/\{([^{}]*)\}/g)) dirs.add(m[1])
  }
  return (name:string)=>{
    if (custom) return
    if (!project) return isPicture(name) ? name : undefined
    const matches=new Set<string>()
    for (const dir of dirs) {
      const path=(dir+name).replace(/^(?:\.\/)+/,'')
      for (const candidate of isPicture(path) ? [path] : images.map(ext=>path+ext)) {
        if (project.files.has(candidate)) matches.add(candidate)
      }
    }
    if (matches.size!==1) return
    const [path]=matches
    if (!project.printed || project.printed.has(path)) return path
  }
}
