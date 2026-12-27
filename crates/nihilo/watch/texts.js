// What the page says. `{x}` is filled in.
const TEXTS = {
  en: {
    only: "Only to be looked at: each joint is a few numbers here, without its circuit and firmware. Nothing here says that anything passes.",
    supply: "{volts} V, {amps} A", again: "At rest", pause: "Pause", on: "Go on",
    press: "Emergency stop", release: "Let go of the stop",
    hint: "Pull at the machine, or turn the view beside it. Wheel or two fingers come closer. A tap on a link shows its joint.",
    look: "Torque, speed and supply of {joint}", torque: "Torque", force: "Force", speed: "Speed", volts: "Supply", made: ", made for {limit}", span: "the last {seconds} s",
    beyond: "{joint} was asked for more {what} than its numbers were made for, from {since} s on. What moves after that is a guess.",
    by: ["torque", "speed", "supply"],
    less: "{joint} has given up for lack of volts or is so warm that it gives less, from {since} s on. What moves after that is a guess.",
    slow: "This computer keeps {pace} of the pace of the clock.",
    about: "What the joints are", apart: "At most {most}° from the full joint in a run that they were not made from.", unknown: "Nobody has measured how far that is from the full joint.",
    stopped: "After an emergency stop a drive brakes by its shorted windings at once, and a servo turns freely. How long the relays take is not in it, so the machine comes down somewhat too soon.",
    blind: "This browser cannot draw in three dimensions. The numbers go on.", no_wasm: "This browser cannot run WebAssembly. A newer one can.", broken: "The machine has stopped: {why}",
    warm: "+{k} K", others: "others",
  },
  zh: {
    only: "只供观看：这里每个关节只是几个数字，没有它的电路和固件。这一页上的任何东西都不说明机器合格。",
    supply: "{volts} V，{amps} A", again: "回到起点", pause: "暂停", on: "继续",
    press: "急停", release: "松开急停",
    hint: "拖机器就是用手拉它；拖旁边转视角，滚轮或双指缩放。轻点一节就看它的关节。",
    look: "看 {joint} 的力矩、转速和电压", torque: "力矩", force: "力", speed: "转速", volts: "电压", made: "，数字的范围到 {limit}", span: "最近 {seconds} 秒",
    beyond: "从第 {since} 秒起，{joint} 的{what}超出了它那组数字的范围，之后的动作只是猜的。",
    by: ["力矩", "转速", "电压"],
    less: "从第 {since} 秒起，{joint} 因为电压太低停了机，或者热得减了力，之后的动作只是猜的。",
    slow: "这台设备只跟得上真实时间的 {pace}。",
    about: "这些关节是什么", apart: "拿一段没有用来得出它们的动作去比，和完整的关节最多差 {most}°。", unknown: "它和完整的关节差多少，还没有人量过。",
    stopped: "按下急停后，带电机的关节马上只剩绕组短接的阻力，舵机可以自由转动。继电器要多久才动作没有算进去，所以机器落下来会比真的快一些。",
    blind: "这个浏览器画不出三维画面，下面的数字照样在走。", no_wasm: "这个浏览器不能运行 WebAssembly，换一个新一点的就能用。", broken: "机器停了：{why}",
    warm: "+{k} K", others: "其他",
  },
};
const LANGUAGE = (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => l in TEXTS) ?? "en";
/** A name out of the source, in the language of the page if somebody has translated it. */
const named = (name) => (SETUP.words.lang.slice(0, 2) === LANGUAGE ? SETUP.words.table[name] : undefined) ?? name;
const words = (key, values = {}) => TEXTS[LANGUAGE][key].replace(/\{(\w+)\}/g, (_, name) => values[name]);
