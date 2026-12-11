use std::{fs, io::{self, Write}, path::{Path, PathBuf}, sync::{Mutex, OnceLock}};
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::{SystemInformation::GetSystemTime, Time::*}};

pub const SPEEDS: &[f32] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
const BEIJING: &str = "China Standard Time";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub animation_speed: f32,
    pub time_zone: String,
    pub weather_enabled: bool,
    pub dock: Option<crate::dock::Position>,
    pub theme:crate::theme::Choice,
}

impl Default for Settings {
    fn default() -> Self {
        Self { animation_speed: crate::animation::PLAYBACK_SPEED, time_zone: BEIJING.into(), weather_enabled: false, dock:None,theme:crate::theme::Choice::Dark }
    }
}

pub struct TimeZone {
    pub key: String,
    pub label: String,
    info: DYNAMIC_TIME_ZONE_INFORMATION,
}

fn utf16(value: &[u16]) -> String {
    String::from_utf16_lossy(&value[..value.iter().position(|&c| c == 0).unwrap_or(value.len())])
}

pub fn time_zones() -> &'static [TimeZone] {
    static ZONES: OnceLock<Vec<TimeZone>> = OnceLock::new();
    ZONES.get_or_init(|| {
        let mut zones = Vec::new();
        for i in 0..1024 {
            let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut info) } != 0 { break; }
            let key = utf16(&info.TimeZoneKeyName);
            let offset = -(info.Bias + info.StandardBias);
            let name = if key == BEIJING { "北京时间".into() } else { utf16(&info.StandardName) };
            let label = format!("(UTC{}{:02}:{:02}) {}", if offset >= 0 { "+" } else { "−" }, offset.abs() / 60, offset.abs() % 60, name);
            zones.push(TimeZone { key, label, info });
        }
        if !zones.iter().any(|z| z.key == BEIJING) {
            zones.push(TimeZone { key: BEIJING.into(), label: "(UTC+08:00) 北京时间".into(), info: DYNAMIC_TIME_ZONE_INFORMATION { Bias: -480, ..Default::default() } });
        }
        zones.sort_by_key(|z| (z.info.Bias, z.key.clone()));
        zones
    })
}

fn parse(text: &str) -> Settings {
    let mut result = Settings::default();
    let (mut edge,mut fraction,mut monitor_x,mut monitor_y)=(None,None,None,None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue; };
        match key.trim().trim_start_matches('\u{feff}') {
            "animation_speed" => {
                if let Ok(speed) = value.trim().parse::<f32>() {
                    if SPEEDS.contains(&speed) { result.animation_speed = speed; }
                }
            }
            "time_zone" if time_zones().iter().any(|z| z.key == value.trim()) => result.time_zone = value.trim().into(),
            "weather_enabled" => result.weather_enabled = value.trim() == "true",
            "theme"=>if let Some(choice)=crate::theme::Choice::parse(value.trim()){result.theme=choice;},
            "dock_edge"=>edge=crate::dock::Edge::parse(value.trim()),
            "dock_fraction"=>fraction=value.trim().parse::<f64>().ok().filter(|v|v.is_finite() && (0.0..=1.0).contains(v)),
            "dock_monitor_x"=>monitor_x=value.trim().parse::<i32>().ok().filter(|v|(-1_000_000..=1_000_000).contains(v)),
            "dock_monitor_y"=>monitor_y=value.trim().parse::<i32>().ok().filter(|v|(-1_000_000..=1_000_000).contains(v)),
            _ => {}
        }
    }
    if let (Some(edge),Some(fraction),Some(monitor_x),Some(monitor_y))=(edge,fraction,monitor_x,monitor_y){result.dock=Some(crate::dock::Position{edge,fraction,monitor_x,monitor_y});}
    result
}

fn path() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "找不到用户配置目录 LOCALAPPDATA"))?;
    Ok(PathBuf::from(base).join("Lingqi").join("settings.ini"))
}

fn store() -> &'static Mutex<Settings> {
    static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();
    SETTINGS.get_or_init(|| Mutex::new(path().ok().and_then(|p| fs::read_to_string(p).ok()).map(|s| parse(&s)).unwrap_or_default()))
}

pub fn snapshot() -> Settings { store().lock().unwrap().clone() }

fn save_to(settings: &Settings, path: &Path) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "配置路径无效"))?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    write!(file, "animation_speed={}\ntime_zone={}\nweather_enabled={}\n", settings.animation_speed, settings.time_zone, settings.weather_enabled)?;
    writeln!(file,"theme={}",settings.theme.name())?;
    if let Some(dock)=settings.dock {write!(file,"dock_edge={}\ndock_fraction={}\ndock_monitor_x={}\ndock_monitor_y={}\n",dock.edge.name(),dock.fraction,dock.monitor_x,dock.monitor_y)?;}
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn save(settings: Settings) -> io::Result<()> {
    save_to(&settings, &path()?)?;
    *store().lock().unwrap() = settings;
    Ok(())
}

pub(crate) fn convert(utc: &SYSTEMTIME, key: &str) -> io::Result<SYSTEMTIME> {
    let zone = time_zones().iter().find(|z| z.key == key).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "未知时区"))?;
    let mut local = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(&zone.info, utc, &mut local) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(local)
}

pub fn clock() -> SYSTEMTIME {
    let mut utc = SYSTEMTIME::default();
    unsafe { GetSystemTime(&mut utc); }
    convert(&utc, &snapshot().time_zone).unwrap_or_else(|_| convert(&utc, BEIJING).unwrap_or(utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_fields_fall_back_independently() {
        assert_eq!(parse("animation_speed=NaN\ntime_zone=bad"), Settings::default());
        assert_eq!(parse("animation_speed=-1\ntime_zone=UTC").animation_speed, 1.25);
        assert_eq!(parse("animation_speed=2.5\ntime_zone=bad").animation_speed, 2.5);
        assert_eq!(parse("animation_speed=999").animation_speed, 1.25);
        assert_eq!(parse("theme=invalid\nanimation_speed=1.75").theme,crate::theme::Choice::Dark);
        for choice in crate::theme::CHOICES{assert_eq!(parse(&format!("theme={}",choice.name())).theme,choice);}
    }

    #[test]
    fn incomplete_or_invalid_docking_does_not_override_other_preferences() {
        let prefix="animation_speed=1.75\ndock_edge=left\ndock_monitor_x=-1000\ndock_monitor_y=500\n";
        for fraction in ["", "dock_fraction=NaN", "dock_fraction=-0.1", "dock_fraction=1.1"] {
            let current=parse(&format!("{prefix}{fraction}"));
            assert_eq!(current.dock,None);assert_eq!(current.animation_speed,1.75);
        }
        assert!(parse(&format!("{prefix}dock_fraction=0.25")).dock.is_some());
    }

    #[test]
    fn saves_and_replaces_existing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/settings.ini");
        save_to(&Settings::default(), &path).unwrap();
        let settings = Settings { animation_speed: 2.0, time_zone: "Pacific Standard Time".into(), weather_enabled: true,dock:Some(crate::dock::Position{edge:crate::dock::Edge::Right,fraction:0.4,monitor_x:-1000,monitor_y:500}),theme:crate::theme::Choice::System };
        save_to(&settings, &path).unwrap();
        assert_eq!(parse(&fs::read_to_string(path).unwrap()), settings);
    }

    #[test]
    fn beijing_date_rollover_and_weekday() {
        let utc = SYSTEMTIME { wYear: 2024, wMonth: 1, wDay: 1, wHour: 20, wMinute: 30, ..Default::default() };
        let local = convert(&utc, BEIJING).unwrap();
        assert_eq!((local.wYear, local.wMonth, local.wDay, local.wDayOfWeek, local.wHour, local.wMinute), (2024, 1, 2, 2, 4, 30));
    }

    #[test]
    fn selected_zone_observes_daylight_saving() {
        let mut utc = SYSTEMTIME { wYear: 2024, wMonth: 1, wDay: 10, wHour: 12, ..Default::default() };
        assert_eq!(convert(&utc, "Pacific Standard Time").unwrap().wHour, 4);
        utc.wMonth = 7;
        assert_eq!(convert(&utc, "Pacific Standard Time").unwrap().wHour, 5);
    }
}
