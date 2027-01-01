"""Test a relocated, extracted distribution. Never send requests to a pre-existing server."""
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile
from contextlib import contextmanager

win = sys.platform == 'win32'
url = 'http://127.0.0.1:8090'
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def request(path, payload=None, method=None):
    raw = None if payload is None else json.dumps(payload).encode()
    req = urllib.request.Request(url + path, raw, {'Content-Type': 'application/json'}, method=method)
    with http.open(req, timeout=10) as response:
        return response.read()


def api(path, payload=None, method=None):
    return json.loads(request('/api' + path, payload, method))['data']


def listening():
    with socket.socket() as s:
        return s.connect_ex(('127.0.0.1', 8090)) == 0


@contextmanager
def launch(program, home):
    if listening():
        raise RuntimeError('Port 8090 is already in use')
    env = dict(os.environ)
    for item in list(env):
        if item.startswith(('TEX', 'MATCHTEX_', 'PERL', 'BIBINPUTS')):
            del env[item]
    env['LOCALAPPDATA' if win else 'HOME'] = str(home)
    env['PATH'] = (os.environ['SystemRoot'] + r'\System32;' + os.environ['SystemRoot']
                   if win else '/usr/bin:/bin:/usr/sbin:/sbin')
    proc = subprocess.Popen([program, '--no-browser'], cwd=home, env=env)
    try:
        for _ in range(200):
            if proc.poll() is not None:
                raise RuntimeError('Application exited during startup')
            if listening():
                break
            time.sleep(.1)
        assert b'<!doctype html' in request('/').lower()
        assert len(api('/templates')) == 6
        yield
    finally:
        if proc.poll() is None:
            if not win:
                # Quit the child as well when exercising the app outside Launch Services.
                subprocess.run(['pkill', '-TERM', '-P', str(proc.pid), '-x', 'matchtex-server'], check=False)
            proc.terminate()
            proc.wait(timeout=12)
        for _ in range(60):
            if not listening():
                break
            time.sleep(.1)
        assert not listening(), 'Server remained running'


def compile_paper(path):
    job = api(path + '/compile', {})
    for _ in range(440):
        job = api(path + '/compile/jobs/' + job['id'])
        if job['status'] not in ('queued', 'running'):
            break
        time.sleep(.25)
    if job['status'] != 'success' or job['error_count']:
        raise RuntimeError(str(job['parsed_logs'][:3]) + job['raw_log'][-5000:])
    pdf = request('/api' + path + '/pdf')
    assert pdf.startswith(b'%PDF-') and len(pdf) > 2500
    print('PDF', job['id'], len(pdf), 'bytes, warnings:', job['warning_count'], flush=True)
    return hashlib.sha256(pdf).digest()


def verify(archive, tmp):
    extracted = tmp / ('Portable' if win else '微光 test')
    extracted.mkdir()
    home = tmp / 'profile'
    home.mkdir()
    root = extracted / 'MatchTeX'
    if win:
        fonts = Path(os.environ['SystemRoot']) / 'Fonts'
        print('Windows CJK fonts:', [f for f in ('simsun.ttc', 'simkai.ttf', 'simhei.ttf', 'simfang.ttf') if (fonts / f).exists()])
        with zipfile.ZipFile(archive) as z:
            z.extractall(extracted)
        program = root / 'MatchTeX.exe'
        data = home / 'MatchTeX'
    else:
        subprocess.run(['ditto', '-x', '-k', archive, extracted], check=True)
        app = root / 'MatchTeX.app'
        subprocess.run(['codesign', '--verify', '--strict', app], check=True)
        program = app / 'Contents/MacOS/MatchTeX'
        data = home / 'Library/Application Support/MatchTeX'
    with launch(program, home):
        for item in api('/templates'):
            print('Checking', item['code'], flush=True)
            p = api('/projects', {'title': 'Release test ' + item['code'], 'template_code': item['code']})
            project = '/projects/' + p['id']
            assert (data / 'workspaces' / p['id'] / 'main.tex').is_file()
            if item['code'] == 'blank-zh':
                original = api(project + '/file?path=main.tex')['content']
                changed = original.replace(r'\end{document}', r'测试中文与公式 $a^2+b^2=c^2$。' + '\n' + r'\end{document}')
                assert changed != original
                api(project + '/file', {'path': 'main.tex', 'content': changed}, 'PUT')
                saved = project
            pdf = compile_paper(project)
            if item['code'] == 'blank-zh':
                digest = pdf
    with launch(program, home):
        assert api(saved + '/file?path=main.tex')['content'] == changed
        assert hashlib.sha256(request('/api' + saved + '/pdf')).digest() == digest
        print('All templates, edit, restart, persisted source and PDF verified.', flush=True)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='mt-') as sandbox:
        verify(Path(sys.argv[1]).resolve(), Path(sandbox))
