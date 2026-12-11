//! A very lightly tinted, explicitly clipped native host backdrop. Only the backing pixels are
//! translucent: text and the pet keep their own alpha, never whole-window alpha.
use std::sync::atomic::{AtomicBool,Ordering};
use windows_sys::Win32::{Foundation::HWND,Graphics::Dwm::*,UI::Controls::MARGINS};

static ACTIVE:AtomicBool=AtomicBool::new(false);
pub fn active()->bool{ACTIVE.load(Ordering::Relaxed)}
pub fn tint_alpha(_light:bool)->u8{230}
fn diagnose(stage:&str,error:&windows::core::Error){
    if let Some(path)=std::env::var_os("LINGQI_MATERIAL_DIAGNOSTICS"){
        let _=std::fs::write(path,format!("{stage}: {error}\n"));
    }
}

// Whole-window SYSTEMBACKDROP_TYPE ignores the custom window silhouette on
// some DWM versions. Use a host-backdrop visual with an explicit geometry clip.
use std::cell::RefCell;
use windows::{core::{implement,Interface,Result as WinResult},Foundation::{Numerics::{Vector2,Vector3},Size},
    Graphics::{IGeometrySource2D,IGeometrySource2D_Impl,SizeInt32,DirectX::{DirectXPixelFormat,DirectXAlphaMode}},System::{DispatcherQueue,DispatcherQueueController},
    UI::Composition::{Compositor,SpriteVisual,ContainerVisual,ShapeVisual,CompositionPath,CompositionDrawingSurface,CompositionGraphicsDevice,Desktop::DesktopWindowTarget},
    Win32::{Graphics::{Direct2D::{*,Common::*},Direct3D::D3D_DRIVER_TYPE_HARDWARE,Direct3D11::*,Dxgi::{IDXGIDevice,Common::DXGI_FORMAT_B8G8R8A8_UNORM}},System::WinRT::{*,Composition::{ICompositorDesktopInterop,ICompositorInterop,ICompositionDrawingSurfaceInterop},Graphics::Direct2D::{IGeometrySource2DInterop,IGeometrySource2DInterop_Impl}}}};

#[implement(IGeometrySource2D,IGeometrySource2DInterop)]
struct GeometrySource(ID2D1Geometry);
impl IGeometrySource2D_Impl for GeometrySource_Impl{}
impl IGeometrySource2DInterop_Impl for GeometrySource_Impl{
    fn GetGeometry(&self)->WinResult<ID2D1Geometry>{Ok(self.0.clone())}
    fn TryGetGeometryUsingFactory(&self,_:Option<&ID2D1Factory>)->WinResult<ID2D1Geometry>{Err(windows::core::Error::from_hresult(windows::core::HRESULT(0x80004001u32 as i32)))}
}
struct Raster {
    surface:CompositionDrawingSurface,visual:SpriteVisual,bitmap:Option<ID2D1Bitmap1>,size:(i32,i32),
}
impl Raster{
    fn new(compositor:&Compositor,device:&CompositionGraphicsDevice)->WinResult<Self>{
        let surface=device.CreateDrawingSurface(Size{Width:1.,Height:1.},DirectXPixelFormat::B8G8R8A8UIntNormalized,DirectXAlphaMode::Premultiplied)?;
        let visual=compositor.CreateSpriteVisual()?;visual.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        Ok(Self{surface,visual,bitmap:None,size:(1,1)})
    }
    unsafe fn upload(&mut self,pixels:&[u8],w:i32,h:i32)->WinResult<()>{
        if self.size!=(w,h){self.surface.Resize(SizeInt32{Width:w,Height:h})?;self.visual.SetSize(Vector2{X:w as f32,Y:h as f32})?;self.bitmap=None;self.size=(w,h);}
        let interop:ICompositionDrawingSurfaceInterop=self.surface.cast()?;let mut offset=windows::Win32::Foundation::POINT::default();
        let dc:ID2D1DeviceContext=interop.BeginDraw(None,&mut offset)?;
        let result=(||->WinResult<()>{
            if let Some(bitmap)=&self.bitmap{bitmap.CopyFromMemory(None,pixels.as_ptr().cast(),w as u32*4)?;}else{
                let properties=D2D1_BITMAP_PROPERTIES1{pixelFormat:D2D1_PIXEL_FORMAT{format:DXGI_FORMAT_B8G8R8A8_UNORM,alphaMode:D2D1_ALPHA_MODE_PREMULTIPLIED},dpiX:96.,dpiY:96.,..Default::default()};
                self.bitmap=Some(dc.CreateBitmap(D2D_SIZE_U{width:w as u32,height:h as u32},Some(pixels.as_ptr().cast()),w as u32*4,&properties)?);
            }
            dc.Clear(Some(&D2D1_COLOR_F{r:0.,g:0.,b:0.,a:0.}));
            let destination=D2D_RECT_F{left:offset.x as f32,top:offset.y as f32,right:(offset.x+w) as f32,bottom:(offset.y+h) as f32};
            dc.DrawBitmap(self.bitmap.as_ref().unwrap(),Some(&destination),1.,D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,None,None);
            Ok(())
        })();let end=interop.EndDraw();result.and(end)
    }
}
struct Backdrop{
    owner:HWND,compositor:Compositor,target:DesktopWindowTarget,root:ContainerVisual,visual:SpriteVisual,
    factory:ID2D1Factory1,key:Option<(i32,i32,u32,Option<crate::dock::Edge>,bool)>,ui:Raster,pet:Raster,rim:ShapeVisual,
    _queue:Option<DispatcherQueueController>,_graphics:CompositionGraphicsDevice,mask:Option<crate::silhouette::Mask>,
}
impl Backdrop{
    unsafe fn new(owner:HWND)->WinResult<Self>{
        let queue=if DispatcherQueue::GetForCurrentThread().is_ok(){None}else{
            Some(CreateDispatcherQueueController(DispatcherQueueOptions{dwSize:size_of::<DispatcherQueueOptions>() as u32,threadType:DQTYPE_THREAD_CURRENT,apartmentType:DQTAT_COM_STA})?)
        };
        let compositor=Compositor::new()?;let interop:ICompositorDesktopInterop=compositor.cast()?;
        let target=interop.CreateDesktopWindowTarget(windows::Win32::Foundation::HWND(owner),true)?;
        let factory:ID2D1Factory1=D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED,None)?;
        let mut device=None;D3D11CreateDevice(None,D3D_DRIVER_TYPE_HARDWARE,windows::Win32::Foundation::HMODULE::default(),D3D11_CREATE_DEVICE_BGRA_SUPPORT,None,D3D11_SDK_VERSION,Some(&mut device),None,None)?;
        let dxgi:IDXGIDevice=device.unwrap().cast()?;let d2d=factory.CreateDevice(&dxgi)?;
        let graphics: ICompositorInterop=compositor.cast()?;let graphics=graphics.CreateGraphicsDevice(&d2d)?;
        let ui=Raster::new(&compositor,&graphics)?;let pet=Raster::new(&compositor,&graphics)?;
        let root=compositor.CreateContainerVisual()?;let visual=compositor.CreateSpriteVisual()?;
        visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let rim=compositor.CreateShapeVisual()?;
        let children=root.Children()?;children.InsertAtTop(&visual)?;children.InsertAtTop(&ui.visual)?;children.InsertAtTop(&pet.visual)?;children.InsertAtTop(&rim)?;
        target.SetRoot(&root)?;
        Ok(Self{owner,compositor,target,root,visual,factory,key:None,ui,pet,rim,_queue:queue,_graphics:graphics,mask:None})
    }
    unsafe fn shape(&mut self,w:i32,h:i32,dpi:u32,edge:Option<crate::dock::Edge>)->WinResult<()>{
        let key=(w,h,dpi,edge,crate::theme::is_light());if self.key==Some(key){return Ok(());}
        let points=crate::silhouette::outline(w,h,dpi,edge).into_iter().map(|(x,y)|D2D_POINT_2F{x:x as f32,y:y as f32}).collect::<Vec<_>>();
        let geometry=self.factory.CreatePathGeometry()?;let sink=geometry.Open()?;
        sink.BeginFigure(points[0],D2D1_FIGURE_BEGIN_FILLED);sink.AddLines(&points[1..]);sink.EndFigure(D2D1_FIGURE_END_CLOSED);sink.Close()?;
        let source:IGeometrySource2D=GeometrySource(geometry.cast()?).into();
        let path=CompositionPath::Create(&source)?;let shape=self.compositor.CreatePathGeometryWithPath(&path)?;
        let clip=self.compositor.CreateGeometricClipWithGeometry(&shape)?;self.root.SetClip(&clip)?;
        let p=crate::silhouette::padding(dpi);let size=Vector2{X:(w+2*p) as f32,Y:(h+2*p) as f32};self.root.SetSize(size)?;self.visual.SetSize(size)?;
        let stroke=self.compositor.CreateSpriteShapeWithGeometry(&shape)?;
        let color=windows::UI::Color{A:if crate::theme::is_light(){58}else{18},R:255,G:255,B:255};
        stroke.SetStrokeBrush(&self.compositor.CreateColorBrushWithColor(color)?)?;stroke.SetStrokeThickness(dpi as f32/96.)?;
        let shapes=self.rim.Shapes()?;shapes.Clear()?;shapes.Append(&stroke)?;self.rim.SetSize(size)?;
        self.mask=Some(crate::silhouette::mask(w,h,dpi,edge));self.key=Some(key);Ok(())
    }
}
impl Drop for Backdrop{fn drop(&mut self){let _=self.target.Close();let _=self.compositor.Close();}}
thread_local!{static BACKDROP:RefCell<Option<Backdrop>>=const{RefCell::new(None)};}
pub unsafe fn configure(hwnd:HWND,w:i32,h:i32,dpi:u32,edge:Option<crate::dock::Edge>){
    let set=|attribute:u32,value:i32|DwmSetWindowAttribute(hwnd,attribute,(&value as *const i32).cast(),4);
    // Disable the rectangular system material, including its non-client area.
    set(DWMWA_SYSTEMBACKDROP_TYPE as u32,DWMSBT_NONE);
    set(DWMWA_USE_IMMERSIVE_DARK_MODE as u32,(!crate::theme::is_light()) as i32);
    set(DWMWA_WINDOW_CORNER_PREFERENCE as u32,DWMWCP_DONOTROUND);
    let host_hr=set(DWMWA_USE_HOSTBACKDROPBRUSH as u32,1);let host=host_hr>=0;
    let result=BACKDROP.with(|slot|->WinResult<()>{
        let mut state=slot.borrow_mut();
        if state.as_ref().is_none_or(|b|b.owner!=hwnd){*state=Some(Backdrop::new(hwnd)?);}
        state.as_mut().unwrap().shape(w,h,dpi,edge)
    });
    if let Err(error)=&result{diagnose("initialize",error);#[cfg(test)]eprintln!("Clipped host backdrop unavailable: {error}");}
    let enabled=host && result.is_ok();
    let margins=MARGINS::default();
    let frame_hr=DwmExtendFrameIntoClientArea(hwnd,&margins);let frame_ok=frame_hr>=0;
    let enabled=enabled && frame_ok;
    if !enabled{BACKDROP.with(|slot|slot.borrow_mut().take());set(DWMWA_USE_HOSTBACKDROPBRUSH as u32,0);DwmExtendFrameIntoClientArea(hwnd,&MARGINS::default());}
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let style=GetWindowLongPtrW(hwnd,GWL_EXSTYLE);let style=if enabled{style|WS_EX_NOREDIRECTIONBITMAP as isize}else{style & !(WS_EX_NOREDIRECTIONBITMAP as isize)};
    SetWindowLongPtrW(hwnd,GWL_EXSTYLE,style);
    ACTIVE.store(enabled,Ordering::Relaxed);
    if enabled{SetPropW(hwnd,crate::wide("LingqiMaterialActive").as_ptr(),1usize as _);}else{RemovePropW(hwnd,crate::wide("LingqiMaterialActive").as_ptr());}
    if let Some(path)=std::env::var_os("LINGQI_MATERIAL_DIAGNOSTICS"){
        let _=std::fs::write(path,format!("configure: host=0x{:08X}; frame=0x{:08X}; compositor={result:?}; active={enabled}; style=0x{:08X}; size={w}x{h}\n",host_hr as u32,frame_hr as u32,GetWindowLongPtrW(hwnd,GWL_EXSTYLE)));
    }
}
pub fn uninstall(owner:HWND){let backdrop=BACKDROP.with(|slot|{let mut state=slot.borrow_mut();if state.as_ref().is_some_and(|b|b.owner==owner){state.take()}else{None}});drop(backdrop);ACTIVE.store(false,Ordering::Relaxed);unsafe{windows_sys::Win32::UI::WindowsAndMessaging::RemovePropW(owner,crate::wide("LingqiMaterialActive").as_ptr());}}

pub unsafe fn present_ui(pixels:&[u8],w:i32,h:i32)->bool{
    if !active(){return false;}
    let result=BACKDROP.with(|slot|{let mut state=slot.borrow_mut();state.as_mut().map(|b|(b.owner,b.ui.upload(pixels,w,h)))});
    match result{Some((_,Ok(())))=>true,Some((owner,Err(error)))=>{diagnose("ui upload",&error);fallback(owner);false},None=>false}
}
pub unsafe fn present_pet(pixels:&[u8],side:i32,x:i32,y:i32){
    if !active(){return;}
    let result=BACKDROP.with(|slot|{let mut state=slot.borrow_mut();state.as_mut().map(|b|{
        let result=b.pet.visual.SetOffset(Vector3{X:x as f32,Y:y as f32,Z:0.}).and_then(|_|b.pet.upload(pixels,side,side));(b.owner,result)
    })});
    if let Some((owner,Err(error)))=result{diagnose("pet upload",&error);fallback(owner);}
}
unsafe fn fallback(owner:HWND){
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    uninstall(owner);DwmExtendFrameIntoClientArea(owner,&MARGINS::default());
    let disabled=0i32;DwmSetWindowAttribute(owner,DWMWA_USE_HOSTBACKDROPBRUSH as u32,(&disabled as *const i32).cast(),4);
    let style=GetWindowLongPtrW(owner,GWL_EXSTYLE)& !(WS_EX_NOREDIRECTIONBITMAP as isize);SetWindowLongPtrW(owner,GWL_EXSTYLE,style);
    SetWindowPos(owner,std::ptr::null_mut(),0,0,0,0,SWP_NOSIZE|SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE|SWP_FRAMECHANGED);
    windows_sys::Win32::Graphics::Gdi::InvalidateRect(owner,std::ptr::null(),0);
}

/// Composite premultiplied artwork over a translucent theme tint. This is also
/// used by the pet, so its transparent corners cannot become an opaque square.
pub fn over_tint(pixel:&mut[u8],background:[u8;3],alpha:u8){
    let remaining=255-u16::from(pixel[3]);
    let backing=(remaining*u16::from(alpha)+127)/255;
    for (channel,color) in pixel[..3].iter_mut().zip(background){
        *channel=channel.saturating_add(((backing*u16::from(color)+127)/255) as u8);
    }
    pixel[3]=(u16::from(pixel[3])+backing) as u8;
}
pub fn pet_backing(pixels:&mut[u8]){
    if active(){return;}
    let [r,g,b]=crate::theme::channels(crate::theme::bg());
    for pixel in pixels.chunks_exact_mut(4){over_tint(pixel,[b,g,r],255);}
}

/// GDI does not maintain alpha for text. Reconstruct the foreground coverage
/// from its distance to the known flat backing, then premultiply only that
/// backing. The far more important original pet alpha never goes through this.
pub fn finish_gdi(pixels:&mut[u8]){
    let [r,g,b]=crate::theme::channels(crate::theme::bg());let background=[b,g,r];
    let base=if active(){tint_alpha(crate::theme::is_light())}else{255};
    for pixel in pixels.chunks_exact_mut(4){
        let distance=pixel[..3].iter().zip(background).map(|(&c,b)|c.abs_diff(b)).max().unwrap_or(0);
        let coverage=(u16::from(distance)*8).min(255);
        let removed=((255-u16::from(base))*(255-coverage)+127)/255;
        for (channel,b) in pixel[..3].iter_mut().zip(background){*channel=channel.saturating_sub(((removed*u16::from(b)+127)/255) as u8);}
        pixel[3]=(255-removed) as u8;
    }
    BACKDROP.with(|slot|{let state=slot.borrow();if let Some(mask)=state.as_ref().and_then(|b|b.mask.as_ref()){
        if pixels.len()==mask.alpha.len()*4{for (pixel,&a) in pixels.chunks_exact_mut(4).zip(&mask.alpha){if a!=255{pixel.fill(0);}}}
    }});
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn tint_preserves_opaque_art_and_has_valid_premultiplied_edges(){
        for light in [false,true]{let [r,g,b]=crate::theme::channels(crate::theme::for_mode(light).bg);let tint=[b,g,r];
            let mut opaque=[12,75,81,255];over_tint(&mut opaque,tint,tint_alpha(light));assert_eq!(opaque,[12,75,81,255]);
            let mut empty=[0;4];over_tint(&mut empty,tint,tint_alpha(light));assert_eq!(empty[3],tint_alpha(light));
            for a in 0..=255{let mut edge=[a/4,a/2,a,a];over_tint(&mut edge,tint,tint_alpha(light));assert!(edge[..3].iter().all(|&c|c<=edge[3]));}
        }
    }
}
