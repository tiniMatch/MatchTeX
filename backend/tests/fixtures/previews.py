"""Compile the actual skeletons, then render separate, synthetic PDF examples."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
TEMPLATES = ROOT / "templates"
PUBLIC = ROOT / "frontend/public/examples"

abstract = "本文用两条步行路线说明如何比较平均通勤时间。所有数据仅供排版演示。"
question = "从同一地点出发，怎样比较两条路线的用时？本文将途中等候计入全程。"
comparison = r"""两条路线的均值见表~\ref{tab:routes}。以原路线为基准，
新路线的平均用时缩短了 $12\%$。"""
calculation = r"""
\begin{equation}
  \Delta = \frac{40.0-35.2}{40.0} = 0.12
\end{equation}
\begin{table}[htbp]
\centering\caption{步行时间对比（示例数据）}\label{tab:routes}
\begin{tabular}{lcc}
\toprule 路线 & 人数 & 平均用时（分钟）\\
\midrule 原路线 & 8 & 40.0\\ 新路线 & 8 & 35.2\\ \bottomrule
\end{tabular}
\end{table}
"""
result = comparison + r"分组记作 A\_B 和 R\&D。" + calculation
limit = "仅凭一次观察无法排除天气和路况的影响，仍需重复测量。"


def compile_pdf(folder):
    run = subprocess.run(["latexmk", "-norc", "-xelatex", "-no-shell-escape", "-halt-on-error",
                    "-interaction=nonstopmode", "main.tex"], cwd=folder, check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if b"xdvipdfmx:warning: Object @page." in run.stdout:
        raise ValueError(f"{folder.name}: duplicate PDF page destination")
    log = (folder / "main.log").read_text(encoding="utf-8", errors="replace")
    for problem in ("undefined references", "undefined citations", "Overfull ", "Missing character:"):
        if problem in log:
            raise ValueError((folder.name, [line for line in log.splitlines() if problem in line]))


def render(folder, write):
    compile_pdf(folder)
    replacements = {
        r"\title{}": r"\title{校园通勤路线比较（排版示例）}", r"\author{}": r"\author{示例作者}",
        "% 在此填写摘要": abstract,
        r"\section{引言}": r"\section{引言}" + "\n" + question + "\n" + result,
        "% 说明本次实验要解决的问题": question,
        "% 可使用 lstlisting 环境插入代码": "对同组学生的两次记录分别求均值。",
        "% 在这里插入图表与结果分析": result,
    }
    # Only fill template fields in the disposable example copy.
    values = {
        'PaperTitle': '校园通勤路线比较（排版示例）',
        'EnglishTitle': 'Comparing Walking Routes on Campus',
        'ReportTitle': '校园通勤路线比较（排版示例）', 'StudentName': '示例作者', 'StudentID': 'XXXXXXXX',
        'CourseName': '数据分析与应用', 'School': '示例学院', 'ClassName': '示例班级', 'Major': '示例专业',
        'Instructor': '指导教师', 'Grade': '本科四年级', 'Department': '示例系', 'Supervisor': '指导教师',
        'CompletionDate': '二〇二六年六月', 'DateInfo': '二〇二六年六月',
    }
    for name, value in values.items():
        key = '\\newcommand{\\'+name+'}'
        replacements[key+'{}'] = key+'{'+value+'}'
    if folder.name == 'lnu-cs-2027':
        values.update(Major='计算机科学与技术', Department='示例学院', ResearchField='数据分析',
                      Supervisor='示例教师、副教授', SubmitDate='2027年5月')
        for name in ('PaperTitle', 'StudentName', 'StudentID', 'Major', 'Department',
                     'ResearchField', 'Supervisor', 'SubmitDate'):
            replacements[f'\\{name}{{}}'] = f'\\{name}{{{values[name]}}}'
        replacements.update({
            r'\begin{abstract}': '\\begin{abstract}\n' + abstract,
            r'\keywords{}': r'\keywords{校园通勤 步行时间 配对观察}',
            r'\begin{enabstract}': '\\begin{enabstract}\nWe compare two walking routes on campus using paired observations. All data are illustrative.',
            r'\enkeywords{}': r'\enkeywords{campus travel; walking time; paired observations}',
            r'\subsection{研究背景与意义}': '\\subsection{研究背景与意义}\n' + question,
            r'\subsection{研究内容与结构安排}': '\\subsection{研究内容与结构安排}\n'
                '同一组学生分别走两条路线。下文比较两组用时，并说明样本的局限。\n'
                '\\section{通勤时间对比}\n' + comparison + calculation + limit,
            r'\section*{附录}': '\\section*{附录}\n记录项包括出发时间、到达时间和途中等候时间。',
            r'\section*{致谢}': '\\section*{致谢}\n感谢参与本次观察的同学。',
        })
    elif folder.name in ('nankai-life', 'xjtu-report'):
        replacements.update({
            r'\keywords{}': r'\keywords{步行；通勤时间；配对观察}',
            '% 在此撰写中文摘要。': abstract,
            '% 在此撰写英文摘要。': 'We compare two walking routes using paired observations from eight students. The data are illustrative.',
            r'\ekeywords{}': r'\ekeywords{walking, travel time, paired observations}',
            '% 请本人撰写致谢，限一页。': '感谢参与观察的同学。',
            '% 无附录时可删除此节。': '记录项包括出发时间、到达时间与途中等候时间。',
        })
        for heading, body in [('前言和文献综述', question), ('引言', question),
                              ('材料与方法', '由同一组同学试走两条路线。'), ('研究方法', '由同一组同学试走两条路线。'),
                              ('实验数据与结果', result), ('结果与分析', result),
                              ('分析与讨论', limit), ('结论', limit)]:
            key = r'\section{' + heading + '}'
            replacements[key] = key + '\n' + body
    elif folder.name == 'article-en':
        replacements.update({
            r"\title{}": r"\title{Comparing Walking Routes}",
            r"\author{}": r"\author{Sample Author}",
            "% 在此填写摘要": "We compare two walking routes using paired measurements from eight students.",
            r"\section{Introduction}": r'''\section{Introduction}
To compare the routes fairly, both measurements include waiting time.
\section{Results}
The average duration decreased from 40.0 to 35.2 minutes.
\[ (40.0-35.2)/40.0 = 12\%. \]'''
        })
    for file in folder.rglob("*.tex"):
        text = file.read_text(encoding="utf-8")
        for old, new in replacements.items():
            text = text.replace(old, new)
        file.write_text(text, encoding="utf-8")
    compile_pdf(folder)
    target = PUBLIC / (folder.name + ".pdf")
    if write:
        PUBLIC.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(folder / "main.pdf", target)
    elif not target.read_bytes().startswith(b"%PDF-"):
        raise ValueError(target)

    if folder.name != "article-en":
        source = folder / "main.tex"
        sample = r"""水的密度为 $\rho_{水}$。
\[ \rho_{水} = \frac{m_{水}}{V_{水}},\qquad T_{室内} - T_{室外} = \Delta T \]"""
        if folder.name == "blank-zh":
            sample += r"""
\section{温度 24℃ 与 CO₂}
测得 76℉，标准差 ±0.5℃，面积 10 m²，浓度 10⁻³ mol/L。
样本 Ⅱ 中 x ∈ ℝ，α ≤ β。\textit{ΔT ≈ 2℃}"""
        source.write_text(source.read_text(encoding="utf-8").replace(
            r"\end{document}", sample + "\n" + r"\end{document}"), encoding="utf-8")
        compile_pdf(folder)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="refresh public examples after template edits")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as stage:
        compile_pdf(shutil.copytree(Path(__file__).parent / "paper", Path(stage) / "paper"))
        for template in json.loads((TEMPLATES / "manifest.json").read_text(encoding="utf-8")):
            code = template["code"]
            render(shutil.copytree(TEMPLATES / code, Path(stage) / code), args.write)
