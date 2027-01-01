import { StreamLanguage } from '@codemirror/language'
import { autocompletion, type Completion, type CompletionContext } from '@codemirror/autocomplete'
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language'
import { tags } from '@lezer/highlight'

/**
 * Lightweight, fast LaTeX syntax highlighter for CodeMirror 6.
 */
export const latexStreamLanguage = StreamLanguage.define<{ inMath: boolean }>({
  startState: () => ({ inMath: false }),
  token(stream, state) {
    if (stream.eatSpace()) return null

    // Line comment
    if (stream.peek() === '%') {
      stream.skipToEnd()
      return 'comment'
    }

    // Display / inline math toggle
    if (stream.match('$$') || stream.match('\\[') || stream.match('\\]')) {
      state.inMath = !state.inMath
      return 'string'
    }
    if (stream.peek() === '$') {
      stream.next()
      state.inMath = !state.inMath
      return 'string'
    }

    // \begin{env} / \end{env}
    if (stream.match(/\\(?:begin|end)\{[^}]*\}/)) {
      return 'typeName'
    }

    // LaTeX commands
    if (stream.match(/\\[a-zA-Z@]+\*?/)) {
      return 'keyword'
    }
    if (stream.match(/\\[^a-zA-Z\s]/)) {
      return 'keyword'
    }

    // Braces & brackets
    if (stream.match(/[{}[\]]/)) {
      return 'bracket'
    }

    // Parameters / numbers
    if (stream.match(/#\d/)) {
      return 'variableName'
    }

    stream.next()
    return state.inMath ? 'string' : null
  },
})

export const matchtexHighlightStyle = syntaxHighlighting(
  HighlightStyle.define([
    { tag: tags.keyword, color: 'var(--syntax-cmd)', fontWeight: '500' },
    { tag: tags.typeName, color: 'var(--syntax-env)', fontWeight: '600' },
    { tag: tags.string, color: 'var(--syntax-math)' },
    { tag: tags.comment, color: 'var(--syntax-comment)', fontStyle: 'italic' },
    { tag: tags.bracket, color: 'var(--syntax-brace)' },
    { tag: tags.variableName, color: 'var(--syntax-param)' },
  ])
)

const COMMON_COMMANDS: Completion[] = [
  { label: '\\section{}', apply: '\\section{', type: 'keyword', detail: '一级标题' },
  { label: '\\subsection{}', apply: '\\subsection{', type: 'keyword', detail: '二级标题' },
  { label: '\\subsubsection{}', apply: '\\subsubsection{', type: 'keyword', detail: '三级标题' },
  { label: '\\chapter{}', apply: '\\chapter{', type: 'keyword', detail: '章标题' },
  { label: '\\textbf{}', apply: '\\textbf{', type: 'keyword', detail: '加粗' },
  { label: '\\textit{}', apply: '\\textit{', type: 'keyword', detail: '斜体' },
  { label: '\\emph{}', apply: '\\emph{', type: 'keyword', detail: '强调' },
  { label: '\\cite{}', apply: '\\cite{', type: 'function', detail: '文献引用' },
  { label: '\\ref{}', apply: '\\ref{', type: 'function', detail: '交叉引用' },
  { label: '\\eqref{}', apply: '\\eqref{', type: 'function', detail: '公式引用' },
  { label: '\\label{}', apply: '\\label{', type: 'function', detail: '定义标签' },
  { label: '\\includegraphics', apply: '\\includegraphics[width=0.8\\textwidth]{figures/}', type: 'function', detail: '插入图片' },
  { label: '\\frac{}{}', apply: '\\frac{}{}', type: 'function', detail: '分式' },
  { label: '\\sum_{}^{}', apply: '\\sum_{i=1}^{n}', type: 'function', detail: '求和' },
  { label: '\\int_{}^{}', apply: '\\int_{a}^{b}', type: 'function', detail: '积分' },
  { label: '\\sqrt{}', apply: '\\sqrt{}', type: 'function', detail: '根号' },
  { label: '\\mathbb{}', apply: '\\mathbb{R}', type: 'function', detail: '黑板粗体' },
  { label: '\\mathcal{}', apply: '\\mathcal{}', type: 'function', detail: '花体字母' },
  { label: '\\begin{equation}', apply: '\\begin{equation}\n  \n\\end{equation}', type: 'type', detail: '编号公式' },
  { label: '\\begin{align}', apply: '\\begin{align}\n  \n\\end{align}', type: 'type', detail: '多行对齐公式' },
  { label: '\\begin{figure}', apply: '\\begin{figure}[htbp]\n  \\centering\n  \\includegraphics[width=0.8\\textwidth]{figures/}\n  \\caption{图标题}\n  \\label{fig:}\n\\end{figure}', type: 'type', detail: '插图环境' },
  { label: '\\begin{table}', apply: '\\begin{table}[htbp]\n  \\centering\n  \\caption{表标题}\n  \\label{tab:}\n  \\begin{tabular}{ccc}\n    \\toprule\n    列1 & 列2 & 列3 \\\\\n    \\midrule\n    A & B & C \\\\\n    \\bottomrule\n  \\end{tabular}\n\\end{table}', type: 'type', detail: '三线表环境' },
  { label: '\\begin{itemize}', apply: '\\begin{itemize}\n  \\item \n\\end{itemize}', type: 'type', detail: '无序列表' },
  { label: '\\begin{enumerate}', apply: '\\begin{enumerate}\n  \\item \n\\end{enumerate}', type: 'type', detail: '有序列表' },
  { label: '\\begin{lstlisting}', apply: '\\begin{lstlisting}[language=Python]\n\n\\end{lstlisting}', type: 'type', detail: '代码块' },
]

export function latexAutocompletion(getBibKeys?: () => string[]) {
  return autocompletion({
    override: [
      (context: CompletionContext) => {
        // 1. \ref{...} or \eqref{...} -> live labels from current document
        const refMatch = context.matchBefore(/\\(?:eq)?ref\{[^}]*/)
        if (refMatch) {
          const docText = context.state.doc.toString()
          const labels = new Set<string>()
          const re = /\\label\{([^}]+)\}/g
          let m: RegExpExecArray | null
          while ((m = re.exec(docText)) !== null) {
            labels.add(m[1])
          }
          const prefixLen = refMatch.text.indexOf('{') + 1
          return {
            from: refMatch.from + prefixLen,
            options: Array.from(labels).map((l) => ({ label: l, type: 'variable', detail: '标签' })),
          }
        }

        // 2. \cite{...} -> bib keys
        const citeMatch = context.matchBefore(/\\cite\{[^}]*/)
        if (citeMatch && getBibKeys) {
          const keys = getBibKeys()
          const prefixLen = citeMatch.text.indexOf('{') + 1
          return {
            from: citeMatch.from + prefixLen,
            options: keys.map((k) => ({ label: k, type: 'constant', detail: '参考文献' })),
          }
        }

        // 3. General LaTeX commands
        const cmdMatch = context.matchBefore(/\\[a-zA-Z{}]*/)
        if (!cmdMatch || (cmdMatch.from === cmdMatch.to && !context.explicit)) return null
        return {
          from: cmdMatch.from,
          options: COMMON_COMMANDS,
        }
      },
    ],
  })
}
