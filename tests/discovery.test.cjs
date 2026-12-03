const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {JSDOM,VirtualConsole}=require('jsdom');
const calls=[],errors=[];let job=0,failApp='b',deferStart=null;
let library={favorites:[],links:[],notifications:[],backgroundEnabled:false};
const vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e));
const dom=new JSDOM(fs.readFileSync(path.join(__dirname,'../web/index.html'),'utf8'),{url:'https://example.test/',runScripts:'dangerously',pretendToBeVisual:true,virtualConsole:vc,beforeParse(w){w.TextDecoder=TextDecoder;w.Response=Response;w.__OSS_DESKTOP__=true;w.HTMLDialogElement.prototype.showModal=function(){this.open=true};w.HTMLDialogElement.prototype.close=function(){this.open=false;this.dispatchEvent(new w.Event('close'))};w.ossDesktop={invoke:async(cmd,args)=>{calls.push([cmd,args===undefined?args:JSON.parse(JSON.stringify(args))]);if(cmd==='bootstrap')return {tokens:{},prefs:{helpSeen:true},firstRun:false};if(cmd==='library_get')return library;if(cmd==='discovery_start'){const id=String(++job);if(deferStart)await deferStart;return {jobId:id};}if(cmd==='link_save'){if(args.appId===failApp)throw Error('application removed');library.links.push({appId:args.appId,name:args.appId,repo:args.repo,installedVersion:args.installedVersion});return library;}if(cmd==='request')return {status:200,headers:{},body:'{"items":[],"total_count":0}'};return null;}};}});
const wait=()=>new Promise(r=>setTimeout(r,25));
const repo=full=>({platform:'github',full});
const row=(id,score=100,version='1.0')=>({app:{id,name:'App '+id,version,publisher:'Publisher'},candidates:[{repo:repo('owner/'+id),score,reasons:['安装主页'],evidence:['homepage'],verified:score>=90,checkedAt:100}],selectedRepo:score>=90?repo('owner/'+id):null,requiresConfirmation:true});
(async()=>{const w=dom.window,d=w.document;const event=(jobId,apps,extra={})=>w.dispatchEvent(new w.CustomEvent('oss-discovery-progress',{detail:{jobId,completed:apps.length,total:apps.length,apps,errors:[],done:true,...extra}}));try{
await wait();d.querySelector('#updatesBtn').click();await wait();
assert(d.querySelector('#allowNameSearch'),'explicit network consent control');assert.equal(d.querySelector('#allowNameSearch').checked,false);
d.querySelector('#scanApps').click();await wait();assert.deepEqual(calls.find(([c])=>c==='discovery_start')[1],{allowNameSearch:false});
event('old',[row('stale')]);assert.equal(d.querySelectorAll('[data-discovery-app]').length,0);
event('1',[row('a'),row('b'),row('low',50),row('empty',100,''),{app:{id:'manual',name:'Unknown game',version:''},candidates:[],selectedRepo:null,requiresConfirmation:true}],{errors:[{appId:'manual',error:'HTTP 429'}]});
assert.equal(d.querySelectorAll('[data-discovery-app]').length,5);assert.equal(d.querySelector('#installedApps'),null,'no inventory dropdown');
assert.equal(calls.filter(([c])=>c==='link_save'||c==='updates_check').length,0);assert(!calls.some(([c,a])=>c==='request'&&/releases/.test(a.path)));
assert.match(d.querySelector('#discoveryErrors').textContent,/429/);assert.equal(d.querySelector('#discoveryUnmatched').open,false);
assert(d.querySelector('[data-discovery-app="empty"] [data-confirm]').disabled);assert(d.querySelector('[data-discovery-app="low"] [data-confirm]').disabled);
d.querySelector('#confirmDiscovery').click();await wait();await wait();assert.deepEqual(calls.filter(([c])=>c==='link_save').map(([,a])=>a.appId),['a','b']);assert.equal(d.querySelector('[data-discovery-app="a"]'),null);assert.match(d.querySelector('[data-discovery-app="b"]').textContent,/application removed/);
// Duplicate progress cannot resurrect saved rows or overwrite edits.
event('1',[row('a'),row('b')]);assert.equal(d.querySelector('[data-discovery-app="a"]'),null);
failApp=null;d.querySelector('[data-discovery-app="b"] [data-confirm]').click();await wait();assert.equal(d.querySelector('[data-discovery-app="b"]'),null);
const manual=d.querySelector('[data-discovery-app="manual"]');const url=manual.querySelector('[data-manual-repo]'),version=manual.querySelector('[data-version]');url.value='https://github.com/manual/project';url.dispatchEvent(new w.Event('input'));assert(manual.querySelector('[data-confirm]').disabled);version.value='2.0';version.dispatchEvent(new w.Event('input'));assert(!manual.querySelector('[data-confirm]').disabled);manual.querySelector('[data-confirm]').click();await wait();assert.equal(calls.filter(([c])=>c==='link_save').at(-1)[1].repo.full,'manual/project');
// Low confidence requires an explicit choice; never trust incoming preselection.
d.querySelector('[data-discovery-app="low"] input[type=radio]').click();assert(!d.querySelector('[data-discovery-app="low"] [data-confirm]').disabled);
d.querySelector('#allowNameSearch').checked=true;d.querySelector('#scanApps').click();await wait();assert.equal(calls.filter(([c])=>c==='discovery_start').at(-1)[1].allowNameSearch,true);
event('1',[row('late')]);assert.equal(d.querySelector('[data-discovery-app="late"]'),null);
event('2',[row('partial')],{done:false,total:3});d.querySelector('#cancelDiscovery').click();await wait();assert.deepEqual(calls.filter(([c])=>c==='discovery_cancel').at(-1)[1],{jobId:'2'});event('2',[row('cancelled')]);assert.equal(d.querySelector('[data-discovery-app="cancelled"]'),null);assert(d.querySelector('[data-discovery-app="partial"]'));
// Progress can race the start reply; retain only the matching job's events.
let release;deferStart=new Promise(r=>release=r);d.querySelector('#scanApps').click();event('3',[row('early')]);release();await wait();deferStart=null;assert(d.querySelector('[data-discovery-app="early"]'));
// Tie and >3 candidates are defended at the UI boundary too.
d.querySelector('#scanApps').click();await wait();const tied=row('tie');tied.candidates=[0,1,2,3].map(i=>({...row('t'+i).candidates[0],score:100}));tied.selectedRepo=tied.candidates[0].repo;event('4',[tied]);assert.equal(d.querySelectorAll('[data-discovery-app="tie"] input[type=radio]').length,3);assert(d.querySelector('[data-discovery-app="tie"] [data-confirm]').disabled);
assert.deepEqual(errors,[]);console.log('PASS discovery consent, job races/cancel, candidates, manual version, no implicit writes/releases, partial bulk failure');
}finally{w.close();}})().catch(e=>{console.error(e);process.exitCode=1});
