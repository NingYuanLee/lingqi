use crate::wide;
use std::{
    io::Cursor,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

pub const PAT: u32 = WM_APP + 3;
pub const MENU: u32 = WM_APP + 4;
pub const AUTOMATIC: usize = 102;
pub const FIRST_MOOD: usize = 110;
pub const LAST_MOOD: usize = FIRST_MOOD + LABELS.len() - 1;
const LABELS: [&str; 8] = [
    "平静",
    "喜 · 欣喜",
    "怒 · 生气",
    "哀 · 低落",
    "乐 · 欢跳",
    "惊 · 吃惊",
    "恐 · 害怕",
    "悲 · 哭泣",
];
unsafe fn context_menu(manual:Option<usize>,theme:crate::theme::Choice)->HMENU{
    let menu=CreatePopupMenu();let moods=CreatePopupMenu();let themes=CreatePopupMenu();
    if menu.is_null() || moods.is_null() || themes.is_null(){
        for m in [menu,moods,themes]{if !m.is_null(){DestroyMenu(m);}}return null_mut();
    }
    AppendMenuW(menu,MF_STRING,crate::ui::APP_SETTINGS,wide("设置").as_ptr());
    AppendMenuW(menu,MF_STRING,crate::ui::APP_ASSISTANT,wide("屏幕助手").as_ptr());
    AppendMenuW(menu,MF_SEPARATOR,0,null());
    AppendMenuW(moods,MF_STRING,AUTOMATIC,wide("自动表情").as_ptr());
    for (i,label) in LABELS.iter().enumerate(){AppendMenuW(moods,MF_STRING,FIRST_MOOD+i,wide(label).as_ptr());}
    CheckMenuRadioItem(moods,AUTOMATIC as u32,LAST_MOOD as u32,manual.map_or(AUTOMATIC,|i|FIRST_MOOD+i) as u32,MF_BYCOMMAND);
    for (i,choice) in crate::theme::CHOICES.iter().enumerate(){AppendMenuW(themes,MF_STRING,crate::ui::FIRST_THEME+i,wide(choice.label()).as_ptr());}
    let selected=crate::theme::CHOICES.iter().position(|&choice|choice==theme).unwrap_or(1);
    CheckMenuRadioItem(themes,crate::ui::FIRST_THEME as u32,crate::ui::LAST_THEME as u32,(crate::ui::FIRST_THEME+selected) as u32,MF_BYCOMMAND);
    AppendMenuW(menu,MF_POPUP,moods as usize,wide("表情").as_ptr());
    AppendMenuW(menu,MF_POPUP,themes as usize,wide("主题切换").as_ptr());
    AppendMenuW(menu,MF_SEPARATOR,0,null());
    AppendMenuW(menu,MF_STRING,crate::ui::EXIT,wide("完全退出").as_ptr());menu
}
pub(super) fn load_pixels(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut reader = png::Decoder::new(Cursor::new(data))
        .read_info()
        .map_err(|e| e.to_string())?;
    let info = reader.info();
    if (info.width, info.height, info.color_type, info.bit_depth)
        != (width, height, png::ColorType::Rgba, png::BitDepth::Eight)
    {
        return Err("灵栖的动画图集格式不正确。".into());
    }
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    // Windows layered windows take premultiplied BGRA. Convert once for all frames.
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0, 2);
        let alpha = p[3] as u16;
        for c in &mut p[..3] {
            *c = ((*c as u16 * alpha + 127) / 255) as u8;
        }
    }
    Ok(bytes)
}

#[test]
fn context_submenus_keep_commands_and_exclusive_selection(){unsafe{
    for manual in std::iter::once(None).chain((0..LABELS.len()).map(Some)){
        for (selected,theme) in crate::theme::CHOICES.into_iter().enumerate(){
            let menu=context_menu(manual,theme);assert!(!menu.is_null());
            assert_eq!(GetMenuItemCount(menu),7);
            assert_eq!(GetMenuItemID(menu,0),crate::ui::APP_SETTINGS as u32);
            assert_eq!(GetMenuItemID(menu,1),crate::ui::APP_ASSISTANT as u32);
            assert_eq!(GetMenuItemID(menu,6),crate::ui::EXIT as u32);
            let moods=GetSubMenu(menu,3);let themes=GetSubMenu(menu,4);
            assert_eq!(GetMenuItemCount(moods),1+LABELS.len() as i32);
            assert_eq!(GetMenuItemCount(themes),3);
            assert_eq!(GetMenuItemID(moods,0),AUTOMATIC as u32);
            assert_eq!(GetMenuState(moods,AUTOMATIC as u32,MF_BYCOMMAND)&MF_CHECKED!=0,manual.is_none());
            for i in 0..LABELS.len(){
                assert_eq!(GetMenuItemID(moods,i as i32+1),(FIRST_MOOD+i) as u32);
                assert_eq!(GetMenuState(moods,(FIRST_MOOD+i) as u32,MF_BYCOMMAND)&MF_CHECKED!=0,manual==Some(i));
            }
            for i in 0..crate::theme::CHOICES.len(){
                assert_eq!(GetMenuItemID(themes,i as i32),(crate::ui::FIRST_THEME+i) as u32);
                assert_eq!(GetMenuState(themes,(crate::ui::FIRST_THEME+i) as u32,MF_BYCOMMAND)&MF_CHECKED!=0,i==selected);
            }
            DestroyMenu(menu);assert_eq!(IsMenu(moods),0);assert_eq!(IsMenu(themes),0);
        }
    }
}}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *mut u8,
    side: i32,
}

impl Surface {
    unsafe fn new(side: i32) -> Result<Self, String> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = side;
        info.bmiHeader.biHeight = -side;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            let e = std::io::Error::last_os_error();
            DeleteDC(dc);
            return Err(e.to_string());
        }
        let original = SelectObject(dc, bitmap);
        Ok(Self {
            dc,
            bitmap,
            original,
            bits: bits.cast(),
            side,
        })
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.original);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            let source = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HDC;
            if !source.is_null() && !crate::material::active() {
                BitBlt(dc, 0, 0, area.right, area.bottom, source, 0, 0, SRCCOPY);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => crate::dock::forward_child(hwnd,msg,w,l),
        WM_RBUTTONUP | WM_CONTEXTMENU => {PostMessageW(GetParent(hwnd),MENU,0,0);0}
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub struct Pet {
    pub hwnd: HWND,
    owner: HWND,
    surface: Surface,
    tracking: crate::animation::Animation,
    body: crate::posture::BodyArt,
    overlay: Option<crate::overlay::Overlay>,
    last_mouse: POINT,
    started: Instant,
    last_tick: f32,
    last_move: f32,
    last_pat: Option<f32>,
    reaction: (usize, f32),
    manual: Option<usize>,
    profile: Option<crate::performance::FrameProfile>,
}

impl Pet {
    pub unsafe fn new(owner: HWND) -> Result<Self, String> {
        let body = crate::posture::BodyArt::load()?;
        let class = wide("LingqiAnimatedPet");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let surface = Surface::new(112)?;
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("灵栖 · 小狐灵").as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            112,
            112,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let mut pet = Self {
            hwnd,
            owner,
            surface,
            tracking: Default::default(),
            body,
            overlay: if crate::region_debug_enabled() { Some(crate::overlay::Overlay::new()?) } else { None },
            last_mouse: cursor,
            started: Instant::now(),
            last_tick: 0.0,
            last_move: 0.0,
            last_pat: None,
            reaction: (0, 0.0),
            manual: None,
            profile: crate::performance::FrameProfile::from_env(),
        };
        pet.set_playback_speed(crate::settings::snapshot().animation_speed);
        pet.layout(false);
        pet.tick();
        SetWindowPos(owner, HWND_TOPMOST, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        Ok(pet)
    }

    pub fn react(&mut self, mood: usize, seconds: f32) {
        self.reaction = (mood, self.started.elapsed().as_secs_f32() + seconds / self.tracking.playback_speed());
    }

    pub fn set_playback_speed(&mut self, speed: f32) {
        let old = self.tracking.playback_speed();
        self.tracking.set_playback_speed(speed);
        let now = self.started.elapsed().as_secs_f32();
        if self.reaction.1 > now {
            self.reaction.1 = now + (self.reaction.1 - now) * old / self.tracking.playback_speed();
        }
    }

    pub fn pat(&mut self) {
        let now = self.started.elapsed().as_secs_f32();
        let playful_scowl = self.last_pat.is_some_and(|last| now - last < 0.65);
        self.last_pat = Some(now);
        self.react(if playful_scowl { 2 } else { 1 }, 2.0);
    }

    pub unsafe fn menu(&mut self) {
        let menu=context_menu(self.manual,crate::settings::snapshot().theme);
        if menu.is_null(){return;}
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(self.owner);
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            self.owner,
            null(),
        );
        DestroyMenu(menu);
    }

    pub fn command(&mut self, id: usize) {
        match id {
            AUTOMATIC => {
                self.manual = None;
                self.react(0, 0.0);
            }
            FIRST_MOOD..=LAST_MOOD => self.manual = Some(id - FIRST_MOOD),
            _ => {}
        }
    }

    pub unsafe fn layout(&mut self, expanded: bool) {
        let dpi = GetDpiForWindow(self.owner).max(96) as i32;
        let scale = |n| (n * dpi + 48) / 96;
        let (x, y, side) = if expanded { (12, 8, 86) } else { (7, 2, 60) };
        let padding=crate::silhouette::padding(dpi as u32);
        let side = scale(side);
        if side != self.surface.side {
            let Ok(surface) = Surface::new(side) else {
                return;
            };
            self.surface = surface;
        }
        SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, self.surface.dc as isize);
        SetWindowPos(
            self.hwnd,
            null_mut(),
            scale(x)+padding,
            scale(y)+padding,
            side,
            side,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }

    pub unsafe fn tick(&mut self) {
        let measured = self.profile.as_ref().map(|_| Instant::now());
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor) == 0 {
            return;
        }
        let now = self.started.elapsed().as_secs_f32();
        let dt = (now - self.last_tick).clamp(0.001, 0.10);
        self.last_tick = now;
        let side = self.surface.side as f32;
        let mut origin = POINT::default();
        if ClientToScreen(self.hwnd, &mut origin) == 0 {
            return;
        }
        let gx = (cursor.x - origin.x) as f32 - side * 0.46;
        let gy = (cursor.y - origin.y) as f32 - side * 0.44;
        let dist =
            ((cursor.x - self.last_mouse.x) as f32).hypot((cursor.y - self.last_mouse.y) as f32);
        if dist > 0.0 {
            self.last_move = now;
            if dist > side && gx.hypot(gy) < side * 2.0 && now > self.reaction.1 {
                self.react(if gx.hypot(gy) < side * 0.5 { 6 } else { 5 }, 1.1);
            }
        }
        self.last_mouse = cursor;
        let mood = self.manual.unwrap_or(if now < self.reaction.1 {
            self.reaction.0
        } else if now - self.last_move > 40.0 {
            3
        } else {
            0
        });
        let pose = self.tracking.update(gx / side, gy / side, dt, mood);
        if let Some(overlay) = &mut self.overlay {
            let (zone, direction) = self.tracking.debug_region();
            overlay.update((origin.x as f32 + side * 0.46).round() as i32,
                (origin.y as f32 + side * 0.44).round() as i32, self.surface.side, zone, direction);
        }
        let size = self.surface.side as usize;
        let pixels = std::slice::from_raw_parts_mut(self.surface.bits, size * size * 4);
        self.body.paint(pixels, size, mood, pose);
        // Keep artwork alpha for the clipped compositor; GDI fallback receives
        // the same artwork flattened onto the current theme background.
        crate::material::pet_backing(pixels);
        let mut offset=POINT::default();MapWindowPoints(self.hwnd,self.owner,&mut offset,1);
        crate::material::present_pet(pixels,self.surface.side,offset.x,offset.y);
        InvalidateRect(self.hwnd, null(), 0);
        if let (Some(profile), Some(started)) = (&mut self.profile, measured) { profile.record(started); }
    }
}
