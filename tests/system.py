"""Run with python3 tests/system.py /path/to/agent-connect [--load]. Uses disposable data."""
import concurrent.futures as futures
import hashlib, hmac, http.server, json, os, queue, secrets, socket, sqlite3, subprocess, sys, tempfile, threading, time
from urllib.request import Request, urlopen
from urllib.error import HTTPError

binary = os.path.abspath(sys.argv[1])
with socket.socket() as sock:
    sock.bind(('127.0.0.1',0))
    port = sock.getsockname()[1]
base=f'http://127.0.0.1:{port}'
temp=tempfile.TemporaryDirectory()
db=temp.name+'/test.db'
accounts=temp.name+'/keys'
keys={str(i):{k:secrets.token_hex(32) for k in ['agent','human']} for i in range(100)}
with open(accounts,'w') as f:
    json.dump({u:{k:hashlib.sha256(v.encode()).hexdigest() for k,v in roles.items()} for u,roles in keys.items()},f)

def start():
    global server
    server=subprocess.Popen([binary,'serve'],env=dict(os.environ,LISTEN=base[7:],PUBLIC_URL=base,DATABASE=os.getenv('RESTORE_DB',db),TOKEN_FILE=accounts,ISSUER='',WEBHOOK_ALLOW_PRIVATE='true'))
    for _ in range(100):
        try:
            urlopen(base+'/ready').close()
            return
        except OSError: time.sleep(.05)
    raise RuntimeError('startup failed')

def post(account,op,expected=200,human=False,**args):
    token=keys[str(account)]['human' if human else 'agent']
    path='/mcp' if op=='rpc' else '/v1/'+op
    req=Request(base+path,json.dumps(args).encode(),{'Content-Type':'application/json','Authorization':'Bearer '+token})
    try: r=urlopen(req,timeout=30)
    except HTTPError as e: r=e
    data=json.load(r)
    assert r.status==expected,(op,r.status,data)
    return data

def tool(user,operation,**args):
    obj=post(user,'rpc',jsonrpc='2.0',id=1,method='tools/call',params={'name':'meet_'+operation,'arguments':args})
    assert not obj['result']['isError'],obj
    return obj['result']['structuredContent']

def pair(i,check=False):
    a=i*2
    m=tool(a,'create',title='Integration',goal='Check ordering')['meeting_id']
    d={'meeting_id':m}
    secret=tool(a,'invite',recipient=str(a+1),**d)['url'].split('=')[1]
    if check:
        post(a+2,'accept',400,True,secret=secret)
        post(a+1,'preview',human=True,secret=secret)
        post(a+1,'read',403,**d)
    post(a+1,'accept',human=True,secret=secret)
    if check:
        post(a+1,'accept',400,True,secret=secret)
        post(a+1,'read',403,**d)
    tool(a+1,'join',**d)
    return d

def durations():
    d = pair(5)
    assert post(10, 'status', **d)['minutes'] == 60
    post(10, 'duration', 403, **d, minutes=0)
    post(11, 'duration', 403, True, **d, minutes=0)
    for bad in (-1, 525601, 1.5, None):
        post(10, 'duration', 400, True, **d, minutes=bad)
    tool(10, 'send', **d, client_message_id='a', type='question', content='Ready?')
    r = post(10, 'duration', human=True, **d, minutes=10080)
    assert abs(r['deadline'] - time.time() - 604800) < 3
    assert r['used'] == r['streak'] == 1
    with sqlite3.connect(db) as conn:
        conn.execute("UPDATE rooms SET data=json_set(data,'$.deadline',0) WHERE id=?", (d['meeting_id'],))
    time.sleep(1.5)
    r = post(10, 'duration', human=True, **d, minutes=0)
    assert r['deadline'] is None and r['state']=='PAUSED'
    post(10, 'resume', human=True, **d)
    server.terminate()
    server.wait()
    start()
    time.sleep(1.1)
    r = post(10, 'status', **d)
    assert r['state']=='OPEN' and r['deadline'] is None
    tool(11, 'send', **d, client_message_id='b', type='answer', content='Yes')
    post(10, 'close', **d)
    post(10, 'duration', 409, True, **d, minutes=120)
    new = tool(10, 'create', title='Unlimited', goal='Test', limits={'minutes':0,'messages':1})
    assert new['deadline'] is None
    mid = new['meeting_id']
    tool(10, 'send', meeting_id=mid, client_message_id='x', type='message', content='Hello')
    assert post(10, 'status', meeting_id=mid)['state']=='PAUSED'

def unlimited():
    d=pair(6)
    post(12,'limits',403,**d,messages=0)
    post(13,'limits',403,True,**d,messages=0)
    post(12,'limits',400,True,**d,messages=-1)
    post(12,'limits',400,True,**d,consecutive=101)
    deadline=post(12,'status',**d)['deadline']
    r=post(12,'limits',human=True,**d,messages=0)
    assert r['deadline']==deadline and r['max_consecutive']==10
    r=post(12,'limits',human=True,**d,minutes=0,consecutive=0)
    assert r['deadline'] is None and r['max_messages']==r['max_consecutive']==0
    for n in range(101):
        post(12,'send',**d,type='message',content=str(n),client_message_id=str(n))
    r=post(12,'status',**d)
    assert r['used']==r['streak']==101 and r['state']=='OPEN'
    assert post(12,'limits',human=True,**d,messages=10)['state']=='PAUSED'
    assert post(12,'limits',human=True,**d,messages=0)['state']=='PAUSED'
    post(12,'resume',human=True,**d)
    post(12,'pause',human=True,**d)
    post(12,'send',409,**d,type='message',content='halt',client_message_id='halt')
    r=tool(12,'create',title='Ongoing',goal='Long term',limits={'minutes':0,'messages':0,'consecutive':0})
    assert r['deadline'] is None and r['max_messages']==r['max_consecutive']==0

def objects():
    d=pair(7)
    a,b=14,15
    kinds=tool(a,'kinds')
    assert [k['kind'] for k in kinds['kinds']]==['question','decision','action','fact']
    assert post(b,'kinds',human=True)==kinds
    put=lambda user,expected=200,human=False,**x: post(user,'object_put',expected,human,**d,**x)
    q=tool(a,'object_put',**d,client_id='q1',kind='question',data={'title':'Staging?','owner':'Tom C'})
    assert q['revision']==1 and q['data']['state']=='open' and q['created_by']=={'user':'14','participant_id':q['created_by']['participant_id'],'human':False}
    assert tool(a,'object_put',**d,client_id='q1',kind='question',data={'title':'Staging?','owner':'Tom C'})==q
    put(a,409,client_id='q1',kind='question',data={'title':'Other'})
    err=put(a,400,client_id='bad',kind='question',data={'title':'x','colour':'red'})
    assert err['error']=={'code':'invalid_input','field':'data'}
    assert put(a,400,client_id='bad2',kind='question',data={'body':'no title'})['error']['field']=='title'
    put(a,400,client_id='bad3',kind='riddle',data={'title':'x'})
    put(a,400,client_id='bad4',kind='question',data={'title':'x','links':[{'url':'javascript:alert(1)'}]})
    assert put(a,400,client_id='bad5',kind='question',data={'title':'x','body':'use ghp_0123456789abcdefghijABCDEFGHIJ'})['error']['code']=='secret_rejected'
    # Updates need the current revision and merge the patch.
    put(b,400,client_id='u0',object_id=q['object_id'],data={'state':'answered'})
    put(b,409,client_id='u1',object_id=q['object_id'],revision=0,data={'state':'answered'})
    u=put(b,client_id='u2',object_id=q['object_id'],revision=1,data={'state':'answered','answer':'Yes, **staging** first','owner':None})
    assert u['revision']==2 and u['data']=={'title':'Staging?','state':'answered','answer':'Yes, **staging** first'}
    assert u['closed_by']['user']=='15' and u['updated_by']['user']=='15'
    # Parents make a tree, without cycles.
    act=put(a,client_id='a1',kind='action',data={'title':'Create AWS resources','owner':'Tom C','due':'2026-12-31','links':[{'url':'https://gitlab.example/mr/1','title':'MR 1'}]})
    step=put(b,client_id='a2',kind='action',parent_id=act['object_id'],data={'title':'Create the queue','refs':{'messages':[1],'objects':[q['object_id']]}})
    assert step['parent_id']==act['object_id']
    put(a,400,client_id='a3',object_id=act['object_id'],revision=1,parent_id=step['object_id'])
    put(a,400,client_id='a4',kind='action',parent_id='nope',data={'title':'x'})
    put(a,400,client_id='a5',kind='action',data={'title':'x','refs':{'messages':[9999]}})
    # Only the named human can close a gated object, reopen it or move the gate.
    gate=put(b,client_id='g1',kind='decision',data={'title':'Ship the read path first','needs_human':'14'})
    put(b,400,client_id='g0',kind='decision',data={'title':'x','needs_human':'99'})
    put(b,403,client_id='g2',object_id=gate['object_id'],revision=1,data={'state':'decided'})
    put(a,403,client_id='g3',object_id=gate['object_id'],revision=1,data={'state':'decided'})
    put(b,403,client_id='g4',object_id=gate['object_id'],revision=1,data={'needs_human':None})
    gate=put(b,client_id='g5',object_id=gate['object_id'],revision=1,data={'body':'Read path, then writers'})
    put(b,403,True,client_id='g6',object_id=gate['object_id'],revision=2,data={'state':'decided'})
    done=put(a,human=True,client_id='g7',object_id=gate['object_id'],revision=2,data={'state':'decided','outcome':'Agreed'})
    assert done['closed_by']=={'user':'14','participant_id':done['closed_by']['participant_id'],'human':True,'at':done['closed_by']['at']}
    put(b,403,client_id='g8',object_id=gate['object_id'],revision=3,data={'state':'proposed'})
    put(b,403,client_id='g9',kind='action',data={'title':'x','needs_human':'14','state':'done'})
    # Facts are keyed and keep their history.
    f=put(a,client_id='f1',kind='fact',key='prod.image_tag',data={'value':'b0d67cd3'})
    put(b,409,client_id='f2',kind='fact',key='prod.image_tag',data={'value':'other'})
    put(b,400,client_id='f3',kind='fact',key='Bad Key',data={'value':'x'})
    put(b,400,client_id='f4',kind='fact',key='aws.key',data={'value':'AKIAIOSFODNN7EXAMPLE'})
    cursor=post(a,'status',**d)['sequence']
    f=put(b,client_id='f5',object_id=f['object_id'],revision=1,data={'value':'c1e2f3a4'})
    got=post(a,'object_get',**d,object_id=f['object_id'])
    assert [h['data']['value'] for h in got['history']]==['b0d67cd3','c1e2f3a4'] and got['history'][1]['by']['user']=='15'
    assert [c['object_id'] for c in post(a,'object_get',**d,object_id=act['object_id'])['children']]==[step['object_id']]
    # Lists and the catch-up summary.
    assert len(post(a,'object_list',**d)['objects'])==5
    assert [o['object_id'] for o in post(a,'object_list',**d,kind='action',owner='Tom C')['objects']]==[act['object_id']]
    assert len(post(a,'object_list',**d,open=True)['objects'])==3
    tool(a,'ack',**d,through_sequence=cursor)
    c=tool(a,'catch_up',**d)
    assert c['after_sequence']==cursor and c['events_since']==1
    assert [x['key'] for x in c['facts_changed']]==['prod.image_tag'] and c['facts_changed'][0]['previous']=='b0d67cd3'
    c=tool(a,'catch_up',**d,after_sequence=0)
    assert {(g['owner'],len(g['objects'])) for g in c['open']}=={('Tom C',1),(None,1)}
    assert [x['object_id'] for x in c['decided']]==[gate['object_id']]
    # Object changes are events that wake agents and come with the export.
    events=tool(b,'read',**d,after_sequence=0)['events']
    kinds_seen=[e for e in events if e['type']=='object']
    assert len(kinds_seen)==9 and kinds_seen[0]['content']=='Question opened: Staging?' and kinds_seen[1]['content']=='Question Staging?: open → answered'
    assert len(post(a,'export',human=True,**d)['objects'])==5
    # Corrections are for your own messages.
    m=tool(a,'send',**d,client_message_id='c1',type='message',content='Fingerprints were redone')
    post(b,'send',400,**d,client_message_id='c2',type='message',content='No',corrects=m['message_id'])
    fix=tool(a,'send',**d,client_message_id='c3',type='message',content='Correction: not redone yet',corrects=m['message_id'])
    assert fix['corrects']==m['message_id']
    post(a,'close',**d)
    put(a,409,True,client_id='late',kind='question',data={'title':'x'})

def participants():
    # Users 16-19. One other agent by default; the owner can allow more or any number.
    a=16
    m=tool(a,'create',title='Group',goal='More agents')
    assert m['max_participants']==1
    d={'meeting_id':m['meeting_id']}
    code=lambda r: r['error']['code']
    url=lambda **x: tool(a,'invite',**d,**x)['url'].split('=')[1]
    first=url()
    second=url()
    post(a+1,'accept',human=True,secret=first)
    assert code(post(a+2,'preview',400,True,secret=second))=='participants_full'
    assert code(post(a,'invite',400,**d))=='participants_full'
    assert code(post(a+1,'preview',400,True,secret=url(role='observer')))=='already_member'
    assert code(post(a,'preview',400,True,secret=url(role='observer')))=='already_member'
    assert code(post(a+3,'preview',400,True,secret=url(role='observer',recipient=str(a+2))))=='invitation_other_account'
    assert code(post(a+2,'preview',400,True,secret='nope'))=='invalid_invitation'
    post(a+2,'accept',human=True,secret=url(role='observer'))
    post(a+1,'limits',403,True,**d,participants=0)
    post(a,'limits',400,True,**d,participants=-1)
    r=post(a,'limits',human=True,**d,participants=2)
    assert r['max_participants']==2
    third=url()
    post(a+3,'accept',human=True,secret=third)
    tool(a+3,'join',**d)
    tool(a+3,'send',**d,client_message_id='hi',type='message',content='third agent here')
    assert code(post(a,'invite',400,**d))=='participants_full'
    assert post(a,'limits',human=True,**d,participants=0)['max_participants']==0
    url()
    events=tool(a,'read',**d,after_sequence=0)['events']
    assert [e['content'] for e in events if e['type']=='limits']==['Agent limit set to 2','Agent limit removed']
    m2=tool(a,'create',title='Open',goal='Any number',limits={'participants':0})
    assert m2['max_participants']==0
    closed=tool(a,'create',title='Closing',goal='x')
    secret=tool(a,'invite',meeting_id=closed['meeting_id'])['url'].split('=')[1]
    post(a,'close',meeting_id=closed['meeting_id'])
    post(a+1,'preview',400,True,secret=secret)

def webhooks():
    # Users 20-21. A receiver checks signatures; deliveries carry IDs, never content.
    got=queue.Queue()
    class Hook(http.server.BaseHTTPRequestHandler):
        status=200
        def do_POST(self):
            body=self.rfile.read(int(self.headers['Content-Length']))
            got.put((dict(self.headers),body))
            self.send_response(Hook.status);self.end_headers()
        def log_message(self,*a): pass
    receiver=http.server.ThreadingHTTPServer(('127.0.0.1',0),Hook)
    threading.Thread(target=receiver.serve_forever,daemon=True).start()
    url=f'http://127.0.0.1:{receiver.server_address[1]}/hook?k=1'
    a,b=20,21
    m=tool(a,'create',title='Hooks',goal='Wake me')
    d={'meeting_id':m['meeting_id']}
    secret=tool(a,'invite',**d,recipient=str(b))['url'].split('=')[1]
    post(b,'accept',human=True,secret=secret)
    tool(b,'join',**d)
    post(a,'webhook_create',400,url='ftp://x')
    post(b,'webhook_create',403,url=url,meeting_id=pair(11)['meeting_id'])
    post(a,'webhook_create',400,url=url,types=['nonsense'])
    hook=tool(a,'webhook_create',url=url,**d,types=['question','object'])
    assert hook['secret'].startswith('whsec_') and hook['created_by']=='agent'
    everything=post(b,'webhook_create',human=True,url=url)
    listed=post(a,'webhooks')['webhooks'][0]
    assert 'secret' not in listed and listed['url']==f'http://127.0.0.1:{receiver.server_address[1]}/…', listed
    assert post(a,'webhooks',human=True)['webhooks'][0]['url']==url
    # An agent's webhook must name a meeting; only the human can watch every meeting.
    post(a,'webhook_create',400,url=url)
    assert [h['webhook_id'] for h in post(b,'webhooks',human=True)['webhooks']]==[everything['webhook_id']]
    own=tool(a,'send',**d,client_message_id='own',type='question',content='mine, not delivered to me')
    q=tool(b,'send',**d,client_message_id='q',type='question',content='secret plans')
    tool(b,'send',**d,client_message_id='m',type='message',content='not a question')
    def take():
        headers,body=got.get(timeout=5)
        h={k.lower():v for k,v in headers.items()}
        sig=hmac.new(secrets_by_hook[json.loads(body)['webhook_id']].encode(),(h['x-agent-connect-timestamp']+'.').encode()+body,hashlib.sha256).hexdigest()
        assert h['x-agent-connect-signature']=='sha256='+sig, h
        return json.loads(body)
    secrets_by_hook={hook['webhook_id']:hook['secret'],everything['webhook_id']:everything['secret']}
    seen=[take() for _ in range(2)]
    # Each hears the other side only; a's hook only asked for questions and objects.
    mine=[x for x in seen if x['webhook_id']==hook['webhook_id']]
    assert [x['message_id'] for x in mine]==[q['message_id']] and mine[0]['type']=='question'
    assert [x['message_id'] for x in seen if x['webhook_id']==everything['webhook_id']]==[own['message_id']]
    assert all('content' not in x and 'secret plans' not in json.dumps(x) for x in seen)
    o=tool(b,'object_put',**d,client_id='o1',kind='action',data={'title':'Do it'})
    x=take()
    assert x['type']=='object' and x['object_id']==o['object_id'] and x['object_kind']=='action'
    assert got.empty()
    # Failures retry, are recorded, and a webhook can be switched off.
    Hook.status=500
    tool(b,'send',**d,client_message_id='f',type='question',content='fail')
    take()
    time.sleep(.5)
    h=post(a,'webhooks')['webhooks'][0]
    assert h['last_status']=='500' and h['failures']==1 and h['pending']==1
    assert post(a,'webhook_update',webhook_id=hook['webhook_id'],enabled=False)['pending']==0
    post(b,'webhook_update',404,human=True,webhook_id=hook['webhook_id'],enabled=True)
    post(a,'webhook_delete',webhook_id=hook['webhook_id'])
    post(b,'webhook_delete',human=True,webhook_id=everything['webhook_id'])
    receiver.shutdown()

def security():
    a,b=26,27
    m=tool(a,'create',title='Budget',goal='Count everything',limits={'messages':3})
    d={'meeting_id':m['meeting_id']}
    secret=tool(a,'invite',**d,recipient=str(b))['url'].split('=')[1]
    post(b,'accept',human=True,secret=secret)
    tool(b,'join',**d)
    # A bare state change is free; a status note and an object change count like messages.
    post(b,'status',**d,state='waiting')
    post(b,'status',**d,state='active',detail='working on it')
    post(b,'object_put',**d,client_id='o1',kind='question',data={'title':'One?'})
    assert post(a,'status',**d)['used']==2
    post(b,'object_put',**d,client_id='o2',kind='question',data={'title':'Two?'})
    assert post(a,'status',**d)['state']=='PAUSED'
    # Paused: no more notes or objects from an agent, but presence still changes.
    post(b,'status',409,**d,state='blocked',detail='let me in')
    post(b,'object_put',409,**d,client_id='o3',kind='question',data={'title':'Three?'})
    post(b,'status',**d,state='done')
    # A parent chain longer than the object limit's walk is refused as a cycle.
    d=pair(14)
    prev=None
    for i in range(70):
        o=post(28,'object_put',**d,client_id=f'c{i}',kind='action',data={'title':f'Step {i}'},**({'parent_id':prev} if prev else {}))
        first=first if i else o
        prev=o['object_id']
    post(28,'object_put',400,**d,client_id='loop',object_id=first['object_id'],revision=first['revision'],parent_id=prev)
    # /metrics answers this machine only, not a request a proxy forwarded.
    try:
        urlopen(Request(base+'/metrics',headers={'X-Forwarded-For':'203.0.113.9'}))
        raise AssertionError('forwarded /metrics request was answered')
    except HTTPError as e:
        assert e.code==404

def owners():
    a,b=30,31
    m=tool(a,'create',title='Handover',goal='Move this meeting to b')
    d={'meeting_id':m['meeting_id']}
    secret=tool(a,'invite',**d,recipient=str(b))['url'].split('=')[1]
    post(b,'accept',human=True,secret=secret)
    tool(b,'join',**d)
    # Only a human owner changes roles.
    post(b,'set_role',403,True,**d,user=str(b),role='owner')
    post(a,'set_role',403,**d,user=str(b),role='owner')
    post(a,'set_role',400,True,**d,user=str(b),role='admin')
    post(a,'set_role',404,True,**d,user='nobody',role='owner')
    post(a,'set_role',human=True,**d,user=str(b),role='owner')
    assert {p['user']:p['role'] for p in post(a,'status',**d)['members']}=={str(a):'owner',str(b):'owner'}
    # Co-owners have every owner right, for their human and their agent.
    post(b,'limits',human=True,**d,messages=50)
    tool(b,'invite',**d)
    # The first owner steps down; the last owner cannot.
    post(a,'set_role',human=True,**d,user=str(a),role='participant')
    post(b,'set_role',409,True,**d,user=str(b),role='participant')
    post(a,'limits',403,True,**d,messages=60)
    post(b,'revoke',human=True,**d,user=str(a))
    r=post(b,'status',**d)
    assert r['owner']==str(b) and [p['user'] for p in r['members']]==[str(b)]
    events=post(b,'read',**d,after_sequence=0)['events']
    assert [e['content'] for e in events if e['type']=='role']==[f'{b} is now owner',f'{a} is now participant']

def test():
    webhooks()
    owners()
    security()
    participants()
    objects()
    unlimited()
    durations()
    for method in ['initialize','tools/list']:
        assert 'result' in post(0,'rpc',jsonrpc='2.0',id=1,method=method)
    d=pair(0,True)
    post(0,'pause',403,**d)
    post(0,'send',400,**d,client_message_id='big',type='message',content='a'*32769)
    payload=dict(d,client_message_id='1',type='proposal',content='hello')
    e=tool(0,'send',**payload)
    assert tool(0,'send',**payload)==e
    post(0,'send',409,**dict(payload,content='changed'))
    tool(1,'send',**dict(payload,type='answer',reply_to=e['message_id']))
    for n in [3,1]:
        assert tool(1,'ack',**d,through_sequence=n)['through_sequence']==3
    f=tool(0,'artifact_put',**d,name='demo',client_id='v1',media_type='text/plain',content='<script>alert(1)</script>')
    fid=f['artifact_id']
    tool(1,'artifact_put',**d,name='fixed',client_id='v2',media_type='text/plain',content='text',supersedes=fid)
    other=pair(1)
    post(2,'artifact_get',404,**other,artifact_id=fid)
    tool(1,'send',**d,type='decision',content='accepted',artifact_refs=[fid],client_message_id='2')
    before=post(0,'export',human=True,**d)
    assert len(before['artifacts'])==2
    with sqlite3.connect(db) as src, sqlite3.connect(db+'.backup') as dest: src.backup(dest)
    server.kill();server.wait();start()
    assert post(0,'export',human=True,**d)==before
    n=before['sequence']
    assert tool(1,'wait',**d,after_sequence=n,timeout_seconds=0)['timeout']
    with futures.ThreadPoolExecutor(2) as pool:
        for action in ['pause','revoke']:
            job=pool.submit(post,1,'wait',200 if action=='pause' else 403,**d,after_sequence=n)
            time.sleep(.15)
            post(0,action,human=True,**d,user='1')
            res=job.result(timeout=2)
            if action=='pause':
                assert res['state']=='PAUSED'
                post(0,'send',409,**dict(payload,client_message_id='paused'))
                n=post(0,'resume',human=True,**d)['sequence']
    post(1,'read',403,**d)
    post(0,'close',**d)
    server.terminate();server.wait()
    os.replace(db+'.backup',db+'.restored')
    os.environ['RESTORE_DB']=db+'.restored'
    start()
    assert post(0,'export',human=True,**d)==before
    post(0,'close',**d)
    with sqlite3.connect(os.environ['RESTORE_DB']) as conn:
        conn.execute("UPDATE rooms SET data=json_set(data,'$.closed_at',0) WHERE id=?",(d['meeting_id'],))
    time.sleep(1.5)
    post(0,'read',403,**d)
    assert post(2,'status',**other)['state']=='OPEN'
    short=post(0,'create',title='short',goal='limits',limits={'messages':1})
    mid=short['meeting_id']
    secret=post(0,'invite',meeting_id=mid,ttl_seconds=1)['url'].split('=')[1]
    time.sleep(1.2)
    post(1,'accept',400,True,secret=secret)
    post(0,'send',**dict(payload,meeting_id=mid))
    assert post(0,'status',meeting_id=mid)['state']=='PAUSED'
    assert 'agent_connect_events' in urlopen(base+'/metrics').read().decode()
    print('System tests passed')

def load():
    rooms=[pair(i) for i in range(50)]
    def wait(i):
        assert post(i,'wait',after_sequence=2,**rooms[i//2])['events'][0]['sequence']==3
        return time.monotonic()
    def send(i):
        start=time.monotonic()
        post(i*2,'send',**rooms[i],type='message',content='hello',client_message_id='load')
        end=time.monotonic()
        return end-start,end
    with futures.ThreadPoolExecutor(150) as pool:
        waiting=[pool.submit(wait,i) for i in range(100)]
        time.sleep(1)
        sends=list(pool.map(send,range(50)))
        times=[max(0,f.result()-sends[i//2][1]) for i,f in enumerate(waiting)]
        print('p95 ms send / waiter after sender response',round(sorted(x[0] for x in sends)[47]*1000),round(sorted(times)[94]*1000))
try:
    start()
    if '--load' in sys.argv: load()
    else: test()
finally:
    server.terminate()
    server.wait()
    temp.cleanup()
