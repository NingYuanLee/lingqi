//! Application palette and read-only Windows app-color preference.
use std::sync::atomic::{AtomicBool,Ordering};
use windows_sys::Win32::{Foundation::*,System::{Registry::*,Threading::*}};

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub enum Choice{Light,#[default]Dark,System}
pub const CHOICES:[Choice;3]=[Choice::Light,Choice::Dark,Choice::System];
impl Choice{
    pub fn name(self)->&'static str{match self{Self::Light=>"light",Self::Dark=>"dark",Self::System=>"system"}}
    pub fn label(self)->&'static str{match self{Self::Light=>"亮浅色",Self::Dark=>"暗深色",Self::System=>"跟随系统"}}
    pub fn parse(value:&str)->Option<Self>{match value{"light"=>Some(Self::Light),"dark"=>Some(Self::Dark),"system"=>Some(Self::System),_=>None}}
}
#[derive(Clone,Copy)]
pub struct Palette{pub bg:u32,pub field:u32,pub ink:u32,pub muted:u32,pub jade:u32,pub rule:u32,pub pressed:u32}
const fn rgb(r:u32,g:u32,b:u32)->u32{r|(g<<8)|(b<<16)}
pub const DARK:Palette=Palette{bg:rgb(19,24,26),field:rgb(34,41,43),ink:rgb(237,242,236),muted:rgb(167,180,176),jade:rgb(161,231,196),rule:rgb(53,63,62),pressed:rgb(74,104,91)};
pub const LIGHT:Palette=Palette{bg:rgb(250,246,235),field:rgb(241,234,218),ink:rgb(54,62,58),muted:rgb(106,112,101),jade:rgb(44,110,83),rule:rgb(215,207,187),pressed:rgb(217,229,215)};
static LIGHT_ACTIVE:AtomicBool=AtomicBool::new(false);
pub fn is_light()->bool{LIGHT_ACTIVE.load(Ordering::Relaxed)}
pub fn for_mode(light:bool)->Palette{if light{LIGHT}else{DARK}}
pub fn palette()->Palette{for_mode(is_light())}
pub fn channels(color:u32)->[u8;3]{let[r,g,b,_]=color.to_le_bytes();[r,g,b]}
pub fn bg()->u32{palette().bg}
pub fn field()->u32{palette().field}
pub fn ink()->u32{palette().ink}
pub fn muted()->u32{palette().muted}
pub fn jade()->u32{palette().jade}
pub fn rule()->u32{palette().rule}
pub fn pressed()->u32{palette().pressed}
fn resolve(choice:Choice,system_light:bool)->bool{match choice{Choice::Light=>true,Choice::Dark=>false,Choice::System=>system_light}}
fn system_light()->bool{unsafe{
    let wide=|s:&str|s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();let mut value=0u32;let mut bytes=4u32;
    RegGetValueW(HKEY_CURRENT_USER,wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),wide("AppsUseLightTheme").as_ptr(),RRF_RT_REG_DWORD,std::ptr::null_mut(),(&mut value as *mut u32).cast(),&mut bytes)==ERROR_SUCCESS && value!=0
}}
pub fn apply(choice:Choice)->bool{
    let light=resolve(choice,choice==Choice::System && system_light());LIGHT_ACTIVE.swap(light,Ordering::Relaxed)!=light
}

/// Read-only registry change notification. The UI polls an event, never the
/// registry, on its existing low-frequency timer. This also covers changes
/// for which Windows did not deliver an ImmersiveColorSet broadcast.
pub struct Monitor{key:HKEY,event:HANDLE}
impl Monitor{
    pub fn new()->Self{unsafe{
        let mut key=std::ptr::null_mut();let mut opened=false;
        for path in ["Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize","Software\\Microsoft\\Windows\\CurrentVersion\\Themes"]{
            let path=path.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            if RegOpenKeyExW(HKEY_CURRENT_USER,path.as_ptr(),0,KEY_NOTIFY,&mut key)==ERROR_SUCCESS{opened=true;break;}
        }
        if !opened{return Self{key:std::ptr::null_mut(),event:std::ptr::null_mut()};}
        let event=CreateEventW(std::ptr::null(),0,0,std::ptr::null());
        let result=Self{key,event};if !event.is_null(){result.arm();}result
    }}
    unsafe fn arm(&self)->bool{RegNotifyChangeKeyValue(self.key,1,REG_NOTIFY_CHANGE_LAST_SET|REG_NOTIFY_CHANGE_NAME,self.event,1)==ERROR_SUCCESS}
    pub fn changed(&mut self)->bool{unsafe{
        if self.event.is_null() || WaitForSingleObject(self.event,0)!=WAIT_OBJECT_0{return false;}
        if !self.arm(){*self=Self::new();}true
    }}
}
impl Drop for Monitor{fn drop(&mut self){unsafe{if !self.key.is_null(){RegCloseKey(self.key);}if !self.event.is_null(){CloseHandle(self.event);}}}}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn explicit_choices_ignore_system_and_follow_system_tracks_both_modes(){
        for system in [false,true]{assert!(resolve(Choice::Light,system));assert!(!resolve(Choice::Dark,system));assert_eq!(resolve(Choice::System,system),system);}
        for choice in CHOICES{assert_eq!(Choice::parse(choice.name()),Some(choice));}assert_eq!(Choice::parse("invalid"),None);
    }
    #[test]
    fn cream_background_keeps_small_text_and_accents_readable(){
        let luminance=|color:u32|{let c=channels(color).map(|v|{let s=v as f64/255.;if s<=0.04045{s/12.92}else{((s+0.055)/1.055).powf(2.4)}});0.2126*c[0]+0.7152*c[1]+0.0722*c[2]};
        for color in [LIGHT.ink,LIGHT.muted,LIGHT.jade]{assert!((luminance(LIGHT.bg)+0.05)/(luminance(color)+0.05)>=4.5);}
        assert_eq!(channels(DARK.bg),[19,24,26]);
    }
}
