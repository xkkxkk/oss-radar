//! Per-user, per-session, per-data-directory ownership and fixed wake signal.
//! No payload is accepted from another process. Handles use the process token's
//! default DACL, are non-inheritable, and never grant Everyone access.
use std::{marker::PhantomData, path::Path, rc::Rc, sync::Arc, thread::JoinHandle};
use sha2::{Digest, Sha256};
use tao::event_loop::EventLoopProxy;
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Security::{GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
    System::Threading::{CreateEventW, CreateMutexW, GetCurrentProcess, OpenProcessToken,
        ReleaseMutex, SetEvent, WaitForMultipleObjects, WaitForSingleObject, INFINITE},
};

struct Handle(HANDLE);
// These kernel handles may be signalled/waited from any thread. Arc owns their
// lifetime; the listener joins before the final handle can be closed.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
fn handle(raw: HANDLE, operation: &str) -> Result<Handle, String> {
    if raw.is_null() { Err(format!("{operation}：{}", std::io::Error::last_os_error())) }
    else { Ok(Handle(raw)) }
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

fn instance_key(directory: &Path) -> Result<String, String> {
    let directory=std::fs::canonicalize(directory).map_err(|e|format!("无法确定数据目录：{e}"))?;
    let mut hasher=Sha256::new();
    // Case-insensitive Windows paths and canonicalized junction aliases.
    for unit in directory.to_string_lossy().to_lowercase().encode_utf16() {
        hasher.update(unit.to_le_bytes());
    }
    unsafe {
        let mut raw=std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&mut raw)==0 {
            return Err(format!("无法读取当前用户：{}",std::io::Error::last_os_error()));
        }
        let token=handle(raw,"无法读取当前用户")?;
        let mut bytes=0u32;
        GetTokenInformation(token.0,TokenUser,std::ptr::null_mut(),0,&mut bytes);
        if bytes==0 || bytes>65536 { return Err("当前用户标识长度异常".into()); }
        // usize backing storage provides alignment for TOKEN_USER and SID.
        let word=std::mem::size_of::<usize>();
        let mut buffer=vec![0usize;(bytes as usize+word-1)/word];
        if GetTokenInformation(token.0,TokenUser,buffer.as_mut_ptr().cast(),bytes,&mut bytes)==0 {
            return Err(format!("无法读取当前用户标识：{}",std::io::Error::last_os_error()));
        }
        let user=&*(buffer.as_ptr().cast::<TOKEN_USER>());
        let length=GetLengthSid(user.User.Sid) as usize;
        if length==0 { return Err("当前用户标识为空".into()); }
        hasher.update(std::slice::from_raw_parts(user.User.Sid.cast::<u8>(),length));
    }
    Ok(format!("{:x}",hasher.finalize()))
}

// The mutex is thread-affine even though ordinary kernel handles are not.
struct Ownership { handle: Handle, _thread: PhantomData<Rc<()>> }
impl Drop for Ownership { fn drop(&mut self) { unsafe { ReleaseMutex(self.handle.0); } } }
pub struct Guard {
    worker: Option<JoinHandle<()>>,
    wake: Arc<Handle>,
    stop: Arc<Handle>,
    // Drop ownership last, after wake listeners and handles have shut down.
    _ownership: Ownership,
}
pub enum Acquire { Primary(Guard), Forwarded }

pub fn acquire(directory: &Path) -> Result<Acquire,String> {
    let key=instance_key(directory)?;
    let wake_name=wide(&format!("Local\\OSS-Radar-{key}-wake"));
    let mutex_name=wide(&format!("Local\\OSS-Radar-{key}-owner"));
    unsafe {
        // Create the wake event before competing for ownership. A launch during
        // UI initialization stays signalled until the primary starts listening.
        let wake=Arc::new(handle(CreateEventW(std::ptr::null(),0,0,wake_name.as_ptr()),"无法创建唤醒事件")?);
        let mutex=handle(CreateMutexW(std::ptr::null(),0,mutex_name.as_ptr()),"无法建立单实例锁")?;
        match WaitForSingleObject(mutex.0,0) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => {
                let ownership=Ownership{handle:mutex,_thread:PhantomData};
                let stop=Arc::new(handle(CreateEventW(std::ptr::null(),1,0,std::ptr::null()),"无法创建停止事件")?);
                Ok(Acquire::Primary(Guard{worker:None,wake,stop,_ownership:ownership}))
            },
            WAIT_TIMEOUT => {
                if SetEvent(wake.0)==0 { return Err(format!("无法唤醒已有窗口：{}",std::io::Error::last_os_error())); }
                Ok(Acquire::Forwarded)
            },
            _ => Err(format!("无法取得单实例锁（Windows 错误 {}）",GetLastError())),
        }
    }
}
impl Guard {
    pub fn listen(&mut self,proxy:EventLoopProxy<String>)->Result<(),String> {
        self.listen_with(move||proxy.send_event("__oss_show".into()).is_ok())
    }
    fn listen_with<F:FnMut()->bool+Send+'static>(&mut self,mut show:F)->Result<(),String> {
        if self.worker.is_some(){return Err("单实例监听已启动".into());}
        let wake=Arc::clone(&self.wake);
        let stop=Arc::clone(&self.stop);
        self.worker=Some(std::thread::Builder::new().name("oss-instance-wake".into()).spawn(move||{
            let handles=[stop.0,wake.0];
            loop {
                let result=unsafe{WaitForMultipleObjects(2,handles.as_ptr(),0,INFINITE)};
                if result==WAIT_OBJECT_0 { break; }
                if result==WAIT_OBJECT_0+1 { if !show(){break;} }
                else { break; }
            }
        }).map_err(|e|format!("无法启动单实例监听：{e}"))?);
        Ok(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe{SetEvent(self.stop.0);}
        if let Some(worker)=self.worker.take(){let _=worker.join();}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn early_wake_survives_until_listener_is_ready() {
        let dir=std::env::temp_dir().join(format!("oss-wake-{}",rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut guard=match acquire(&dir).unwrap(){Acquire::Primary(g)=>g,_=>panic!("fresh lock")};
        let other=dir.clone();
        assert!(std::thread::spawn(move||matches!(acquire(&other).unwrap(),Acquire::Forwarded)).join().unwrap());
        let (send,receive)=std::sync::mpsc::channel();
        guard.listen_with(move||send.send(()).is_ok()).unwrap();
        receive.recv_timeout(std::time::Duration::from_secs(2)).unwrap();
        drop(guard);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
