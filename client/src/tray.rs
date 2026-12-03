//! Native notification-area icon; the hidden owner window lives on Tao's UI thread.
use std::ptr::{null,null_mut};
use tao::event_loop::EventLoopProxy;
use windows_sys::Win32::{Foundation::*,System::LibraryLoader::GetModuleHandleW,UI::{Shell::*,WindowsAndMessaging::*}};
const CALLBACK:u32=WM_APP+61;
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn copy_wide<const N:usize>(dst:&mut[u16;N],s:&str){for(d,c)in dst.iter_mut().take(N-1).zip(s.encode_utf16()){*d=c;}}
struct State{proxy:EventLoopProxy<String>,restart:u32,icon:HICON,notice:String,available:bool}
pub struct Tray{hwnd:HWND,state:Box<State>}
fn data(hwnd:HWND,icon:HICON)->NOTIFYICONDATAW{unsafe{let mut d:NOTIFYICONDATAW=std::mem::zeroed();d.cbSize=std::mem::size_of::<NOTIFYICONDATAW>()as u32;d.hWnd=hwnd;d.uID=1;d.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP;d.uCallbackMessage=CALLBACK;d.hIcon=icon;copy_wide(&mut d.szTip,"开源项目雷达 · 右键打开菜单");d}}
unsafe extern "system" fn procedure(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM)->LRESULT{
    if msg==WM_NCCREATE{let create=&*(l as *const CREATESTRUCTW);SetWindowLongPtrW(hwnd,GWLP_USERDATA,create.lpCreateParams as isize);}
    let ptr=GetWindowLongPtrW(hwnd,GWLP_USERDATA)as *mut State;
    if !ptr.is_null(){
        // Do not hold Rust references across popup-menu calls, which pump nested messages.
        if msg==(*ptr).restart{
            let d=data(hwnd,(*ptr).icon);(*ptr).available=Shell_NotifyIconW(NIM_ADD,&d)!=0;
            if !(*ptr).available{let _=(*ptr).proxy.send_event("__oss_tray_failed".into());}
            return 0;
        }
        if msg==CALLBACK{
            match l as u32{
                WM_LBUTTONUP|WM_LBUTTONDBLCLK=>{let _=(*ptr).proxy.send_event("__oss_show".into());},
                NIN_BALLOONUSERCLICK=>{let payload=(*ptr).notice.clone();let _=(*ptr).proxy.send_event(if payload.is_empty(){"__oss_show".into()}else{format!("__oss_open:{payload}")});},
                WM_RBUTTONUP=>{
                    let menu=CreatePopupMenu();if menu.is_null(){return 0;}
                    AppendMenuW(menu,MF_STRING,1,wide("显示主窗口").as_ptr());
                    AppendMenuW(menu,MF_STRING,2,wide("检查应用更新").as_ptr());
                    AppendMenuW(menu,MF_SEPARATOR,0,null());
                    AppendMenuW(menu,MF_STRING,3,wide("退出雷达").as_ptr());
                    let mut point:POINT=std::mem::zeroed();GetCursorPos(&mut point);SetForegroundWindow(hwnd);
                    let command=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_RIGHTBUTTON,point.x,point.y,0,hwnd,null());
                    DestroyMenu(menu);PostMessageW(hwnd,WM_NULL,0,0);
                    let action=match command{1=>"__oss_show",2=>"__oss_check",3=>"__oss_exit",_=>""};
                    if !action.is_empty(){let _=(*ptr).proxy.send_event(action.into());}
                },_=>{}
            }return 0;
        }
        if msg==WM_NCDESTROY{SetWindowLongPtrW(hwnd,GWLP_USERDATA,0);}
    }
    DefWindowProcW(hwnd,msg,w,l)
}
impl Tray{
    pub fn new(proxy:EventLoopProxy<String>)->Result<Self,String>{unsafe{
        let module=GetModuleHandleW(null());let class=wide("OssRadarNotificationOwner");
        let mut wc:WNDCLASSW=std::mem::zeroed();wc.hInstance=module;wc.lpszClassName=class.as_ptr();wc.lpfnWndProc=Some(procedure);
        if RegisterClassW(&wc)==0{return Err("无法注册托盘窗口".into());}
        let loaded=LoadImageW(module,1usize as *const u16,IMAGE_ICON,16,16,LR_SHARED)as HICON;
        let icon=if loaded.is_null(){LoadIconW(null_mut(),IDI_APPLICATION)}else{loaded};
        let mut state=Box::new(State{proxy,restart:RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),icon,notice:String::new(),available:false});
        let hwnd=CreateWindowExW(0,class.as_ptr(),wide("开源项目雷达通知").as_ptr(),0,0,0,0,0,null_mut(),null_mut(),module,(&mut*state as *mut State).cast());
        if hwnd.is_null(){return Err("无法创建托盘窗口".into());}
        let d=data(hwnd,icon);state.available=Shell_NotifyIconW(NIM_ADD,&d)!=0;
        if !state.available{DestroyWindow(hwnd);return Err("系统托盘不可用，不会隐藏主窗口".into());}
        Ok(Self{hwnd,state})
    }}
    pub fn available(&self)->bool{self.state.available}
    pub fn notify(&mut self,notice:&serde_json::Value,count:usize){unsafe{
        if !self.available(){return;}
        let mut d=data(self.hwnd,self.state.icon);d.uFlags=NIF_INFO;d.dwInfoFlags=NIIF_INFO|NIIF_RESPECT_QUIET_TIME;
        let name=notice["name"].as_str().unwrap_or("已关联应用");let tag=notice["tag"].as_str().unwrap_or("");
        copy_wide(&mut d.szInfoTitle,if notice["kind"]=="upgrade"{"已关联应用有可用更新"}else{"发现新发行版，请核对版本"});
        copy_wide(&mut d.szInfo,&format!("{name} · {tag}\n本次发现 {count} 条发行版提醒。点击查看对应项目，其余见应用内铃铛。"));
        // A single aggregated balloon avoids mismatching queued notifications and click targets.
        self.state.notice=serde_json::to_string(&notice["repo"]).unwrap_or_default();
        Shell_NotifyIconW(NIM_MODIFY,&d);
    }}
}
impl Drop for Tray{fn drop(&mut self){unsafe{let d=data(self.hwnd,self.state.icon);Shell_NotifyIconW(NIM_DELETE,&d);DestroyWindow(self.hwnd);}}}
