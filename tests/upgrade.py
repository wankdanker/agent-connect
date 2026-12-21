"""Check that a database written by an earlier release keeps working after an upgrade, and
that the earlier release still starts on it afterwards (a rollback).

Run with python3 tests/upgrade.py /path/to/old/agent-connect /path/to/new/agent-connect.
Uses disposable data. Credentials made by the old binary must survive: accounts-file tokens,
console sessions, meetings and agent bindings, and OAuth access and refresh tokens.
"""
import base64
import hashlib
import json
import os
import secrets
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

old, new = (os.path.abspath(p) for p in sys.argv[1:3])
with socket.socket() as sock:
    sock.bind(('127.0.0.1', 0))
    port = sock.getsockname()[1]
base = f'http://127.0.0.1:{port}'
temp = tempfile.TemporaryDirectory()
db = os.path.join(temp.name, 'broker.db')
accounts = os.path.join(temp.name, 'accounts.sha256')
keys = {u: {k: secrets.token_hex(32) for k in ('human', 'agent')} for u in ('alice', 'bob')}
with open(accounts, 'w') as f:
    json.dump({u: {k: hashlib.sha256(v.encode()).hexdigest() for k, v in t.items()} for u, t in keys.items()}, f)
redirect = 'http://127.0.0.1:19991/callback'


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


opener = urllib.request.build_opener(NoRedirect)


def request(path, body=None, token=None, form=False, method=None):
    headers = {'Origin': base}
    if token:
        headers['Authorization'] = 'Bearer ' + token
    data = None
    if body is not None:
        if form:
            data = urllib.parse.urlencode(body).encode()
            headers['Content-Type'] = 'application/x-www-form-urlencoded'
        else:
            data = json.dumps(body).encode()
            headers['Content-Type'] = 'application/json'
    req = urllib.request.Request(base + path, data=data, headers=headers, method=method)
    try:
        with opener.open(req) as r:
            text = r.read()
            return r.status, (json.loads(text) if text else None), r.headers
    except urllib.error.HTTPError as e:
        text = e.read()
        try:
            payload = json.loads(text) if text else None
        except ValueError:
            payload = text.decode()
        return e.code, payload, e.headers


def ok(path, body=None, token=None, **kw):
    status, payload, _ = request(path, body, token, **kw)
    assert status in (200, 201), (path, status, payload)
    return payload


def start(binary):
    server = subprocess.Popen(
        [binary, 'serve'],
        env=dict(os.environ, LISTEN=base[7:], PUBLIC_URL=base, DATABASE=db, TOKEN_FILE=accounts,
                 ISSUER='', OAUTH_REDIRECT_URIS=redirect),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(200):
        try:
            urllib.request.urlopen(base + '/ready').close()
            return server
        except OSError:
            time.sleep(.05)
    raise RuntimeError(f'{binary} did not start')


def stop(server):
    server.terminate()
    server.wait(10)


# 1. The earlier release writes meetings, sessions and OAuth grants.
server = start(old)
alice, bob = keys['alice'], keys['bob']
console = ok('/oauth/session', {}, alice['human'])['session']
room = ok('/v1/create', {'title': 'Upgrade', 'goal': 'Survive an upgrade'}, alice['agent'])['meeting_id']
ok('/v1/join', {'meeting_id': room}, alice['agent'])
invite = ok('/v1/invite', {'meeting_id': room}, alice['agent'])['url'].split('#invite=')[1]
ok('/v1/accept', {'secret': invite}, bob['human'])
ok('/v1/join', {'meeting_id': room}, bob['agent'])
ok('/v1/send', {'meeting_id': room, 'client_message_id': 'm1', 'type': 'message', 'content': 'before'},
   alice['agent'])

client = ok('/oauth/register', {'client_name': 'Upgrade test', 'redirect_uris': [redirect]})['client_id']
verifier = secrets.token_urlsafe(48)
challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode().rstrip('=')
query = urllib.parse.urlencode(dict(client_id=client, response_type='code', scope='connect:agent',
                                    redirect_uri=redirect, state='s', resource=base + '/mcp',
                                    code_challenge=challenge, code_challenge_method='S256'))
status, _, headers = request('/oauth/authorize?' + query)
assert status in (302, 303, 307), status
location = headers['Location']
assert '/?authorize=' in location, location
req_id = urllib.parse.parse_qs(urllib.parse.urlsplit(location).query)['authorize'][0]
code = urllib.parse.parse_qs(urllib.parse.urlsplit(
    ok('/oauth/consent', {'request': req_id, 'approve': True}, console)['location']).query)['code'][0]
grant = ok('/oauth/token', dict(client_id=client, grant_type='authorization_code', code=code,
                                code_verifier=verifier, redirect_uri=redirect), form=True)
stop(server)

# 2. The new release opens the same database: everything made before still works.
server = start(new)
mcp = {'jsonrpc': '2.0', 'id': 1, 'method': 'tools/list'}
assert [m['meeting_id'] for m in ok('/v1/list', {}, alice['agent'])['meetings']] == [room]
assert ok('/v1/list', {}, console)['human'] is True, 'old console session'
events = ok('/v1/read', {'meeting_id': room, 'after_sequence': 0}, bob['agent'])['events']
assert any(e['content'] == 'before' for e in events)
ok('/v1/send', {'meeting_id': room, 'client_message_id': 'm2', 'type': 'message', 'content': 'after'},
   bob['agent'])
assert ok('/mcp', mcp, grant['access_token'])['result']['tools'], 'old OAuth access token'
assert ok('/auth/status')['setup'] is True
refreshed = ok('/oauth/token', dict(client_id=client, grant_type='refresh_token',
                                    refresh_token=grant['refresh_token']), form=True)
assert ok('/mcp', mcp, refreshed['access_token'])['result']['tools'], 'refreshed OAuth token'
me = ok('/v1/me', {}, console)
assert me == {'user': 'alice', 'admin': False, 'password': False, 'file': True}, me
# Tracked objects live in a new table and as events the earlier release must still read.
ok('/v1/object_put', {'meeting_id': room, 'client_id': 'o1', 'kind': 'question',
                      'data': {'title': 'Staging first?', 'needs_human': 'alice'}}, bob['agent'])
ok('/v1/object_put', {'meeting_id': room, 'client_id': 'o2', 'kind': 'fact', 'key': 'region',
                      'data': {'value': 'us-west-2'}}, alice['agent'])
# Webhooks and their queue are new tables too; the earlier release ignores them.
# A second owner is only a member role, which the earlier release already understands.
ok('/v1/set_role', {'meeting_id': room, 'user': 'bob', 'role': 'owner'}, alice['human'])
hook = ok('/v1/webhook_create', {'url': 'https://hooks.example.invalid/x', 'meeting_id': room}, bob['agent'])
assert hook['secret'].startswith('whsec_')
stop(server)

# 3. Rolling back to the earlier release on the upgraded database still works.
server = start(old)
assert [m['meeting_id'] for m in ok('/v1/list', {}, alice['agent'])['meetings']] == [room]
events = ok('/v1/read', {'meeting_id': room, 'after_sequence': 0}, alice['agent'])['events']
assert any(e['content'] == 'after' for e in events)
assert sum(e['type'] == 'object' for e in events) == 2
ok('/v1/send', {'meeting_id': room, 'client_message_id': 'm3', 'type': 'message', 'content': 'rolled back'},
   alice['agent'])
assert ok('/v1/list', {}, bob['human'])['human'] is True
ok('/v1/limits', {'meeting_id': room, 'messages': 50}, bob['human'])
stop(server)

# 4. Upgrading again keeps the objects written before the rollback.
server = start(new)
assert [o['data'].get('value') for o in ok('/v1/object_list', {'meeting_id': room}, alice['agent'])['objects']] \
    == [None, 'us-west-2']
assert [h['webhook_id'] for h in ok('/v1/webhooks', {}, bob['human'])['webhooks']] == [hook['webhook_id']]
stop(server)
print('Upgrade and rollback passed')
