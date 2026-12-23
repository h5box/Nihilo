//! What the operator reads, in English and in Chinese.

use super::station;
use nihilo_ir::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub en: String,
    pub zh: String,
}

impl Words {
    fn new(en: String, zh: String) -> Words {
        Words { en, zh }
    }
}

/// `button SW1`
pub fn part(d: &Design, id: PartId) -> Words {
    let p = &d.parts[id];
    let color = |zh: bool| {
        let known = [("red", "红色"), ("green", "绿色"), ("blue", "蓝色"), ("yellow", "黄色"), ("white", "白色"), ("orange", "橙色")];
        let name = p.options.get("color").map_or("", String::as_str);
        let found = known.iter().find(|(en, _)| *en == name);
        found.map_or(String::new(), |(en, cn)| if zh { cn.to_string() } else { format!("{en} ") })
    };
    let (en, zh) = match d.def(id).class {
        PartClass::Switch => ("button".to_string(), "按键".to_string()),
        PartClass::Display => ("display".into(), "显示屏".into()),
        PartClass::Led => (format!("{}light", color(false)), format!("{}指示灯", color(true))),
        PartClass::Sounder => ("buzzer".into(), "蜂鸣器".into()),
        PartClass::Sensor => ("sensor".into(), "传感器".into()),
        PartClass::Connector => ("connector".into(), "插座".into()),
        _ => ("part".into(), "元件".into()),
    };
    Words::new(format!("{en} {}", p.refdes), format!("{zh} {}", p.refdes))
}

/// What a person does to bring an action about, and how long it takes. None if
/// nobody can do it at a test station.
pub fn act(d: &Design, action: &Action) -> Option<(Words, f64)> {
    let (id, stimulus, value, hold) = match action {
        Action::Set { part, stimulus, value, .. } => (*part, stimulus, *value, None),
        Action::Pulse { part, stimulus, value, hold } => (*part, stimulus, *value, Some(*hold)),
        Action::Send { .. } | Action::Ambient { .. } => return None,
    };
    let def = d.def(id);
    let s = def.stimuli.iter().find(|s| s.name == *stimulus)?;
    let who = part(d, id);
    let words = |en: String, zh: String, seconds: f64| Some((Words::new(en, zh), seconds));
    if stimulus == "pressed" {
        return match hold {
            Some(t) if t > 0.6 => words(
                format!("Hold {} down for {} and let go.", who.en, format_si(t, Unit::Second)),
                format!("按住{} {} 秒后松开。", who.zh, t),
                station::time::PRESS + t,
            ),
            Some(_) => words(format!("Press {} once, briefly.", who.en), format!("短按一次{}。", who.zh), station::time::PRESS),
            None if value > 0.5 => {
                words(format!("Press {} and keep it down.", who.en), format!("按住{} 不放。", who.zh), station::time::PRESS)
            }
            None => words(format!("Let go of {}.", who.en), format!("松开{}。", who.zh), station::time::PRESS),
        };
    }
    match s.default.unit {
        Unit::Celsius if value > station::ROOM.1 => words(
            format!("Blow hot air on {} with a hair dryer, up to {}.", who.en, celsius(value)),
            format!("用电吹风对{} 吹热风，直到约 {} °C。", who.zh, value),
            station::time::WARM,
        ),
        // A room is as warm as it is.
        Unit::Celsius => None,
        Unit::Percent if value > s.default.value => {
            words(format!("Breathe on {}.", who.en), format!("对{} 哈气。", who.zh), station::time::PRESS)
        }
        _ => None,
    }
}

/// The same act for somebody who has to look while it lasts.
pub fn held(d: &Design, action: &Action) -> Words {
    match action {
        Action::Pulse { part: id, stimulus, .. } if stimulus == "pressed" => {
            let who = part(d, *id);
            Words::new(format!("Hold {} down.", who.en), format!("按住{} 不放。", who.zh))
        }
        _ => act(d, action).map(|a| a.0).unwrap_or_default(),
    }
}

fn celsius(v: f64) -> String {
    format!("{v} °C")
}

/// Something that is to be seen or heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Fitted,
    Shows,
    Lit,
    Flashes,
    Dark,
    Sounds,
    Silent,
}

/// The question whether it is so.
pub fn sign(d: &Design, id: PartId, sign: Sign) -> Words {
    let who = part(d, id);
    let (en, zh) = match sign {
        Sign::Fitted => (format!("is {} in its place", who.en), format!("{} 是否装好", who.zh)),
        Sign::Shows => (format!("does {} show a clean picture", who.en), format!("{} 显示是否清晰完整", who.zh)),
        Sign::Lit => (format!("is {} lit", who.en), format!("{} 是否亮着", who.zh)),
        Sign::Flashes => (format!("does {} flash", who.en), format!("{} 是否闪烁", who.zh)),
        Sign::Dark => (format!("is {} dark", who.en), format!("{} 是否熄灭", who.zh)),
        Sign::Sounds => (format!("do you hear {}", who.en), format!("{} 是否发声", who.zh)),
        Sign::Silent => (format!("is {} silent", who.en), format!("{} 是否安静", who.zh)),
    };
    Words::new(en, zh)
}

/// One question that is answered with yes or no.
pub fn prompt(acts: &[Words], signs: &[Words]) -> Words {
    let mut en: Vec<String> = acts.iter().map(|w| w.en.clone()).collect();
    let mut zh: String = acts.iter().map(|w| w.zh.as_str()).collect();
    if !signs.is_empty() {
        let mut question = signs.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(", and ");
        if let Some(first) = question.get(..1) {
            question = first.to_uppercase() + &question[1..];
        }
        en.push(format!("{question}?"));
        zh += &signs.iter().map(|w| w.zh.as_str()).collect::<Vec<_>>().join("，");
        zh += "？";
    }
    Words::new(en.join(" "), zh)
}
