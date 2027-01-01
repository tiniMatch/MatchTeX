"""Exercise a fresh Compose volume on a disposable release runner."""
import hashlib
import os
import subprocess
import time
import urllib.error
import urllib.request

import verify


def compose(*args):
    return subprocess.check_output(['docker', 'compose', *args], text=True).strip()


def start():
    compose('up', '-d', '--no-build', '--pull', 'never', '--force-recreate')
    for _ in range(60):
        try:
            assert b'<!doctype html' in verify.request('/').lower()
            return
        except OSError:
            time.sleep(.5)
    raise RuntimeError('Container did not become ready')


def check():
    start()
    try:
        verify.api('/projects')
    except urllib.error.HTTPError as error:
        assert error.code == 401
    else:
        raise AssertionError('Expected anonymous access to be denied')

    key = compose('exec', '-T', 'matchtex', 'matchtex', 'account', 'add', 'tester')
    verify.api('/session', {'key': key})
    project = verify.api('/projects', {'title': '容器测试', 'template_code': 'blank-zh'})
    path = '/projects/' + project['id']
    source = verify.api(path + '/file?path=main.tex')['content']
    source = source.replace(r'\end{document}', '中文测试 $x^2$。\n' + r'\end{document}')
    assert '中文测试' in source
    verify.api(path + '/file', {'path': 'main.tex', 'content': source}, 'PUT')
    pdf = verify.compile_paper(path)

    start()
    verify.api('/session', {'key': key})
    assert verify.api(path + '/file?path=main.tex')['content'] == source
    assert hashlib.sha256(verify.request('/api' + path + '/pdf')).digest() == pdf
    print('Login, Chinese source and identical PDF verified after container recreation.')


if __name__ == '__main__':
    os.environ['COMPOSE_PROJECT_NAME'] = 'matchtex-test-' + os.urandom(6).hex()
    verify.url = 'http://127.0.0.1:8091'
    verify.http.add_handler(urllib.request.HTTPCookieProcessor())
    try:
        check()
    except Exception:
        subprocess.run(['docker', 'compose', 'logs', '--tail', '40'])
        raise
    finally:
        compose('down', '-v')
