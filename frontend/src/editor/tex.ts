// Half-open end of a balanced LaTeX group, or -1 if it crosses an unparsed comment.
export function groupEnd(s: string, start: number) {
  let depth = 0
  for (let i = start; i < s.length; i++) {
    if (s[i] === '\\') { i++; continue }
    if (s[i] === '{') depth++
    if (s[i] === '}' && --depth === 0) return i + 1
    if (s[i] === '%') break
  }
  return -1
}
