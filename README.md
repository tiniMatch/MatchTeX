<h1 align="center"><img src="frontend/public/favicon.svg" width="30" height="30" alt=""> 微光排印 MatchTeX</h1>

<p align="center">AI 时代的论文编辑器</p>
<p align="center"><strong>论文想怎么改，直接告诉你的 AI。</strong></p>

<p align="center">
  <strong><a href="https://github.com/tiniMatch/MatchTeX/releases/download/v0.1.0/MatchTeX-Windows-x64.zip">下载 Windows 版</a></strong> · <strong><a href="https://github.com/tiniMatch/MatchTeX/releases/download/v0.1.0/MatchTeX-macOS-Universal.zip">下载 Mac 版</a></strong> · <a href="https://github.com/tiniMatch/MatchTeX/releases/tag/v0.1.0">v0.1.0</a>
</p>

## 有了 Word，为什么用微光？

像用 Word 一样写正文，模板自动排版。[连接 AI](#连接-ai-改稿) 后，它能通读全文、直接改稿，省去来回复制粘贴。

![直接给 AI 发要求：润色摘要，用表 1 的数据把结论写清楚。示例论文改后写明了模拟结果，沿湖路多用 1.5 分钟，却能少晒 3 分钟。](docs/images/revision.svg)

![接着让 AI 改排版：封面不显示页码，摘要用罗马数字，正文从第 1 页开始。](docs/images/pagination.svg)

**从一句话到整篇论文，都可以请 AI 帮你改。**

- 「把摘要译成英文，沿用正文的术语。」
- 「合并第二章里重复的两节，保留引用。」
- 「把表 3 画成折线图，标出峰值。」
- 「按学校要求统一参考文献格式。」

在微光里逐句看改动，对照两版 PDF，满意再点「采用修改」。

## 第一次打开

- **Windows 10/11 x64**　完整解压到简短的英文目录（如 `C:\MatchTeX`），双击 `MatchTeX.exe`。
- **macOS 13+**　解压后双击 `MatchTeX.app`，支持 Apple 芯片和 Intel。

浏览器会自动打开[微光](http://127.0.0.1:8090)。点「新建论文」，选模板、填名称就能写。无需注册或另装 LaTeX。

<details>
<summary>打开时遇到系统提示？</summary>

Windows 请保留 `MatchTeX.exe` 旁的 `Resources` 文件夹。中文安装路径可能导致排版失败。

当前是预览版，尚未使用商业发行证书签名，也未经过 Apple 公证。请核对下载来源和[文件校验值](https://github.com/tiniMatch/MatchTeX/releases/download/v0.1.0/SHA256SUMS.txt)。[查看 Apple 的说明](https://support.apple.com/zh-cn/102445)

</details>

左边写正文、改公式和表格，右边看 PDF。不连 AI 也能写。

![左侧编辑论文，右侧预览 PDF](docs/images/workbench.jpg)

<details>
<summary>学校只发了 Word 模板？</summary>

点「新建论文」→「让 AI 适配自己的模板」，把邀请、Word 模板和格式要求一起发给 AI。

> 按学校模板做一份可填写的空白论文。保留封面、目录和编号规则，去掉示例正文。

先用真实题目和一段正文试排。学校指定的字体可能需要另装，交稿前请核对 PDF。

</details>

<details>
<summary>看 6 套模板的 PDF 样张</summary>

| 模板 | PDF 样张 |
| --- | --- |
| 通用论文 | [中文](frontend/public/examples/blank-zh.pdf) · [英文](frontend/public/examples/article-en.pdf) |
| 辽宁大学 | [计算机科学与技术专业 2027 届本科毕业论文](frontend/public/examples/lnu-cs-2027.pdf) · [课程与实验报告](frontend/public/examples/lnu-report.pdf) |
| 南开大学 | [生命科学学院本科毕业论文，参考 2025 版](frontend/public/examples/nankai-life.pdf) |
| 西安交通大学 | [课程报告，社区版](frontend/public/examples/xjtu-report.pdf) |

</details>

<details>
<summary>插入新表后，正文里的表号会跟着变吗？</summary>

用工具栏的「引用」插入表号，就会跟着变。手打的数字不会更新。下面是辽宁大学计科模板的实测结果。

| 这次改了什么 | 表格上方的标题 | 正文里的引用 |
| --- | --- | --- |
| 原稿按全文编号 | 表 2　日晒时间 | 见表 2 |
| 改成按章编号 | 表 2.1　日晒时间 | 见表 2.1 |
| 在它前面再插一张表 | 表 2.2　日晒时间 | 见表 2.2 |

</details>

### 连接 AI 改稿

1. 点「让 AI 帮我改」→「复制邀请」，发给 Codex、Claude Code 等能在电脑上执行命令的 AI 助手。
2. 回微光核对连接码，点「确认连接」。之后直接在原来的 AI 对话里提要求。

<details>
<summary>用示例论文试一次</summary>

在首页导入下载包里的 [校园步行路线研究.tex](docs/校园步行路线研究.tex)，像这样请 AI 修改摘要和结论。

> 根据表 1 和公式，算算沿湖走要多花几分钟、能少晒几分钟。把结果写进摘要和结论，保留原始数据。

点「查看修改稿」核对结果。上方的摘要示例就来自这篇论文，数据为模拟值。

</details>

![示例论文的修改稿。左侧逐句对照摘要和结论，右侧查看排好的 PDF。](docs/images/review.jpg)

## 交稿和备份

点「下载 PDF」交稿，点「备份此版」保留源文件和资料。微光目前不导出 `.docx`。

<details>
<summary>论文存在哪儿？怎么备份全部论文？</summary>

关闭浏览器后微光仍在运行。请先退出微光（Windows 在启动窗口按 Ctrl+C，Mac 在程序坞退出），再复制整个论文目录，包括 `metadata.json`。

- Windows　`%LOCALAPPDATA%\MatchTeX`
- Mac　`~/Library/Application Support/MatchTeX`
- 从源码运行　默认在项目根目录的 `data/`

</details>

<details>
<summary>我的论文会发给谁？</summary>

论文保存在本机。微光监听 `127.0.0.1`，本机程序无需登录就能访问论文。请在可信电脑上打开可信的工程和模板，不要把端口转发到公网。

连接 AI 后，助手可能把论文内容发送到它使用的模型服务。请先确认数据处理方式，只把连接邀请发给你信任的助手。不要把真实论文、邀请、凭据或运行配置提交到公开仓库。

</details>

## 开发者

<details>
<summary>从源码运行</summary>

前端使用 Vue 和 CodeMirror，后端使用 Rust。无需外部数据库。

准备 Rust 和 Cargo、Node.js 22.18 或更新版本、pnpm 10，以及支持中文的 TeX Live。建议安装完整版，并确认终端能找到 `latexmk`、`xelatex` 和 `synctex`。

下载或克隆仓库后，在项目根目录运行以下命令。

```sh
cd frontend
pnpm install --frozen-lockfile
pnpm build
cd ../backend
cp -n config/config.example.toml config/config.toml
cargo run --locked
```

**Windows PowerShell**

```powershell
cd frontend
pnpm install --frozen-lockfile
pnpm build
cd ../backend
if (!(Test-Path config/config.toml)) {
  Copy-Item config/config.example.toml config/config.toml
}
cargo run --locked
```

打开 [微光排印](http://127.0.0.1:8090)，点「新建论文」选择模板，或导入已有的 `.tex` 文件和 LaTeX 工程 ZIP。

下次启动只需在 `backend` 目录执行 `cargo run --locked`。修改前端后先重新执行 `pnpm build`。如果需要更换端口，同时修改 `backend/config/config.toml` 中的 `port` 和 `base_url`。

通用模板使用新版 TeX Live 的 Yinshui 字体，也兼容旧版的 Fandol。完整版包含辽大毕业论文所需的 Biber 和提供 `gb7714-2025.bbx`、`gb7714-2025.cbx` 的 `biblatex-gb7714-2015` 宏包。复杂工程可能需要额外宏包。

</details>

<details>
<summary>运行测试</summary>

在仓库根目录运行以下命令。模板编译还需要 Python 3。

```sh
(cd backend && cargo test --locked)
(cd frontend && pnpm build && node --experimental-strip-types --test tests/writing.test.mjs)
python3 backend/tests/fixtures/previews.py
```

浏览器测试见[本地回归流程](.agents/skills/matchtex-regression/SKILL.md)，请使用单独的空数据目录。

</details>

## 开源许可

MatchTeX 代码采用 [MIT 许可](LICENSE)。西安交通大学课程报告模板保留[原作者许可](templates/xjtu-report/LICENSE.txt)。第三方素材的权利归各自权利人所有。
