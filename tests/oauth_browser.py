"""Test login, approval and revocation in a disposable local console."""
import base64
import hashlib
import json
import os
from pathlib import Path
from urllib.parse import urlencode, parse_qs, urlsplit
from playwright.sync_api import sync_playwright

base = os.getenv('PUBLIC_URL','http://localhost:8080')
credentials = json.loads(Path('accounts.json').read_text())['alice']
redirect = 'http://127.0.0.1:19991/callback'
verifier = 'a' * 64
challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode().rstrip('=')
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path='/usr/bin/chromium', args=['--no-sandbox'])
    page = browser.new_page()
    page.set_default_timeout(7000)
    page.on('pageerror',lambda error:print(error))
    def sign_in():
        page.get_by_label('Access token', exact=True).fill(credentials['human'])
        page.get_by_role('button',name='Sign in',exact=True).click()

    page.goto(base)
    sign_in()
    page.get_by_label('Sign out').wait_for()
    key = page.evaluate("JSON.parse(sessionStorage.getItem('agent-connect.console')).token")
    assert key.startswith('acs_') and key!=credentials['human']
    page.reload()
    page.get_by_label('Sign out').wait_for()
    page.get_by_label('Sign out').click()
    page.get_by_label('Access token',exact=True).wait_for()
    assert not page.evaluate("sessionStorage.getItem('agent-connect.console')")
    assert page.request.post(base+'/v1/list',data={},headers={'Authorization':'Bearer '+key}).status==401

    client=page.request.post(base+'/oauth/register',data={'client_name':'Browser test','redirect_uris':[redirect]}).json()['client_id']
    query=urlencode(dict(client_id=client,response_type='code',scope='connect:agent',redirect_uri=redirect,state='test',resource=base+'/mcp',code_challenge=challenge,code_challenge_method='S256'))
    page.route(redirect+'*',lambda route:route.fulfill(body='Callback received',content_type='text/plain'))
    page.goto(base+'/oauth/authorize?'+query)
    sign_in()
    page.get_by_text('Browser test',exact=True).wait_for()
    page.reload()
    page.get_by_role('button',name='Approve access').click()
    page.wait_for_url(redirect+'*')
    fields=parse_qs(urlsplit(page.url).query)
    assert fields['state']==['test']
    access=page.request.post(base+'/oauth/token',form=dict(client_id=client,grant_type='authorization_code',code=fields['code'][0],code_verifier=verifier,redirect_uri=redirect)).json()['access_token']
    def check():
        return page.request.post(base+'/mcp',data={'jsonrpc':'2.0','id':1,'method':'tools/list'},headers={'Authorization':'Bearer '+access}).status
    assert check()==200
    page.goto(base)
    page.get_by_role('button',name='Connected apps').click()
    page.on('dialog',lambda d:d.accept())
    page.locator('dialog .event').filter(has_text='Browser test').first.get_by_role('button',name='Revoke access').click()
    page.get_by_text('No connected OAuth clients.').wait_for()
    assert check()==401
    print('Browser session, consent, sign out and revocation passed')
