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

/// `button`, `green light`
fn noun(d: &Design, id: PartId) -> Words {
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
        PartClass::Fuse => ("fuse".into(), "保险丝".into()),
        PartClass::Connector => ("connector".into(), "插座".into()),
        _ => ("part".into(), "元件".into()),
    };
    Words::new(en, zh)
}

/// `button SW1`
fn part(d: &Design, id: PartId) -> Words {
    let (noun, refdes) = (noun(d, id), &d.parts[id].refdes);
    Words::new(format!("{} {refdes}", noun.en), format!("{} {refdes}", noun.zh))
}

/// `connectors J1 and J2 and display DS1`
fn parts(d: &Design, ids: &[PartId]) -> Words {
    let mut kinds: Vec<(Words, Vec<&str>)> = Vec::new();
    for id in ids {
        let (noun, refdes) = (noun(d, *id), d.parts[*id].refdes.as_str());
        match kinds.iter_mut().find(|(n, _)| *n == noun) {
            Some((_, all)) => all.push(refdes),
            None => kinds.push((noun, vec![refdes])),
        }
    }
    let en = kinds.iter().map(|(n, all)| format!("{}{} {}", n.en, if all.len() > 1 { "s" } else { "" }, all.join(" and ")));
    let zh = kinds.iter().map(|(n, all)| format!("{} {}", n.zh, all.join("、")));
    Words::new(en.collect::<Vec<_>>().join(" and "), zh.collect::<Vec<_>>().join("、"))
}

/// What a person does to bring an action about, and how long it takes. None if
/// nobody can do it at a test station.
pub fn act(d: &Design, action: &Action) -> Option<(Words, f64)> {
    let (id, stimulus, value, hold) = match action {
        Action::Set { part, stimulus, value, .. } => (*part, stimulus, *value, None),
        Action::Pulse { part, stimulus, value, hold } => (*part, stimulus, *value, Some(*hold)),
        Action::Send { .. } | Action::Hang { .. } | Action::Ambient { .. } => return None,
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
    // The package knows best what a hand does with this part.
    if let Some(h) = &s.hand {
        let amount = format_si(value, s.default.unit);
        let (does, does_zh) = (h.does.replace("{}", &amount), h.does_zh.replace("{}", &amount));
        return match hold {
            Some(t) => {
                let t = t.max(1.0);
                words(
                    format!("{does} Keep it so for {t} s, then undo it."),
                    format!("{does_zh}保持 {t} 秒，然后恢复原状。"),
                    station::time::PRESS + t,
                )
            }
            None => words(does, does_zh, station::time::PRESS),
        };
    }
    match s.default.unit {
        Unit::Celsius if value > station::ROOM.1 => {
            let seconds = station::time::WARM;
            words(
                format!("Blow hot air on {} with a hair dryer for {seconds} seconds. It has to reach {value} °C.", who.en),
                format!("用电吹风对{} 吹热风 {seconds} 秒，须达到 {value} °C。", who.zh),
                seconds,
            )
        }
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

/// Something that is to be seen or heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Fitted,
    /// A plug goes into it.
    Plugged,
    Shows,
    Lit,
    Flashes,
    Dark,
    Sounds,
    Silent,
}

impl Sign {
    /// Whether all good boards show it, if they take `low` to `high` amperes meanwhile,
    /// or have so many pixels lit.
    pub fn holds(self, low: f64, high: f64) -> bool {
        match self {
            Sign::Lit | Sign::Flashes | Sign::Sounds => low > station::FAINT,
            Sign::Dark | Sign::Silent => high < station::NOTICED,
            Sign::Shows => low > 0.0,
            Sign::Fitted | Sign::Plugged => true,
        }
    }
}

/// The question whether it is so for all of these parts.
fn sign(d: &Design, ids: &[PartId], sign: Sign) -> Words {
    let who = parts(d, ids);
    let many = ids.len() > 1;
    let (be, does, places) = if many { ("are", "do", "their places") } else { ("is", "does", "its place") };
    let all = if many { "都" } else { "" };
    let (en, zh) = match sign {
        Sign::Fitted => (format!("{be} {} in {places}", who.en), format!("{} 是否{all}已装好", who.zh)),
        Sign::Plugged => (
            format!(
                "put the {} of the jig into {}: {does} {} go in",
                if many { "plugs" } else { "plug" },
                who.en,
                if many { "they" } else { "it" }
            ),
            format!("把治具的插头插入{}：{all}插得进去吗", who.zh),
        ),
        Sign::Shows => (format!("{does} {} show a clean picture", who.en), format!("{} 是否{all}显示清晰完整", who.zh)),
        Sign::Lit => (format!("{be} {} lit", who.en), format!("{} 是否{all}亮着", who.zh)),
        Sign::Flashes => (format!("{does} {} flash", who.en), format!("{} 是否{all}在闪烁", who.zh)),
        Sign::Dark => (format!("{be} {} dark", who.en), format!("{} 是否{all}熄灭", who.zh)),
        Sign::Sounds => (format!("do you hear {}", who.en), format!("{} 是否{all}发声", who.zh)),
        Sign::Silent => (format!("{be} {} silent", who.en), format!("{} 是否{all}安静", who.zh)),
    };
    Words::new(en, zh)
}

/// One question that is answered with yes or no, after what there is to do first.
pub fn prompt(d: &Design, acts: &[Words], signs: &[(PartId, Sign)]) -> Words {
    let mut en: Vec<String> = acts.iter().map(|w| w.en.clone()).collect();
    let mut zh: String = acts.iter().map(|w| w.zh.as_str()).collect();
    let mut kinds: Vec<(Sign, Vec<PartId>)> = Vec::new();
    for (id, sign) in signs {
        match kinds.iter_mut().find(|k| k.0 == *sign) {
            // The source may look at a display more than once.
            Some((_, ids)) if ids.contains(id) => {}
            Some((_, ids)) => ids.push(*id),
            None => kinds.push((*sign, vec![*id])),
        }
    }
    let asked: Vec<Words> = kinds.iter().map(|(kind, ids)| sign(d, ids, *kind)).collect();
    if !asked.is_empty() {
        let mut question = asked.iter().map(|w| w.en.as_str()).collect::<Vec<_>>().join(", and ");
        if let Some(first) = question.get(..1) {
            question = first.to_uppercase() + &question[1..];
        }
        en.push(format!("{question}?"));
        zh += &asked.iter().map(|w| w.zh.as_str()).collect::<Vec<_>>().join("，");
        zh += "？";
    }
    Words::new(en.join(" "), zh)
}
