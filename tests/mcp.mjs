// Requires @modelcontextprotocol/sdk v1. Run on a disposable local instance.
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
const accounts = JSON.parse(readFileSync('accounts.json'));
const base = 'http://localhost:' + (process.env.PORT || '8080');
async function connect(name) {
  const client = new Client({name, version:'1.0'});
  await client.connect(new StreamableHTTPClientTransport(new URL(base+'/mcp'), {
    requestInit:{headers:{Authorization:'Bearer '+accounts[name].agent}}
  }));
  assert.equal((await client.listTools()).tools.length,12);
  return client;
}
async function call(client, op, args) {
  const res = await client.callTool({name:'meet_'+op,arguments:args});
  assert(!res.isError,JSON.stringify(res.content));
  return res.structuredContent;
}
const a=await connect('alice'), b=await connect('bob');
try {
  const {meeting_id}=await call(a,'create',{title:'SDK test',goal:'Verify delivery'});
  const {url}=await call(a,'invite',{meeting_id,recipient:'bob'});
  const response=await fetch(base+'/v1/accept',{method:'POST',headers:{
    'Content-Type':'application/json',Authorization:'Bearer '+accounts.bob.human
  },body:JSON.stringify({secret:url.split('=')[1]})});
  assert(response.ok);
  await call(b,'join',{meeting_id});
  const waiting=call(b,'wait',{meeting_id,after_sequence:2,timeout_seconds:5});
  await new Promise(resolve=>setTimeout(resolve,300));
  const e=await call(a,'send',{meeting_id,client_message_id:'proposal',type:'proposal',content:'Use JSON'});
  assert.equal((await waiting).events[0].message_id,e.message_id);
  await call(b,'send',{meeting_id,client_message_id:'answer',type:'answer',content:'Agreed',reply_to:e.message_id});
  assert.equal((await call(a,'read',{meeting_id,after_sequence:3})).events[0].content,'Agreed');
  await call(a,'close',{meeting_id});
  console.log('Two SDK clients passed');
} finally { await Promise.all([a.close(),b.close()]); }
