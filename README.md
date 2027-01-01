<p align="center">
  <img src="frontend/public/favicon.svg" width="64" height="64" alt="">
</p>

<h1 align="center">微光排印 · MatchTeX</h1>

<p align="center"><strong>AI 时代的 LaTeX 论文写作工作台</strong></p>
<p align="center">你写正文，AI 改排版。先看改了什么，再决定是否采用。</p>
<p align="center">
  <a href="#快速开始">本地运行</a> ·
  <a href="#试一次-ai-改稿">试一次 AI 改稿</a> ·
  <a href="#论文模板">论文模板</a> ·
  <a href="LICENSE">MIT 许可</a>
</p>

![微光排印写作界面，左侧直接编辑论文标题、摘要和表格，右侧预览编译后的 PDF](docs/images/workbench.jpg)

如果你喜欢 Overleaf 那样左边写、右边看 PDF 的体验，微光还给了你一种选择。**日常写作可以直接点进正文、公式和表格里改。** 想精调排版，随时切到 LaTeX 源码，或把要求告诉你电脑上的 AI。三种方式改的是同一份论文。

微光在本机运行，无需注册。即使不连接 AI，也可以独立写作、编译、查看历史版本、下载 PDF 和导出完整工程。

## 试一次 AI 改稿

从宿舍到图书馆，穿过广场最近，沿湖走却有更多树荫。多走 120 米，能少晒多久？

[启动微光](#快速开始)后，点「导入已有论文」，选择仓库里的 [校园步行路线研究.tex](docs/校园步行路线研究.tex)。这篇一页短文包含表格、公式和交叉引用，数据均为模拟。

1. 点论文右上角的「让 AI 帮我改」，把邀请发给能在你电脑上执行命令的 AI 助手，例如 Codex 或 Claude Code。
2. 回到微光核对连接码，确认连接。接下来直接在同一个 AI 对话里说出你的要求。

> 请用表 1 和公式复算两条路线的日晒时间。在摘要和结论里写清楚，沿湖走要多花几分钟、能少晒几分钟。保留原始数据，先给我看修改稿。

![审阅示例，左侧对照摘要和结论的改动，右侧查看修改后的 PDF](docs/images/review.jpg)

这次，**多走 1.5 分钟，少晒 3 分钟**。打开修改稿，左边逐处核对文字，右边切换原稿和修改稿看排版。满意再点「采用修改」，论文和 PDF 一起更新。

同样的方法也能用来改版式。比如「封面不显示页码，摘要用罗马数字，正文从第 1 页开始」，或者「这张表要跨页，续页重复表头，别动表内数据」。改完后，记得核对数字、引文和学校的格式要求。

## 快速开始

这是单人本地版，前端使用 Vue 和 CodeMirror，后端使用 Rust。无需外部数据库。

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

<details>
<summary>Windows PowerShell 启动命令</summary>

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

</details>

打开 [微光排印](http://127.0.0.1:8090)，点「新建论文」选择模板，或导入已有的 `.tex` 文件和 LaTeX 工程 ZIP。

下次启动只需在 `backend` 目录执行 `cargo run --locked`。修改前端后先重新执行 `pnpm build`。如果需要更换端口，同时修改 `backend/config/config.toml` 中的 `port` 和 `base_url`。

## 论文模板

新建时可以先看排版样张，再用空白模板开始写。这里的样张都使用示例数据。

| 模板 | PDF 样张 |
| --- | --- |
| 通用论文 | [中文](frontend/public/examples/blank-zh.pdf) · [英文](frontend/public/examples/article-en.pdf) |
| 辽宁大学 | [计算机科学与技术专业 2027 届本科毕业论文](frontend/public/examples/lnu-cs-2027.pdf) · [课程与实验报告](frontend/public/examples/lnu-report.pdf) |
| 南开大学 | [生命科学学院本科毕业论文，参考 2025 版](frontend/public/examples/nankai-life.pdf) |
| 西安交通大学 | [课程报告，社区版](frontend/public/examples/xjtu-report.pdf) |

**手里只有学校的 Word 模板？** 在「新建论文」里点「让 AI 适配自己的模板」，把邀请、模板和格式要求一起发给你的 AI，请它制作一份可继续填写的 LaTeX 模板。采用前，先用真实标题和一段正文试排。

通用模板使用 TeX Live 自带的 Fandol 字体。辽大毕业论文还需要 Biber 和提供 `gb7714-2025.bbx`、`gb7714-2025.cbx` 的 `biblatex-gb7714-2015` 宏包。字体和院系要求可能变化，交稿前请按当年规范核对最终 PDF。

## 论文与备份

- 论文默认保存在项目根目录的 `data/`。单篇可以导出工程 ZIP。备份整个论文库时，先停止服务，再复制完整的 `data/` 目录，包括 `metadata.json`。
- 服务监听 `127.0.0.1`，本机进程无需登录即可操作论文。请在可信电脑上使用可信的工程和模板，勿转发到公网或用作多人服务。
- 连接 AI 前，请确认助手的数据处理方式。本机存储并不保证发给助手的内容只在本机处理。请勿将真实论文、邀请、凭据或运行配置提交到仓库。

## 开发与验证

在仓库根目录运行以下命令。模板编译还需要 Python 3。

```sh
(cd backend && cargo test --locked)
(cd frontend && pnpm build && node --experimental-strip-types --test tests/writing.test.mjs)
python3 backend/tests/fixtures/previews.py
```

浏览器测试见[本地回归流程](.agents/skills/matchtex-regression/SKILL.md)，请使用单独的空数据目录。

## 开源许可

MatchTeX 代码采用 [MIT 许可](LICENSE)。西安交通大学课程报告模板保留[原作者许可](templates/xjtu-report/LICENSE.txt)。第三方素材的权利归各自权利人所有。
