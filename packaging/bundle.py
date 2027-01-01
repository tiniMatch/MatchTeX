"""Assemble only release files. Run from the project root on macOS or Windows."""
import hashlib
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import zipfile

from texlive import windows, arch


def run(*args):
    subprocess.run(args, check=True)


def notices(target):
    # Keep dependency license texts, including those of embedded web assets.
    host = subprocess.check_output(['rustc', '-vV'], text=True).split('host: ')[1].splitlines()[0]
    meta = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--offline', '--filter-platform', host,
                                             '--format-version=1'], cwd='backend'))
    deps = [(p['name']+' '+p['version'], Path(p['manifest_path']).parent, p['license'])
            for p in meta['packages'] if p['source']]
    for node in Path('frontend/node_modules/.pnpm').glob('*/node_modules'):
        for manifest in [*node.glob('*/package.json'), *node.glob('@*/*/package.json')]:
            if manifest.parent.is_symlink() or not manifest.is_file():
                continue
            npm = json.loads(manifest.read_text('utf8'))
            deps.append((npm['name']+' '+npm['version'], manifest.parent, npm.get('license')))
    with target.open('w', encoding='utf8') as out:
        print('MatchTeX • Third-party notices (including build tools)\n', file=out)
        print('Includes a selection from TeX Live. See tex/LICENSE.TL, tex/LICENSE.CTAN and tex/tlpkg/texlive.tlpdb.',
              'TeX Live source: https://tug.org/texlive/svn/   Packages: https://ctan.org/pkg/',
              'Biber: https://github.com/plk/biber   Perl: https://www.perl.org/', sep='\n', file=out)
        for label, folder, license_id in sorted(deps, key=lambda x: x[0]):
            print('\n---', label, license_id or '', '---', file=out)
            for path in sorted(folder.iterdir()):
                if path.name.lower().startswith(('license', 'licence', 'copying', 'notice', 'copyright')) and path.is_file():
                    print(path.read_text(encoding='utf8', errors='replace'), file=out)


def mac_app(root, server, universal):
    content = root / 'MatchTeX.app/Contents'
    mac = content / 'MacOS'
    mac.mkdir(parents=True)
    info = dict(CFBundleIdentifier='io.github.tinimatch.MatchTeX',
                CFBundleExecutable='MatchTeX', CFBundleName='MatchTeX',
                CFBundleDisplayName='微光排印', CFBundlePackageType='APPL',
                CFBundleShortVersionString='0.1.0', CFBundleVersion='1',
                NSHighResolutionCapable=True, LSMinimumSystemVersion='13.0')
    (content / 'Info.plist').write_bytes(plistlib.dumps(info))
    archs = ['arm64', 'x86_64'] if universal else ['arm64']
    parts = []
    for cpu in archs:
        part = root.parent / ('Launcher-' + cpu)
        run('swiftc', '-O', '-target', cpu + '-apple-macosx13.0', 'packaging/Launcher.swift', '-o', part)
        parts.append(part)
    run('lipo', '-create', *parts, '-output', mac / 'MatchTeX')
    shutil.copy2(server, mac / 'matchtex-server')
    # Sign nested code before the outer bundle, regardless of directory order.
    run('codesign', '--force', '-s', '-', mac / 'matchtex-server')
    return content / 'Resources'


def bundle(tex, server, out, universal):
    tag = 'Windows-x64' if windows else 'macOS-' + ('Universal' if universal else 'arm64')
    stage = out.parent / 'unpacked' / 'MatchTeX'
    stage.mkdir(parents=True)
    out.mkdir(exist_ok=True)
    if windows:
        resources = stage / 'Resources'
        shutil.copy2(server, stage / 'MatchTeX.exe')
    else:
        resources = mac_app(stage, server, universal)
    shutil.copytree('frontend/dist', resources / 'web')
    shutil.copytree('templates', resources / 'templates', ignore=shutil.ignore_patterns('.DS_Store'))
    (resources / 'config').mkdir()
    shutil.copy2('backend/config/texmf.cnf', resources / 'config')
    shutil.copy2('backend/config/config.example.toml', resources / 'MatchTeX.toml')
    shutil.copy2('LICENSE', resources)
    shutil.copy2('docs/校园步行路线研究.tex', stage)
    notices(resources / 'THIRD-PARTY.txt')
    (stage / '使用说明.txt').write_text(
        '微光排印 MatchTeX  ·  本地完整版\n\n'
        + ('请完整解压到简短的英文路径（如 C:\\MatchTeX），中文安装路径可能导致编译失败。双击 MatchTeX.exe，写作时保持启动窗口打开，退出请按 Ctrl+C。\n'
           '论文目录为 %LOCALAPPDATA%\\MatchTeX。\n' if windows else
           '解压后双击 MatchTeX.app。也可以将应用拖入“应用程序”。在程序坞中退出可关闭服务。\n'
           '论文目录为 ~/Library/Application Support/MatchTeX。\n')
        + '浏览器会自动打开 http://127.0.0.1:8090 。如未打开，请手动访问。\n'
          '可从首页导入同目录的示例论文。无需安装 TeX Live，特殊宏包、院校指定字体可能需要单独准备。\n'
          '升级前退出应用并备份论文目录。单人使用，请仅打开可信工程，不要转发端口。\n'
          '项目与反馈  https://github.com/tiniMatch/MatchTeX\n', encoding='utf-8-sig')
    dest = resources / 'tex'
    shutil.copytree(tex, dest, symlinks=True,
                    ignore=shutil.ignore_patterns('*.log', '*.profile', 'install-tl*', 'random_seed',
                                                 'secring.gpg', 'texlive-fontconfig.conf', '.DS_Store'))
    # A doc-free TeX Live installation may leave a dangling bin/*/man link.
    man = dest / 'bin' / arch / 'man'
    if man.is_symlink() and not man.exists():
        man.unlink()
    for tool in ['latexmk', 'xelatex', 'synctex', 'biber']:
        exe = dest / 'bin' / arch / (tool + ('.exe' if windows else ''))
        if not exe.is_file() or not exe.resolve().is_relative_to(dest.resolve()):
            raise RuntimeError('Missing bundled tool ' + tool)
    artifact = out / ('MatchTeX-' + tag + '.zip')
    if windows:
        with zipfile.ZipFile(artifact, 'w', zipfile.ZIP_DEFLATED, compresslevel=5) as z:
            for p in sorted(stage.rglob('*')):
                if p.is_file():
                    z.write(p, p.relative_to(stage.parent))
    else:
        run('codesign', '--force', '-s', '-', stage / 'MatchTeX.app')
        run('codesign', '--verify', '--strict', stage / 'MatchTeX.app')
        run('ditto', '-c', '-k', '--norsrc', '--keepParent', stage, artifact)
    print(artifact.name, artifact.stat().st_size, hashlib.sha256(artifact.read_bytes()).hexdigest())


if __name__ == '__main__':
    bundle(*[Path(arg).resolve() for arg in sys.argv[1:4]], '--universal' in sys.argv)
