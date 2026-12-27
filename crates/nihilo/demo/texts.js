"use strict";

// What the page says, in the languages it speaks. What comes from the source of the device stays in its own words, but for
// the names of what hands and the world do, which many packages share.

const TEXTS = {
  en: {
    wake: "Waking up …", press: "Press", again: "Start again", out: "Unplug", in: "Plug in", night: "Light off", day: "Light on", mute: "Mute", loud: "Sound on",
    open: "Open the case", shut: "Close the case", stories: "Watch a story", stories_note: "What the maker has written down for this device, played as if somebody did it.", stop: "Stop",
    terminal: "What it writes", send: "Send", type: "Write to it", more: "What else may differ", more_note: "Every piece and every place is a little different. Here one can try that.",
    fault: "{part}: {text}", faults: "Something went wrong", quiet: "Nothing written yet.",
    pace_even: "Runs at the pace of the clock.", pace_slow: "Runs at {pace} % of the pace of the clock on this machine: it has too much to compute.",
    pace_part: "{share} % of the time goes into `{part}` ({what}).", pace_circuit: "{share} % of the time goes into the circuit; `{part}` ({what}) switches most in it.", pace_whole: "{share} % of the time goes into the circuit.",
    note: "It has not been built yet. What runs here is the program that will be in its chip, on a simulated circuit that Nihilo has simplified by itself; light, colours and the sound of the sounder are for show.",
    broken: "The simulation has stopped: {why}", no_wasm: "This browser cannot run WebAssembly. A newer one can.", no_webgl: "This browser cannot draw in three dimensions (WebGL2); everything else works.",
    canvas: "{name}, in three dimensions. Drag to turn it; the arrow keys do so too.", other: "中文", yes: "on", no: "off", device: "On the device", world: "Around it", story: "Playing: {name}",
    names: {},
  },
  zh: {
    wake: "正在醒来……", press: "按", again: "重新开机", out: "拔掉", in: "插上", night: "关灯", day: "开灯", mute: "静音", loud: "开声音",
    open: "打开外壳", shut: "合上外壳", stories: "看一段故事", stories_note: "设计者为它写下的情景，像有人在旁边操作一样演一遍。", stop: "停",
    terminal: "它写出来的字", send: "发送", type: "写给它", more: "还有哪些会不一样", more_note: "每一件、每个地方都差一点点，这里可以试。",
    fault: "{part}：{text}", faults: "出了问题", quiet: "还没有写什么。",
    pace_even: "和真实时间一样快。", pace_slow: "在这台机器上只有真实时间的 {pace}%：要算的太多了。",
    pace_part: "{share}% 的时间花在 `{part}`（{what}）上。", pace_circuit: "{share}% 的时间花在电路上，其中切换最多的是 `{part}`（{what}）。", pace_whole: "{share}% 的时间花在电路上。",
    note: "它还没有造出来。这里运行的是将来烧进芯片的那份程序，电路是仿真的，由 Nihilo 自己化简；光线、颜色和音色只是示意。",
    broken: "仿真停了：{why}", no_wasm: "这个浏览器不能运行 WebAssembly，换一个新一点的就能用。", no_webgl: "这个浏览器画不出三维画面（WebGL2），其余的都能用。",
    canvas: "{name}，三维样子。拖动可以转，方向键也行。", other: "English", yes: "是", no: "否", device: "设备上", world: "周围", story: "正在演：{name}",
    names: {
      pressed: "按钮", connected: "线缆", temperature: "温度", humidity: "湿度", light: "光照", volts: "电压", amps: "电流", charge: "电量", turned: "装反", flipped: "插头翻面", marked: "带芯片的线", gap: "距离", lift: "抬起",
      pressure: "气压", distance: "距离", speed: "速度", angle: "角度", position: "位置", weight: "重物", jar: "罐子", honey: "蜂蜜", push: "用手压", hand: "手贴得多紧", skin: "手的温度", back: "背面散热", start: "一开始的温度", load: "负载", closed: "接通", plugged: "插上",
      bounce: "触点弹跳", noise: "噪声", offset: "零点误差", gain_error: "增益误差", deviation: "个体差异", slowness: "快慢差异", "clock-error": "时钟误差", "slow-clock": "低速时钟", reference: "内部基准", "adc-error": "读数误差", threshold: "阈值", sampling: "采样间隔",
      ssd1306: "旧款控制器", open: "串口已打开", restart: "重启线", asleep: "电脑休眠", loader: "下载模式", shorted: "短路", delay: "延时", limit: "限流", capacitance: "电容", iron: "铁皮门", cut: "断线", tremble: "手抖", ohms: "电阻", zero: "零点", hours: "过了几小时", judge: "核对读数", more: "灵敏度差异",
      field: "磁场", torque: "力矩", hertz: "频率", there: "有没有", error: "误差", gas: "气体", moisture: "湿润程度", level: "液位", motion: "有人走动", sound: "声音", colour: "颜色", touched: "碰到",
    },
  },
};
