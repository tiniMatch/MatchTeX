"""Install a separate portable TeX tree for packaging, never copy a user's installation."""
from pathlib import Path
import hashlib
import os
import subprocess
import sys
import tarfile
import zipfile

windows = sys.platform == 'win32'
arch = 'windows' if windows else 'universal-darwin'
packages = """
xetex latexmk synctex texcount ctex xecjk yinshui gnu-freefont xits tex-gyre amsmath
amsfonts amscls tools fontspec unicode-math tex-gyre-math latex-bin latexconfig
latex-fonts graphics geometry caption booktabs fancyhdr hyperref kvoptions listings
lastpage multirow setspace enumitem natbib pgf ulem xcolor epstopdf-pkg biblatex
biblatex-gb7714-2015 biber mathtools xstring pdftexcmds tabulary threeparttable
makecell bigfoot psnfss zapfding symbol xltabular ltablex colortbl etoolbox csquotes
float footmisc titlesec tocloft adjustbox subfig
""".split()


def install(stage):
    repo = 'https://mirrors.mit.edu/CTAN/systems/texlive/tlnet'
    stage.mkdir(parents=True, exist_ok=False)
    name = 'install-tl.zip' if windows else 'install-tl-unx.tar.gz'
    for item in (name, name + '.sha512'):
        subprocess.run(['curl', '-fsSL', '--retry', '3', '--max-time', '160',
                        f'{repo}/{item}', '-o', item], cwd=stage, check=True)
    dist = stage / name
    checksum = (stage / (name + '.sha512')).read_text().split()[0]
    if hashlib.sha512(dist.read_bytes()).hexdigest() != checksum:
        raise RuntimeError('TeX Live installer checksum mismatch')
    if windows:
        with zipfile.ZipFile(dist) as z:
            z.extractall(stage)
    else:
        with tarfile.open(dist) as z:
            z.extractall(stage, filter='data')
    installer = next(stage.glob('install-tl-*/install-tl'))
    perl = installer.parent / 'tlpkg/tlperl/bin/perl.exe' if windows else '/usr/bin/perl'
    dest = stage / 'tex'
    env = dict(os.environ)
    if windows:
        env['PATH'] = str(perl.parent) + os.pathsep + env['PATH']
    subprocess.run([perl, installer, '-portable', '-scheme', 'basic', '-texdir', dest.as_posix(),
                    '-repository', repo, '-no-interaction', '-no-doc-install', '-no-src-install',
                    '-no-gui'], cwd=installer.parent, env=env, check=True)
    bindir = dest / 'bin' / arch
    env['PATH'] = str(bindir) + os.pathsep + env['PATH']
    manager = [perl, dest / 'texmf-dist/scripts/texlive/tlmgr.pl'] if windows else [bindir / 'tlmgr']
    subprocess.run([*manager, '--repository', repo, 'install', *packages], env=env, cwd=stage, check=True)
    for tool in ('xelatex', 'latexmk', 'synctex', 'biber'):
        subprocess.run([bindir / (tool + ('.exe' if windows else '')), 'help' if tool == 'synctex' else '--version'],
                       env=env, cwd=stage, check=True)


if __name__ == '__main__':
    install(Path(sys.argv[1]).resolve())
