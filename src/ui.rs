use crate::theme::{bg,field,ink,muted,jade,rule};
use crate::{battery_badge, bluetooth, calendar, codex, pet, screen, settings, weather, wide};
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread::JoinHandle,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[path="ui_settings.rs"]
mod settings_window;
pub(crate) const EXIT: usize = 11;
pub(crate) const APP_SETTINGS: usize = 200;
pub(crate) const APP_ASSISTANT: usize = 201;
pub(crate) const FIRST_THEME:usize=210;
pub(crate) const LAST_THEME:usize=FIRST_THEME+crate::theme::CHOICES.len()-1;
const RESET_HOME: usize = 202;
const NAV_FIRST: usize = 1000;
const DEFAULT_OUTPUT: &str = "输入问题后按 Enter 或点击「Codex 联网问答」，将本次主屏幕截图发送给 Codex。";
const QUESTION: usize = 14;
const OUTPUT: usize = 16;
const STATUS: usize = 17;
const CODEX: usize = 18;
const SPEED: usize = 19;
const TIME_ZONE: usize = 20;
const SETTINGS_STATUS: usize = 21;
const WEATHER_REFRESH: usize = 22;
const LOCATION_SETTINGS: usize = 23;
const WEATHER_OFF: usize = 24;
const WEATHER_SOURCE: usize = 25;
const BT_REFRESH: usize = 26;
const BT_SETTINGS: usize = 27;
const BT_LIST: usize = 28;
const BT_STATUS: usize = 29;
const BT_DETAILS: usize = 30;
const THEME:usize=31;
const DEFAULT_QUESTION: &str = "请概括我当前屏幕上显示的内容。";
pub(crate) const ACTION: u32 = WM_APP + 1;
pub(crate) const RELAYOUT: u32 = WM_APP + 2;
const THEME_CHANGED:u32=WM_APP+9;
const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

fn scale(n: i32, dpi: u32) -> i32 {
    (n * dpi as i32 + 48) / 96
}
unsafe fn dpi(hwnd: HWND) -> u32 {
    GetDpiForWindow(hwnd).max(96)
}
unsafe fn font(d: u32, size: i32, weight: i32, face: &str) -> HFONT {
    CreateFontW(
        -scale(size, d),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide(face).as_ptr(),
    )
}
unsafe fn text(
    dc: HDC,
    d: u32,
    x: i32,
    y: i32,
    value: &str,
    size: i32,
    color: u32,
    face: &str,
    weight: i32,
) {
    let f = font(d, size, weight, face);
    let old = SelectObject(dc, f);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as i32);
    let s = wide(value);
    TextOutW(
        dc,
        scale(x, d),
        scale(y, d),
        s.as_ptr(),
        (s.len() - 1) as i32,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
unsafe fn rounded(dc: HDC, rect: RECT, radius: i32, fill: u32, border: u32) {
    let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, fill);
    SetDCPenColor(dc, border);
    RoundRect(
        dc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius,
        radius,
    );
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}
unsafe fn line(dc: HDC, d: u32, x: i32, y: i32, width: i32, value: &str, size: i32, color: u32) {
    let f=font(d,size,400,"Microsoft YaHei UI");
    let old=SelectObject(dc,f);
    SetTextColor(dc,color); SetBkMode(dc,TRANSPARENT as i32);
    let mut bounds=rect(d,x,y,width,size+5);
    DrawTextW(dc,wide(value).as_ptr(),-1,&mut bounds,DT_SINGLELINE|DT_END_ELLIPSIS|DT_NOPREFIX);
    SelectObject(dc,old); DeleteObject(f);
}
fn rect(d: u32, x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: scale(x, d),
        top: scale(y, d),
        right: scale(x + w, d),
        bottom: scale(y + h, d),
    }
}
unsafe fn badge_label(dc:HDC,d:u32,center:i32,value:&str,color:u32) {
    let f=font(d,10,600,"Microsoft YaHei UI");let old=SelectObject(dc,f);
    SetTextColor(dc,color);SetBkMode(dc,TRANSPARENT as i32);
    let mut bounds=rect(d,center-23,45,46,15);
    DrawTextW(dc,wide(value).as_ptr(),-1,&mut bounds,DT_CENTER|DT_SINGLELINE|DT_NOPREFIX);
    SelectObject(dc,old);DeleteObject(f);
}
pub(crate) unsafe fn device_badge(dc:HDC,d:u32,center:i32,kind:bluetooth::DeviceKind,level:Option<u8>,stale:bool,label:&str) {
    let side=scale(36,d);
    let pixels=battery_badge::texture(side as usize,level,stale);
    let mut info=BITMAPINFO::default();
    info.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth=side;info.bmiHeader.biHeight=-side;
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;
    SetDIBitsToDevice(dc,scale(center-18,d),scale(6,d),side as u32,side as u32,0,0,0,side as u32,pixels.as_ptr().cast(),&info,DIB_RGB_COLORS);
    let size=match label.chars().count(){5.. =>7,4 if stale=>7,_=>8};
    let f=font(d,size,600,"Microsoft YaHei UI");let old=SelectObject(dc,f);
    let label=wide(label);let bounds=rect(d,center-16,16,28,16);
    let flags=DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_NOPREFIX;
    SetBkMode(dc,TRANSPARENT as i32);SetTextColor(dc,rgb(27,43,37));
    // A one-pixel dark edge keeps the white label readable even over a
    // full green/yellow battery, without covering the charge indicator.
    for (dx,dy) in [(-1,0),(1,0),(0,-1),(0,1)]{
        let mut outline=RECT{left:bounds.left+dx,top:bounds.top+dy,right:bounds.right+dx,bottom:bounds.bottom+dy};
        DrawTextW(dc,label.as_ptr(),-1,&mut outline,flags);
    }
    SetTextColor(dc,rgb(255,255,255));let mut bounds=bounds;DrawTextW(dc,label.as_ptr(),-1,&mut bounds,flags);
    SelectObject(dc,old);DeleteObject(f);
    let glyph_side=scale(14,d);let left=scale(center,d)-glyph_side/2;
    let glyph=battery_badge::device_texture(glyph_side as usize,kind,stale);
    info.bmiHeader.biWidth=glyph_side;info.bmiHeader.biHeight=-glyph_side;
    SetDIBitsToDevice(dc,left,scale(35,d),glyph_side as u32,glyph_side as u32,0,0,0,glyph_side as u32,glyph.as_ptr().cast(),&info,DIB_RGB_COLORS);
}
unsafe fn compact_bluetooth(dc:HDC,d:u32,width:i32) {
    let snapshot=battery_badge::snapshot();
    let layout=battery_badge::layout(snapshot.devices.len(),width);
    rounded(dc,rect(d,357,14,1,36),0,rule(),rule());
    let first=battery_badge::BASE_WIDTH+battery_badge::GAP+battery_badge::PITCH/2;
    if snapshot.devices.is_empty() {
        let label=if !snapshot.loaded {"读取中"} else if snapshot.stale {"未更新"} else {"无连接"};
        device_badge(dc,d,first,bluetooth::DeviceKind::Bluetooth,None,snapshot.stale,label);
    } else {
        for (index,device) in snapshot.devices.iter().take(layout.shown).enumerate() {
            let label=battery_badge::meter(device.level,snapshot.stale).1;
            device_badge(dc,d,first+index as i32*battery_badge::PITCH,device.kind,device.level,snapshot.stale,&label);
        }
        if layout.hidden>0 {
            let center=first+layout.shown as i32*battery_badge::PITCH;
            rounded(dc,rect(d,center-17,7,34,34),scale(34,d),field(),rule());
            text(dc,d,center-12,14,&format!("+{}",layout.hidden),14,jade(),"Segoe UI",600);
            badge_label(dc,d,center,"更多",muted());
        }
    }
}
unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dest = BeginPaint(hwnd, &mut ps);
    let mut area = RECT::default();
    GetClientRect(hwnd, &mut area);
    let dc = CreateCompatibleDC(dest);
    let mut info=BITMAPINFO::default();info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:area.right,biHeight:-area.bottom,biPlanes:1,biBitCount:32,..Default::default()};
    let mut bits=null_mut();let bmp=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);
    if bmp.is_null(){DeleteDC(dc);EndPaint(hwnd,&ps);return;}
    let old = SelectObject(dc, bmp);
    let d = dpi(hwnd);
    let brush = CreateSolidBrush(bg());
    FillRect(dc, &area, brush);
    DeleteObject(brush);
    let t = settings::clock();
    let calendar = calendar::for_date(t.wYear,t.wMonth,t.wDay);
    let clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
    let weather=weather::view();
    let inset=crate::silhouette::padding(d);
    SetViewportOrgEx(dc,inset,inset,null_mut());
        text(dc,d,73,4,&calendar.weekday,11,muted(),"Microsoft YaHei UI",400);
        text(dc, d, 73, 19, &clock, 23, ink(), "Segoe UI", 600);
        text(
            dc,
            d,
            141,
            28,
            &format!("{:02}", t.wSecond),
            13,
            jade(),
            "Consolas",
            400,
        );
        text(dc, d, 176, 7, &calendar.date, 12, ink(), "Microsoft YaHei UI", 400);
        text(dc, d, 176, 26, &calendar.lunar, 12, jade(), "Microsoft YaHei UI", 400);
        line(dc,d,176,45,176,&calendar.compact_hint,11,muted());
        let weather_x=if let Some(icon)=weather.icon{crate::weather_icon::draw(dc,d,73,46,16,icon,weather.stale);92}else{73};
        line(dc,d,weather_x,47,168-weather_x,&weather.compact,11,jade());
        compact_bluetooth(dc,d,(area.right-2*inset)*96/d as i32);
    SetViewportOrgEx(dc,0,0,null_mut());
    GdiFlush();
    let pixels=std::slice::from_raw_parts_mut(bits as *mut u8,(area.right*area.bottom*4) as usize);
    crate::material::finish_gdi(pixels);
    if !crate::material::present_ui(pixels,area.right,area.bottom){BitBlt(
        dest,
        ps.rcPaint.left,
        ps.rcPaint.top,
        ps.rcPaint.right - ps.rcPaint.left,
        ps.rcPaint.bottom - ps.rcPaint.top,
        dc,
        ps.rcPaint.left,
        ps.rcPaint.top,
        SRCCOPY,
    );}
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(hwnd, &ps);
}

unsafe fn window_text(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; GetWindowTextLengthW(hwnd) as usize + 1];
    let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..len as usize])
}
unsafe fn paint_button(item: &DRAWITEMSTRUCT) {
    let d = dpi(item.hwndItem);
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let id = item.CtlID as usize;
    let navigation = (NAV_FIRST..NAV_FIRST+settings_window::PAGE_COUNT).contains(&id);
    let selected = navigation && settings_window::page(GetParent(item.hwndItem)) as usize == id-NAV_FIRST;
    let primary = id == CODEX || selected;
    let fill = if disabled {
        field()
    } else if pressed {
        crate::theme::pressed()
    } else if primary {
        jade()
    } else {
        field()
    };
    let color = if disabled {
        muted()
    } else if primary && !pressed {
        bg()
    } else {
        ink()
    };
    let dc = item.hDC;
    // Owner-drawn controls own their corners as well.
    let bg = CreateSolidBrush(bg());
    FillRect(dc, &item.rcItem, bg);
    DeleteObject(bg);
    rounded(
        dc,
        item.rcItem,
        scale(16, d),
        fill,
        if item.itemState & ODS_FOCUS != 0 {
            ink()
        } else {
            fill
        },
    );
    let f = font(d, if item.CtlID as usize==WEATHER_SOURCE { 11 } else { 14 }, 600, "Microsoft YaHei UI");
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    let mut label_bounds = item.rcItem;
    DrawTextW(
        dc,
        wide(&window_text(item.hwndItem)).as_ptr(),
        -1,
        &mut label_bounds,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg==crate::tray::CALLBACK{crate::tray::on_callback(hwnd,wp,lp);return 0;}
    if msg!=0 && msg==crate::tray::taskbar_created(){PostMessageW(hwnd,crate::tray::RECREATE,0,0);return 0;}
    if let Some(result)=crate::dock::handle(hwnd,msg,wp,lp){return result;}
    match msg {
        WM_PAINT => { paint(hwnd); 0 }
        WM_ERASEBKGND => 1,
        WM_RBUTTONUP | WM_CONTEXTMENU => { PostMessageW(hwnd,pet::MENU,0,0); 0 }
        WM_COMMAND => { PostMessageW(hwnd,ACTION,wp&0xffff,0); 0 }
        WM_DEVICECHANGE => {PostMessageW(hwnd,ACTION,BT_REFRESH,0);DefWindowProcW(hwnd,msg,wp,lp)}
        WM_WINDOWPOSCHANGED=>{crate::silhouette::sync(hwnd);DefWindowProcW(hwnd,msg,wp,lp)}
        WM_SHOWWINDOW=>{if wp==0{crate::silhouette::hide(hwnd);}else{PostMessageW(hwnd,RELAYOUT,0,0);}DefWindowProcW(hwnd,msg,wp,lp)}
        WM_DPICHANGED | WM_DISPLAYCHANGE => { PostMessageW(hwnd,RELAYOUT,0,0); 0 }
        WM_SETTINGCHANGE=>{PostMessageW(hwnd,THEME_CHANGED,0,0);PostMessageW(hwnd,RELAYOUT,0,0);0}
        WM_THEMECHANGED|WM_SYSCOLORCHANGE=>{PostMessageW(hwnd,THEME_CHANGED,0,0);DefWindowProcW(hwnd,msg,wp,lp)}
        WM_DWMCOMPOSITIONCHANGED=>{PostMessageW(hwnd,RELAYOUT,0,0);0}
        WM_DESTROY => {crate::silhouette::uninstall(hwnd);PostQuitMessage(0);0}
        _ => DefWindowProcW(hwnd,msg,wp,lp),
    }
}

struct Island {
    hwnd: HWND,
    panel: Option<settings_window::Window>,
    pending: Option<Receiver<Result<String,String>>>,
    closing: Arc<AtomicBool>,
    codex_worker: Option<JoinHandle<()>>,
    weather: weather::Controller,
    bluetooth: bluetooth::Controller,
    bluetooth_devices: Vec<bluetooth::Device>,
    bluetooth_status: String,
    bluetooth_error: Option<String>,
}
impl Island {
    unsafe fn new(hwnd:HWND)->Result<Self,String>{
        crate::silhouette::install(hwnd)?;
        let mut island=Self{hwnd,panel:None,pending:None,closing:Arc::new(AtomicBool::new(false)),codex_worker:None,
            weather:weather::Controller::new(),bluetooth:bluetooth::Controller::new(),bluetooth_devices:Vec::new(),
            bluetooth_status:"正在读取…".into(),bluetooth_error:None};
        island.layout();Ok(island)
    }
    unsafe fn panel_hwnd(&self)->HWND {self.panel.as_ref().map_or(self.hwnd,|p|p.hwnd)}
    unsafe fn child(&self,id:usize)->HWND {self.panel.as_ref().map_or(null_mut(),|p|GetDlgItem(p.hwnd,id as i32))}
    unsafe fn set(&self,id:usize,value:&str){let child=self.child(id);if !child.is_null(){SetWindowTextW(child,wide(value).as_ptr());}}
    unsafe fn open_settings(&mut self,target:Option<settings_window::Page>){
        if self.panel.is_none(){
            match settings_window::Window::new(self.hwnd){
                Ok(panel)=>{self.panel=Some(panel);self.sync_settings();self.populate_bluetooth(None,0);}
                Err(error)=>{MessageBoxW(self.hwnd,wide(&error).as_ptr(),wide("设置窗口无法打开").as_ptr(),MB_OK|MB_ICONERROR);return;}
            }
        }
        self.panel.as_ref().unwrap().show(target);
    }
    unsafe fn sync_settings(&self){
        let current=settings::snapshot();
        let speed=settings::SPEEDS.iter().position(|&s|s==current.animation_speed).unwrap_or(3);
        let zone=settings::time_zones().iter().position(|z|z.key==current.time_zone).unwrap_or(0);
        SendMessageW(self.child(SPEED),CB_SETCURSEL,speed,0);SendMessageW(self.child(TIME_ZONE),CB_SETCURSEL,zone,0);
        let theme=crate::theme::CHOICES.iter().position(|&choice|choice==current.theme).unwrap_or(1);SendMessageW(self.child(THEME),CB_SETCURSEL,theme,0);
    }
    unsafe fn repaint_theme(&mut self,pet:&mut pet::Pet){
        self.layout();pet.layout(false);pet.tick();UpdateWindow(pet.hwnd);
        InvalidateRect(self.hwnd,null(),0);
        UpdateWindow(self.hwnd);
        if let Some(panel)=&self.panel{settings_window::apply_theme(panel.hwnd);}
    }
    unsafe fn refresh_theme(&mut self,pet:&mut pet::Pet){
        if crate::theme::apply(settings::snapshot().theme){self.repaint_theme(pet);}
    }
    unsafe fn change_theme(&mut self,pet:&mut pet::Pet){
        let selected=SendMessageW(self.child(THEME),CB_GETCURSEL,0,0);let Some(&choice)=crate::theme::CHOICES.get(selected as usize)else{return;};
        self.select_theme(choice,pet);
    }
    unsafe fn select_theme(&mut self,choice:crate::theme::Choice,pet:&mut pet::Pet){
        let mut current=settings::snapshot();current.theme=choice;
        match settings::save(current){
            Ok(())=>{self.refresh_theme(pet);if self.panel.is_some(){self.sync_settings();}self.set(SETTINGS_STATUS,"主题已保存");InvalidateRect(self.panel_hwnd(),null(),0);}
            Err(error)=>{self.sync_settings();self.set(SETTINGS_STATUS,"保存失败，已恢复原主题");MessageBoxW(self.panel_hwnd(),wide(&error.to_string()).as_ptr(),wide("主题设置").as_ptr(),MB_OK|MB_ICONERROR);}
        }
    }
    unsafe fn change_settings(&self,pet:&mut pet::Pet){
        let speed=SendMessageW(self.child(SPEED),CB_GETCURSEL,0,0);let zone=SendMessageW(self.child(TIME_ZONE),CB_GETCURSEL,0,0);
        let (Some(&speed),Some(zone))=(settings::SPEEDS.get(speed as usize),settings::time_zones().get(zone as usize)) else{return;};
        match settings::save(settings::Settings{animation_speed:speed,time_zone:zone.key.clone(),..settings::snapshot()}){
            Ok(())=>{pet.set_playback_speed(speed);self.set(SETTINGS_STATUS,"设置已保存");InvalidateRect(self.hwnd,null(),0);InvalidateRect(self.panel_hwnd(),null(),0);}
            Err(error)=>{self.sync_settings();self.set(SETTINGS_STATUS,"保存失败，已恢复原设置");MessageBoxW(self.panel_hwnd(),wide(&error.to_string()).as_ptr(),wide("灵栖设置").as_ptr(),MB_OK|MB_ICONERROR);}
        }
    }
    unsafe fn layout(&mut self){
        let d=dpi(self.hwnd);let work=crate::dock::work_area(self.hwnd);
        let w=scale(battery_badge::layout(battery_badge::snapshot().devices.len(),(work.right-work.left)*96/d as i32).width,d);
        let h=scale(64,d);let padding=crate::silhouette::padding(d);
        if let Err(error)=crate::silhouette::configure(self.hwnd,w,h,d,crate::dock::shape_edge()){
            MessageBoxW(self.hwnd,wide(&error).as_ptr(),wide("灵动岛轮廓").as_ptr(),MB_OK|MB_ICONERROR);return;
        }
        if crate::region_debug_enabled(){
            let x=GetSystemMetrics(SM_CXSCREEN)/2-scale(7,d)-(scale(60,d) as f32*0.46).round() as i32;
            let y=GetSystemMetrics(SM_CYSCREEN)/2-scale(2,d)-(scale(60,d) as f32*0.44).round() as i32;
            SetWindowPos(self.hwnd,HWND_TOPMOST,x-padding,y-padding,w+2*padding,h+2*padding,SWP_NOACTIVATE);
        } else {crate::dock::place(self.hwnd,w,h);}
        InvalidateRect(self.hwnd,null(),0);
    }
    unsafe fn populate_bluetooth(&self,identity:Option<String>,top:usize){
        let list=self.child(BT_LIST);if list.is_null(){return;}
        self.set(BT_STATUS,&self.bluetooth_status);SendMessageW(list,WM_SETREDRAW,0,0);SendMessageW(list,LB_RESETCONTENT,0,0);
        if self.bluetooth_devices.is_empty(){
            let empty=self.bluetooth_error.as_deref().unwrap_or("暂无已连接设备，请连接蓝牙设备后刷新");SendMessageW(list,LB_ADDSTRING,0,wide(empty).as_ptr() as isize);
        }else{for device in &self.bluetooth_devices{SendMessageW(list,LB_ADDSTRING,0,wide(&device.row()).as_ptr() as isize);}}
        if let Some(index)=identity.and_then(|key|self.bluetooth_devices.iter().position(|device|device.key==key)){SendMessageW(list,LB_SETCURSEL,index,0);}
        SendMessageW(list,LB_SETTOPINDEX,top.min(self.bluetooth_devices.len().saturating_sub(1)),0);
        SendMessageW(list,WM_SETREDRAW,1,0);InvalidateRect(list,null(),0);
    }
    unsafe fn start(&mut self,pet:&mut pet::Pet){
        if self.pending.is_some() || self.panel.is_none(){return;}
        let mut question=window_text(self.child(QUESTION)).trim().to_string();if question.is_empty(){question=DEFAULT_QUESTION.into();}
        let panel=self.panel.as_ref().unwrap();let visible=panel.visible();panel.hide();ShowWindow(self.hwnd,SW_HIDE);DwmFlush();
        let captured=screen::capture(1600);ShowWindow(self.hwnd,SW_SHOWNA);if visible{panel.show(None);}
        let frame=match captured{Ok(f)=>f,Err(e)=>{pet.react(6,3.0);self.set(STATUS,"截屏失败");self.set(OUTPUT,&e);return;}};
        self.set(STATUS,"正在等待 Codex…");self.set(OUTPUT,"");EnableWindow(self.child(CODEX),0);
        let(tx,rx)=mpsc::channel();self.pending=Some(rx);let closing=Arc::clone(&self.closing);
        self.codex_worker=Some(std::thread::spawn(move||{let _=tx.send(codex::ask(frame,&question,&closing));}));
    }
    unsafe fn tick(&mut self,pet:&mut pet::Pet){
        self.weather.tick();
        if let Some(update)=self.bluetooth.tick(){
            if !update.pending{
                let old_count=battery_badge::snapshot().devices.len();battery_badge::update(&update.devices,update.error.is_some());
                let work=crate::dock::work_area(self.hwnd);let available=(work.right-work.left)*96/dpi(self.hwnd) as i32;
                if battery_badge::layout(old_count,available).width!=battery_badge::layout(update.devices.len(),available).width{self.layout();pet.layout(false);pet.tick();}
            }
            let list=self.child(BT_LIST);let selected=SendMessageW(list,LB_GETCURSEL,0,0);
            let identity=self.bluetooth_devices.get(selected as usize).map(|d|d.key.clone());let top=SendMessageW(list,LB_GETTOPINDEX,0,0).max(0) as usize;
            self.bluetooth_devices=update.devices;self.bluetooth_status=update.status;self.bluetooth_error=update.error;
            self.populate_bluetooth(identity,top);
        }
        let button=self.child(WEATHER_REFRESH);let label=if settings::snapshot().weather_enabled{"刷新天气"}else{"定位天气"};
        if !button.is_null() && window_text(button)!=label{self.set(WEATHER_REFRESH,label);}
        let mut bounds=RECT::default();GetClientRect(self.hwnd,&mut bounds);bounds.left=scale(70,dpi(self.hwnd))+crate::silhouette::padding(dpi(self.hwnd));InvalidateRect(self.hwnd,&bounds,0);
        if let Some(panel)=&self.panel{if panel.visible() && IsIconic(panel.hwnd)==0{InvalidateRect(panel.hwnd,null(),0);}}
        let Some(rx)=&self.pending else{return;};
        let result=match rx.try_recv(){Ok(r)=>r,Err(mpsc::TryRecvError::Empty)=>return,Err(_)=>Err("处理已中断，请重试。".into())};
        self.pending=None;if let Some(worker)=self.codex_worker.take(){let _=worker.join();}
        let(status,result)=match result{Ok(s)=>{pet.react(4,3.0);("已完成",s)},Err(s)=>{pet.react(7,3.0);("未完成",s)}};
        self.set(STATUS,status);self.set(OUTPUT,&result.replace("\r\n","\n").replace('\n',"\r\n"));EnableWindow(self.child(CODEX),1);
    }
    unsafe fn action(&mut self,id:usize,pet:&mut pet::Pet){
        match id{
            APP_SETTINGS=>self.open_settings(None),APP_ASSISTANT=>self.open_settings(Some(settings_window::Page::Assistant)),
            EXIT=>{self.closing.store(true,Ordering::Relaxed);if let Some(panel)=&self.panel{panel.hide();}DestroyWindow(self.hwnd);}
            RESET_HOME=>{let mut current=settings::snapshot();current.dock=None;match settings::save(current){
                Ok(())=>{self.layout();pet.layout(false);self.set(SETTINGS_STATUS,"已恢复主屏顶部居中");}
                Err(e)=>{MessageBoxW(self.panel_hwnd(),wide(&e.to_string()).as_ptr(),wide("停靠位置保存失败").as_ptr(),MB_OK|MB_ICONERROR);}
            }}
            CODEX=>self.start(pet),SPEED|TIME_ZONE if self.panel.is_some()=>self.change_settings(pet),
            THEME if self.panel.is_some()=>self.change_theme(pet),
            FIRST_THEME..=LAST_THEME=>self.select_theme(crate::theme::CHOICES[id-FIRST_THEME],pet),
            WEATHER_REFRESH if self.panel.is_some()=>{SetForegroundWindow(self.panel_hwnd());self.weather.request();}
            WEATHER_OFF=>{if let Err(e)=self.weather.disable(){MessageBoxW(self.panel_hwnd(),wide(&e).as_ptr(),wide("天气设置保存失败").as_ptr(),MB_OK|MB_ICONERROR);}}
            LOCATION_SETTINGS|WEATHER_SOURCE|BT_SETTINGS=>{
                let url=match id{LOCATION_SETTINGS=>"ms-settings:privacy-location",BT_SETTINGS=>"ms-settings:bluetooth",_=>"https://open-meteo.com/"};
                windows_sys::Win32::UI::Shell::ShellExecuteW(self.panel_hwnd(),wide("open").as_ptr(),wide(url).as_ptr(),null(),null(),SW_SHOWNORMAL);
            }
            BT_REFRESH=>{if self.bluetooth.refresh(){self.bluetooth_status="正在读取…".into();self.set(BT_STATUS,&self.bluetooth_status);}}
            BT_DETAILS if self.panel.is_some()=>{let index=SendMessageW(self.child(BT_LIST),LB_GETCURSEL,0,0);if let Some(device)=self.bluetooth_devices.get(index as usize){MessageBoxW(self.panel_hwnd(),wide(&device.detail()).as_ptr(),wide("蓝牙设备电量").as_ptr(),MB_OK);}}
            pet::AUTOMATIC|pet::FIRST_MOOD..=pet::LAST_MOOD=>pet.command(id),_=>{}
        }
    }
}

pub fn run() -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(if cfg!(test) {
            "LingqiDesktopIslandTest"
        } else {
            "LingqiDesktopIsland"
        });
        let existing = FindWindowW(class.as_ptr(), null());
        if std::env::args_os().any(|arg|arg=="--quit"){
            if !existing.is_null(){PostMessageW(existing,ACTION,EXIT,0);}
            return Ok(());
        }
        if !existing.is_null() {
            if std::env::args_os().any(|arg|arg=="--settings") {PostMessageW(existing,ACTION,APP_SETTINGS,0);}
            SetForegroundWindow(existing);
            return Ok(());
        }
        crate::theme::apply(settings::snapshot().theme);
        let mut theme_monitor=crate::theme::Monitor::new();
        let _apartment=weather::Apartment::ui()?;
        // Resolve today's calendar before showing the window or starting
        // the frame clock, so first-use calendar work cannot stall a frame.
        let today = settings::clock();
        let _ = calendar::for_date(today.wYear,today.wMonth,today.wDay);
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: LoadIconW(instance,1usize as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("灵栖 · 桌面灵动岛").as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            152,
            44,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        crate::dock::install(hwnd);
        let mut island = Island::new(hwnd)?;
        let mut pet = pet::Pet::new(hwnd)?;
        let mut tray=crate::tray::Tray::new(hwnd)?;
        SetTimer(hwnd, 1, 500, None);
        let mut frame_clock = crate::performance::FrameClock::new()?;
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if IsWindowVisible(hwnd)==0 {ShowWindow(hwnd,SW_SHOWNOACTIVATE);}
        if std::env::args_os().any(|arg|arg=="--settings") {island.open_settings(None);}
        let mut msg = MSG::default();
        let mut frame_ready = false;
        loop {
            if frame_ready || frame_clock.due() {
                pet.tick();
                UpdateWindow(pet.hwnd);
                frame_clock.advance()?;
                frame_ready = false;
            }
            if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                frame_ready = frame_clock.wait()?;
                continue;
            }
            if msg.message == WM_QUIT {
                break;
            }
            match msg.message {
                ACTION => island.action(msg.wParam, &mut pet),
                pet::MENU => pet.menu(),
                pet::PAT => pet.pat(),
                crate::tray::MENU=>tray.menu(msg.wParam,msg.lParam),
                crate::tray::RECREATE=>tray.recreate(),
                THEME_CHANGED=>island.refresh_theme(&mut pet),
                RELAYOUT => {
                    island.layout();
                    pet.layout(false);
                    pet.tick();
                }
                WM_TIMER if msg.hwnd == hwnd && msg.wParam == 1 => {if theme_monitor.changed(){island.refresh_theme(&mut pet);}tray.tick();island.tick(&mut pet);}
                WM_KEYDOWN if msg.wParam==VK_ESCAPE as usize && island.panel.as_ref().is_some_and(|p|msg.hwnd==p.hwnd || IsChild(p.hwnd,msg.hwnd)!=0)=>{
                    island.panel.as_ref().unwrap().hide();
                }
                WM_KEYDOWN
                    if msg.wParam == VK_RETURN as usize && msg.hwnd == island.child(QUESTION) =>
                {
                    island.action(CODEX, &mut pet)
                }
                _ => {
                    let handled=island.panel.as_ref().is_some_and(|p|p.visible() && (msg.hwnd==p.hwnd || IsChild(p.hwnd,msg.hwnd)!=0) && IsDialogMessageW(p.hwnd,&msg)!=0);
                    if !handled {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
        crate::dock::uninstall();
        drop(tray);
        drop(island.panel.take());
        island.closing.store(true, Ordering::Relaxed);
        if let Some(worker) = island.codex_worker.take() {
            let _ = worker.join();
        }
        Ok(())
    }
}

#[test]
#[ignore = "opens an interactive window for desktop integration checks"]
fn isolated_desktop_window() {
    run().unwrap();
}

#[cfg(test)]
unsafe fn capture_theme_preview(hwnd:HWND,name:&str){
    #[link(name="user32")]
    unsafe extern "system"{#[link_name="PrintWindow"]fn print_window(hwnd:HWND,dc:HDC,flags:u32)->i32;}
    let mut bounds=RECT::default();GetWindowRect(hwnd,&mut bounds);let(w,h)=(bounds.right-bounds.left,bounds.bottom-bounds.top);
    let dc=CreateCompatibleDC(null_mut());let mut info=BITMAPINFO::default();info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,..Default::default()};
    let mut bits=null_mut();let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);assert!(!bitmap.is_null());let old=SelectObject(dc,bitmap);
    RedrawWindow(hwnd,null(),null_mut(),RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN|RDW_UPDATENOW|RDW_FRAME);
    DwmFlush();
    assert_ne!(print_window(hwnd,dc,2),0);GdiFlush();let mut pixels=std::slice::from_raw_parts(bits as *const u8,(w*h*4) as usize).to_vec();
    for pixel in pixels.chunks_exact_mut(4){pixel.swap(0,2);pixel[3]=255;}
    SelectObject(dc,old);DeleteObject(bitmap);DeleteDC(dc);
    let folder=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Lingqi/Themes");std::fs::create_dir_all(&folder).unwrap();
    let mut encoder=png::Encoder::new(std::fs::File::create(folder.join(format!("{name}.png"))).unwrap(),w as u32,h as u32);encoder.set_color(png::ColorType::Rgba);encoder.set_depth(png::BitDepth::Eight);encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

#[test]
#[ignore="creates native settings/tray windows; requires an Explorer notification area"]
fn settings_tray_lifecycle(){
    unsafe{
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let preferences=settings::snapshot();let _apartment=weather::Apartment::ui().unwrap();
        crate::theme::apply(preferences.theme);
        let class=wide("LingqiTrayLifecycleTest");let instance=GetModuleHandleW(null());
        let wc=WNDCLASSW{lpfnWndProc:Some(procedure),hInstance:instance,lpszClassName:class.as_ptr(),..Default::default()};
        assert_ne!(RegisterClassW(&wc),0);
        let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW,class.as_ptr(),wide("灵栖托盘验证").as_ptr(),WS_POPUP,0,0,152,44,null_mut(),null_mut(),instance,null());
        assert!(!hwnd.is_null());crate::dock::install(hwnd);
        let mut island=Island::new(hwnd).unwrap();let mut pet=pet::Pet::new(hwnd).unwrap();
        ShowWindow(hwnd,SW_SHOWNOACTIVATE);if IsWindowVisible(hwnd)==0{ShowWindow(hwnd,SW_SHOWNOACTIVATE);}
        let fringe=crate::silhouette::fringe_window(hwnd);assert!(!fringe.is_null());assert_ne!(IsWindowVisible(fringe),0);
        let p=crate::silhouette::padding(dpi(hwnd));
        let clip=CreateRectRgn(0,0,0,0);assert_ne!(GetWindowRgn(hwnd,clip),0);
        assert_eq!(PtInRegion(clip,0,0),0,"transparent padding must not intercept desktop clicks");assert_ne!(PtInRegion(clip,p+scale(200,dpi(hwnd)),p+scale(32,dpi(hwnd))),0);DeleteObject(clip);
        let mut before=RECT::default();GetWindowRect(hwnd,&mut before);
        let content_hit=WindowFromPoint(POINT{x:before.left+p+scale(200,dpi(hwnd)),y:before.top+p+scale(32,dpi(hwnd))});
        assert_ne!(content_hit,fringe,"transparent fringe interior must pass mouse input to the content");
        let padding_hit=WindowFromPoint(POINT{x:before.right-p/2,y:before.top+p+scale(32,dpi(hwnd))});
        assert_ne!(padding_hit,fringe,"transparent fringe padding must pass mouse input through");assert_ne!(padding_hit,hwnd);
        let point=|x:i32,y:i32|((x as u16 as u32)|((y as u16 as u32)<<16)) as isize;
        SendMessageW(hwnd,WM_LBUTTONDOWN,1,point(p+scale(100,dpi(hwnd)),p+scale(24,dpi(hwnd))));
        let delta=scale(20,dpi(hwnd));
        SendMessageW(hwnd,WM_MOUSEMOVE,1,point(p+scale(100,dpi(hwnd))+delta,p+scale(24,dpi(hwnd))));
        assert_eq!(crate::dock::shape_edge(),None);island.layout();pet.layout(false);
        let mut moved=RECT::default();GetWindowRect(hwnd,&mut moved);assert_eq!((moved.left,moved.top),(before.left+delta,before.top),"switching to four rounded corners must not move the content");
        SendMessageW(hwnd,WM_CANCELMODE,0,0);island.layout();pet.layout(false);
        GetWindowRect(hwnd,&mut moved);assert_eq!((moved.left,moved.top),(before.left,before.top));
        ShowWindow(hwnd,SW_HIDE);assert_eq!(IsWindowVisible(fringe),0,"screenshot hiding must include the antialias fringe");
        ShowWindow(hwnd,SW_SHOWNOACTIVATE);assert_ne!(IsWindowVisible(fringe),0);
        let mut tray=crate::tray::Tray::new(hwnd).unwrap();assert!(tray.registered(),"Explorer did not register the tray icon");
        crate::tray::tests::check_menu();
        island.action(APP_SETTINGS,&mut pet);let panel=island.panel_hwnd();
        assert_ne!(IsWindowVisible(panel),0);assert_eq!(IsIconic(panel),0);
        assert_ne!(GetWindowLongPtrW(panel,GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW,0);
        assert_eq!(SendMessageW(island.child(THEME),CB_GETCOUNT,0,0),3);
        island.open_settings(Some(settings_window::Page::Theme));
        for (index,choice) in crate::theme::CHOICES.into_iter().enumerate(){
            crate::theme::apply(choice);island.repaint_theme(&mut pet);SendMessageW(island.child(THEME),CB_SETCURSEL,index,0);
            assert!(crate::silhouette::fringe_matches_background(hwnd),"theme changes must update the antialias fringe");
            let pet_dc=GetWindowLongPtrW(pet.hwnd,GWLP_USERDATA) as HDC;
            let [r,g,b]=crate::theme::channels(crate::theme::bg());let alpha:u8=if crate::material::active(){0}else{255};
            let premultiply=|c:u8|((u16::from(c)*u16::from(alpha)+127)/255) as u32;
            assert_eq!(GetPixel(pet_dc,0,0),rgb(premultiply(r),premultiply(g),premultiply(b)),"pet corners must share the translucent theme tint");
            GetWindowRect(hwnd,&mut moved);assert_eq!((moved.left,moved.top),(before.left,before.top),"theme changes must not move the island");
            UpdateWindow(panel);capture_theme_preview(panel,&format!("settings-{}",choice.name()));capture_theme_preview(hwnd,&format!("island-{}",choice.name()));
            if crate::material::active(){
                let mut backdrop=0i32;
                assert_eq!(windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(hwnd,38,(&mut backdrop as *mut i32).cast(),4),0);
                assert_eq!(backdrop,1,"the rectangular system backdrop must be disabled");
            }
        }
        crate::theme::apply(preferences.theme);island.repaint_theme(&mut pet);island.sync_settings();
        ShowWindow(panel,SW_MINIMIZE);
        assert_ne!(IsWindowVisible(panel),0,"minimized window must retain its taskbar entry");assert_ne!(IsIconic(panel),0);
        island.open_settings(None);assert_eq!(island.panel_hwnd(),panel);assert_eq!(IsIconic(panel),0);
        SendMessageW(panel,WM_CLOSE,0,0);
        assert_eq!(IsWindowVisible(panel),0,"closed settings must hide their taskbar window");assert_ne!(IsWindow(hwnd),0);assert!(tray.registered());
        SendMessageW(hwnd,crate::tray::CALLBACK,0,((1u32<<16)|windows_sys::Win32::UI::Shell::NIN_SELECT) as isize);
        let mut message=MSG::default();assert_ne!(PeekMessageW(&mut message,hwnd,ACTION,ACTION,PM_REMOVE),0);
        assert_eq!(message.wParam,APP_SETTINGS);island.action(message.wParam,&mut pet);
        assert_eq!(island.panel_hwnd(),panel);assert_ne!(IsWindowVisible(panel),0);
        tray.recreate();assert!(tray.registered(),"repeated tray registration must not duplicate or lose the icon");
        let id=windows_sys::Win32::UI::Shell::NOTIFYICONIDENTIFIER{cbSize:size_of::<windows_sys::Win32::UI::Shell::NOTIFYICONIDENTIFIER>() as u32,hWnd:hwnd,uID:1,
            guidItem:windows_sys::core::GUID::from_u128(0x07a2c321_5de8_49ae_942b_1ae1d5dcd402)};
        // Simulate Explorer losing only this test icon, without restarting
        // the user's Explorer process or disturbing other notification icons.
        let lost=windows_sys::Win32::UI::Shell::NOTIFYICONDATAW{cbSize:size_of::<windows_sys::Win32::UI::Shell::NOTIFYICONDATAW>() as u32,hWnd:hwnd,uID:1,guidItem:id.guidItem,uFlags:windows_sys::Win32::UI::Shell::NIF_GUID,..Default::default()};
        windows_sys::Win32::UI::Shell::Shell_NotifyIconW(windows_sys::Win32::UI::Shell::NIM_DELETE,&lost);assert!(!tray.registered());
        SendMessageW(hwnd,crate::tray::taskbar_created(),0,0);
        assert_ne!(PeekMessageW(&mut message,hwnd,crate::tray::RECREATE,crate::tray::RECREATE,PM_REMOVE),0);
        tray.recreate();assert!(tray.registered(),"Explorer recreation must restore the icon");
        island.action(EXIT,&mut pet);assert_eq!(IsWindow(hwnd),0);assert!(island.closing.load(Ordering::Relaxed));
        drop(tray);drop(island.panel.take());crate::dock::uninstall();
        let mut bounds=RECT::default();assert_ne!(windows_sys::Win32::UI::Shell::Shell_NotifyIconGetRect(&id,&mut bounds),0,"fully exiting must remove the tray icon");
        assert_eq!(IsWindow(panel),0);assert_eq!(settings::snapshot(),preferences);
        assert_eq!(IsWindow(fringe),0,"fully exiting must remove the contour window");
    }
}

#[test]
#[ignore="opens a short-lived taskbar-visible material preview for visual inspection"]
fn native_material_preview(){unsafe{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _apartment=weather::Apartment::ui().unwrap();crate::theme::apply(settings::snapshot().theme);
    let class=wide("LingqiMaterialPreview");let instance=GetModuleHandleW(null());
    let wc=WNDCLASSW{lpfnWndProc:Some(procedure),hInstance:instance,lpszClassName:class.as_ptr(),..Default::default()};assert_ne!(RegisterClassW(&wc),0);
    let hwnd=CreateWindowExW(WS_EX_APPWINDOW|WS_EX_TOPMOST,class.as_ptr(),wide("灵栖 · 材质预览").as_ptr(),WS_POPUP|WS_CLIPCHILDREN,0,0,152,44,null_mut(),null_mut(),instance,null());assert!(!hwnd.is_null());
    crate::dock::install(hwnd);let mut island=Island::new(hwnd).unwrap();let mut pet=pet::Pet::new(hwnd).unwrap();
    ShowWindow(hwnd,SW_SHOWNOACTIVATE);ShowWindow(hwnd,SW_SHOWNOACTIVATE);
    let mut bounds=RECT::default();GetWindowRect(hwnd,&mut bounds);let work=crate::dock::work_area(hwnd);
    SetWindowPos(hwnd,HWND_TOPMOST,(work.left+work.right-bounds.right+bounds.left)/2,(work.top+work.bottom-bounds.bottom+bounds.top)/2,0,0,SWP_NOSIZE|SWP_NOACTIVATE);
    let started=std::time::Instant::now();let mut tick=std::time::Instant::now();
    while started.elapsed().as_secs()<40{
        let mut message=MSG::default();while PeekMessageW(&mut message,null_mut(),0,0,PM_REMOVE)!=0{if message.message==RELAYOUT{continue;}TranslateMessage(&message);DispatchMessageW(&message);}
        pet.tick();UpdateWindow(pet.hwnd);if tick.elapsed().as_millis()>500{island.tick(&mut pet);tick=std::time::Instant::now();}
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    DestroyWindow(hwnd);crate::dock::uninstall();
}}

#[test]
#[ignore="checks actual compositor output against a controlled native background"]
fn composed_contour_has_no_rectangular_backing(){unsafe{
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _apartment=weather::Apartment::ui().unwrap();let preferences=settings::snapshot();crate::theme::apply(preferences.theme);
    unsafe extern "system" fn backdrop(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
        if msg==WM_PAINT{let mut ps=PAINTSTRUCT::default();let dc=BeginPaint(hwnd,&mut ps);let brush=CreateSolidBrush(GetWindowLongPtrW(hwnd,GWLP_USERDATA) as u32);FillRect(dc,&ps.rcPaint,brush);DeleteObject(brush);EndPaint(hwnd,&ps);return 0;}
        DefWindowProcW(hwnd,msg,wp,lp)
    }
    let instance=GetModuleHandleW(null());let plate_class=wide("LingqiClipTestPlate");let island_class=wide("LingqiClipTestIsland");
    let plate_wc=WNDCLASSW{lpfnWndProc:Some(backdrop),hInstance:instance,lpszClassName:plate_class.as_ptr(),..Default::default()};assert_ne!(RegisterClassW(&plate_wc),0);
    let island_wc=WNDCLASSW{lpfnWndProc:Some(procedure),hInstance:instance,lpszClassName:island_class.as_ptr(),..Default::default()};assert_ne!(RegisterClassW(&island_wc),0);
    let plate=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST,plate_class.as_ptr(),wide("灵栖裁切测试底板").as_ptr(),WS_POPUP,0,0,1,1,null_mut(),null_mut(),instance,null());assert!(!plate.is_null());
    let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST,island_class.as_ptr(),wide("灵栖裁切测试").as_ptr(),WS_POPUP|WS_CLIPCHILDREN,0,0,152,44,plate,null_mut(),instance,null());assert!(!hwnd.is_null());
    crate::dock::install(hwnd);let mut island=Island::new(hwnd).unwrap();let mut pet=pet::Pet::new(hwnd).unwrap();
    assert!(crate::material::active(),"native clipped compositor did not initialize");
    let mut original=RECT::default();GetWindowRect(hwnd,&mut original);let(w,h)=(original.right-original.left,original.bottom-original.top);let work=crate::dock::work_area(hwnd);
    let(x,y)=((work.left+work.right-w)/2,(work.top+work.bottom-h)/2);
    SetWindowPos(plate,HWND_TOPMOST,x-40,y-40,w+80,h+80,SWP_NOACTIVATE|SWP_SHOWWINDOW);
    SetWindowPos(hwnd,HWND_TOPMOST,x,y,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
    for choice in [crate::theme::Choice::Light,crate::theme::Choice::Dark]{
        crate::theme::apply(choice);island.repaint_theme(&mut pet);
        SetWindowPos(hwnd,HWND_TOPMOST,x,y,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
        let d=dpi(hwnd);let p=crate::silhouette::padding(d);
        for edge in [None,Some(crate::dock::Edge::Top),Some(crate::dock::Edge::Bottom),Some(crate::dock::Edge::Left),Some(crate::dock::Edge::Right)]{
        crate::silhouette::configure(hwnd,w-2*p,h-2*p,d,edge).unwrap();
        let mask=crate::silhouette::mask(w-2*p,h-2*p,d,edge);let mut body_colors=Vec::new();
        for color in [rgb(0,0,0),rgb(255,255,255)]{
            SetWindowLongPtrW(plate,GWLP_USERDATA,color as isize);InvalidateRect(plate,null(),0);UpdateWindow(plate);
            RedrawWindow(hwnd,null(),null_mut(),RDW_INVALIDATE|RDW_UPDATENOW|RDW_ALLCHILDREN);pet.tick();UpdateWindow(pet.hwnd);
            for _ in 0..36{
                let mut message=MSG::default();while PeekMessageW(&mut message,null_mut(),0,0,PM_REMOVE)!=0{TranslateMessage(&message);DispatchMessageW(&message);}
                DwmFlush();std::thread::sleep(std::time::Duration::from_millis(12));
            }
            let screen=GetDC(null_mut());let dc=CreateCompatibleDC(screen);let mut info=BITMAPINFO::default();
            info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,..Default::default()};
            let mut bits=null_mut();let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);assert!(!bitmap.is_null());let old=SelectObject(dc,bitmap);
            assert_ne!(BitBlt(dc,0,0,w,h,screen,x,y,SRCCOPY|CAPTUREBLT),0);GdiFlush();
            let raw=std::slice::from_raw_parts(bits as *const u8,(w*h*4) as usize);
            let at=|xx:i32,yy:i32|{let i=(yy*w+xx) as usize*4;[raw[i+2],raw[i+1],raw[i]]};
            let expected=crate::theme::channels(color);
            for yy in (0..h).step_by((h/18).max(1) as usize){for xx in (0..w).step_by((w/72).max(1) as usize){
                if mask.alpha[(yy*w+xx) as usize]!=0{continue;}
                let observed=at(xx,yy);assert!(observed.iter().zip(expected).all(|(&a,b)|a.abs_diff(b)<=14),"rectangular fill outside contour in {} {edge:?}: ({xx},{yy})={observed:?}, expected={expected:?}",choice.name());
            }}
            let body=at(p+scale(169,d),p+scale(34,d));let tint=crate::theme::channels(crate::theme::bg());
            assert!(body.iter().zip(tint).all(|(&a,b)|a.abs_diff(b)<30),"body must remain visible with its theme tint: {body:?} vs {tint:?}");
            body_colors.push(body);SelectObject(dc,old);DeleteObject(bitmap);DeleteDC(dc);ReleaseDC(null_mut(),screen);
        }
        eprintln!("{} {edge:?} body over black/white: {body_colors:?}",choice.name());
        assert_ne!(body_colors[0],body_colors[1],"the slight native transparency must remain visible");
        assert!(body_colors[0].iter().zip(body_colors[1]).all(|(&a,b)|a.abs_diff(b)<=30),"transparency must stay subtle");
        }
    }
    DestroyWindow(hwnd);DestroyWindow(plate);crate::dock::uninstall();crate::theme::apply(preferences.theme);
    assert_eq!(settings::snapshot(),preferences);
}}
