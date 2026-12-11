//! Small antialiased device glyphs and horizontal batteries. These are cached UI
//! images, independent of the pet's animation and artwork.
use std::{collections::VecDeque, sync::{Arc,Mutex,OnceLock}};
use crate::bluetooth::{Device,DeviceKind};

pub const BASE_WIDTH:i32=360;
pub const GAP:i32=12;
pub const PITCH:i32=52;

#[derive(Clone,Default)]
pub struct Snapshot {pub devices:Arc<[Device]>,pub stale:bool,pub loaded:bool}
fn state() -> &'static Mutex<Snapshot> {
    static STATE:OnceLock<Mutex<Snapshot>>=OnceLock::new();
    STATE.get_or_init(||Mutex::new(Snapshot::default()))
}
pub fn snapshot() -> Snapshot {state().lock().unwrap().clone()}
pub fn update(devices:&[Device],stale:bool) {
    *state().lock().unwrap()=Snapshot {devices:devices.iter().filter(|d|d.connected==Some(true)).cloned().collect(),stale,loaded:true};
}

pub struct Layout {pub width:i32,pub shown:usize,pub hidden:usize}
pub fn layout(count:usize,available:i32) -> Layout {
    let capacity=((available-BASE_WIDTH-GAP)/PITCH).max(1) as usize;
    let slots=count.max(1).min(capacity);
    let shown=if count>slots {slots-1} else {count};
    Layout {width:BASE_WIDTH+GAP+slots as i32*PITCH,shown,hidden:count-shown}
}
pub const GREEN:[u8;3]=[136,224,176];
pub const YELLOW:[u8;3]=[246,197,101];
pub const RED:[u8;3]=[244,119,121];
pub const GREY:[u8;3]=[123,140,137];

pub fn meter(level:Option<u8>,stale:bool) -> ([u8;3],String) {
    match level.filter(|&v|v<=100) {
        Some(level)=>{
            let color=if stale {GREY} else if level<=20 {RED} else if level<=50 {YELLOW} else {GREEN};
            (color,format!("{level}%{}",if stale {"旧"} else {""}))
        }
        None=>(GREY,if stale {"未更新".into()} else {"未知".into()}),
    }
}

#[derive(Clone,Copy,PartialEq,Eq)]
struct TextureKey {side:usize,kind:Option<DeviceKind>,level:Option<u8>,stale:bool,light:bool}
type Textures=VecDeque<(TextureKey,Arc<[u8]>)>;
pub fn texture(side:usize,level:Option<u8>,stale:bool) -> Arc<[u8]> {
    cached_texture(TextureKey{side,kind:None,level:level.filter(|&v|v<=100),stale,light:crate::theme::is_light()})
}
pub fn device_texture(side:usize,kind:DeviceKind,muted:bool)->Arc<[u8]>{
    cached_texture(TextureKey{side,kind:Some(kind),level:None,stale:muted,light:crate::theme::is_light()})
}
fn cached_texture(key:TextureKey)->Arc<[u8]>{
    static CACHE:OnceLock<Mutex<Textures>>=OnceLock::new();
    let mut cache=CACHE.get_or_init(||Mutex::new(VecDeque::new())).lock().unwrap();
    if let Some(index)=cache.iter().position(|(stored,_)|*stored==key) {
        let entry=cache.remove(index).unwrap();let pixels=Arc::clone(&entry.1);cache.push_front(entry);return pixels;
    }
    let pixels:Arc<[u8]>=render(key).into();
    cache.push_front((key,Arc::clone(&pixels)));
    cache.truncate(24);
    pixels
}

fn segment(x:f32,y:f32,a:(f32,f32),b:(f32,f32)) -> f32 {
    let (vx,vy)=(b.0-a.0,b.1-a.1);
    let t=(((x-a.0)*vx+(y-a.1)*vy)/(vx*vx+vy*vy).max(0.0001)).clamp(0.,1.);
    (x-a.0-t*vx).hypot(y-a.1-t*vy)
}
fn rectangle(x:f32,y:f32,cx:f32,cy:f32,w:f32,h:f32,r:f32) -> f32 {
    let (qx,qy)=((x-cx).abs()-w*0.5+r,(y-cy).abs()-h*0.5+r);
    qx.max(0.).hypot(qy.max(0.))+qx.max(qy).min(0.)-r
}
fn icon_distance(kind:DeviceKind,x:f32,y:f32) -> f32 {
    let line=|a,b|segment(x,y,a,b)-0.65;
    match kind {
        DeviceKind::Keyboard=>{
            let mut d=rectangle(x,y,0.,0.,18.,11.,1.3).abs()-0.65;
            for yy in [-2.6,0.] {for xx in [-6.,-2.,2.,6.] {d=d.min(rectangle(x,y,xx,yy,1.5,0.9,0.3));}}
            d.min(line((-4.,2.8),(4.,2.8)))
        }
        DeviceKind::Mouse=>rectangle(x,y,0.,0.,10.,17.,4.8).abs().min(segment(x,y,(-4.8,-1.5),(4.8,-1.5)))-0.65,
        DeviceKind::Headphones=>{
            let arch=if y<=0. {((x*x+y*y).sqrt()-7.).abs()-0.75} else {f32::INFINITY};
            arch.min(rectangle(x,y,-6.7,2.5,3.4,7.,1.2).abs()-0.65)
                .min(rectangle(x,y,6.7,2.5,3.4,7.,1.2).abs()-0.65)
        }
        DeviceKind::Speaker=>rectangle(x,y,0.,0.,11.,17.,1.5).abs().min((x.hypot(y-3.)-3.).abs()).min((x.hypot(y+4.)-0.8).abs())-0.65,
        DeviceKind::Phone=>rectangle(x,y,0.,0.,10.,17.,1.8).abs().min(segment(x,y,(-1.,5.5),(1.,5.5)))-0.65,
        DeviceKind::Gamepad=>rectangle(x,y,0.,0.,19.,11.,4.).abs().min(segment(x,y,(-7.,0.),(-2.,0.))).min(segment(x,y,(-4.5,-2.5),(-4.5,2.5))).min((x-4.).hypot(y+1.3)).min((x-6.).hypot(y-1.3))-0.65,
        DeviceKind::Bluetooth=>{
            [((0.,-8.),(0.,8.)),((0.,-8.),(5.,-3.)),((5.,-3.),(-5.,5.)),((0.,8.),(5.,3.)),((5.,3.),(-5.,-5.))]
                .into_iter().map(|(a,b)|line(a,b)).fold(f32::INFINITY,f32::min)
        }
    }
}
fn charge_distance(x:f32,y:f32,level:u8)->f32{
    if level==0{return f32::INFINITY;}
    let width=26.*level as f32/100.;
    rectangle(x,y,-15.+width*0.5,0.,width,12.,(width*0.5).min(1.2))
}
fn render(key:TextureKey) -> Vec<u8> {
    let mut pixels=vec![0u8;key.side*key.side*4];
    let scale=key.side as f32/40.;
    let color=if key.light{match key.level{_ if key.stale=>[133,141,130],Some(0..=20)=>[193,73,72],Some(21..=50)=>[185,132,35],Some(_)=>[55,132,88],None=>[133,141,130]}}else{meter(key.level,key.stale).0};
    let ink=if key.stale {if key.light{[133,141,130]}else{GREY}}else if key.light{[37,100,73]}else{[242,255,249]};
    let background=crate::theme::channels(crate::theme::for_mode(key.light).bg);
    let track=if key.light{[220,215,200]}else{[48,62,61]};
    for y in 0..key.side {for x in 0..key.side {
        let (xx,yy)=((x as f32+0.5)/scale-20.,(y as f32+0.5)/scale-20.);
        let mut rgb=background.map(|v|v as f32);
        let mut blend=|color:[u8;3],distance:f32| {
            let coverage=(0.5-distance*scale).clamp(0.,1.);
            for c in 0..3 {rgb[c]+=(color[c] as f32-rgb[c])*coverage;}
        };
        if let Some(kind)=key.kind {
            // Device glyphs have their own square, centered below the battery.
            blend(ink,icon_distance(kind,xx*0.58,yy*0.58)/0.58);
            if kind==DeviceKind::Mouse {blend(ink,(segment(xx*0.58,yy*0.58,(0.,-5.2),(0.,-3.3))-0.65)/0.58);}
        }else{
            blend(track,rectangle(xx,yy,-2.,0.,31.,18.,3.));
            blend(color,rectangle(xx,yy,-2.,0.,32.,19.,3.).abs()-0.75);
            blend(color,rectangle(xx,yy,16.5,0.,3.,7.,1.));
            if let Some(level)=key.level{blend(color,charge_distance(xx,yy,level));}
        }
        let offset=(y*key.side+x)*4;
        pixels[offset..offset+4].copy_from_slice(&[rgb[2].round() as u8,rgb[1].round() as u8,rgb[0].round() as u8,255]);
    }}
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_and_unknown_are_distinct_and_thresholds_have_meaning() {
        assert_eq!(meter(Some(0),false),(RED,"0%".into()));
        assert_eq!(meter(None,false),(GREY,"未知".into()));
        assert_eq!(meter(Some(20),false).0,RED);
        assert_eq!(meter(Some(21),false).0,YELLOW);
        assert_eq!(meter(Some(51),false).0,GREEN);
        assert_eq!(meter(Some(80),true),(GREY,"80%旧".into()));
        assert_eq!(meter(Some(255),false).0,GREY);
    }
    #[test]
    fn horizontal_charge_grows_from_left_and_unknown_differs_from_empty() {
        assert!(charge_distance(-12.,0.,25)<0.);
        assert!(charge_distance(5.,0.,25)>0.);
        assert!(charge_distance(5.,0.,100)<0.);
        assert!(charge_distance(-12.,0.,0).is_infinite());
        assert_ne!(&*texture(80,None,false),&*texture(80,Some(0),false));
    }
    #[test]
    fn available_width_has_explicit_overflow_instead_of_hidden_devices() {
        let one=layout(1,1280);assert_eq!(one.width,424);assert_eq!(one.hidden,0);
        let crowded=layout(9,528);assert_eq!(crowded.shown,2);assert_eq!(crowded.hidden,7);assert!(crowded.width<=528);
        assert_eq!(layout(0,1280).width,424);
    }
    #[test]
    #[ignore="writes battery/device samples for visual verification"]
    fn badge_variants() {
        use std::ptr::null_mut;
        use windows_sys::Win32::Graphics::Gdi::*;
        let kinds=[DeviceKind::Keyboard,DeviceKind::Mouse,DeviceKind::Headphones,DeviceKind::Speaker,DeviceKind::Phone,DeviceKind::Gamepad,DeviceKind::Bluetooth];
        let states=[(Some(100),false),(Some(50),false),(Some(15),false),(Some(0),false),(None,false),(Some(100),true),(Some(80),true),(None,true)];
        let folder=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Lingqi/BluetoothBadge");
        std::fs::create_dir_all(&folder).unwrap();
        // Render the production GDI layout, including text, at actual display
        // scales; texture-only samples cannot reveal clipping or row spacing.
        for dpi in [96,144,216]{unsafe{
            let scale=|n:i32|(n*dpi+48)/96;let(width,height)=(scale(kinds.len() as i32*PITCH),scale(states.len() as i32*64));
            let dc=CreateCompatibleDC(null_mut());let mut info=BITMAPINFO::default();
            info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:width,biHeight:-height,biPlanes:1,biBitCount:32,..Default::default()};
            let mut bits=null_mut();let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);assert!(!bitmap.is_null());
            let old=SelectObject(dc,bitmap);let brush=CreateSolidBrush(crate::theme::bg());
            FillRect(dc,&windows_sys::Win32::Foundation::RECT{left:0,top:0,right:width,bottom:height},brush);DeleteObject(brush);
            for (row,(level,stale)) in states.into_iter().enumerate(){
                SetViewportOrgEx(dc,0,scale(row as i32*64),null_mut());
                for(column,kind)in kinds.into_iter().enumerate(){crate::ui::device_badge(dc,dpi as u32,column as i32*PITCH+PITCH/2,kind,level,stale,&meter(level,stale).1);}
            }
            GdiFlush();let raw=std::slice::from_raw_parts(bits as *const u8,width as usize*height as usize*4);
            let mut image=raw.to_vec();for p in image.chunks_exact_mut(4){p.swap(0,2);p[3]=255;}
            SelectObject(dc,old);DeleteObject(bitmap);DeleteDC(dc);
            let file=std::fs::File::create(folder.join(format!("variants-{dpi}.png"))).unwrap();
            let mut encoder=png::Encoder::new(file,width as u32,height as u32);encoder.set_color(png::ColorType::Rgba);encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&image).unwrap();
        }}
    }
}
