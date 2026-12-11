use std::{cell::RefCell,ptr::null_mut};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,UI::{HiDpi::GetDpiForWindow,Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Edge {Top,Bottom,Left,Right}
impl Edge {
    pub fn name(self)->&'static str {match self {Self::Top=>"top",Self::Bottom=>"bottom",Self::Left=>"left",Self::Right=>"right"}}
    pub fn parse(value:&str)->Option<Self>{match value {"top"=>Some(Self::Top),"bottom"=>Some(Self::Bottom),"left"=>Some(Self::Left),"right"=>Some(Self::Right),_=>None}}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Position {pub edge:Edge,pub fraction:f64,pub monitor_x:i32,pub monitor_y:i32}

fn clamp(value:i32,start:i32,span:i32)->i32{value.clamp(start,start+span.max(0))}
pub fn anchored(work:RECT,w:i32,h:i32,edge:Edge,fraction:f64)->POINT {
    let horizontal=(work.right-work.left-w).max(0);let vertical=(work.bottom-work.top-h).max(0);
    let fraction=fraction.clamp(0.,1.);
    match edge {
        Edge::Top=>POINT{x:work.left+(horizontal as f64*fraction).round() as i32,y:work.top},
        Edge::Bottom=>POINT{x:work.left+(horizontal as f64*fraction).round() as i32,y:work.top+vertical},
        Edge::Left=>POINT{x:work.left,y:work.top+(vertical as f64*fraction).round() as i32},
        Edge::Right=>POINT{x:work.left+horizontal,y:work.top+(vertical as f64*fraction).round() as i32},
    }
}
pub fn nearest(window:RECT,work:RECT)->(Edge,f64,POINT) {
    let w=window.right-window.left;let h=window.bottom-window.top;
    let candidates=[(Edge::Top,(window.top-work.top).abs()),(Edge::Bottom,(work.bottom-window.bottom).abs()),(Edge::Left,(window.left-work.left).abs()),(Edge::Right,(work.right-window.right).abs())];
    let edge=candidates.into_iter().min_by_key(|(_,distance)|*distance).unwrap().0;
    let (value,start,span)=match edge {Edge::Top|Edge::Bottom=>(window.left,work.left,(work.right-work.left-w).max(0)),_ =>(window.top,work.top,(work.bottom-work.top-h).max(0))};
    let fraction=if span==0 {0.} else {(clamp(value,start,span)-start) as f64/span as f64};
    (edge,fraction,anchored(work,w,h,edge,fraction))
}

struct Drag {mouse:POINT,window:RECT,moved:bool,pet:bool}
struct State {hwnd:HWND,drag:Option<Drag>}
thread_local!{static STATE:RefCell<Option<State>>=const {RefCell::new(None)};}
pub fn install(hwnd:HWND){STATE.with(|state|*state.borrow_mut()=Some(State{hwnd,drag:None}));}
pub fn uninstall(){STATE.with(|state|*state.borrow_mut()=None);}
pub fn shape_edge()->Option<Edge>{
    if crate::region_debug_enabled(){return None;}
    let moving=STATE.with(|s|s.try_borrow().ok().is_some_and(|s|s.as_ref().is_some_and(|s|s.drag.as_ref().is_some_and(|d|d.moved))));
    if moving{None}else{crate::settings::snapshot().dock.map(|p|p.edge)}
}
unsafe fn monitor_work(monitor:HMONITOR)->RECT {
    let mut info=MONITORINFO{cbSize:size_of::<MONITORINFO>() as u32,..Default::default()};
    GetMonitorInfoW(monitor,&mut info);info.rcWork
}
pub unsafe fn work_area(hwnd:HWND)->RECT {
    let dragging=STATE.with(|s|s.try_borrow().ok().is_some_and(|s|s.as_ref().is_some_and(|s|s.drag.is_some())));
    if dragging {return monitor_work(MonitorFromWindow(hwnd,MONITOR_DEFAULTTONEAREST));}
    let saved=crate::settings::snapshot().dock;
    let point=saved.map_or(POINT{x:0,y:0},|p|POINT{x:p.monitor_x,y:p.monitor_y});
    monitor_work(MonitorFromPoint(point,MONITOR_DEFAULTTONEAREST))
}
pub unsafe fn place(hwnd:HWND,w:i32,h:i32) {
    let work=work_area(hwnd);
    let dragging=STATE.with(|s|s.try_borrow().ok().is_some_and(|s|s.as_ref().is_some_and(|s|s.drag.is_some())));
    let p=crate::silhouette::padding(GetDpiForWindow(hwnd).max(96));
    let point=if dragging {
        let mut current=RECT::default();GetWindowRect(hwnd,&mut current);POINT{x:current.left,y:current.top}
    } else {
        let body=if let Some(saved)=crate::settings::snapshot().dock{anchored(work,w,h,saved.edge,saved.fraction)}
        else{POINT{x:work.left+(work.right-work.left-w)/2,y:work.top+(12*GetDpiForWindow(hwnd).max(96) as i32+48)/96}};
        POINT{x:body.x-p,y:body.y-p}
    };
    SetWindowPos(hwnd,HWND_TOPMOST,point.x,point.y,w+2*p,h+2*p,SWP_NOACTIVATE);
}
unsafe fn cursor_from_message(hwnd:HWND,lp:LPARAM)->POINT {
    let mut point=POINT{x:(lp as u16) as i16 as i32,y:((lp as usize>>16) as u16) as i16 as i32};
    ClientToScreen(hwnd,&mut point);point
}
pub unsafe fn forward_child(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM)->LRESULT {
    let parent=GetParent(hwnd);
    let mut point=POINT{x:(lp as u16) as i16 as i32,y:((lp as usize>>16) as u16) as i16 as i32};
    MapWindowPoints(hwnd,parent,&mut point,1);
    let packed=((point.x as u16 as u32)|((point.y as u16 as u32)<<16)) as LPARAM;
    SendMessageW(parent,msg,wp,packed)
}
pub unsafe fn handle(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM)->Option<LRESULT> {
    if !matches!(msg,WM_LBUTTONDOWN|WM_LBUTTONUP|WM_MOUSEMOVE|WM_CAPTURECHANGED|WM_CANCELMODE|WM_KEYDOWN){return None;}
    STATE.with(|slot|{
        let Ok(mut guard)=slot.try_borrow_mut() else{return None;};
        let state=guard.as_mut()?;if state.hwnd!=hwnd{return None;}
        match msg {
            WM_LBUTTONDOWN=>{
                let mut window=RECT::default();GetWindowRect(hwnd,&mut window);
                let mouse=cursor_from_message(hwnd,lp);let mut client=mouse;ScreenToClient(hwnd,&mut client);
                let child=ChildWindowFromPoint(hwnd,client);
                state.drag=Some(Drag{mouse,window,moved:false,pet:!child.is_null() && child!=hwnd});
                SetCapture(hwnd);Some(0)
            }
            WM_MOUSEMOVE|WM_LBUTTONUP if state.drag.is_some()=>{
                let point=cursor_from_message(hwnd,lp);
                let drag=state.drag.as_mut().unwrap();
                let (dx,dy)=(point.x-drag.mouse.x,point.y-drag.mouse.y);
                let threshold=(4*GetDpiForWindow(hwnd).max(96) as i32/96).max(4);
                let was_moved=drag.moved;
                if dx.abs()>=threshold || dy.abs()>=threshold {drag.moved=true;}
                if drag.moved && !was_moved{PostMessageW(hwnd,crate::ui::RELAYOUT,0,0);}
                if drag.moved {SetWindowPos(hwnd,null_mut(),drag.window.left+dx,drag.window.top+dy,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);}
                if msg==WM_LBUTTONUP {
                    let completed=state.drag.take().unwrap();let moved=completed.moved;
                    if GetCapture()==hwnd {ReleaseCapture();}
                    if !moved && completed.pet {PostMessageW(hwnd,crate::pet::PAT,0,0);}
                    if moved {
                        let mut window=RECT::default();GetWindowRect(hwnd,&mut window);
                        let body=crate::silhouette::body_rect(window,GetDpiForWindow(hwnd).max(96));
                        let work=monitor_work(MonitorFromRect(&body,MONITOR_DEFAULTTONEAREST));
                        let (edge,fraction,point)=nearest(body,work);let p=crate::silhouette::padding(GetDpiForWindow(hwnd).max(96));
                        SetWindowPos(hwnd,null_mut(),point.x-p,point.y-p,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);
                        let mut settings=crate::settings::snapshot();
                        settings.dock=Some(Position{edge,fraction,monitor_x:(work.left+work.right)/2,monitor_y:(work.top+work.bottom)/2});
                        if let Err(error)=crate::settings::save(settings) {MessageBoxW(hwnd,crate::wide(&format!("停靠位置无法保存：{error}")).as_ptr(),crate::wide("灵栖").as_ptr(),MB_OK|MB_ICONERROR);}
                        PostMessageW(hwnd,crate::ui::RELAYOUT,0,0);
                    }
                }
                Some(0)
            }
            WM_CAPTURECHANGED|WM_CANCELMODE|WM_KEYDOWN if state.drag.is_some() && (msg!=WM_KEYDOWN || wp==VK_ESCAPE as usize)=>{
                let drag=state.drag.take().unwrap();
                if drag.moved {SetWindowPos(hwnd,null_mut(),drag.window.left,drag.window.top,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);}
                if drag.moved{PostMessageW(hwnd,crate::ui::RELAYOUT,0,0);}
                if GetCapture()==hwnd {ReleaseCapture();}Some(0)
            }
            _=>None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x:i32,y:i32,w:i32,h:i32)->RECT{RECT{left:x,top:y,right:x+w,bottom:y+h}}
    #[test]
    fn all_four_edges_are_nearest_and_avoid_the_taskbar(){
        let work=rect(0,0,1920,1040);
        for (r,expected) in [(rect(500,5,400,64),Edge::Top),(rect(500,970,400,64),Edge::Bottom),(rect(8,400,400,64),Edge::Left),(rect(1500,400,400,64),Edge::Right)]{
            let (edge,_,p)=nearest(r,work);assert_eq!(edge,expected);
            assert!(p.x>=work.left && p.y>=work.top && p.x+400<=work.right && p.y+64<=work.bottom);
        }
    }
    #[test]
    fn negative_monitor_coordinates_and_resizing_preserve_the_anchor(){
        let work=rect(-1920,-200,1920,1040);
        let (_,fraction,point)=nearest(rect(-410,200,400,64),work);
        assert_eq!(point.x,-400);
        let resized=anchored(work,600,64,Edge::Right,fraction);
        assert_eq!(resized.x,-600);assert_eq!(resized.y,point.y);
    }
    #[test]
    fn oversized_windows_and_offscreen_positions_do_not_overflow_clamps(){
        let work=rect(0,0,300,200);let (edge,fraction,_)=nearest(rect(-400,-300,500,250),work);
        let point=anchored(work,500,250,edge,fraction);assert_eq!((point.x,point.y),(0,0));
    }
}
