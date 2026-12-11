#[path="../src/weather_icon.rs"]
#[allow(dead_code)]
mod weather_icon;
#[path="../src/theme.rs"]
#[allow(dead_code)]
mod theme;
fn main()->Result<(),Box<dyn std::error::Error>>{
    let icons=[(0,false),(0,true),(2,false),(2,true),(3,false),(45,false),(63,false),(71,false),(95,false)];
    let(w,h)=(icons.len()*64,256);let mut rgba=vec![0;w*h*4];
    for(row,(muted,light))in [(false,false),(true,false),(false,true),(true,true)].into_iter().enumerate(){for(col,(code,night))in icons.into_iter().enumerate(){
        let texture=weather_icon::texture_for_mode(64,weather_icon::from_code(code,night).unwrap(),muted,light);
        for y in 0..64{for x in 0..64{let a=(y*64+x)*4;let b=((row*64+y)*w+col*64+x)*4;rgba[b..b+4].copy_from_slice(&[texture[a+2],texture[a+1],texture[a],255]);}}
    }}
    std::fs::create_dir_all("target")?;let mut e=png::Encoder::new(std::fs::File::create("target/weather-icons.png")?,w as u32,h as u32);e.set_color(png::ColorType::Rgba);e.set_depth(png::BitDepth::Eight);e.write_header()?.write_image_data(&rgba)?;Ok(())
}
