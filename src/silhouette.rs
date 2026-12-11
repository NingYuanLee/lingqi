//! G2 continuous corners, rasterized once per geometry change. The ordinary
//! GDI window owns fully opaque pixels; a tiny owned layered window supplies
//! the translucent fringe and a barely visible, click-through outer shadow.
use std::{cell::RefCell,ptr::{null,null_mut}};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,UI::WindowsAndMessaging::*};
use crate::dock::Edge;

pub const INSET:i32=16;
pub fn padding(dpi:u32)->i32{(INSET*dpi.max(96) as i32+48)/96}
pub fn body_rect(window:RECT,dpi:u32)->RECT{let p=padding(dpi);RECT{left:window.left+p,top:window.top+p,right:window.right-p,bottom:window.bottom-p}}
type Point=(f64,f64);
pub(crate) fn outline(w:i32,h:i32,dpi:u32,edge:Option<Edge>)->Vec<Point>{
    let corners=corners(w,h,dpi,edge);let mut polygon=Vec::with_capacity(261);polygon.push(corners[0][5]);
    for curve in [corners[1],corners[2],corners[3],corners[0]]{polygon.push(curve[0]);for i in 1..=64{polygon.push(bezier(curve,i as f64/64.));}}
    polygon
}
fn mix(a:Point,b:Point,t:f64)->Point{(a.0+(b.0-a.0)*t,a.1+(b.1-a.1)*t)}
fn controls(a:Point,c:Point,b:Point)->[Point;6]{[a,mix(a,c,0.4),mix(a,c,0.8),mix(b,c,0.8),mix(b,c,0.4),b]}
fn bezier(mut p:[Point;6],t:f64)->Point{for n in (1..6).rev(){for i in 0..n{p[i]=mix(p[i],p[i+1],t);}}p[0]}
fn corners(w:i32,h:i32,dpi:u32,edge:Option<Edge>)->[[Point;6];4]{
    let p=padding(dpi) as f64;let(l,t,r,b)=(p,p,p+w as f64,p+h as f64);
    let radius=(27.*dpi as f64/96.).min(w as f64/2.).min(h as f64/2.);let inv=p.min(h as f64/2.).min(w as f64/2.);
    // Each corner is traversed clockwise: TL, TR, BR, BL. Inverse
    // endpoints lie outside the body along the edge of the display.
    let tl=match edge{Some(Edge::Top)=>((l,t+inv),(l-p,t)),Some(Edge::Left)=>((l,t-p),(l+inv,t)),_=>((l,t+radius),(l+radius,t))};
    let tr=match edge{Some(Edge::Top)=>((r+p,t),(r,t+inv)),Some(Edge::Right)=>((r-inv,t),(r,t-p)),_=>((r-radius,t),(r,t+radius))};
    let br=match edge{Some(Edge::Bottom)=>((r,b-inv),(r+p,b)),Some(Edge::Right)=>((r,b+p),(r-inv,b)),_=>((r,b-radius),(r-radius,b))};
    let bl=match edge{Some(Edge::Bottom)=>((l-p,b),(l,b-inv)),Some(Edge::Left)=>((l+inv,b),(l,b+p)),_=>((l+radius,b),(l,b-radius))};
    [controls(tl.0,(l,t),tl.1),controls(tr.0,(r,t),tr.1),controls(br.0,(r,b),br.1),controls(bl.0,(l,b),bl.1)]
}
pub struct Mask{pub width:i32,pub height:i32,pub alpha:Vec<u8>}

fn shadow(mask:&Mask,dpi:u32,light:bool)->Vec<u8>{
    let (w,h)=(mask.width as usize,mask.height as usize);
    let sigma=4.0*dpi.max(96) as f32/96.;let radius=(sigma*3.).ceil() as i32;
    let mut kernel=(-radius..=radius).map(|v|(-0.5*(v as f32/sigma).powi(2)).exp()).collect::<Vec<_>>();
    let sum=kernel.iter().sum::<f32>();for v in &mut kernel{*v/=sum;}
    let mut horizontal=vec![0f32;w*h];
    for y in 0..h{for x in 0..w{
        horizontal[y*w+x]=kernel.iter().enumerate().filter_map(|(k,&weight)|{
            let xx=x as i32+k as i32-radius;(xx>=0 && xx<w as i32).then(||weight*mask.alpha[y*w+xx as usize] as f32/255.)
        }).sum();
    }}
    let mut result=vec![0;w*h];let offset=(2*dpi.max(96) as i32+48)/96;
    let strength=if light{14.0}else{18.0};
    for y in 0..h{for x in 0..w{if mask.alpha[y*w+x]==255{continue;}
        let blurred: f32=kernel.iter().enumerate().filter_map(|(k,&weight)|{
            let yy=y as i32-offset+k as i32-radius;(yy>=0 && yy<h as i32).then(||weight*horizontal[yy as usize*w+x])
        }).sum();
        result[y*w+x]=(blurred*strength).round() as u8;
    }}result
}
fn frame_pixels(mask:&Mask,dpi:u32,light:bool)->Vec<u8>{
    let shadows=shadow(mask,dpi,light);let [r,g,b]=crate::theme::channels(crate::theme::for_mode(light).bg);
    let shadow_color=if light{[32u16,38,35]}else{[8u16,14,18]};
    let mut pixels=vec![0;mask.alpha.len()*4];
    for ((pixel,&coverage),&shade) in pixels.chunks_exact_mut(4).zip(&mask.alpha).zip(&shadows){
        if coverage==255{continue;}
        let a=u16::from(coverage);let s=(u16::from(shade)*(255-a)+127)/255;
        for (channel,(tint,shade)) in pixel[..3].iter_mut().zip([b,g,r].into_iter().zip(shadow_color.into_iter().rev())){
            *channel=((u16::from(tint)*a+shade*s+127)/255) as u8;
        }pixel[3]=(a+s) as u8;
    }pixels
}
pub fn mask(w:i32,h:i32,dpi:u32,edge:Option<Edge>)->Mask{
    let p=padding(dpi);let(width,height)=(w+2*p,h+2*p);let polygon=outline(w,h,dpi,edge);
    let mut alpha=vec![0;width as usize*height as usize];let mut coverage=vec![0f64;width as usize];let mut intersections=Vec::with_capacity(8);
    for y in 0..height{
        coverage.fill(0.);
        // Analytic horizontal overlap and eight vertical samples retain
        // subpixel coverage without a high-resolution full-window bitmap.
        for sample in 0..8{
            let scan=y as f64+(sample as f64+0.5)/8.;intersections.clear();
            for i in 0..polygon.len(){let(a,b)=(polygon[i],polygon[(i+1)%polygon.len()]);
                if (a.1<=scan && b.1>scan)||(b.1<=scan && a.1>scan){intersections.push(a.0+(scan-a.1)*(b.0-a.0)/(b.1-a.1));}
            }
            intersections.sort_by(f64::total_cmp);
            for span in intersections.chunks_exact(2){let(a,b)=(span[0].clamp(0.,width as f64),span[1].clamp(0.,width as f64));
                for x in a.floor() as usize..(b.ceil() as usize).min(width as usize){coverage[x]+=(b.min(x as f64+1.)-a.max(x as f64)).max(0.);}
            }
        }
        for (x,&c) in coverage.iter().enumerate(){alpha[y as usize*width as usize+x]=(c*255./8.).round().clamp(0.,255.) as u8;}
    }
    Mask{width,height,alpha}
}

unsafe fn opaque_region(mask:&Mask)->HRGN{
    let mut rectangles:Vec<RECT>=Vec::new();
    for y in 0..mask.height{let row=&mask.alpha[y as usize*mask.width as usize..(y+1) as usize*mask.width as usize];let mut x=0;
        while x<mask.width{if row[x as usize]!=255{x+=1;continue;}let left=x;while x<mask.width && row[x as usize]==255{x+=1;}
            if let Some(last)=rectangles.last_mut().filter(|r|r.left==left && r.right==x && r.bottom==y){last.bottom=y+1;}
            else{rectangles.push(RECT{left,top:y,right:x,bottom:y+1});}
        }
    }
    let mut data=vec![0u32;8+rectangles.len()*4];data[..8].copy_from_slice(&[32,RDH_RECTANGLES,rectangles.len() as u32,(rectangles.len()*16) as u32,0,0,mask.width as u32,mask.height as u32]);
    for (i,r) in rectangles.iter().enumerate(){data[8+i*4..12+i*4].copy_from_slice(&[r.left as u32,r.top as u32,r.right as u32,r.bottom as u32]);}
    ExtCreateRegion(null(),(data.len()*4) as u32,data.as_ptr().cast())
}
struct Surface{dc:HDC,bitmap:HBITMAP,old:HGDIOBJ,width:i32,height:i32}
impl Surface{
    unsafe fn new(mask:&Mask,dpi:u32)->Result<Self,String>{
        let dc=CreateCompatibleDC(null_mut());if dc.is_null(){return Err("无法创建轮廓绘制缓冲区。".into());}
        let mut info=BITMAPINFO::default();info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:mask.width,biHeight:-mask.height,biPlanes:1,biBitCount:32,..Default::default()};
        let mut bits=null_mut();let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);
        if bitmap.is_null(){DeleteDC(dc);return Err("无法创建轮廓透明图层。".into());}
        let old=SelectObject(dc,bitmap);let pixels=std::slice::from_raw_parts_mut(bits as *mut u8,mask.alpha.len()*4);
        pixels.copy_from_slice(&frame_pixels(mask,dpi,crate::theme::is_light()));
        Ok(Self{dc,bitmap,old,width:mask.width,height:mask.height})
    }
}
impl Drop for Surface{fn drop(&mut self){unsafe{SelectObject(self.dc,self.old);DeleteObject(self.bitmap);DeleteDC(self.dc);}}}
struct Frame{owner:HWND,hwnd:HWND,surface:Option<Surface>,key:Option<(i32,i32,u32,Option<Edge>,bool)>}
impl Drop for Frame{fn drop(&mut self){unsafe{if IsWindow(self.hwnd)!=0{DestroyWindow(self.hwnd);}}}}
thread_local!{static FRAME:RefCell<Option<Frame>>=const{RefCell::new(None)};}

unsafe extern "system" fn procedure(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM)->LRESULT{
    match msg{
        WM_ERASEBKGND=>1,
        WM_PAINT=>{let mut ps=PAINTSTRUCT::default();BeginPaint(hwnd,&mut ps);EndPaint(hwnd,&ps);0}
        WM_MOUSEACTIVATE=>MA_NOACTIVATE as isize,
        WM_LBUTTONDOWN|WM_LBUTTONUP|WM_MOUSEMOVE|WM_RBUTTONUP=>crate::dock::forward_child(hwnd,msg,wp,lp),
        WM_CONTEXTMENU=>{PostMessageW(GetParent(hwnd),crate::pet::MENU,0,0);0}
        _=>DefWindowProcW(hwnd,msg,wp,lp),
    }
}
pub unsafe fn install(owner:HWND)->Result<(),String>{
    let class=crate::wide("LingqiAntialiasFringe");let instance=GetModuleHandleW(null());
    let wc=WNDCLASSW{lpfnWndProc:Some(procedure),hInstance:instance,hCursor:LoadCursorW(null_mut(),IDC_ARROW),lpszClassName:class.as_ptr(),..Default::default()};
    if RegisterClassW(&wc)==0 && GetLastError()!=ERROR_CLASS_ALREADY_EXISTS{return Err(std::io::Error::last_os_error().to_string());}
    let hwnd=CreateWindowExW(WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_TOPMOST,class.as_ptr(),crate::wide("灵栖轮廓").as_ptr(),WS_POPUP,0,0,1,1,owner,null_mut(),instance,null());
    if hwnd.is_null(){return Err(std::io::Error::last_os_error().to_string());}
    FRAME.with(|s|*s.borrow_mut()=Some(Frame{owner,hwnd,surface:None,key:None}));Ok(())
}
pub unsafe fn configure(owner:HWND,w:i32,h:i32,dpi:u32,edge:Option<Edge>)->Result<(),String>{
    crate::material::configure(owner,w,h,dpi,edge);
    let result=FRAME.with(|slot|{
        let mut guard=slot.borrow_mut();let Some(frame)=guard.as_mut().filter(|f|f.owner==owner)else{return Err("未初始化灵动岛轮廓。".into());};
        let key=(w,h,dpi,edge,crate::theme::is_light());if frame.key==Some(key){return Ok(());}
        let mask=mask(w,h,dpi,edge);let surface=Surface::new(&mask,dpi)?;let region=opaque_region(&mask);
        if region.is_null(){return Err("无法创建轮廓裁切区域。".into());}
        let mut rect=RECT::default();GetWindowRect(owner,&mut rect);let dst=POINT{x:rect.left,y:rect.top};let src=POINT{x:0,y:0};let size=SIZE{cx:surface.width,cy:surface.height};
        let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
        if UpdateLayeredWindow(frame.hwnd,null_mut(),&dst,&size,surface.dc,&src,0,&blend,ULW_ALPHA)==0{DeleteObject(region);return Err(std::io::Error::last_os_error().to_string());}
        if SetWindowRgn(owner,region,1)==0{DeleteObject(region);return Err(std::io::Error::last_os_error().to_string());}
        frame.surface=Some(surface);frame.key=Some(key);Ok(())
    });
    sync(owner);result
}
pub unsafe fn sync(owner:HWND){FRAME.with(|slot|{
    let Ok(guard)=slot.try_borrow_mut()else{return;};let Some(frame)=guard.as_ref().filter(|f|f.owner==owner && f.surface.is_some())else{return;};
    if IsWindowVisible(owner)==0{ShowWindow(frame.hwnd,SW_HIDE);return;}
    let mut rect=RECT::default();GetWindowRect(owner,&mut rect);
    SetWindowPos(frame.hwnd,HWND_TOPMOST,rect.left,rect.top,0,0,SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
});}
pub unsafe fn hide(owner:HWND){FRAME.with(|slot|{if let Ok(guard)=slot.try_borrow_mut(){if let Some(frame)=guard.as_ref().filter(|f|f.owner==owner){ShowWindow(frame.hwnd,SW_HIDE);}}});}
pub fn uninstall(owner:HWND){crate::material::uninstall(owner);let frame=FRAME.with(|slot|{let mut state=slot.borrow_mut();if state.as_ref().is_some_and(|f|f.owner==owner){state.take()}else{None}});drop(frame);}
#[cfg(test)]
pub fn fringe_window(owner:HWND)->HWND{FRAME.with(|slot|slot.borrow().as_ref().filter(|f|f.owner==owner).map_or(null_mut(),|f|f.hwnd))}
#[cfg(test)]
pub unsafe fn fringe_matches_background(owner:HWND)->bool{FRAME.with(|slot|{
    let guard=slot.borrow();let Some(surface)=guard.as_ref().filter(|f|f.owner==owner).and_then(|f|f.surface.as_ref())else{return false;};
    let mut dib=DIBSECTION::default();if GetObjectW(surface.bitmap,size_of::<DIBSECTION>() as i32,(&mut dib as *mut DIBSECTION).cast())==0{return false;}
    let pixels=std::slice::from_raw_parts(dib.dsBm.bmBits as *const u8,(surface.width*surface.height*4) as usize);
    let Some((w,h,dpi,edge,light))=guard.as_ref().and_then(|f|f.key)else{return false;};
    pixels==frame_pixels(&mask(w,h,dpi,edge),dpi,light)
})}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn straight_to_corner_curvature_vanishes_at_both_ends(){
        for edge in [None,Some(Edge::Top),Some(Edge::Bottom),Some(Edge::Left),Some(Edge::Right)]{for p in corners(424,64,216,edge){
            let cross=|a:Point,b:Point|a.0*b.1-a.1*b.0;
            let sub=|a:Point,b:Point|(a.0-b.0,a.1-b.1);
            assert!(cross(sub(p[1],p[0]),sub(sub(p[2],p[1]),sub(p[1],p[0]))).abs()<1e-8);
            assert!(cross(sub(p[5],p[4]),sub(sub(p[5],p[4]),sub(p[4],p[3]))).abs()<1e-8);
        }}
    }
    #[test]
    fn inverse_corners_extend_only_at_the_attached_edge_and_have_alpha_fringe(){
        for dpi in [96,144,216]{let p=padding(dpi);let(w,h)=(424*dpi as i32/96,64*dpi as i32/96);
            for edge in [None,Some(Edge::Top),Some(Edge::Bottom),Some(Edge::Left),Some(Edge::Right)]{
                let m=mask(w,h,dpi,edge);let at=|x:i32,y:i32|m.alpha[(y*m.width+x) as usize];
                assert_eq!(at(p+w/2,p+h/2),255);assert!(m.alpha.iter().any(|&a|a>0 && a<255));
                assert_eq!(at(0,0),0);
                assert_eq!(at(p-2,p),if edge==Some(Edge::Top){255}else{0});
                assert_eq!(at(p+w+1,p+h-1),if edge==Some(Edge::Bottom){255}else{0});
                assert_eq!(at(p,p-2),if edge==Some(Edge::Left){255}else{0});
                assert_eq!(at(p+w-1,p+h+1),if edge==Some(Edge::Right){255}else{0});
            }
        }
    }
    #[test]
    fn soft_shadow_is_only_outside_the_shape_and_fades_without_an_opaque_box(){
        let m=mask(424,64,96,None);
        for light in [false,true]{let pixels=frame_pixels(&m,96,light);let mut shadow_count=0;
            for (p,&coverage) in pixels.chunks_exact(4).zip(&m.alpha){
                assert!(p[..3].iter().all(|&v|v<=p[3]),"layered pixels must stay premultiplied");
                if coverage==255{assert_eq!(p,[0,0,0,0],"never shade the content");}
                if coverage==0 && p[3]>0{shadow_count+=1;assert!(p[3]<=12,"shadow must remain very faint");}
            }
            assert!(shadow_count>400);assert_eq!(pixels[3],0,"no rectangular shadow backing");
        }
    }
    #[test]
    #[ignore="writes floating and four docked antialias previews"]
    fn contour_previews(){
        let folder=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Lingqi/Contours");std::fs::create_dir_all(&folder).unwrap();
        for (name,edge) in [("floating",None),("top",Some(Edge::Top)),("bottom",Some(Edge::Bottom)),("left",Some(Edge::Left)),("right",Some(Edge::Right))]{
            let m=mask(848,128,192,edge);let mut rgba=vec![0;m.alpha.len()*4];
            for (p,&a) in rgba.chunks_exact_mut(4).zip(&m.alpha){let mix=|fg:u16,bg:u16|((fg*a as u16+bg*(255-a as u16)+127)/255) as u8;p.copy_from_slice(&[mix(19,172),mix(24,191),mix(26,203),255]);}
            let mut e=png::Encoder::new(std::fs::File::create(folder.join(format!("{name}.png"))).unwrap(),m.width as u32,m.height as u32);e.set_color(png::ColorType::Rgba);e.set_depth(png::BitDepth::Eight);e.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }
}
