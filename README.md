<h1 align="center"><img src="frontend/public/favicon.svg" width="30" height="30" alt=""> 微光排印 MatchTeX</h1>

<p align="center">AI 时代的论文编辑器</p>
<p align="center"><strong>专心写内容，格式交给微光。</strong></p>

<p align="center">
  <strong><a href="https://github.com/tiniMatch/MatchTeX/releases/download/v0.1.0/MatchTeX-Windows-x64.zip">下载 Windows 版</a></strong> · <strong><a href="https://github.com/tiniMatch/MatchTeX/releases/download/v0.1.0/MatchTeX-macOS-Universal.zip">下载 Mac 版</a></strong> · <a href="https://github.com/tiniMatch/MatchTeX/releases/tag/v0.1.0">v0.1.0</a>
</p>

<p align="center">
  <strong>多人在线协作</strong> · <a href="#docker-自部署">用 Docker 一条命令启动</a>，邀请同学实时合写，也可以给导师只读权限。
</p>

## 有了 Word，为什么用微光？

像用 Word 一样写正文，LaTeX 按模板排版。增删章节或图表，目录、编号和交叉引用都会自动更新。

[连接 Codex、Claude Code 等 AI 助手](#连接-ai-改稿)，让它通读全文，按你的要求改内容、调排版，省去来回复制粘贴。

![直接给 AI 发要求：润色摘要，用表 1 的数据把结论写清楚。示例论文改后写明了模拟结果，沿湖路多用 1.5 分钟，却能少晒 3 分钟。](docs/images/revision.svg)

![接着让 AI 改排版：封面不显示页码，摘要用罗马数字，正文从第 1 页开始。](docs/images/pagination.svg)

改好后，在微光里对照原稿和修改稿，满意再点「采用修改」。

## 第一次打开

- **Windows 10/11 x64**　完整解压到简短的英文目录（如 `C:\MatchTeX`），双击 `MatchTeX.exe`。
- **macOS 13+**　解压后双击 `MatchTeX.app`，支持 Apple 芯片和 Intel。

浏览器会自动打开[微光](http://127.0.0.1:8090)。点「新建论文」，选模板、填名称就能写。

桌面版供个人使用，无需注册或另装 LaTeX。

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

### 连接 AI 改稿

1. 打开要改的论文。想先试试，可以在首页导入下载包里的 [校园步行路线研究.tex](docs/校园步行路线研究.tex)。
2. 点右上角「让 AI 帮我改」→「复制邀请」，发给能在你电脑上执行命令的 AI 助手。
3. 回微光核对连接码，点「确认连接」。在刚才的 AI 对话里说出修改要求。

> 用表 1 的模拟数据算算，沿湖走多花几分钟、少晒几分钟？把结果写进摘要和结论，保留原始数据。

回微光点「查看修改稿」，左边核对改动，右边看 PDF。

![示例论文的修改稿。左侧逐句对照摘要和结论，右侧查看排好的 PDF。](docs/images/review.jpg)

## 交稿和备份

点「下载 PDF」交稿，点「备份此版」保留源文件和资料。微光目前不导出 `.docx`。

<details>
<summary>论文存在哪儿？怎么备份全部论文？</summary>

桌面版关闭浏览器后仍在运行。请先退出微光（Windows 在启动窗口按 Ctrl+C，Mac 在程序坞退出），再复制整个论文目录，包括 `metadata.json`。

- Windows　`%LOCALAPPDATA%\MatchTeX`
- Mac　`~/Library/Application Support/MatchTeX`
- 从源码运行本地版　默认在项目根目录的 `data/`

</details>

<details>
<summary>我的论文会发给谁？</summary>

自建站点的论文和资料保存在部署者的服务器，管理员能读取文件。

桌面版的论文保存在本机。微光监听 `127.0.0.1`，本机程序无需登录就能访问论文。请在可信电脑上打开可信的工程和模板，不要把端口转发到公网。

连接 AI 后，助手可能把论文内容发送到它使用的模型服务。请先确认数据处理方式，只把连接邀请发给你信任的助手。不要把真实论文、邀请、凭据或运行配置提交到公开仓库。

</details>

## Docker 自部署

适合课题组、竞赛队等互相信任的小团队。部署一次，大家用浏览器实时合写。各自的论文默认私有，创建者可以按篇添加可编辑或只读成员。只发链接不会开放权限。

在 Linux 服务器的空目录运行下面这条命令，即可下载[完整镜像](https://github.com/tiniMatch/MatchTeX/pkgs/container/matchtex)并启动。内含 TeX 和中文字体，无需自行编译微光。

需要 Docker、Compose v2 或更新版本和 curl。支持 AMD64 和 ARM64，内核须启用 Landlock 文件和网络限制（建议 Linux 6.7 或更新版本）。

```sh
curl -fsSLO https://raw.githubusercontent.com/tiniMatch/MatchTeX/main/compose.yaml && docker compose up -d
```

在同一目录为每个人创建账号。把下面的用户名换成你们自己的。

```sh
docker compose exec matchtex matchtex account add alice
docker compose exec matchtex matchtex account add bob
```

把输出的个人登录码分别私发给本人。默认只能在[服务器本机](http://127.0.0.1:8091)访问，远程使用请按下方说明配置域名。登录后打开论文，点「协作者」添加对方的用户名，对方就能在「我的论文」中打开。

<details>
<summary>让同学从外网访问</summary>

用独立域名指向服务器，在 `compose.yaml` 同目录的 `.env` 写入实际站点地址，再执行 `docker compose up -d`。

```dotenv
MATCHTEX_ORIGIN=https://papers.example.org
```

用宿主机上的反向代理提供 HTTPS，保留原始 Host 并转发 WebSocket。例如在 Caddyfile 中加入以下站点并替换域名。

```caddyfile
papers.example.org {
    reverse_proxy 127.0.0.1:8091
}
```

只对外开放代理。若 8091 已被占用，在 `.env` 设置 `MATCHTEX_PORT`，同步修改代理端口。AI 邀请和审阅链接使用同一站点地址。

</details>

<details>
<summary>账号、备份与升级</summary>

- 用户名可用 1–32 位小写字母、数字、短横线或下划线。登录码相当于密码，用 `docker compose exec matchtex matchtex account reset alice` 换新码，换成 `disable alice` 可停用。重置会使旧登录码、现有会话和 AI 授权失效。
- 单实例运行。论文、账号及历史版本保存在 Docker 的 `papers` 数据卷中，独立于桌面版。重启后重新登录。停服后备份整个卷，妥善保管备份，切勿执行 `docker compose down -v`。
- 升级前先备份，再在原部署目录运行 `docker compose pull && docker compose up -d`。从旧版源码构建切换到镜像时，保留原目录名、Compose 项目名和 `.env`，以便继续使用同一个数据卷。
- 容器以普通用户运行，启动时检查编译隔离。请只给可信成员开账号，导入可信工程。学校指定的商业字体和额外宏包需自行安装到镜像。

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
