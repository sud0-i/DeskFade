use super::*;

// Accept only the desktop view owned by the shell process.
pub unsafe fn desktop()->Option<(HWND,HWND,HWND)>{
 let mut pid=0;
 GetWindowThreadProcessId(GetShellWindow(),&mut pid);
 if pid==0{return None}
 for class in [w!("Progman"),w!("WorkerW")]{
 let mut host=null_mut();
 loop{
 host=FindWindowExW(null_mut(),host,class,null());
 if host.is_null(){break}
 let view=FindWindowExW(host,null_mut(),w!("SHELLDLL_DefView"),null());
 if view.is_null(){continue}
 let list=FindWindowExW(view,null_mut(),w!("SysListView32"),null());
 let mut owner=0;
 if !list.is_null() && GetWindowThreadProcessId(list,&mut owner)!=0 && owner==pid{return Some((host,view,list))}
 }
 }
 None
}
pub unsafe fn visible(h:HWND)->bool{GetWindowLongW(h,GWL_STYLE) as u32 & WS_VISIBLE!=0}
pub unsafe fn blank(p:POINT)->bool{
 let Some((host,view,list))=desktop() else{return false};
 let hit=WindowFromPoint(p);
 if !visible(list){return hit==view||hit==host}
 if hit!=list || !FindWindowExW(list,null_mut(),w!("Edit"),null()).is_null(){return false}
 // LVM_GETSELECTEDCOUNT has no cross-process pointer. A busy view vetoes the gesture.
 let mut count=0;
 SendMessageTimeoutW(list,0x1032,0,0,SMTO_ABORTIFHUNG,100,&mut count)!=0 && count==0
}
unsafe fn display(h:HWND,show:bool)->bool{
 if visible(h)==show{return true}
 if ShowWindowAsync(h,if show{SW_SHOWNA}else{SW_HIDE})==0{return false}
 // Bound acknowledgement time, never block on a synchronous call into Explorer.
 for _ in 0..25{
 if IsWindow(h)==0{return false}
 if visible(h)==show{return true}
 std::thread::sleep(std::time::Duration::from_millis(4));
 }
 false
}
pub struct Session{pub initial:bool,pub desired:Option<bool>,fade:Option<Fade>}
struct Fade{list:HWND,start:std::time::Instant,ms:u32,show:bool}
impl Session{
 pub fn new(initial:bool)->Self{Self{initial,desired:None,fade:None}}
 pub unsafe fn finish(&mut self){
 if let Some(f)=self.fade.take(){
 if desktop().is_some_and(|d|d.2==f.list){
 display(f.list,f.show);
 SetLayeredWindowAttributes(f.list,0,255,LWA_ALPHA);
 let style=GetWindowLongW(f.list,GWL_EXSTYLE) as u32;
 SetWindowLongW(f.list,GWL_EXSTYLE,(style & !WS_EX_LAYERED) as i32);
 InvalidateRect(f.list,null(),1);
 }
 }
 }
 pub unsafe fn frame(&mut self)->bool{
 let Some(f)=&self.fade else{return false};
 let elapsed=f.start.elapsed().as_millis() as u32;
 if elapsed<f.ms && desktop().is_some_and(|d|d.2==f.list){
 let a=(255*elapsed/f.ms) as u8;
 if SetLayeredWindowAttributes(f.list,0,if f.show{a}else{255-a},LWA_ALPHA)!=0{return true}
 }
 self.finish();false
 }
 pub unsafe fn change(&mut self,target:Option<bool>,ms:u32)->bool{
 self.finish();
 let Some((_,_,list))=desktop() else{return false};
 let show=target.unwrap_or_else(||!visible(list));
 if visible(list)==show{return true}
 self.desired=Some(show);
 if ms>0{
 let style=GetWindowLongW(list,GWL_EXSTYLE) as u32;
 if style & WS_EX_LAYERED==0{
 SetLastError(0);
 if SetWindowLongW(list,GWL_EXSTYLE,(style|WS_EX_LAYERED) as i32)!=0||GetLastError()==0{
 self.fade=Some(Fade{list,show,ms,start:std::time::Instant::now()});
 if SetLayeredWindowAttributes(list,0,if show{0}else{255},LWA_ALPHA)!=0 && (!show||display(list,true)){return true}
 self.finish();
 }
 }
 }
 display(list,show)
 }
 pub fn animating(&self)->bool{self.fade.is_some()}
 pub unsafe fn restore(&mut self){
 self.finish();
 if self.desired.is_some(){self.change(Some(self.initial),0);}
 }
}
#[cfg(test)]
#[test]
fn disposable_window(){
 unsafe{
 let h=CreateWindowExW(0,w!("STATIC"),null(),WS_POPUP,0,0,0,0,null_mut(),null_mut(),GetModuleHandleW(null()),null());
 assert!(!h.is_null());
 assert!(!visible(h));
 // Same-thread asynchronous requests need a message pump.
 ShowWindow(h,SW_SHOWNA);
 assert!(visible(h));
 assert!(display(h,true));
 ShowWindow(h,SW_HIDE);
 assert!(!visible(h));
 DestroyWindow(h);
 }
}
