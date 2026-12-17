"""Run with python3 tests/system.py /path/to/agent-connect [--load]. Uses disposable data."""
import concurrent.futures as futures
import hashlib, json, os, secrets, socket, sqlite3, subprocess, sys, tempfile, time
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
    server=subprocess.Popen([binary,'serve'],env=dict(os.environ,LISTEN=base[7:],PUBLIC_URL=base,DATABASE=os.getenv('RESTORE_DB',db),TOKEN_FILE=accounts,ISSUER=''))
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

def test():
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
