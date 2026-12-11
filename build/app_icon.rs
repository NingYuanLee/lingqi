//! Extract the intact calm portrait from the original design, rather than
//! reusing animation sockets which deliberately omit ears and pupils.
use std::{io::Cursor,path::Path};

fn portrait(side:u32,source:&[u8])->Vec<u8>{
    // The first original pose occupies x=0..443, y=0..440. The lower
    // boundary follows the jaw so scarf/body artwork is not pulled in.
    const JAW:&[(f32,f32)]=&[(45.,215.),(70.,223.),(100.,228.),(110.,235.),(120.,234.),(130.,233.),(140.,238.),(150.,241.),(160.,243.),(170.,245.),(180.,247.),(190.,248.),(200.,251.),(210.,254.),(220.,252.),(230.,248.),(240.,245.),(250.,242.),(260.,240.),(270.,237.),(280.,233.),(290.,231.),(320.,221.),(350.,205.)];
    let mut output=vec![0;side as usize*side as usize*4];
    let step=336./side as f32;
    for y in 0..side {for x in 0..side {
        let mut rgba=[0f32;4];
        for sy in [0.125,0.375,0.625,0.875]{for sx in [0.125,0.375,0.625,0.875]{
            let px=38.+(x as f32+sx)*step;
            let py=-38.+(y as f32+sy)*step;
            if !(0.0..887.).contains(&py) || !(0.0..443.).contains(&px){continue;}
            let bottom=JAW.windows(2).find_map(|p|if px>=p[0].0 && px<=p[1].0 {Some(p[0].1+(p[1].1-p[0].1)*(px-p[0].0)/(p[1].0-p[0].0))}else{None});
            if bottom.is_none_or(|bottom|py>=bottom){continue;}
            let i=(py as usize*1774+px as usize)*4;let alpha=source[i+3] as f32/255.;
            for c in 0..3{rgba[c]+=source[i+c] as f32*alpha;}
            rgba[3]+=alpha;
        }}
        let i=(y as usize*side as usize+x as usize)*4;
        if rgba[3]>0.{for c in 0..3{output[i+c]=(rgba[c]/rgba[3]).round() as u8;}output[i+3]=(rgba[3]*255./16.).round() as u8;}
    }}
    output
}
fn png(side:u32,pixels:&[u8])->Vec<u8>{
    let mut bytes=Vec::new();
    let mut encoder=png::Encoder::new(&mut bytes,side,side);encoder.set_color(png::ColorType::Rgba);encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().expect("icon PNG header").write_image_data(pixels).expect("icon PNG pixels");bytes
}
fn dib(side:u32,pixels:&[u8])->Vec<u8>{
    // Conventional 32-bit icon frames carry both straight-alpha BGRA and an
    // AND mask. Keep 256px compressed; small Shell icons remain directly
    // readable by native icon extractors without a PNG decoder.
    let mask_stride=((side+31)/32*4) as usize;
    let image_size=side as usize*side as usize*4+mask_stride*side as usize;
    let mut bytes=Vec::with_capacity(40+image_size);
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(side as i32).to_le_bytes());
    bytes.extend_from_slice(&((side*2) as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());bytes.extend_from_slice(&(image_size as u32).to_le_bytes());
    bytes.extend_from_slice(&[0;16]);
    for y in (0..side as usize).rev(){for x in 0..side as usize{
        let p=&pixels[(y*side as usize+x)*4..][..4];bytes.extend_from_slice(&[p[2],p[1],p[0],p[3]]);
    }}
    for y in (0..side as usize).rev(){let mut mask=vec![0;mask_stride];
        for x in 0..side as usize{if pixels[(y*side as usize+x)*4+3]==0{mask[x/8]|=0x80>>(x%8);}}
        bytes.extend_from_slice(&mask);
    }bytes
}
pub fn write(output:&Path){
    let mut reader=png::Decoder::new(Cursor::new(std::fs::read("assets/lingqi-poses.png").expect("original character design"))).read_info().expect("original design PNG");
    let mut source=vec![0;reader.output_buffer_size()];let info=reader.next_frame(&mut source).expect("original design pixels");
    assert_eq!((info.width,info.height,info.color_type),(1774,887,png::ColorType::Rgba));
    let sizes=[16,20,24,32,40,48,64,96,128,256];
    let frames:Vec<Vec<u8>>=sizes.iter().map(|&side|{
        let pixels=portrait(side,&source);if side==256{png(side,&pixels)}else{dib(side,&pixels)}
    }).collect();
    let mut ico=vec![0,0,1,0];ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset=6+16*sizes.len();
    for (&side,frame) in sizes.iter().zip(&frames){
        ico.extend_from_slice(&[if side==256{0}else{side as u8},if side==256{0}else{side as u8},0,0]);
        ico.extend_from_slice(&1u16.to_le_bytes());ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(frame.len() as u32).to_le_bytes());ico.extend_from_slice(&(offset as u32).to_le_bytes());offset+=frame.len();
    }
    for frame in frames{ico.extend_from_slice(&frame);}
    std::fs::write(output.join("lingqi.ico"),ico).expect("write Windows application icon");
    std::fs::write(output.join("lingqi-logo.png"),png(256,&portrait(256,&source))).expect("write logo preview");
}

pub fn compile(output:&Path){
    let icon=output.join("lingqi.ico").to_string_lossy().replace('\\',"/");
    let rc_file=output.join("lingqi-icon.rc");let res=output.join("lingqi-icon.res");
    let version=std::env::var("CARGO_PKG_VERSION").expect("package version");
    let mut parts=[0u16;4];for (slot,part) in parts.iter_mut().zip(version.split('.')){*slot=part.parse().expect("numeric package version");}
    let numeric=parts.map(|p|p.to_string()).join(",");let display=parts.map(|p|p.to_string()).join(".");
    let resource=format!(r#"#pragma code_page(65001)
LANGUAGE 0x09, 0x01
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "灵栖 · 桌面灵动岛与屏幕助手\0"
      VALUE "FileVersion", "{display}\0"
      VALUE "InternalName", "lingqi\0"
      VALUE "OriginalFilename", "lingqi.exe\0"
      VALUE "ProductName", "灵栖\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#);
    std::fs::write(&rc_file,resource).expect("write application icon and version resource script");
    let compiler=std::env::var_os("RC").map(std::path::PathBuf::from).or_else(||{
        let root=std::path::PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
        let mut versions:Vec<_>=std::fs::read_dir(root).ok()?.filter_map(Result::ok).map(|e|e.path()).filter(|p|p.file_name().is_some_and(|s|s.to_string_lossy().starts_with("10."))).collect();
        versions.sort();versions.reverse();versions.into_iter().map(|p|p.join("x64/rc.exe")).find(|p|p.is_file())
    }).unwrap_or_else(||"rc.exe".into());
    let status=std::process::Command::new(compiler).arg("/nologo").arg("/c65001").arg("/fo").arg(&res).arg(&rc_file).status().expect("run Windows SDK resource compiler");
    assert!(status.success(),"compile Windows icon resources");
    println!("cargo:rustc-link-arg-bin=lingqi={}",res.display());
}
