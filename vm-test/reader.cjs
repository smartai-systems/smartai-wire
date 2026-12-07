const {spawn,execFileSync}=require('node:child_process');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http');
const {once}=require('node:events');
const assert=require('node:assert/strict');
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const root=process.env.RUNNER_TEMP,exe=process.env.WIRE_EXE;
assert.equal(process.env.RUNNER_ENVIRONMENT,'github-hosted');
assert.equal(process.env.GITHUB_ACTIONS,'true');
const library=path.join(root,'wire-clean-profile');
assert.ok(!fs.existsSync(library));
let app,ws,fixture,restoreNetwork=false;let seq=0;const pending=new Map();
async function until(fn,label,ms=60000){const limit=Date.now()+ms;let last;
  while(Date.now()<limit){try{const value=await fn();if(value)return value}catch(e){last=e}await sleep(250)}
  throw Error('Timed out: '+label+(last?' ('+last.message+')':''))}
function rpc(method,params={}){const id=++seq;return new Promise((resolve,reject)=>{pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}))})}
async function evaluate(expression){const r=await rpc('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
  if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value}
function invoke(command,args={}){return evaluate('window.__TAURI_INTERNALS__.invoke('+JSON.stringify(command)+','+JSON.stringify(args)+')')}
async function click(selector,text){const expr='Array.from(document.querySelectorAll('+JSON.stringify(selector)+')).find(n=>n.textContent.trim()==='+JSON.stringify(text)+' && !n.disabled)';
  await until(()=>evaluate('!!('+expr+')'),text);await evaluate('('+expr+').click()')}
function ps(code){return execFileSync('powershell.exe',['-NoProfile','-Command',"$ErrorActionPreference='Stop';"+code],{encoding:'utf8',timeout:45000})}
async function start(lap){
  const port=19200+lap;
  app=spawn(exe,['--library-dir',library],{stdio:'ignore',env:{...process.env,WEBVIEW2_USER_DATA_FOLDER:path.join(root,'webview-'+lap),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port}});
  const tab=await until(async()=>{if(app.exitCode!==null)throw Error('Wire quit '+app.exitCode);
    return (await(await fetch('http://127.0.0.1:'+port+'/json/list')).json()).find(t=>t.type==='page'&&t.url.includes('tauri.localhost'))},'installed Wire window');
  ws=new WebSocket(tab.webSocketDebuggerUrl);await new Promise((ok,fail)=>{ws.onopen=ok;ws.onerror=fail});
  ws.onmessage=e=>{const m=JSON.parse(e.data);if(!pending.has(m.id))return;const p=pending.get(m.id);pending.delete(m.id);if(m.error)p.reject(Error(m.error.message));else p.resolve(m.result)};
  await until(()=>evaluate("!!document.querySelector('.sideRow')"),'reader controls');
}
async function stop(){if(ws){ws.close();ws=null}if(app&&app.exitCode===null){try{ps('(Get-Process -Id '+app.pid+').CloseMainWindow() | Out-Null')}catch{};await until(()=>app.exitCode!==null,'Wire exits',10000).catch(()=>app.kill())}app=null}
(async()=>{try{
  await start(1);assert.equal((await invoke('library')).feeds.length,0);
  console.log('PASS Installed Wire launched with a fresh library.');
  await click('button','Feed library');await until(()=>evaluate("!!document.querySelector('.catalogSearch input')"),'feed catalog');
  await evaluate("(()=>{const e=document.querySelector('.catalogSearch input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,'Go Blog');e.dispatchEvent(new Event('input',{bubbles:true}))})()");
  await until(()=>evaluate("!!document.querySelector('button[aria-label=\"Subscribe to Go Blog\"]')"),'Go Blog subscription button');
  await evaluate("document.querySelector('button[aria-label=\"Subscribe to Go Blog\"]').click()");
  const go=await until(async()=>(await invoke('library')).feeds.find(f=>f.url==='https://go.dev/blog/feed.atom'),'catalog subscription');
  await until(async()=>(await invoke('list_stories',{view:'all',feed:go.id,search:'',offset:0})).stories.length,'download from Go Blog');
  console.log('PASS Subscribed to public Go Blog using the catalog button and downloaded its stories.');
  fixture=http.createServer((req,res)=>{res.setHeader('Content-Type','application/rss+xml');res.end('<rss version="2.0"><channel><title>Field notes</title><link>https://example.org/</link><description>Test fixture</description><item><guid isPermaLink="false">mars</guid><title>Rust dust diary</title><description>A rover collected Martian soil samples and surveyed the atmosphere of the red planet.</description></item><item><guid isPermaLink="false">music</guid><title>Evening rehearsal</title><description>Opera singers prepared an aria for the orchestra.</description></item></channel></rss>')});fixture.listen(0,'127.0.0.1');await once(fixture,'listening');
  const xml='<opml version="2.0"><body><outline text="Field notes" type="rss" xmlUrl="http://127.0.0.1:'+fixture.address().port+'/feed"/></body></opml>';
  await evaluate("(()=>{const input=document.querySelector('input[type=file]'),dt=new DataTransfer();dt.items.add(new File(["+JSON.stringify(xml)+"],'test.opml',{type:'text/xml'}));input.files=dt.files;input.dispatchEvent(new Event('change',{bubbles:true}))})()");
  await until(()=>evaluate("Array.from(document.querySelectorAll('.storyCard')).some(n=>n.textContent.includes('Rust dust diary'))"),'fixture story');
  await evaluate("Array.from(document.querySelectorAll('.storyCard')).find(n=>n.textContent.includes('Rust dust diary')).click()");
  await click('button','Save story');await until(async()=>(await invoke('library')).saved===1,'saved flag');await stop();fixture.closeAllConnections();await new Promise(r=>fixture.close(r));fixture=null;
  // These commands run exclusively on the disposable hosted VM. Reconnect in finally.
  restoreNetwork=true;
  console.log(ps("$n=@(Get-NetAdapter | Where-Object Status -eq Up);if(!$n.Count){throw 'No active adapters before disconnect'};$n.Name | ConvertTo-Json -AsArray | Out-File (Join-Path $env:RUNNER_TEMP 'wire-nics.json');foreach($a in $n){Disable-NetAdapter -Name $a.Name -Confirm:$false};if(@(Get-NetAdapter | Where-Object Status -eq Up).Count){throw 'Guest still has an active adapter'};'PASS No active guest network adapters before offline relaunch.'".replace(' | ConvertTo-Json -AsArray',' | ConvertTo-Json')));
  await start(2);await click('button','Semantic search');
  await click('button','Downloaded stories');await evaluate("(()=>{const e=document.querySelector('.meaningForm input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,'exploring distant planets');e.dispatchEvent(new Event('input',{bubbles:true}))})()");
  await click('.meaningForm button','Search');await until(()=>evaluate("document.querySelector('.meaningHit strong')?.textContent==='Rust dust diary'"),'offline semantic search top hit');
  await evaluate("document.querySelector('.meaningHit').click()");await until(()=>evaluate("document.querySelector('.article h2')?.textContent==='Rust dust diary' && !!document.querySelector('.article [aria-pressed=true]') && document.querySelector('.prose')?.textContent.includes('Martian soil')"),'saved article and cached text');
  assert.equal(ps("(@(Get-NetAdapter | Where-Object Status -eq Up)).Count").trim(),'0');
  console.log('PASS With all guest adapters disabled, relaunched Wire, searched for "exploring distant planets", opened the top result "Rust dust diary", and verified its saved flag and cached text.');
}finally{
  if(restoreNetwork){console.log(ps("$f=Join-Path $env:RUNNER_TEMP 'wire-nics.json';if(Test-Path $f){foreach($n in @((Get-Content $f -Raw|ConvertFrom-Json))){Enable-NetAdapter -Name $n -Confirm:$false}};'Guest adapters re-enabled.'"))}
  await stop();if(fixture){fixture.closeAllConnections();fixture.close()}
}})().catch(e=>{console.error(e);process.exitCode=1});
