use std::sync::{Arc, atomic::{AtomicUsize,Ordering}};
use oss_radar::{bridge::{self,Envelope},geometry::{centered,WorkArea},store::Store};
use tao::{event::{Event,WindowEvent},event_loop::{ControlFlow,EventLoopBuilder},window::WindowBuilder,platform::windows::WindowExtWindows};
use wry::{WebViewBuilder, WebViewBuilderExtWindows, WebContext, http::Response};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,UI::{WindowsAndMessaging::*,Shell::ShellExecuteW,HiDpi::GetDpiForWindow}};

const INIT: &str = r#"(()=>{
if(location.origin!=='https://oss.localhost')return;
const pending=new Map(); let next=0;
Object.defineProperty(window,'__OSS_DESKTOP__',{value:true});
Object.defineProperty(window,'__ossResolve',{value:function(r){const p=pending.get(r.id);if(!p)return;pending.delete(r.id);clearTimeout(p.timer);r.ok?p.resolve(r.value):p.reject(new Error(r.error||'本地请求失败'));}});
Object.defineProperty(window,'ossDesktop',{value:Object.freeze({invoke(command,args={}){return new Promise((resolve,reject)=>{const id=++next;const timer=setTimeout(()=>{pending.delete(id);reject(new Error('本地请求超时'));},command==='downloads_preview'?600000:command==='downloads_directory'?300000:35000);pending.set(id,{resolve,reject,timer});window.ipc.postMessage(JSON.stringify({id,command,args}));});}})});
})();"#;
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn alert(text:&str, flags:u32)->i32{unsafe{MessageBoxW(std::ptr::null_mut(),wide(text).as_ptr(),wide("开源项目雷达").as_ptr(),flags)}}
fn open(url:&str)->Result<(),String>{
    let u=bridge::safe_external_url(url)?;
    let result=unsafe{ShellExecuteW(std::ptr::null_mut(),wide("open").as_ptr(),wide(u.as_str()).as_ptr(),std::ptr::null(),std::ptr::null(),SW_SHOWNORMAL)};
    if result as isize<=32 {Err("无法打开默认浏览器".into())}else{Ok(())}
}
fn place(window:&tao::window::Window){unsafe{
    let hwnd=window.hwnd() as HWND;
    let mut point=POINT{x:0,y:0};GetCursorPos(&mut point);
    let monitor=MonitorFromPoint(point,MONITOR_DEFAULTTOPRIMARY);
    let mut info:MONITORINFO=std::mem::zeroed();info.cbSize=std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(monitor,&mut info)==0{return;}
    // 先移到目标显示器，使窗口 DPI 正确，再测量边框并计算工作区中心。
    SetWindowPos(hwnd,std::ptr::null_mut(),info.rcWork.left,info.rcWork.top,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);
    let mut outer:RECT=std::mem::zeroed(); let mut inner:RECT=std::mem::zeroed();GetWindowRect(hwnd,&mut outer);GetClientRect(hwnd,&mut inner);
    let border=((outer.right-outer.left-inner.right).max(0) as u32,(outer.bottom-outer.top-inner.bottom).max(0) as u32);
    let r=info.rcWork;
    let g=centered(WorkArea{x:r.left,y:r.top,width:(r.right-r.left) as u32,height:(r.bottom-r.top) as u32},GetDpiForWindow(hwnd) as f64/96.0,border);
    SetWindowPos(hwnd,std::ptr::null_mut(),g.x,g.y,g.width as i32,g.height as i32,SWP_NOZORDER|SWP_NOACTIVATE);
}}
fn choose_download_directory()->Result<std::path::PathBuf,String>{
    use std::os::windows::process::CommandExt;
    let out=std::process::Command::new("powershell.exe").args(["-NoProfile","-STA","-NonInteractive","-Command",r#"[Console]::OutputEncoding = [Text.UTF8Encoding]::new(); Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = '选择附件保存目录（不会自动安装）'; if ($d.ShowDialog() -eq 'OK') { [Console]::Write($d.SelectedPath) }"#]).creation_flags(0x08000000).output().map_err(|_|"无法打开目录选择器")?;
    if !out.status.success(){return Err("目录选择器启动失败".into());}
    let path=std::path::PathBuf::from(String::from_utf8(out.stdout).map_err(|_|"目录编码无效")?.trim_start_matches('\u{feff}'));
    oss_radar::downloads::validate_directory(&path)?;Ok(path)
}
pub fn run(){
    if std::env::args().skip(1).any(|s|s.starts_with("--")) {
        alert("原 egui 截图/自检参数不再适用。请使用 tests/web.test.cjs 和 cargo test 验证共享网页客户端。",MB_OK|MB_ICONINFORMATION);return;
    }
    let mut instance_guard=match crate::instance::acquire(&oss_radar::store::data_dir()) {
        Ok(crate::instance::Acquire::Primary(guard))=>guard,
        Ok(crate::instance::Acquire::Forwarded)=>return,
        Err(error)=>{alert(&error,MB_OK|MB_ICONERROR);return;}
    };
    if wry::webview_version().is_err(){
        if alert("缺少 Microsoft Edge WebView2 Runtime。\n\n点击“确定”打开微软官方安装程序下载，自动匹配电脑架构。下载并运行安装程序后，请重新打开客户端。安装需要联网。",MB_OKCANCEL|MB_ICONINFORMATION)==IDOK {let _=open(bridge::INSTALLER_URL);}return;
    }
    let event_loop=EventLoopBuilder::<String>::with_user_event().build();
    let window=match WindowBuilder::new().with_title("开源项目雷达").with_visible(false).with_inner_size(tao::dpi::LogicalSize::new(1320.0,880.0)).build(&event_loop){Ok(w)=>w,Err(e)=>{alert(&format!("创建窗口失败：{e}"),MB_OK|MB_ICONERROR);return;}};
    place(&window);
    // EXE resource icon alone does not set the native title-bar icon.
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        for (kind, cx, cy) in [(ICON_SMALL, SM_CXSMICON, SM_CYSMICON), (ICON_BIG, SM_CXICON, SM_CYICON)] {
            let icon = LoadImageW(module, 1usize as *const u16, IMAGE_ICON, GetSystemMetrics(cx), GetSystemMetrics(cy), LR_SHARED);
            if !icon.is_null() { SendMessageW(window.hwnd() as HWND, WM_SETICON, kind as usize, icon as isize); }
        }
    }
    let proxy=event_loop.create_proxy();
    if let Err(error)=instance_guard.listen(proxy.clone()) {alert(&error,MB_OK|MB_ICONERROR);return;}
    let store=Store::current();
    let event_store=store.clone();
    let event_proxy=proxy.clone();
    let mut tray=crate::tray::Tray::new(proxy.clone()).ok();
    let mut background=store.load_library().ok().and_then(|v|v["backgroundEnabled"].as_bool()).unwrap_or(false)&&tray.as_ref().map_or(false,|t|t.available());
    let update_busy=Arc::new(std::sync::atomic::AtomicBool::new(false));
    let discovery_cache=Arc::new(std::sync::Mutex::new(oss_radar::discovery::DiscoveryCache::default()));
    let mut discovery_job:Option<(String,Arc<std::sync::atomic::AtomicBool>)>=None;
    let mut discovery_sequence=0u64;
    let download_proxy=event_proxy.clone();
    let mut downloads=oss_radar::downloads::DownloadManager::new(Arc::new(move|v|{let _=download_proxy.send_event(format!("window.dispatchEvent(new CustomEvent('oss-download-progress',{{detail:{v}}}));"));}));
    let mut download_directory:Option<std::path::PathBuf>=store.load_library().ok().and_then(|l|l["settings"]["downloadDirectory"].as_str().map(std::path::PathBuf::from));
    let mut download_preview_busy=false;
    let mut next_check=std::time::Instant::now()+std::time::Duration::from_secs(30);
    // 独立 WebView 配置目录，不与普通浏览器共享状态。
    let mut context=WebContext::new(Some(oss_radar::store::data_dir().join("webview")));
    let busy=Arc::new(AtomicUsize::new(0));
    let webview=WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("oss".into(),move|_,request|{
            let ok=request.uri().path()=="/index.html" || request.uri().path()=="/";
            Response::builder().status(if ok{200}else{404})
                .header("Content-Type","text/html; charset=utf-8")
                .header("Content-Security-Policy","default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src https: data:; frame-src 'self' about:; connect-src 'none'; object-src 'none'; base-uri 'none'")
                .body(if ok {include_bytes!("../../web/index.html").to_vec()}else{Vec::new()}).unwrap().map(Into::into)
        })
        .with_initialization_script(INIT)
        .with_https_scheme(true)
        .with_url(concat!("oss://", "local", "host/index.html"))
        .with_navigation_handler(|url|bridge::is_app_url(&url))
        .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
        .with_ipc_handler(move|request|{
            if !bridge::is_app_url(&request.uri().to_string()){return;}
            let Ok(m)=bridge::parse_message(request.body())else{return;};
            let send=|r|{if let Ok(js)=bridge::response_script(&r){let _=proxy.send_event(js);}};
            if matches!(m.command.as_str(),"downloads_directory"|"downloads_preview"|"downloads_start"|"downloads_cancel"|"background_set"|"updates_check"|"installed_apps"|"link_save"|"discovery_start"|"discovery_cancel") {
                if let Ok(payload)=serde_json::to_string(&serde_json::json!({"id":m.id,"command":m.command,"args":m.args})){let _=proxy.send_event(format!("__oss_command:{payload}"));}
                return;
            }
            if matches!(m.command.as_str(),"request"|"verify_token"){
                if busy.load(Ordering::Relaxed)>=8{send(Envelope::failure(m.id,"请求过多，请稍后重试".into()));return;}
                let tokens=match store.load_tokens(){Ok(t)=>t,Err(e)=>{send(Envelope::failure(m.id,e));return;}};
                busy.fetch_add(1,Ordering::Relaxed);
                let proxy=proxy.clone();let busy=busy.clone();
                std::thread::spawn(move||{
                    let r=match bridge::network(tokens,&m){Ok(v)=>Envelope::success(m.id,v),Err(e)=>Envelope::failure(m.id,e)};
                    if let Ok(js)=bridge::response_script(&r){let _=proxy.send_event(js);}
                    busy.fetch_sub(1,Ordering::Relaxed);
                });
            }else{
                let result=if m.command=="open_browser" {
                    store.load_tokens().and_then(oss_radar::browser::start).and_then(|handoff| {
                        let result=open(&handoff.url);if result.is_err(){handoff.cancel();}result.map(|_|serde_json::Value::Null)
                    })
                }else if m.command=="open_external" {m.args.get("url").and_then(|v|v.as_str()).ok_or("缺少链接".into()).and_then(open).map(|_|serde_json::Value::Null)}else{bridge::execute(&store,&m)};
                send(match result{Ok(v)=>Envelope::success(m.id,v),Err(e)=>Envelope::failure(m.id,e)});
            }
        }).build(&window);
    let webview=match webview{Ok(w)=>w,Err(e)=>{alert(&format!("网页视图启动失败：{e}\n请检查 WebView2 Runtime。"),MB_OK|MB_ICONERROR);return;}};
    window.set_visible(true);
    event_loop.run(move|event,_,control|{
        let _keep_instance_owned=&instance_guard;
        *control=if background{ControlFlow::WaitUntil(next_check)}else{ControlFlow::Wait};
        let send_result=|id:u64,result:Result<serde_json::Value,String>|{let reply=match result{Ok(v)=>Envelope::success(id,v),Err(e)=>Envelope::failure(id,e)};if let Ok(js)=bridge::response_script(&reply){let _=webview.evaluate_script(&js);}};
        let start_check=|id:Option<u64>|{
            if update_busy.swap(true,Ordering::SeqCst){if let Some(id)=id{send_result(id,Err("正在检查更新，请稍候".into()));}return;}
            let snapshot=event_store.load_library().and_then(|v|event_store.load_tokens().map(|t|(v,t)));
            match snapshot{
                Ok((library,tokens))=>{let p=event_proxy.clone();std::thread::spawn(move||{let results=oss_radar::library::check_releases(&library,tokens);let payload=serde_json::json!({"id":id,"results":results});let _=p.send_event(format!("__oss_checked:{payload}"));});},
                Err(e)=>{update_busy.store(false,Ordering::SeqCst);if let Some(id)=id{send_result(id,Err(e));}}
            }
        };
        if background&&std::time::Instant::now()>=next_check{next_check=std::time::Instant::now()+std::time::Duration::from_secs(6*3600);start_check(None);}
        match event {
            Event::UserEvent(js)=>{
                if js=="__oss_exit"{*control=ControlFlow::Exit;}
                else if js=="__oss_show"{window.set_visible(true);window.set_minimized(false);window.set_focus();}
                else if js=="__oss_tray_failed"{background=false;window.set_visible(true);window.set_minimized(false);alert("系统托盘恢复失败，已显示主窗口并暂停后台模式。",MB_OK|MB_ICONWARNING);}
                else if js=="__oss_check"{start_check(None);}
                else if let Some(payload)=js.strip_prefix("__oss_open:"){
                    window.set_visible(true);window.set_minimized(false);window.set_focus();
                    if let Ok(repo)=serde_json::from_str::<serde_json::Value>(payload){let _=webview.evaluate_script(&format!("window.dispatchEvent(new CustomEvent('oss-update-open',{{detail:{repo}}}));"));}
                }
                else if let Some(payload)=js.strip_prefix("__oss_command:"){
                    if let Ok(m)=bridge::parse_message(payload){match m.command.as_str(){
                        "downloads_directory"=>{let p=event_proxy.clone();std::thread::spawn(move||{let result=choose_download_directory();let v=match result{Ok(path)=>serde_json::json!({"id":m.id,"directory":path}),Err(e)=>serde_json::json!({"id":m.id,"error":e})};let _=p.send_event(format!("__oss_download_directory:{v}"));});},
                        "downloads_preview"=>{
                            let snapshot=(||{if download_preview_busy{return Err("正在获取预览，请稍候".to_string());}let dir=download_directory.clone().ok_or("请先在下载设置中选择保存目录")?;Ok((event_store.load_library()?,event_store.load_tokens()?,dir))})();
                            match snapshot{Err(e)=>send_result(m.id,Err(e)),Ok((lib,tokens,dir))=>{download_preview_busy=true;let p=event_proxy.clone();std::thread::spawn(move||{let v=match oss_radar::downloads::preview(&lib,&tokens,&m.args["notificationIds"],&dir){Ok(v)=>serde_json::json!({"id":m.id,"value":v,"directory":dir}),Err(e)=>serde_json::json!({"id":m.id,"error":e})};let _=p.send_event(format!("__oss_download_preview:{v}"));});}}
                        },
                        "downloads_start"=>{let result=event_store.load_library().and_then(|lib|downloads.start(m.args["previewId"].as_str().unwrap_or(""),&m.args["selections"],&lib));send_result(m.id,result);},
                        "downloads_cancel"=>send_result(m.id,downloads.cancel(m.args["jobId"].as_str().unwrap_or("")).map(|_|serde_json::Value::Null)),
                        "background_set"=>{let enabled=m.args["enabled"].as_bool();let result=(||{let enabled=enabled.ok_or("后台设置格式错误")?;if enabled&&!tray.as_ref().map_or(false,|t|t.available()){return Err("托盘不可用，不能开启后台运行".into());}let mut lib=event_store.load_library()?;lib["backgroundEnabled"]=serde_json::json!(enabled);event_store.save_library(&lib)?;background=enabled;next_check=std::time::Instant::now()+std::time::Duration::from_secs(5);Ok(lib)})();send_result(m.id,result);},
                        "discovery_start"=>{
                            if let Some((_,cancel))=discovery_job.take(){cancel.store(true,Ordering::SeqCst);}
                            let allow=m.args["allowNameSearch"].as_bool().unwrap_or(false);
                            let tokens=if allow{event_store.load_tokens()}else{Ok(Default::default())};
                            match tokens {
                                Err(error)=>send_result(m.id,Err(error)),
                                Ok(tokens)=>{
                                    discovery_sequence+=1;
                                    let job=format!("discovery-{discovery_sequence}");
                                    let cancel=Arc::new(std::sync::atomic::AtomicBool::new(false));
                                    discovery_job=Some((job.clone(),cancel.clone()));
                                    // Reply before worker progress can reach the WebView.
                                    send_result(m.id,Ok(serde_json::json!({"jobId":job})));
                                    let p=event_proxy.clone();let cache=discovery_cache.clone();
                                    std::thread::spawn(move||{
                                        // Replacement jobs wait for the bounded in-flight request;
                                        // cancellation stops all subsequent queries. No overlap.
                                        let mut cache=match cache.lock(){Ok(c)=>c,Err(_)=>{let payload=serde_json::json!({"jobId":job,"apps":[],"completed":0,"total":0,"errors":[{"error":"候选缓存不可用，请重启客户端"}],"done":true});let _=p.send_event(format!("__oss_discovery:{payload}"));return;}};
                                        if cancel.load(Ordering::SeqCst){return;}
                                        oss_radar::discovery::run(&job,allow,&cancel,&tokens,&mut cache,|payload|{let _=p.send_event(format!("__oss_discovery:{payload}"));});
                                    });
                                }
                            }
                        },
                        "discovery_cancel"=>{
                            let cancelled=discovery_job.as_ref().map_or(false,|(job,cancel)|{if m.args["jobId"].as_str()==Some(job.as_str()){cancel.store(true,Ordering::SeqCst);true}else{false}});
                            if cancelled{discovery_job=None;}
                            send_result(m.id,Ok(serde_json::json!({"cancelled":cancelled})));
                        },
                        "updates_check"=>{send_result(m.id,Ok(serde_json::json!({"started":true})));start_check(None);},
                        "installed_apps"|"link_save"=>{let p=event_proxy.clone();std::thread::spawn(move||{let result=oss_radar::library::installed_apps();let payload=match result{Ok(apps)=>serde_json::json!({"id":m.id,"command":m.command,"args":m.args,"apps":apps}),Err(error)=>serde_json::json!({"id":m.id,"error":error})};let _=p.send_event(format!("__oss_scanned:{payload}"));});},_=>{}
                    }}
                }
                else if let Some(payload)=js.strip_prefix("__oss_download_directory:"){
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(payload){let result=(||{if let Some(e)=v["error"].as_str(){return Err(e.to_string());}let dir=std::path::PathBuf::from(v["directory"].as_str().ok_or("目录无效")?);oss_radar::downloads::validate_directory(&dir)?;let mut lib=event_store.load_library()?;lib["settings"]["downloadDirectory"]=v["directory"].clone();event_store.save_library(&lib)?;download_directory=Some(dir);Ok(serde_json::json!({"directory":v["directory"]}))})();send_result(v["id"].as_u64().unwrap_or(0),result);}
                }
                else if let Some(payload)=js.strip_prefix("__oss_download_preview:"){
                    download_preview_busy=false;
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(payload){let result=if let Some(e)=v["error"].as_str(){Err(e.to_string())}else{downloads.cache(v["value"].clone(),std::path::PathBuf::from(v["directory"].as_str().unwrap_or("")));Ok(v["value"].clone())};send_result(v["id"].as_u64().unwrap_or(0),result);}
                }
                else if let Some(payload)=js.strip_prefix("__oss_discovery:"){
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(payload){
                        if discovery_job.as_ref().map_or(false,|(job,cancel)|v["jobId"].as_str()==Some(job.as_str())&&!cancel.load(Ordering::SeqCst)){
                            let _=webview.evaluate_script(&format!("window.dispatchEvent(new CustomEvent('oss-discovery-progress',{{detail:{v}}}));"));
                            if v["done"]==true{discovery_job=None;}
                        }
                    }
                }
                else if let Some(payload)=js.strip_prefix("__oss_scanned:"){
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(payload){if let Some(id)=v["id"].as_u64(){let result=if let Some(error)=v["error"].as_str(){Err(error.to_string())}else if v["command"]=="link_save"{oss_radar::library::link_save(&event_store,&v["args"],&v["apps"])}else{Ok(v["apps"].clone())};send_result(id,result);}}
                }
                else if let Some(payload)=js.strip_prefix("__oss_checked:"){
                    update_busy.store(false,Ordering::SeqCst);
                    if let Ok(v)=serde_json::from_str::<serde_json::Value>(payload){if let Some(results)=v["results"].as_array(){
                        let previous=event_store.load_library().ok();
                        match oss_radar::library::merge_results(&event_store,results){
                            Ok(lib)=>{let old=previous.as_ref().and_then(|p|p["notifications"].as_array());let fresh:Vec<_>=lib["notifications"].as_array().into_iter().flatten().filter(|n|!old.map_or(false,|o|o.iter().any(|x|x["id"]==n["id"]))).collect();if background{if let (Some(t),Some(n))=(tray.as_mut(),fresh.first()){t.notify(n,fresh.len());}}let _=webview.evaluate_script(&format!("window.dispatchEvent(new CustomEvent('oss-library-updated',{{detail:{lib}}}));"));},
                            Err(error)=>{let message=serde_json::to_string(&error).unwrap_or_default();let _=webview.evaluate_script(&format!("window.dispatchEvent(new CustomEvent('oss-library-error',{{detail:{message}}}));"));}
                        }
                    }}
                }
                else{let _=webview.evaluate_script(&js);}
            },
            Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>{if background&&tray.as_ref().map_or(false,|t|t.available()){window.set_visible(false);}else{*control=ControlFlow::Exit;}},
            _=>{}
        }
    });
}
