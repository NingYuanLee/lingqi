//! Small colored weather symbols rendered locally, independent of emoji fonts.
use std::{collections::VecDeque,sync::{Arc,Mutex,OnceLock}};
use windows_sys::Win32::Graphics::Gdi::*;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind{Clear,Partial,Cloud,Fog,Rain,Snow,Storm}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Icon{pub kind:Kind,pub night:bool}
pub fn from_code(code:i64,night:bool)->Option<Icon>{
    let kind=match code{
        0=>Kind::Clear,1|2=>Kind::Partial,3=>Kind::Cloud,45|48=>Kind::Fog,
        51|53|55|56|57|61|63|65|66|67|80|81|82=>Kind::Rain,
        71|73|75|77|85|86=>Kind::Snow,95|96|97|99=>Kind::Storm,_=>return None,
    };Some(Icon{kind,night:night && matches!(kind,Kind::Clear|Kind::Partial)})
}
#[derive(Clone,Copy,PartialEq,Eq)]
struct Key{side:usize,icon:Icon,muted:bool,light:bool}
type Cache=VecDeque<(Key,Arc<[u8]>)>;
pub fn texture(side:usize,icon:Icon,muted:bool)->Arc<[u8]>{
    texture_for_mode(side,icon,muted,crate::theme::is_light())
}
pub fn texture_for_mode(side:usize,icon:Icon,muted:bool,light:bool)->Arc<[u8]>{
    static CACHE:OnceLock<Mutex<Cache>>=OnceLock::new();
    let key=Key{side,icon,muted,light};let mut cache=CACHE.get_or_init(||Mutex::new(VecDeque::new())).lock().unwrap();
    if let Some(index)=cache.iter().position(|(k,_)|*k==key){let entry=cache.remove(index).unwrap();let image=Arc::clone(&entry.1);cache.push_front(entry);return image;}
    let image:Arc<[u8]>=render(key).into();cache.push_front((key,Arc::clone(&image)));cache.truncate(24);image
}
fn segment(x:f32,y:f32,a:(f32,f32),b:(f32,f32))->f32{
    let(dx,dy)=(b.0-a.0,b.1-a.1);let t=(((x-a.0)*dx+(y-a.1)*dy)/(dx*dx+dy*dy).max(0.0001)).clamp(0.,1.);
    (x-a.0-t*dx).hypot(y-a.1-t*dy)
}
fn cloud(x:f32,y:f32)->f32{
    ((x-7.).hypot(y-12.5)-4.).min((x-12.).hypot(y-10.)-5.).min((x-17.).hypot(y-13.)-3.8)
        .min(segment(x,y,(7.,14.2),(17.,14.2))-2.7)
}
fn sun(x:f32,y:f32,cx:f32,cy:f32,r:f32)->f32{
    let mut d=(x-cx).hypot(y-cy)-r;
    for i in 0..8{let a=i as f32*std::f32::consts::FRAC_PI_4;let(s,c)=a.sin_cos();d=d.min(segment(x,y,(cx+c*(r+1.6),cy+s*(r+1.6)),(cx+c*(r+3.3),cy+s*(r+3.3)))-0.7);}
    d
}
fn moon(x:f32,y:f32,cx:f32,cy:f32,r:f32)->f32{((x-cx).hypot(y-cy)-r).max(-((x-cx-r*0.55).hypot(y-cy+r*0.45)-r*0.92))}
fn lightning(x:f32,y:f32)->f32{
    let points=[(13.,14.5),(8.5,20.),(12.,20.),(11.,23.4),(17.,17.7),(13.5,17.7)];
    let mut inside=false;let mut distance=f32::INFINITY;
    for i in 0..points.len(){let(a,b)=(points[i],points[(i+1)%points.len()]);distance=distance.min(segment(x,y,a,b));if (a.1>y)!=(b.1>y) && x<(b.0-a.0)*(y-a.1)/(b.1-a.1)+a.0{inside=!inside;}}
    if inside{-distance}else{distance}
}
fn render(key:Key)->Vec<u8>{
    let mut pixels=vec![0;key.side*key.side*4];let scale=key.side as f32/24.;
    for y in 0..key.side{for x in 0..key.side{
        let background=crate::theme::channels(crate::theme::for_mode(key.light).bg).map(|v|v as f32);
        let(xx,yy)=((x as f32+0.5)/scale,(y as f32+0.5)/scale);let mut rgb=background;
        let mut blend=|color:[f32;3],distance:f32|{let a=(0.5-distance*scale).clamp(0.,1.);for c in 0..3{let target=if key.muted{background[c]+(color[c]-background[c])*0.45}else{color[c]};rgb[c]+=(target-rgb[c])*a;}};
        let gold=if key.light{[196.,126.,22.]}else{[255.,203.,92.]};
        let moon_color=if key.light{[106.,124.,177.]}else{[180.,201.,255.]};
        match key.icon.kind{
            Kind::Clear=>{if key.icon.night{blend(moon_color,moon(xx,yy,11.5,12.,7.));blend(gold,segment(xx,yy,(18.,4.),(18.,7.))-0.5);blend(gold,segment(xx,yy,(16.5,5.5),(19.5,5.5))-0.5);}else{blend(if key.light{[224.,146.+yy*1.6,32.]}else{[255.,185.+yy*2.,72.]},sun(xx,yy,12.,12.,4.5));}}
            _=>{
                if key.icon.kind==Kind::Partial{
                    if key.icon.night{blend(moon_color,moon(xx,yy,7.,7.5,4.8));}else{blend(gold,sun(xx,yy,7.,7.,3.2));}
                }
                let shift=if key.icon.kind==Kind::Partial{1.5}else{0.};
                let shade=if key.light{if key.icon.kind==Kind::Storm{[104.,124.,146.]}else{[152.-yy*1.5,174.-yy*1.5,181.-yy]}}else if key.icon.kind==Kind::Storm{[145.,167.,194.]}else{[215.-yy*1.8,233.-yy*1.7,244.-yy*1.2]};
                blend(shade,cloud(xx-shift,yy-shift));
                match key.icon.kind{
                    Kind::Rain=>for cx in [7.,12.,17.]{blend(if key.light{[37.,127.,195.]}else{[81.,176.,255.]},segment(xx,yy,(cx+0.6,18.5),(cx-0.6,21.5))-0.85);},
                    Kind::Snow=>for cx in [7.,17.]{for angle in [0.,std::f32::consts::FRAC_PI_3,-std::f32::consts::FRAC_PI_3]{let(s,c)=angle.sin_cos();blend(if key.light{[42.,129.,164.]}else{[159.,226.,255.]},segment(xx,yy,(cx-c*1.8,20.-s*1.8),(cx+c*1.8,20.+s*1.8))-0.55);}},
                    Kind::Storm=>blend(if key.light{[211.,144.,23.]}else{[255.,213.,84.]},lightning(xx,yy)),
                    Kind::Fog=>{let color=if key.light{[99.,131.,143.]}else{[167.,198.,207.]};blend(color,segment(xx,yy,(4.5,18.3),(19.,18.3))-0.7);blend(color,segment(xx,yy,(7.,21.2),(17.,21.2))-0.7);},
                    _=>{}
                }
            }
        }
        let i=(y*key.side+x)*4;pixels[i..i+4].copy_from_slice(&[rgb[2].round() as u8,rgb[1].round() as u8,rgb[0].round() as u8,255]);
    }}pixels
}
pub unsafe fn draw(dc:HDC,dpi:u32,x:i32,y:i32,size:i32,icon:Icon,muted:bool){
    let scale=|n:i32|(n*dpi as i32+48)/96;let side=scale(size);let image=texture(side as usize,icon,muted);
    let mut info=BITMAPINFO::default();info.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:side,biHeight:-side,biPlanes:1,biBitCount:32,..Default::default()};
    SetDIBitsToDevice(dc,scale(x),scale(y),side as u32,side as u32,0,0,0,side as u32,image.as_ptr().cast(),&info,DIB_RGB_COLORS);
}
