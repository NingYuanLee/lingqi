//! Read Windows-reported battery levels, without pairing or opening a GATT
//! connection. AEP supplies connection state; PnP supplies the battery value.
use std::{collections::BTreeMap, ptr::null_mut, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{core::{GUID, HSTRING, Interface}, Devices::{Bluetooth::{BluetoothDevice, BluetoothLEDevice}, Enumeration::{DeviceInformation, DeviceInformationKind}}, Foundation::{AsyncStatus, Collections::IIterable, IPropertyValue}};
use windows_sys::Win32::{Devices::{DeviceAndDriverInstallation::*, Properties::*}, Foundation::DEVPROPKEY};

const BATTERY: DEVPROPKEY=DEVPROPKEY { fmtid:windows_sys::core::GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),pid:2 };
const ADDRESS: DEVPROPKEY=DEVPROPKEY { fmtid:windows_sys::core::GUID::from_u128(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a),pid:1 };

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Hash)]
pub enum DeviceKind { Keyboard,Mouse,Headphones,Speaker,Gamepad,Phone,#[default] Bluetooth }

fn kind_from_metadata(category:&str,appearance:Option<u16>,name:&str) -> DeviceKind {
    match appearance {Some(961)=>return DeviceKind::Keyboard,Some(962)=>return DeviceKind::Mouse,Some(963|964)=>return DeviceKind::Gamepad,Some(64)=>return DeviceKind::Phone,_=>{}}
    let category=category.to_ascii_lowercase();
    for (word,kind) in [("keyboard",DeviceKind::Keyboard),("mouse",DeviceKind::Mouse),("headset",DeviceKind::Headphones),("headphone",DeviceKind::Headphones),("speaker",DeviceKind::Speaker),("gamepad",DeviceKind::Gamepad),("phone",DeviceKind::Phone)] {
        if category.contains(word) {return kind;}
    }
    let name=name.to_lowercase();
    for (word,kind) in [("keyboard",DeviceKind::Keyboard),("键盘",DeviceKind::Keyboard),("mouse",DeviceKind::Mouse),("鼠标",DeviceKind::Mouse),("headphone",DeviceKind::Headphones),("headset",DeviceKind::Headphones),("earbud",DeviceKind::Headphones),("airpods",DeviceKind::Headphones),("耳机",DeviceKind::Headphones),("speaker",DeviceKind::Speaker),("音箱",DeviceKind::Speaker),("gamepad",DeviceKind::Gamepad),("controller",DeviceKind::Gamepad),("手柄",DeviceKind::Gamepad),("手机",DeviceKind::Phone)] {
        if name.contains(word) {return kind;}
    }
    DeviceKind::Bluetooth
}

#[derive(Clone, Debug)]
pub struct Device {
    pub(crate) key: String,
    pub name: String,
    pub connected: Option<bool>,
    pub level: Option<u8>,
    pub kind: DeviceKind,
}
impl Device {
    pub fn detail(&self) -> String {
        let state=match self.connected { Some(true)=>"已连接",Some(false)=>"未连接",None=>"连接状态未知" };
        let battery=match (self.connected,self.level) {
            (Some(true),Some(value))=>format!("{value}%"),
            (Some(true),None)=>"未提供电量".into(),
            _=>"—".into(),
        };
        format!("{}　{} · {}",self.name,battery,state)
    }
    pub fn row(&self) -> String {
        let mut device=self.clone();
        let mut width=0;
        let mut shortened=String::new();
        for c in self.name.chars() {
            width+=if c.is_ascii() { 1 } else { 2 };
            if width>24 { shortened.push('…');break; }
            shortened.push(c);
        }
        device.name=shortened;
        device.detail()
    }
}
struct BatteryReading { container:Option<[u8;16]>, address:Option<String>, level:u8, rank:u8 }
struct KindHint { container:Option<[u8;16]>, address:Option<String>, kind:DeviceKind }

fn percentage(kind:u32, bytes:&[u8]) -> Option<u8> {
    let value=match kind {
        DEVPROP_TYPE_BYTE if bytes.len()==1=>bytes[0] as u32,
        DEVPROP_TYPE_UINT32 if bytes.len()==4=>u32::from_le_bytes(bytes.try_into().ok()?),
        _=>return None,
    };
    (value<=100).then_some(value as u8)
}
fn address(value:&str) -> Option<String> {
    let compact:String=value.chars().filter(|c| c.is_ascii_hexdigit()).map(|c| c.to_ascii_uppercase()).collect();
    (compact.len()==12).then_some(compact)
}
fn address_from_id(value:&str) -> Option<String> {
    let text=value.to_ascii_uppercase();
    if let Some(start)=text.find("DEV_") {
        if let Some(result)=text.get(start+4..start+16).and_then(address) {return Some(result);}
    }
    for segment in text.split('\\') {
        let tail=segment.rsplit('_').next()?;
        if tail.len()==12 {if let Some(result)=address(tail){return Some(result);}}
        let tail=segment.rsplit('&').next()?.split('_').next()?;
        if tail.len()==12 {if let Some(result)=address(tail){return Some(result);}}
    }
    None
}
fn guid_bytes(guid:GUID) -> [u8;16] {
    let mut bytes=[0u8;16];
    bytes[..4].copy_from_slice(&guid.data1.to_le_bytes());
    bytes[4..6].copy_from_slice(&guid.data2.to_le_bytes());
    bytes[6..8].copy_from_slice(&guid.data3.to_le_bytes());
    bytes[8..].copy_from_slice(&guid.data4); bytes
}
fn container(bytes:&[u8]) -> Option<[u8;16]> {
    let bytes=<[u8;16]>::try_from(bytes).ok()?;
    bytes.iter().any(|&v|v!=0).then_some(bytes)
}
fn key(container:Option<[u8;16]>, address:Option<&str>, fallback:&str) -> String {
    if let Some(bytes)=container { format!("container:{bytes:02X?}") }
    else if let Some(address)=address { format!("address:{address}") }
    else { fallback.into() }
}

unsafe fn property(node:u32, key:&DEVPROPKEY) -> Option<(u32,Vec<u8>)> {
    let mut kind=0; let mut size=0;
    let result=CM_Get_DevNode_PropertyW(node,key,&mut kind,null_mut(),&mut size,0);
    if (result!=CR_BUFFER_SMALL && result!=CR_SUCCESS) || size==0 || size>65536 { return None; }
    let mut bytes=vec![0u8;size as usize];
    if CM_Get_DevNode_PropertyW(node,key,&mut kind,bytes.as_mut_ptr(),&mut size,0)!=CR_SUCCESS { return None; }
    bytes.truncate(size as usize); Some((kind,bytes))
}
fn text(bytes:&[u8]) -> String {
    let units:Vec<_>=bytes.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).take_while(|&c|c!=0).collect();
    String::from_utf16_lossy(&units)
}
fn device_ids(enumerator:&str) -> Result<Vec<String>,String> {
    device_ids_filtered(enumerator,CM_GETIDLIST_FILTER_ENUMERATOR|CM_GETIDLIST_FILTER_PRESENT)
}
fn device_ids_filtered(enumerator:&str,flags:u32) -> Result<Vec<String>,String> {
    unsafe {
        let filter=crate::wide(enumerator);
        for _ in 0..3 {
            let mut size=0;
            let code=CM_Get_Device_ID_List_SizeW(&mut size,filter.as_ptr(),flags);
            if code!=CR_SUCCESS { return Err(format!("读取蓝牙设备列表失败（系统代码 {code}）")); }
            if size>1_000_000 { return Err("蓝牙设备列表过大".into()); }
            let mut buffer=vec![0u16;size.max(2) as usize];
            let code=CM_Get_Device_ID_ListW(filter.as_ptr(),buffer.as_mut_ptr(),buffer.len() as u32,flags);
            if code==CR_BUFFER_SMALL { continue; }
            if code!=CR_SUCCESS { return Err(format!("读取蓝牙设备列表失败（系统代码 {code}）")); }
            return Ok(buffer.split(|&c|c==0).filter(|s|!s.is_empty()).map(String::from_utf16_lossy).collect());
        }
        Err("蓝牙设备正在变化，请重新刷新".into())
    }
}
fn batteries(cancel:&AtomicBool) -> Result<(Vec<BatteryReading>,Vec<KindHint>),String> {
    let mut readings=Vec::new();
    let mut hints=Vec::new();
    for enumerator in ["BTHLE","BTHENUM","BTHLEDEVICE"] {
        for id in device_ids(enumerator)? {
            if cancel.load(Ordering::Relaxed) { return Err("蓝牙读取已取消".into()); }
            unsafe {
                let mut node=0;
                if CM_Locate_DevNodeW(&mut node,crate::wide(&id).as_ptr(),CM_LOCATE_DEVNODE_NORMAL)!=CR_SUCCESS { continue; }
                let container=property(node,&DEVPKEY_Device_ContainerId).filter(|(kind,_)|*kind==DEVPROP_TYPE_GUID).and_then(|(_,bytes)|container(&bytes));
                let address=property(node,&ADDRESS).filter(|(kind,_)|*kind==DEVPROP_TYPE_STRING).and_then(|(_,bytes)|address(&text(&bytes))).or_else(||address_from_id(&id));
                if let Some((_,bytes))=property(node,&DEVPKEY_DeviceContainer_Category) {
                    let units:Vec<_>=bytes.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect();
                    let kind=kind_from_metadata(&String::from_utf16_lossy(&units),None,"");
                    if kind!=DeviceKind::Bluetooth {hints.push(KindHint {container,address:address.clone(),kind});}
                }
                let Some((kind,value))=property(node,&BATTERY) else { continue; };
                let Some(level)=percentage(kind,&value) else { continue; };
                let rank=if id.starts_with("BTHLE\\DEV_") || id.starts_with("BTHENUM\\DEV_") {0} else {1};
                readings.push(BatteryReading { container,address,level,rank });
            }
        }
    }
    readings.sort_by_key(|r|r.rank);
    // Some keyboards advertise generic BLE appearance and expose both
    // keyboard and mouse HID interfaces. Prefer their keyboard interface.
    for (class,kind) in [("{4d36e96b-e325-11ce-bfc1-08002be10318}",DeviceKind::Keyboard),("{4d36e96f-e325-11ce-bfc1-08002be10318}",DeviceKind::Mouse)] {
        for id in device_ids_filtered(class,CM_GETIDLIST_FILTER_CLASS|CM_GETIDLIST_FILTER_PRESENT)? {
            if cancel.load(Ordering::Relaxed) {return Err("蓝牙读取已取消".into());}
            unsafe {
                let mut node=0;
                if CM_Locate_DevNodeW(&mut node,crate::wide(&id).as_ptr(),CM_LOCATE_DEVNODE_NORMAL)!=CR_SUCCESS {continue;}
                if let Some(container)=property(node,&DEVPKEY_Device_ContainerId).and_then(|(_,bytes)|container(&bytes)) {
                    hints.push(KindHint {container:Some(container),address:None,kind});
                }
            }
        }
    }
    Ok((readings,hints))
}
fn merge(devices:Vec<Device>) -> Vec<Device> {
    let mut unique:BTreeMap<String,Device>=BTreeMap::new();
    for mut device in devices {
        if device.connected!=Some(true) { device.level=None; }
        match unique.get_mut(&device.key) {
            Some(old) if old.connected==Some(true) && device.connected!=Some(true)=>{},
            Some(old) if old.connected==device.connected && old.level.is_some() && device.level.is_none()=>{},
            _=>{unique.insert(device.key.clone(),device);},
        }
    }
    let mut devices:Vec<_>=unique.into_values().collect();
    devices.sort_by_key(|d|(d.connected!=Some(true),d.level.unwrap_or(101),d.name.to_lowercase()));
    devices
}

pub fn read(cancel:&AtomicBool) -> Result<Vec<Device>,String> {
    let _apartment=crate::weather::Apartment::worker()?;
    let (readings,hints)=batteries(cancel)?;
    let classic=BluetoothDevice::GetDeviceSelectorFromPairingState(true).map_err(|e|e.to_string())?;
    let le=BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).map_err(|e|e.to_string())?;
    let query=HSTRING::from(format!("({classic}) OR ({le})"));
    let properties:IIterable<HSTRING>=vec![HSTRING::from("System.Devices.Aep.IsConnected"),HSTRING::from("System.Devices.Aep.DeviceAddress"),HSTRING::from("System.Devices.Aep.ContainerId"),HSTRING::from("System.Devices.Aep.Bluetooth.Le.Appearance")].try_into().map_err(|e:windows::core::Error|e.to_string())?;
    let operation=DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&query,&properties,DeviceInformationKind::AssociationEndpoint).map_err(|e|format!("无法查询蓝牙设备：{e}"))?;
    let deadline=Instant::now()+Duration::from_secs(15);
    loop {
        if cancel.load(Ordering::Relaxed) || Instant::now()>=deadline { let _=operation.Cancel();return Err("蓝牙设备查询超时或已取消".into()); }
        if operation.Status().map_err(|e|e.to_string())?!=AsyncStatus::Started { break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    let collection=operation.GetResults().map_err(|e|format!("无法读取蓝牙设备，请检查系统蓝牙设置（{e}）"))?;
    let mut devices=Vec::new();
    for index in 0..collection.Size().map_err(|e|e.to_string())? {
        let info=collection.GetAt(index).map_err(|e|e.to_string())?;
        let name=info.Name().map_err(|e|e.to_string())?.to_string();
        let props=info.Properties().map_err(|e|e.to_string())?;
        let value=|name:&str| props.Lookup(&HSTRING::from(name)).ok()?.cast::<IPropertyValue>().ok();
        let connected=value("System.Devices.Aep.IsConnected").and_then(|v|v.GetBoolean().ok());
        let address=value("System.Devices.Aep.DeviceAddress").and_then(|v|v.GetString().ok()).and_then(|v|address(&v.to_string()));
        let container=value("System.Devices.Aep.ContainerId").and_then(|v|v.GetGuid().ok()).and_then(|guid|container(&guid_bytes(guid)));
        let appearance=value("System.Devices.Aep.Bluetooth.Le.Appearance").and_then(|v|v.GetUInt16().ok());
        let mut kind=kind_from_metadata("",appearance,"");
        if kind==DeviceKind::Bluetooth {
            kind=hints.iter().find(|h|(container.is_some() && h.container==container)||(address.is_some() && h.address==address)).map(|h|h.kind).unwrap_or_else(||kind_from_metadata("",None,&name));
        }
        let level=if connected==Some(true) { readings.iter().find(|r| container.is_some() && r.container==container)
            .or_else(||readings.iter().find(|r|address.is_some() && r.address==address)).map(|r|r.level) } else {None};
        devices.push(Device { key:key(container,address.as_deref(),&info.Id().map_err(|e|e.to_string())?.to_string()),name,connected,level,kind });
    }
    Ok(visible_devices(merge(devices)))
}

fn visible_devices(devices:Vec<Device>) -> Vec<Device> {
    devices.into_iter().filter(|device|device.connected==Some(true)).collect()
}

pub struct Update { pub status:String, pub devices:Vec<Device>, pub error:Option<String>, pub pending:bool }
pub struct Controller {
    receiver:Option<Receiver<Result<Vec<Device>,String>>>,
    worker:Option<JoinHandle<()>>,
    cancel:Arc<AtomicBool>,
    last:Vec<Device>,
    next:Instant,
}
impl Controller {
    pub fn new() -> Self { Self {receiver:None,worker:None,cancel:Arc::new(AtomicBool::new(false)),last:Vec::new(),next:Instant::now()} }
    pub fn refresh(&mut self) -> bool {
        if self.receiver.is_some() { return false; }
        let (tx,rx)=mpsc::channel();self.receiver=Some(rx);
        let cancel=Arc::clone(&self.cancel);
        self.worker=Some(std::thread::spawn(move || {let _=tx.send(read(&cancel));})); true
    }
    pub fn tick(&mut self) -> Option<Update> {
        if let Some(receiver)=&self.receiver {
            let result=match receiver.try_recv() {Ok(value)=>value,Err(mpsc::TryRecvError::Empty)=>return None,Err(_)=>Err("蓝牙查询已中断，请刷新重试".into())};
            self.receiver=None;
            if let Some(worker)=self.worker.take() {let _=worker.join();}
            self.next=Instant::now()+Duration::from_secs(60);
            return Some(match result {
                Ok(devices)=>{self.last=devices.clone();let status=if devices.is_empty(){"暂无已连接设备".into()}else{format!("{} 台设备 · 已更新",devices.len())};Update{status,devices,error:None,pending:false}},
                Err(error)=>Update{status:"读取失败 · 未更新".into(),devices:self.last.clone(),error:Some(error),pending:false},
            });
        }
        if Instant::now()>=self.next && self.refresh() {return Some(Update {status:"正在读取…".into(),devices:self.last.clone(),error:None,pending:true});}
        None
    }
}
impl Drop for Controller {fn drop(&mut self){self.cancel.store(true,Ordering::Relaxed);}}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_is_a_real_percentage_and_invalid_values_are_unknown() {
        assert_eq!(percentage(DEVPROP_TYPE_BYTE,&[0]),Some(0));
        assert_eq!(percentage(DEVPROP_TYPE_BYTE,&[100]),Some(100));
        assert_eq!(percentage(DEVPROP_TYPE_BYTE,&[255]),None);
        assert_eq!(percentage(DEVPROP_TYPE_UINT32,&95u32.to_le_bytes()),Some(95));
        assert_eq!(percentage(DEVPROP_TYPE_STRING,&[50,0]),None);
    }
    #[test]
    fn duplicate_profiles_merge_and_disconnected_devices_hide_old_battery() {
        let make=|key:&str,connected,level|Device{key:key.into(),name:key.into(),connected,level,kind:DeviceKind::Bluetooth};
        let result=merge(vec![make("headset",Some(false),Some(80)),make("headset",Some(true),Some(80)),make("headset",Some(true),None),make("keyboard",Some(true),Some(0)),make("mouse",Some(false),Some(95))]);
        assert_eq!(result.len(),3);assert_eq!(result[0].name,"keyboard");
        assert_eq!(result[1].level,Some(80));assert_eq!(result[2].level,None);
        assert!(result[2].detail().contains("未连接"));assert!(!result[2].detail().contains("95%"));
    }
    #[test]
    fn identifiers_match_without_matching_devices_by_name() {
        assert_eq!(address("AA:BB:CC:DD:EE:FF"),Some("AABBCCDDEEFF".into()));
        assert_eq!(address_from_id("BTHLE\\DEV_AABBCCDDEEFF\\instance"),Some("AABBCCDDEEFF".into()));
        assert_eq!(container(&[0;16]),None);
        assert_ne!(key(None,Some("AABBCCDDEEFF"),""),key(None,Some("112233445566"),""));
    }
    #[test]
    fn device_icons_prefer_reported_metadata_to_friendly_names() {
        assert_eq!(kind_from_metadata("",Some(961),"Gaming Mouse"),DeviceKind::Keyboard);
        assert_eq!(kind_from_metadata("Input.Mouse",None,""),DeviceKind::Mouse);
        assert_eq!(kind_from_metadata("Communication.Headset.Bluetooth",None,""),DeviceKind::Headphones);
        assert_eq!(kind_from_metadata("",None,""),DeviceKind::Bluetooth);
    }
    #[test]
    fn disconnected_and_unknown_connection_devices_are_hidden() {
        let make=|connected|Device {key:format!("{connected:?}"),name:"device".into(),connected,level:None,kind:DeviceKind::Bluetooth};
        let visible=visible_devices(vec![make(Some(true)),make(Some(false)),make(None)]);
        assert_eq!(visible.len(),1);
        assert_eq!(visible[0].connected,Some(true));
    }
    #[test]
    #[ignore="queries this machine's paired Bluetooth devices, without pairing or connecting"]
    fn live_bluetooth_devices() {
        let start=Instant::now();let devices=read(&AtomicBool::new(false)).unwrap();
        for device in &devices {println!("{} [{:?}]",device.detail(),device.kind);}
        println!("{} devices, {} ms",devices.len(),start.elapsed().as_millis());
    }
}
