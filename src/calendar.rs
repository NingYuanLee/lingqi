//! Chinese calendar labels for the selected clock's civil Gregorian date.
//! Calendar work is cached by day and never runs in the pet render loop.
use std::sync::{Arc, Mutex, OnceLock};
use tyme4rs::tyme::{Culture, Tyme, festival::{LunarFestival, LUNAR_FESTIVAL_NAMES}, solar::SolarDay};

pub struct CalendarInfo {
    pub date: String,
    pub weekday: String,
    pub lunar: String,
    pub festival: Option<String>,
    pub festival_hint: String,
    pub term_hint: String,
    pub compact_hint: String,
}

fn festival_name(name: String) -> String {
    if name == "龙头节" { "龙抬头".into() } else { name }
}

impl CalendarInfo {
    fn build(year: u16, month: u16, day: u16) -> Self {
        let mut info = Self { date: format!("{year}年{month}月{day}日"),weekday:String::new(),lunar: "农历暂不可用".into(),
            festival: None, festival_hint: String::new(), term_hint: "节气暂不可用".into(),compact_hint:"节气暂不可用".into() };
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) { return info; }
        let Ok(today) = SolarDay::new(year as isize, month as usize, day as usize) else { return info; };
        info.weekday=format!("星期{}",today.get_week().get_name());
        if !(1901..=2100).contains(&year) { return info; }
        let lunar = today.get_lunar_day();
        info.lunar = format!("{}{}", lunar.get_lunar_month().get_name(), lunar.get_name());
        info.festival = lunar.get_festival().map(|f| festival_name(f.get_name()));

        // The library's term-year begins at the previous December solstice.
        // Using get_term_day()/next() avoids assuming civil-year indices.
        let current = today.get_term_day();
        let term = current.get_solar_term();
        if current.get_day_index() == 0 {
            info.term_hint = format!("今日是{}", term.get_name());
        } else {
            let next = term.next(1);
            let date = next.get_solar_day();
            info.term_hint = format!("距离{}还有{}天", next.get_name(),date.subtract(today));
        }
        info.compact_hint=if let Some(festival)=&info.festival{
            let term_name=term.get_name();
            if current.get_day_index()==0 && festival.trim_end_matches('节')!=term_name.trim_end_matches('节'){
                format!("今日是{festival} · {term_name}")
            }else{format!("今日是{festival}")}
        }else{info.term_hint.clone()};

        if let Some(name) = &info.festival {
            info.festival_hint = format!("今日是{name}");
        } else {
            let mut upcoming: Option<(isize, String, SolarDay)> = None;
            for y in [lunar.get_year(), lunar.get_year()+1] {
                for index in 0..LUNAR_FESTIVAL_NAMES.len() {
                    let Some(festival) = LunarFestival::from_index(y,index) else { continue; };
                    let date = festival.get_day().get_solar_day();
                    let distance = date.subtract(today);
                    if distance > 0 && upcoming.as_ref().is_none_or(|(best,_,_)| distance < *best) {
                        upcoming = Some((distance,festival_name(festival.get_name()),date));
                    }
                }
            }
            if let Some((_,name,date)) = upcoming {
                let year = if date.get_year() != year as isize { format!("{}年", date.get_year()) } else { String::new() };
                info.festival_hint = format!("下个传统节日 {name} · {year}{}月{}日",date.get_month(),date.get_day());
            }
        }
        info
    }
}

pub fn for_date(year: u16, month: u16, day: u16) -> Arc<CalendarInfo> {
    type CachedDay = Option<((u16,u16,u16),Arc<CalendarInfo>)>;
    static CACHE: OnceLock<Mutex<CachedDay>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(None)).lock().unwrap();
    let key = (year,month,day);
    if let Some((cached,value)) = &*cache {
        if *cached == key { return Arc::clone(value); }
    }
    let value = Arc::new(CalendarInfo::build(year,month,day));
    *cache = Some((key,Arc::clone(&value)));
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_date_matches_hko_calendar_and_full_weekday() {
        let info = CalendarInfo::build(2026,12,10);
        assert_eq!(info.date,"2026年12月10日");assert_eq!(info.weekday,"星期四");
        assert_eq!(info.lunar,"十一月初二");
        assert_eq!(info.term_hint,"距离冬至还有12天");assert_eq!(info.compact_hint,info.term_hint);
        assert_eq!(info.festival_hint,"下个传统节日 冬至节 · 12月22日");
    }

    #[test]
    fn traditional_festivals_and_new_year_eve() {
        for (month,day,name) in [(2,16,"除夕"),(2,17,"春节"),(3,3,"元宵节"),(4,5,"清明节"),(6,19,"端午节"),(9,25,"中秋节"),(12,22,"冬至节")] {
            assert_eq!(CalendarInfo::build(2026,month,day).festival.as_deref(),Some(name),"2026-{month}-{day}");
        }
        // The lunar month ending in January 2025 has 29 days.
        assert_eq!(CalendarInfo::build(2025,1,28).festival.as_deref(),Some("除夕"));
        assert_eq!(CalendarInfo::build(2025,1,29).festival.as_deref(),Some("春节"));
    }

    #[test]
    fn leap_month_does_not_repeat_regular_month_festivals() {
        let leap = SolarDay::from_ymd(2025,7,25).get_lunar_day();
        assert_eq!(leap.get_month(),-6);
        assert!(CalendarInfo::build(2025,7,25).lunar.contains("闰六月初一"));
        let leap_day = tyme4rs::tyme::lunar::LunarDay::from_ymd(2023,-2,2).get_solar_day();
        assert!(CalendarInfo::build(leap_day.get_year() as u16,leap_day.get_month() as u16,leap_day.get_day() as u16).festival.is_none());
    }

    #[test]
    fn all_2026_solar_term_days_match_hko_almanac() {
        let dates = [(1,5),(1,20),(2,4),(2,18),(3,5),(3,20),(4,5),(4,20),(5,5),(5,21),(6,5),(6,21),(7,7),(7,23),(8,7),(8,23),(9,7),(9,23),(10,8),(10,23),(11,7),(11,22),(12,7),(12,22)];
        let names = ["小寒","大寒","立春","雨水","惊蛰","春分","清明","谷雨","立夏","小满","芒种","夏至","小暑","大暑","立秋","处暑","白露","秋分","寒露","霜降","立冬","小雪","大雪","冬至"];
        for ((month,day),name) in dates.into_iter().zip(names) {
            assert_eq!(CalendarInfo::build(2026,month,day).term_hint,format!("今日是{name}"));
        }
    }

    #[test]
    fn year_rollover_finds_the_next_term_and_festival() {
        let info = CalendarInfo::build(2026,12,31);
        assert_eq!(info.term_hint,"距离小寒还有5天");
        assert!(info.festival_hint.contains("2027年"));
        assert!(info.festival_hint.contains("腊八节"));
    }

    #[test]
    fn changing_display_date_refreshes_calendar_and_invalid_input_is_safe() {
        assert_eq!(for_date(2026,2,16).compact_hint,"今日是除夕");
        assert_eq!(for_date(2026,2,17).compact_hint,"今日是春节");
        assert_eq!(for_date(2026,2,16).compact_hint,"今日是除夕");
        assert_eq!(CalendarInfo::build(2026,2,30).lunar,"农历暂不可用");
        assert_eq!(CalendarInfo::build(2101,1,1).lunar,"农历暂不可用");
    }

    #[test]
    fn today_festival_replaces_countdown_and_same_term_is_not_repeated(){
        assert_eq!(CalendarInfo::build(2026,2,17).compact_hint,"今日是春节");
        assert_eq!(CalendarInfo::build(2026,4,5).compact_hint,"今日是清明节");
        assert_eq!(CalendarInfo::build(2026,12,22).compact_hint,"今日是冬至节");
        assert_eq!(CalendarInfo::build(2026,12,21).compact_hint,"距离冬至还有1天");
        assert_eq!(CalendarInfo::build(2026,12,22).lunar,"十一月十四");
    }

    #[test]
    fn selected_time_zone_can_cross_the_chinese_new_year_boundary() {
        let utc = windows_sys::Win32::Foundation::SYSTEMTIME { wYear:2026,wMonth:2,wDay:16,wHour:20,..Default::default() };
        let beijing = crate::settings::convert(&utc,"China Standard Time").unwrap();
        let pacific = crate::settings::convert(&utc,"Pacific Standard Time").unwrap();
        assert_eq!(for_date(beijing.wYear,beijing.wMonth,beijing.wDay).festival.as_deref(),Some("春节"));
        assert_eq!(for_date(pacific.wYear,pacific.wMonth,pacific.wDay).festival.as_deref(),Some("除夕"));
    }
}
