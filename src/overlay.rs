use std::{f32::consts::{PI, TAU}, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
use crate::animation::{INNER_RADIUS, MIDDLE_RADIUS, STEP};

pub struct Overlay { hwnd: HWND, dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, bits: *mut u8, width: i32, height: i32, left: i32, top: i32, last: Option<(i32,i32,i32,u8,Option<usize>)> }

impl Overlay {
    pub unsafe fn new() -> Result<Self, String> {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if width <= 0 || height <= 0 { return Err("无法获取屏幕尺寸".into()); }
        let class = crate::wide("LingqiRegionOverlay");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: instance, lpszClassName: class.as_ptr(), ..Default::default() };
        if RegisterClassW(&wc) == 0 { return Err(std::io::Error::last_os_error().to_string()); }
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class.as_ptr(), crate::wide("灵栖区域辅助线").as_ptr(), WS_POPUP,
            left, top, width, height, null_mut(), null_mut(), instance, null());
        if hwnd.is_null() { return Err(std::io::Error::last_os_error().to_string()); }
        let dc = CreateCompatibleDC(null_mut());
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dc.is_null() || bitmap.is_null() { DestroyWindow(hwnd); if !dc.is_null() { DeleteDC(dc); } return Err("无法创建区域辅助图层".into()); }
        let old = SelectObject(dc, bitmap);
        Ok(Self { hwnd, dc, bitmap, old, bits: bits.cast(), width, height, left, top, last: None })
    }

    pub unsafe fn update(&mut self, center_x: i32, center_y: i32, side: i32, zone: u8, dir: Option<usize>) {
        let dir = if zone == 0 { None } else { dir };
        let key = (center_x, center_y, side, zone, dir);
        if self.last == Some(key) { return; }
        self.last = Some(key);
        let cx = (center_x-self.left) as f32; let cy = (center_y-self.top) as f32;
        let scale = side as f32;
        let pixels = std::slice::from_raw_parts_mut(self.bits, self.width as usize * self.height as usize * 4);
        for y in 0..self.height { for x in 0..self.width {
            let dx=x as f32-cx; let dy=y as f32-cy;
            let radius=dx.hypot(dy)/scale;
            let d=((dy.atan2(dx)/STEP).round() as i32).rem_euclid(16) as usize;
            let ring=if radius<INNER_RADIUS {0} else if radius<MIDDLE_RADIUS {1} else {2};
            let highlighted=zone==ring && (ring==0 || dir==Some(d));
            let angle=(dy.atan2(dx)+PI+STEP/2.).rem_euclid(TAU);
            let fraction=(angle/STEP).fract();
            let line=fraction.min(1.-fraction)*STEP*radius*scale < 0.8 && ring!=0;
            let circle=(radius-INNER_RADIUS).abs()*scale<1.2 || (radius-MIDDLE_RADIUS).abs()*scale<1.2;
            let a=if circle || line {145u8} else if highlighted {70} else if ring==0 {30} else if d%2==0 {30} else {18};
            let (r,g,b)=if circle || line {(180u16,240u16,220u16)} else if highlighted {(58,215,154)} else if ring==1 {(90,166,239)} else if ring==2 {(100,212,174)} else {(240,190,107)};
            let i=((y*self.width+x) as usize)*4;
            pixels[i]=(b*a as u16/255) as u8; pixels[i+1]=(g*a as u16/255) as u8; pixels[i+2]=(r*a as u16/255) as u8; pixels[i+3]=a;
        }}
        // The middle and outer rings have unique numbers. 01/17 point right,
        // 05/21 down, 09/25 left, 13/29 up; the center is 00.
        for d in 0..16 { for (ring,number) in [(1,d+1),(2,d+17)] {
            let rad=if ring==1 {1.83} else {3.23} * scale;
            let angle=d as f32*STEP;
            let x=(cx+rad*angle.cos()).round() as i32;
            let y=(cy+rad*angle.sin()).round() as i32;
            draw_number(pixels,self.width,self.height,x,y,number,zone==ring && dir==Some(d));
        }}
        // Center label is outside the pet's silhouette while still in the disk.
        draw_number(pixels,self.width,self.height,cx as i32, (cy-scale*0.83) as i32,0,zone==0);
        let dst=POINT{x:self.left,y:self.top}; let src=POINT{x:0,y:0}; let sz=SIZE{cx:self.width,cy:self.height};
        let blend=BLENDFUNCTION{BlendOp: AC_SRC_OVER as u8, BlendFlags:0, SourceConstantAlpha:255, AlphaFormat:AC_SRC_ALPHA as u8};
        UpdateLayeredWindow(self.hwnd, null_mut(), &dst, &sz, self.dc, &src, 0, &blend, ULW_ALPHA);
        ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
    }
}

fn draw_number(buf:&mut [u8],w:i32,h:i32,x:i32,y:i32,num:usize,selected:bool) {
    const DIGITS:[u16;10]=[0b111101101101111,0b010110010010111,0b111001111100111,0b111001111001111,0b101101111001001,0b111100111001111,0b111100111101111,0b111001010010010,0b111101111101111,0b111101111001111];
    let unit=2; let total=14; let left=x-total/2; let top=y-7;
    for py in top-3..top+13 { for px in left-3..left+total+3 { if px>=0 && px<w && py>=0 && py<h {
        let idx=((py*w+px)*4) as usize; let a=if selected {220u8} else {175};
        buf[idx]=(10*u16::from(a)/255) as u8; buf[idx+1]=(24*u16::from(a)/255) as u8; buf[idx+2]=(18*u16::from(a)/255) as u8; buf[idx+3]=a;
    }}}
    for (n,d) in [num/10,num%10].into_iter().enumerate() { for row in 0..5 { for col in 0..3 {
        if DIGITS[d] & (1 << (14-row*3-col)) == 0 { continue; }
        for yy in 0..unit { for xx in 0..unit { let px=left+n as i32*8+col*unit+xx; let py=top+row*unit+yy;
            if px>=0 && px<w && py>=0 && py<h { let i=((py*w+px)*4) as usize; buf[i]=220;buf[i+1]=245;buf[i+2]=240;buf[i+3]=245; }
        }}
    }}}
}
impl Drop for Overlay { fn drop(&mut self) { unsafe { DestroyWindow(self.hwnd); SelectObject(self.dc,self.old); DeleteObject(self.bitmap); DeleteDC(self.dc); } } }
