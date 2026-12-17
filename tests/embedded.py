"""Check the packaged binary in an empty working directory, without ui/build."""
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import time
from urllib.request import urlopen

binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as directory:
    Path(directory, 'tokens').write_text('{}')
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        host = '127.0.0.1:%d' % sock.getsockname()[1]
    base = 'http://' + host
    env = dict(os.environ, ISSUER='', LISTEN=host, PUBLIC_URL=base,
               TOKEN_FILE='tokens', DATABASE='test.db')
    server = subprocess.Popen([binary, 'serve'], cwd=directory, env=env)
    try:
        for _ in range(100):
            try:
                html = urlopen(base + '/', timeout=2).read().decode()
                break
            except OSError:
                time.sleep(.05)
        else:
            raise RuntimeError('Console did not load')
        assert 'Agent Connect' in html
        assets = re.findall(r'_app/immutable/[^"]+?\.(?:js|css)', html)
        assert assets
        for key in set(assets):
            with urlopen(base + '/' + key) as response:
                assert response.headers.get_content_type() in ('text/javascript', 'text/css')
                assert response.read()
        print('Embedded UI passed')
    finally:
        server.terminate()
        server.wait()
