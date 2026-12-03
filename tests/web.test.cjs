const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const {JSDOM,VirtualConsole}=require('jsdom');
const html=fs.readFileSync(path.join(__dirname,'../web/index.html'),'utf8');
const scripts=[...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map(m=>m[1]);
for(const script of scripts)new vm.Script(script);
let checks=0;
function check(name,fn){fn();checks++;console.log('PASS',name);}
const calls=[],errors=[];
const vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
let dom=new JSDOM(html,{url:'https://oss.localhost/index.html',runScripts:'dangerously',virtualConsole:vc,beforeParse(w){
  w.Response=Response;w.TextDecoder=TextDecoder;w.__OSS_DESKTOP__=true;
  w.ossDesktop={invoke:async(command,args)=>{
    calls.push({command,args});
    if(command==='bootstrap')return {tokens:{github:true,gitee:false},prefs:{keyword:'rust',stars:'',pushed:'',helpSeen:true},firstRun:false};
    if(command==='save_prefs')return null;
    if(command==='save_tokens')return {github:!!args.github,gitee:false};
    if(command==='request')return {status:200,headers:{},body:JSON.stringify({items:[],total_count:0})};
    if(command==='open_external'||command==='open_browser')return null;
    throw new Error('Unexpected '+command);
  }};
  w.fetch=()=>{throw new Error('Desktop must not call fetch');};
}});
(async()=>{
  await new Promise(r=>setTimeout(r,80));
  const w=dom.window;
  check('scripts parse and desktop initializes',()=>assert.deepEqual(errors,[]));
  check('desktop requests use native bridge',()=>assert(calls.some(x=>x.command==='request' && x.args.platform==='github')));
  check('no desktop tokens enter localStorage',()=>assert.equal(w.localStorage.length,0));
  check('saved token never populates password field',()=>{assert.equal(w.document.querySelector('#tokenGh').value,'');assert.match(w.document.querySelector('#tokenGh').placeholder,/已加密/);});
  check('token dialog owns fields and compact action groups',()=>{
    const dialog=w.document.querySelector('#tokenDialog');assert(dialog);assert.equal(dialog.tagName,'DIALOG');
    for(const suffix of ['Gh','Gt']){const input=w.document.querySelector('#token'+suffix);assert(dialog.contains(input));const group=w.document.querySelector('#tokenActions'+suffix);assert.equal(group.querySelectorAll('button').length,3);assert.equal(input.parentElement,group.parentElement);assert.equal(input.parentElement.querySelectorAll('input').length,1);}
    assert.equal(dialog.querySelectorAll('[data-verify]').length,2);assert.equal(dialog.querySelectorAll('#doneTokens').length,1);
  });
  check('token opening and closing preserves focus and scroll state',()=>{
    const dialog=w.document.querySelector('#tokenDialog');
    // jsdom has no native modal implementation; exercise our event wiring with a shim.
    dialog.showModal=()=>dialog.setAttribute('open','');dialog.close=()=>{dialog.removeAttribute('open');dialog.dispatchEvent(new w.Event('close'));};
    const opener=w.document.querySelector('#tokenBtn');opener.focus();opener.click();assert(dialog.open);assert.equal(w.document.activeElement.id,'tokenGh');assert.equal(w.document.body.style.overflow,'hidden');w.document.querySelector('#doneTokens').click();assert(!dialog.open);assert.equal(w.document.activeElement,opener);assert.equal(w.document.body.style.overflow,'');
  });
  check('README height tracks long and shrinking content without inner scroll',()=>{
    const box=w.document.createElement('div');w.document.body.append(box);w.showReadme(box,'<p>test</p>');const frame=box.querySelector('iframe');assert.equal(frame.getAttribute('scrolling'),'no');assert.match(frame.srcdoc,/id="readmeContent"/);
    // jsdom does not lay out srcdoc: supply measured content for the resize event path.
    frame.contentDocument.body.innerHTML='<main id="readmeContent">test</main>';const content=frame.contentDocument.getElementById('readmeContent');let height=42000;content.getBoundingClientRect=()=>({height});frame.dispatchEvent(new w.Event('load'));assert.equal(frame.style.height,'42000px');height=320;w.dispatchEvent(new w.Event('resize'));assert.equal(frame.style.height,'320px');height=900;content.dispatchEvent(new w.Event('toggle'));assert.equal(frame.style.height,'900px');box.remove();
  });
  const pendingBox=w.document.createElement('div');w.document.querySelector('#dhBody').append(pendingBox);
  const createElement=w.document.createElement.bind(w.document);
  w.document.createElement=function(tag,...args){const el=createElement(tag,...args);if(tag==='iframe'){const add=el.addEventListener.bind(el);el.addEventListener=(type,...rest)=>{if(type!=='load')add(type,...rest);};}return el;};
  w.showReadme(pendingBox,'<p>Body before images</p>');w.document.createElement=createElement;
  const pendingFrame=pendingBox.querySelector('iframe');pendingFrame.contentDocument.body.innerHTML='<main id="readmeContent">Body before images</main>';
  pendingFrame.contentDocument.getElementById('readmeContent').getBoundingClientRect=()=>({height:1800});
  await new Promise(r=>setTimeout(r,180));
  check('README becomes visible without iframe load event',()=>assert.equal(pendingFrame.style.height,'1800px'));
  pendingBox.remove();
  check('offline Markdown includes tables and nested lists',()=>{const rendered=w.marked.parse('| A | B |\n|---|---|\n| 1 | 2 |\n\n- item\n  - nested\n');assert.match(rendered,/<table>/);assert.match(rendered,/<ul>/);});
  check('remove active and clobbering content',()=>{
    const safe=w.sanitizeHTML('<script>evil()</script><form id="go"><input name="ipc"></form><img src="javascript:evil()" onerror="evil()"><svg><a href="x">x</a></svg><p>keep</p>');
    const fixed=w.fixReadmeHTML(safe,'https://raw.githubusercontent.com/a/b/main/','https://github.com/a/b/blob/main/');
    assert(!/<script|<form|<svg|onerror|javascript:/i.test(fixed));assert.match(fixed,/<p>keep<\/p>/);
  });
  check('README relative resources use containing directory',()=>{
    const fixed=w.fixReadmeHTML(w.sanitizeHTML('<img src="../img/a.png"><a href="guide.md">guide</a>'),'https://raw.githubusercontent.com/a/b/main/docs/','https://github.com/a/b/blob/main/docs/');
    assert.match(fixed,/https:\/\/raw.githubusercontent.com\/a\/b\/main\/img\/a.png/);assert.match(fixed,/https:\/\/github.com\/a\/b\/blob\/main\/docs\/guide.md/);
  });
  check('dangerous link protocols removed',()=>{for(const url of ['javascript:alert(1)','data:text/html,x','file:///etc/passwd','https://user:pass@example.com']){const fixed=w.fixReadmeHTML(w.sanitizeHTML('<a href="'+url+'">link</a>'),'https://x.test/','https://x.test/');assert(!fixed.includes('href='));}});
  check('sandbox README never enables scripts',()=>{const box=w.document.createElement('div');w.document.body.append(box);w.showReadme(box,'<h1>Title</h1>');const f=box.querySelector('iframe');assert(!f.sandbox?.contains?.('allow-scripts'));assert(!f.getAttribute('sandbox').includes('allow-scripts'));assert.match(f.srcdoc,/default-src 'none'/);});
  check('external links go through host',()=>w.openExternal('https://github.com/a/b'));
  check('unsafe external link not forwarded',()=>{const n=calls.length;w.openExternal('javascript:alert(1)');assert.equal(calls.length,n);});
  check('per-platform repository deduplication',()=>{w.eval("state.items=[];addItems([{platform:'github',full:'a/b'},{platform:'github',full:'a/b'},{platform:'gitee',full:'a/b'}]);");assert.equal(w.eval('state.items.length'),2);});
  check('close invalidates pending preview',()=>{const before=w.eval('previewEpoch');w.closeDrawer();assert.equal(w.eval('previewEpoch'),before+1);});
  w.eval("desktopPrefs={q:'legacy query',lang:'Rust',stars:1234,days:90,pp:30,sort:'f'};loadState();");
  check('legacy native preferences migrate without losing thresholds',()=>{assert.equal(w.document.querySelector('#kw').value,'legacy query');assert.equal(w.document.querySelector('#lang').value,'Rust');assert.equal(w.document.querySelector('#stars').value,'>1233');assert.equal(w.document.querySelector('#sort').value,'forks');});
  check('Gitee search normalizes the current search API response',()=>{
    const item=w.normGitee({title:'HuLaSpark/HuLa',name:'HuLa',url:'https://gitee.com/HuLaSpark/HuLa',description:'chat',stars:1616,forks:638,last_push_at:'2026-11-24 13:22:06',owner:'HuLaSpark',path:'HuLa',languages:['Vue','TypeScript','Rust'],license:'Apache-2.0'});
    assert.equal(item.full,'HuLaSpark/HuLa');assert.equal(item.url,'https://gitee.com/HuLaSpark/HuLa');assert.equal(item.stars,1616);assert.equal(item.forks,638);assert.equal(item.lang,'Vue');assert.deepEqual(Array.from(item.languages),['Vue','TypeScript','Rust']);assert.equal(item.license,'Apache-2.0');
  });
  check('Gitee search request uses current endpoint and offset pagination',()=>{
    w.eval("state.keyword='HuLa';state.language='';state.pages.gitee=3;state.sort='stars';");
    assert.equal(w.buildGiteeSearchPath(),'/search/repos?q=HuLa&from=200&size=100&sort_by_f=count.star%3Adesc');
    w.eval("state.sort='forks';");
    assert.equal(w.buildGiteeSearchPath(),'/search/repos?q=HuLa&from=200&size=100&sort_by_f=count.fork%3Adesc');
  });
  check('Gitee search requires a real query instead of fabricating empty-search matches',()=>{
    w.eval("state.keyword='';state.language='';");assert.equal(w.buildGiteeSearchPath(),null);
  });
  w.ossDesktop.invoke=async()=>({status:200,headers:{},body:JSON.stringify({unexpected:[]})});
  w.eval("state.tokens.gitee=true;state.keyword='HuLa';state.language='';state.pages.gitee=1;state.sort='best';state.items=[];state.stars='';state.pushed='';state.noArch=false;state.noFork=false;");
  await w.searchGitee();
  check('Gitee search surfaces malformed success bodies as errors',()=>{assert.equal(w.eval('state.status.gitee'),'error');assert.match(w.eval('state.errors.gitee.message'),/响应格式/);});
  check('duplicate Markdown heading anchors remain distinct',()=>{const safe=w.sanitizeHTML('<h2>Hello world</h2><h2>Hello world</h2>');assert.match(safe,/id="hello-world"/);assert.match(safe,/id="hello-world-1"/);});
  // All 100 records can be filtered out without ending Gitee pagination.
  w.ossDesktop.invoke=async(command,args)=>({status:200,headers:{},body:JSON.stringify({total_count:200,data:Array.from({length:100},(_,i)=>({title:'owner/repo'+i,name:'repo'+i,url:'https://gitee.com/owner/repo'+i,stars:0,languages:['Go'],owner:'owner',path:'repo'+i}))})});
  w.eval("state.tokens.gitee=true;state.keyword='rust';state.language='Rust';state.items=[];state.stars='';state.pushed='';state.noArch=false;state.noFork=false;");
  await w.searchGitee();
  check('Gitee pagination uses raw count not filtered count',()=>{assert.equal(w.eval('state.items.length'),0);assert.equal(w.eval('state.hasMore.gitee'),true);assert.equal(w.eval('state.status.gitee'),'filtered');});
  let finishDetail;
  w.ossDesktop.invoke=(command,args)=>new Promise(resolve=>{finishDetail=resolve;});
  const preview=w.openPreview({platform:'github',full:'owner/old',desc:''});
  w.closeDrawer();
  const before=w.document.querySelector('#dhBody').innerHTML;
  finishDetail({status:404,headers:{},body:'{}'});await preview;
  check('closed preview ignores late failed detail response',()=>assert.equal(w.document.querySelector('#dhBody').innerHTML,before));
  w.ossDesktop.invoke=async(command,args)=>{calls.push({command,args});return null;};
  w.document.querySelector('#browserBtn').click();await new Promise(r=>setTimeout(r,10));
  check('globe button delegates browser launch without tokens',()=>{const call=calls.find(c=>c.command==='open_browser');assert(call);assert(!JSON.stringify(call.args||{}).includes('token'));});
  const browserCalls=[];
  const browserDom=new JSDOM(html,{url:'http://127.0.0.1:12345/random/index.html',runScripts:'dangerously',virtualConsole:new VirtualConsole(),beforeParse(b){
    b.TextDecoder=TextDecoder;b.Response=Response;b.__OSS_BROWSER_TOKENS__={github:'test-gh',gitee:'test-gt'};
    b.fetch=async(url,options)=>{browserCalls.push({url,options});return new Response(JSON.stringify(String(url).includes('gitee')?[]:{items:[],total_count:0}),{status:200,headers:{'Content-Type':'application/json'}});};
  }});
  await new Promise(r=>setTimeout(r,60));const bw=browserDom.window;
  check('browser handoff uses tokens without desktop bridge or persistence',()=>{
    assert.equal(bw.eval('state.tokens.github'),'test-gh');assert.equal(bw.eval('state.tokens.gitee'),'test-gt');assert.equal(bw.__OSS_BROWSER_TOKENS__,undefined);assert.equal(bw.location.pathname,'/browser');
    bw.saveState();assert.equal(bw.localStorage.getItem('oss_radar_v3'),null);assert(browserCalls.some(c=>JSON.stringify(c).includes('test-gh')));
    bw.document.querySelector('#tokenGh').value='browser-only';bw.document.querySelector('#tokenGh').dispatchEvent(new bw.Event('input'));assert.equal(bw.eval('state.tokens.github'),'browser-only');assert.equal(bw.localStorage.getItem('oss_radar_v3'),null);assert.equal(bw.ossDesktop,undefined);
  });browserDom.window.close();
  console.log(`${checks} checks passed`);dom.window.close();
})().catch(e=>{console.error(e);dom.window.close();process.exitCode=1;});
