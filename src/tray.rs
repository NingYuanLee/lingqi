//! Native notification-area entry, independent of the settings taskbar button.
use std::{ptr::null,sync::OnceLock,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::*,System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::{GetDpiForWindow,GetSystemMetricsForDpi},Shell::*,WindowsAndMessaging::*}};

pub const CALLBACK:u32=WM_APP+5;
pub const MENU:u32=WM_APP+6;
pub const RECREATE:u32=WM_APP+7;
const ICON_ID:u32=1;
const ICON_GUID:windows_sys::core::GUID=windows_sys::core::GUID::from_u128(if cfg!(test){
    0x07a2c321_5de8_49ae_942b_1ae1d5dcd402
}else{0x07a2c321_5de8_49ae_942b_1ae1d5dcd401});

pub fn taskbar_created()->u32{
    static MESSAGE:OnceLock<u32>=OnceLock::new();
    *MESSAGE.get_or_init(||unsafe{RegisterWindowMessageW(crate::wide("TaskbarCreated").as_ptr())})
}

#[derive(Debug,PartialEq,Eq)]
enum Event{Open,Menu}
fn event(wp:WPARAM,lp:LPARAM)->Option<Event>{
    let packed=lp as usize;
    let version4=(packed>>16)&0xffff==ICON_ID as usize;
    if !version4 && wp!=ICON_ID as usize{return None;}
    let code=if version4{(packed&0xffff) as u32}else{packed as u32};
    if (version4 && [NIN_SELECT,NIN_SELECT|NINF_KEY].contains(&code)) || (!version4 && [WM_LBUTTONUP,WM_LBUTTONDBLCLK].contains(&code)) {Some(Event::Open)}
    else if (version4 && code==WM_CONTEXTMENU) || (!version4 && code==WM_RBUTTONUP){Some(Event::Menu)}
    else{None}
}
pub unsafe fn on_callback(hwnd:HWND,wp:WPARAM,lp:LPARAM){
    match event(wp,lp){
        Some(Event::Open)=>{PostMessageW(hwnd,crate::ui::ACTION,crate::ui::APP_SETTINGS,0);}
        Some(Event::Menu)=>{PostMessageW(hwnd,MENU,wp,lp);}
        None=>{}
    }
}

pub struct Tray{data:NOTIFYICONDATAW,added:bool,retry:Instant}
impl Tray{
    pub unsafe fn new(hwnd:HWND)->Result<Self,String>{
        let size=GetSystemMetricsForDpi(SM_CXSMICON,GetDpiForWindow(hwnd).max(96));
        let icon=LoadImageW(GetModuleHandleW(null()),1usize as *const u16,IMAGE_ICON,size,size,LR_DEFAULTCOLOR) as HICON;
        if icon.is_null(){return Err("无法加载灵栖托盘图标。".into());}
        let mut data=NOTIFYICONDATAW{cbSize:size_of::<NOTIFYICONDATAW>() as u32,hWnd:hwnd,uID:ICON_ID,
            uFlags:NIF_ICON|NIF_MESSAGE|NIF_TIP|NIF_SHOWTIP|NIF_GUID,guidItem:ICON_GUID,uCallbackMessage:CALLBACK,hIcon:icon,..Default::default()};
        let tip=crate::wide("灵栖 · 单击打开设置");data.szTip[..tip.len()].copy_from_slice(&tip);
        let mut result=Self{data,added:false,retry:Instant::now()};result.recreate();Ok(result)
    }
    pub unsafe fn recreate(&mut self){
        self.added=Shell_NotifyIconW(NIM_ADD,&self.data)!=0 || Shell_NotifyIconW(NIM_MODIFY,&self.data)!=0;
        if self.added{self.data.Anonymous.uVersion=NOTIFYICON_VERSION_4;Shell_NotifyIconW(NIM_SETVERSION,&self.data);}
        self.retry=Instant::now()+Duration::from_secs(5);
    }
    pub unsafe fn tick(&mut self){if !self.added && Instant::now()>=self.retry{self.recreate();}}
    unsafe fn create_menu()->HMENU{
        let menu=CreatePopupMenu();if menu.is_null(){return menu;}
        AppendMenuW(menu,MF_STRING,crate::ui::APP_SETTINGS,crate::wide("设置").as_ptr());
        AppendMenuW(menu,MF_STRING,crate::ui::EXIT,crate::wide("完全退出").as_ptr());
        SetMenuDefaultItem(menu,crate::ui::APP_SETTINGS as u32,0);menu
    }
    pub unsafe fn menu(&self,wp:WPARAM,lp:LPARAM){
        let menu=Self::create_menu();if menu.is_null(){return;}
        let mut point=POINT::default();
        if (lp as usize>>16)&0xffff==ICON_ID as usize{
            point=POINT{x:(wp as u16) as i16 as i32,y:((wp>>16) as u16) as i16 as i32};
        }else{GetCursorPos(&mut point);}
        if point.x== -1 && point.y== -1{
            let mut rect=RECT::default();
            let id=self.identifier();
            if Shell_NotifyIconGetRect(&id,&mut rect)==0{point=POINT{x:rect.left,y:rect.bottom};}else{GetCursorPos(&mut point);}
        }
        SetForegroundWindow(self.data.hWnd);
        let command=TrackPopupMenuEx(menu,TPM_RETURNCMD|TPM_NONOTIFY|TPM_RIGHTBUTTON,point.x,point.y,self.data.hWnd,null()) as usize;
        DestroyMenu(menu);
        // Return keyboard focus to the notification area before posting the
        // action, so a subsequent settings window can take focus normally.
        Shell_NotifyIconW(NIM_SETFOCUS,&self.data);PostMessageW(self.data.hWnd,WM_NULL,0,0);
        if [crate::ui::APP_SETTINGS,crate::ui::EXIT].contains(&command){PostMessageW(self.data.hWnd,crate::ui::ACTION,command,0);}
    }
    fn identifier(&self)->NOTIFYICONIDENTIFIER{NOTIFYICONIDENTIFIER{cbSize:size_of::<NOTIFYICONIDENTIFIER>() as u32,hWnd:self.data.hWnd,uID:ICON_ID,guidItem:ICON_GUID}}
    #[cfg(test)]
    pub unsafe fn registered(&self)->bool{let mut rect=RECT::default();Shell_NotifyIconGetRect(&self.identifier(),&mut rect)==0}
}
impl Drop for Tray{fn drop(&mut self){unsafe{Shell_NotifyIconW(NIM_DELETE,&self.data);DestroyIcon(self.data.hIcon);}}}

#[cfg(test)]
pub(crate) mod tests{
    use super::*;
    #[test]
    fn v4_selection_and_legacy_click_open_but_button_noise_does_not(){
        for code in [NIN_SELECT,NIN_SELECT|NINF_KEY]{assert_eq!(event(0,((ICON_ID<<16)|code) as isize),Some(Event::Open));}
        assert_eq!(event(ICON_ID as usize,WM_LBUTTONUP as isize),Some(Event::Open));
        assert_eq!(event(0,((ICON_ID<<16)|WM_LBUTTONUP) as isize),None);
        assert_eq!(event(2,WM_LBUTTONUP as isize),None);
    }
    #[test]
    fn context_menu_handles_both_shell_versions_and_ignores_other_icons(){
        assert_eq!(event(0,((ICON_ID<<16)|WM_CONTEXTMENU) as isize),Some(Event::Menu));
        assert_eq!(event(ICON_ID as usize,WM_RBUTTONUP as isize),Some(Event::Menu));
        assert_eq!(event(0,((2<<16)|WM_CONTEXTMENU) as isize),None);
    }
    pub(crate) unsafe fn check_menu(){
        let menu=Tray::create_menu();assert!(!menu.is_null());assert_eq!(GetMenuItemCount(menu),2);
        assert_eq!(GetMenuItemID(menu,0),crate::ui::APP_SETTINGS as u32);assert_eq!(GetMenuItemID(menu,1),crate::ui::EXIT as u32);
        for (index,expected) in ["设置","完全退出"].iter().enumerate(){let mut name=[0u16;32];let count=GetMenuStringW(menu,index as u32,name.as_mut_ptr(),32,MF_BYPOSITION);assert_eq!(&String::from_utf16_lossy(&name[..count as usize]),expected);}
        DestroyMenu(menu);
    }
}
