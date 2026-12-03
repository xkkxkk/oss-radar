const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {JSDOM,VirtualConsole}=require('jsdom');
const html=fs.readFileSync(path.join(__dirname,'../web/index.html'),'utf8');
const calls=[];let fail=false,delay=0;
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const dom=new JSDOM(html,{url:'https://example.test/',runScripts:'dangerously',pretendToBeVisual:true,virtualConsole:new VirtualConsole(),beforeParse(w){
  w.__OSS_DESKTOP__=true;w.TextDecoder=TextDecoder;w.Response=Response;
  w.ossDesktop={invoke:async(command,args)=>{
    if(command==='bootstrap')return {tokens:{github:true,gitee:false},prefs:{keyword:'rust',stars:'',pushed:'',helpSeen:true},firstRun:false};
    if(command==='save_prefs')return null;
    if(command==='request'){
      calls.push(args);if(delay)await wait(delay);if(fail)throw Error('offline');
      const page=Number(new URL('https://example.test'+args.path).searchParams.get('page'));
      return {status:200,headers:{},body:JSON.stringify({total_count:1000,items:[{full_name:'owner/repo'+page,name:'repo'+page,owner:{login:'owner'},stargazers_count:page*100,html_url:'https://github.com/owner/repo'+page}]})};
    }
    return null;
  }};
}});
(async()=>{
 const w=dom.window;w.document.querySelector('#moreWrap').getBoundingClientRect=()=>({top:99999,bottom:100000});
 await wait(80);assert.equal(calls.length,1);const first=w.document.querySelector('#results').firstElementChild;
 const footer=w.document.querySelector('#moreWrap');footer.getBoundingClientRect=()=>({top:w.innerHeight*3+1,bottom:w.innerHeight*3+50});
 w.checkLoadMore();await wait(20);assert.equal(calls.length,1);
 footer.getBoundingClientRect=()=>({top:w.innerHeight*3-1,bottom:w.innerHeight*3+50});delay=30;
 w.checkLoadMore();w.checkLoadMore();footer.getBoundingClientRect=()=>({top:99999,bottom:100000});await wait(80);
 assert.equal(calls.length,2);assert.match(calls[1].path,/page=2/);assert.equal(w.document.querySelector('#results').firstElementChild,first);
 assert.deepEqual(Array.from(w.eval('state.items.map(r=>r.full)')),['owner/repo1','owner/repo2']);console.log('PASS early threshold, single in-flight request, stable cards and order');
 fail=true;await w.loadMoreResults(true);assert.equal(w.eval('state.pages.github'),3);const failedCount=calls.length;
 await w.loadMoreResults(false);assert.equal(calls.length,failedCount);assert.match(w.document.querySelector('#moreStatus').textContent,/失败/);
 fail=false;await w.loadMoreResults(true);assert.match(calls.at(-1).path,/page=3/);console.log('PASS failure pauses auto load and retries same page');
 w.eval('state.hasMore.github=false');const ended=calls.length;await w.loadMoreResults(true);assert.equal(calls.length,ended);w.updateMoreState();assert.match(w.document.querySelector('#moreStatus').textContent,/全部/);console.log('PASS exhausted platform stops requests');
 w.eval('state.hasMore.github=true');w.document.querySelector('#drawer').classList.add('on');footer.getBoundingClientRect=()=>({top:0,bottom:50});w.checkLoadMore();await wait(20);assert.equal(calls.length,ended);w.document.querySelector('#drawer').classList.remove('on');footer.getBoundingClientRect=()=>({top:99999,bottom:100000});
 w.document.querySelector('#kw').value='new query';const loading=w.loadMoreResults(true);w.runSearch(false);await loading;await wait(50);
 assert.match(calls.at(-1).path,/page=1/);assert.match(calls.at(-1).path,/new%20query/);assert.equal(w.eval('autoLoadPaused'),false);console.log('PASS drawer pauses prefetch and queued query resets pagination');
 console.log('PASS two-screen prefetch baseline');
 w.eval('scrollSpeed=4;requestTime=1800;lastScrollTime=performance.now()');assert(w.prefetchDistance()>w.innerHeight*2);assert(w.prefetchDistance()<=w.innerHeight*6);
 assert(!/html,body\{height:100%\}/.test(html),'sticky parent must grow with long results');
 assert(/\.topbar:focus-within\{[^}]*transition:none/.test(html),'keyboard focus reveals the entire bar immediately');
 w.document.activeElement?.blur();
 const savedQuery=w.document.querySelector('#kw').value;
 w.document.querySelector('.topbar').classList.add('is-hidden');
 const slash=new w.KeyboardEvent('keydown',{key:'/',bubbles:true,cancelable:true});w.document.body.dispatchEvent(slash);assert.equal(w.document.activeElement.id,'kw');assert(slash.defaultPrevented);
 assert.equal(w.document.querySelector('#kw').value,savedQuery,'first slash must not alter query');
 assert(!w.document.querySelector('.topbar').classList.contains('is-hidden'));
 const input=w.document.querySelector('#kw');input.setSelectionRange(input.value.length,input.value.length);
 const literalSlash=new w.KeyboardEvent('keydown',{key:'/',bubbles:true,cancelable:true});input.dispatchEvent(literalSlash);assert(!literalSlash.defaultPrevented);
 // jsdom has no native keyboard insertion; model the uncancelled default action.
 input.setRangeText('/',input.selectionStart,input.selectionEnd,'end');assert.equal(input.value,savedQuery+'/');
 const typing=new w.KeyboardEvent('keydown',{key:'/',bubbles:true,cancelable:true});w.document.querySelector('#kw').dispatchEvent(typing);assert(!typing.defaultPrevented);w.document.querySelector('#kw').blur();
 Object.defineProperty(w,'scrollY',{value:500,writable:true,configurable:true});w.updateScrollIntent();assert(w.document.querySelector('.topbar').classList.contains('is-hidden'));
 w.scrollY=470;w.updateScrollIntent();assert(!w.document.querySelector('.topbar').classList.contains('is-hidden'));console.log('PASS adaptive distance, slash typing isolation, directional header');
 w.document.querySelector('#kw').value='line-art-animation';w.document.querySelector('#stars').value='>10000';w.document.querySelector('#lang').value='Rust';w.searchByName();await wait(80);
 const q=new URL('https://example.test'+calls.at(-1).path).searchParams.get('q');assert.equal(q,'line-art-animation in:name');assert.equal(w.document.querySelector('#stars').value,'');assert.equal(w.document.querySelector('#lang').value,'');console.log('PASS explicit name search removes filters and targets repository name');
 dom.window.close();
})().catch(e=>{console.error(e);dom.window.close();process.exitCode=1;});
