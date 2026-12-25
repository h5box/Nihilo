# Nihilo

给 AI 智能体用的硬件编译器。一台设备，或者一台由几块板、几个电机和几个关节组成的机器，它的电路、电路板、外壳、结构件、固件和要求都写成文本，`nihilo` 把它编译成两样东西：

- **一个能跑的程序**，行为和成品一样。真实固件跑在仿真电路上，电机会转，胳膊会动；每条要求都是一个会失败的测试。
- **一个交给工厂的文件夹**：电路板文件、物料和贴片清单、外壳和结构件、固件、测试治具和检验报告。

没有画图界面。智能体改文本、看诊断、再编译；人只看结果，决定要不要花钱下单。

**还没有一块板子真的进过工厂。** 固件在一块买来的 ESP32-C3 开发板上跑过，和仿真差在哪里都量了出来，记在 [docs/TRUTH.md](docs/TRUTH.md)；其余结论来自仿真，以及和第三方软件、和别人公布的测量的比对。哪些没有建模、哪些数字是假设的，都写在 [docs/LIMITS.md](docs/LIMITS.md) 和 [docs/ESTIMATES.md](docs/ESTIMATES.md)，下单前请先读它。

> **In English.** Nihilo is a compiler for hardware, made for AI agents. One text source describes a device, or a machine of several boards, motors and joints: circuit, board, enclosure, brackets,
> firmware and what it has to do. It compiles to a native program that behaves like the finished thing, and to the files a factory needs to build it. There is no editor to draw in. No board of ours
> has been built yet. Its firmware has run on one real chip, an ESP32-C3 on a bought board; everything else comes from simulation, from comparing with other programs and from measurements that others
> have published. Today it knows seven microcontrollers (CH32V003, ESP32-C3, STM32G031, STM32G431, STM32G474, STM32F405, RP2354A), some 600 order numbers in 450 packages, boards of two, four or six layers after the
> rules of JLCPCB, and printed enclosures. The documentation is in English:
> [language](docs/LANGUAGE.md), [architecture](docs/ARCHITECTURE.md), [status](docs/STATUS.md), [limits](docs/LIMITS.md), [what a real chip said](docs/TRUTH.md).

## 装

需要 18 以上的 clang 和 lld，固件和仿真程序都用它们编译：

| 系统 | 装 clang |
|---|---|
| Ubuntu 24.04 | `sudo apt install clang lld` |
| Windows 10、11 | `winget install LLVM.LLVM` |
| macOS | `brew install llvm lld`；Xcode 自带的 clang 编不了单片机的固件 |

装在别处的，用环境变量 `NIHILO_CLANG` 指过去。主要在 Linux（x86-64）上用过，其他系统试到什么程度见 [docs/STATUS.md](docs/STATUS.md)。

现在还没有发布现成的程序，要自己编译，需要 Rust 1.89 以上。在 Windows 上编译还要 Visual Studio 生成工具里的 C++ 部分，Rust 的安装程序会带你装；只运行 `nihilo` 用不着它。

```bash
cargo install --locked --path crates/nihilo
```

编译要几分钟，之后 `nihilo` 就是一个单独的程序，元件库和文档都在里面。

## 走一遍

仓库里有一台完整的样例：USB-C 供电的温湿度监测仪，带屏幕、蜂鸣器、按键和串口。先照着它建一个项目：

```bash
nihilo init monitor --from sentinel
```

```bash
cd monitor
```

静态检查，几十毫秒：

```bash
nihilo check
```

真实固件跑在仿真电路上，逐条核对要求：

```bash
nihilo sim
```

```text
boot         passed   2.5 s simulated, 39 times real time
  ok    expect volts V3V3 3.2V..3.4V from 400ms  3.301V
  ok    expect term "monitor 0.1.0" by 1s        at 169.981ms
  ok    expect term "T=23.0" by 2s               at 259.111ms
  ok    expect lit oled 200..                    1066 pixels
  ok    expect term never "ERR"                  not received
  ok    expect frequency tone ..1Hz              0Hz
too-hot      passed   5 s simulated, 3.6 times real time
  ok    expect term "ALARM" by 2.8s          at 2.231606s
  ok    expect term "MUTED" by 3.8s          at 3.521267s
  ...
```

布局布线、外壳、攻击测试、产线测试，全部通过才会写出工厂文件。这一条要几分钟；只想先看看板子，用 `nihilo fab --draft`，电路板、图片和价格先出来，产线测试能查出百分之几的装配错误，一分钟内算得完才顺便算，算不完就说要多久：

```bash
nihilo fab
```

```text
...
monitor 0.1.0: 7 scenarios passed, 22 promises kept
attacks   286 survived
          judged by scenario `boot`, 2.5 s long, unless a finding names another
heat      usb.ldo at 61 C inside, with 50 C around the device
test      finds 67 % of 225 assembly mistakes
          a board passes even without buzzer.dfly, drx, dtx, sw, usb.tvs
outside   54.8 x 42.8 x 14.9 mm, and 1.0 mm stand out of the lid, no lower because of oled; link stands 0.3 mm out of its window; oled lies 3.2 mm deep in its window; dled lies 7.6 mm deep in a hole of 2 mm: out of sight from 7 degrees aside
cost      5.73 USD per device at 100 pieces, the work of printing, shipping and taxes not included
          parts 3.70, bare boards 0.33, set-up and stencil 0.34, feeders 0.34, surface joints 0.48, joints by hand 0.17, printed plastic 0.35, screws 0.03

build/fab: 48 files; order.md says how to order, `nihilo deploy` prepares it
```

看结果。这一条生成一个网页，里面有三维的板子和外壳、波形、成本，以及没有人验证过的地方：

```bash
nihilo view
```

## 命令

| 命令 | 做什么 |
|---|---|
| `init` | 新建项目：一台已经能跑的小设备，加一份写给智能体的说明；`--from battery`（锂电池供电、带屏的温湿度计）、`wifi`（联网的灯）从更接近的样子开始 |
| `add` | 从元件库加一个元件，电源和总线按电气类型自动接好 |
| `check` | 静态检查：电压、电流、总线、引脚、尺寸 |
| `sim` | 真实固件跑在仿真电路上，逐条核对要求 |
| `evolve` | 在允许的范围里换元件、换数值，列出没有被别的方案全面胜过的那些 |
| `redteam` | 攻击仿真设备：电源波动、静电、冷热、断电、总线干扰、接错线、开机 49.7 天后时钟归零；对整机则是断线、松脱、卡住关节、按急停 |
| `replay` | 把真机黑匣子的记录放给仿真设备重演，指出从哪一刻、哪个量开始不一样，以及设计里哪个数字最能解释 |
| `faults` | 让每个零件各坏一次，看 `safety` 里的承诺破没破、有没有人被告知 |
| `fab` | 从布局到治具全部做完、全部检查，然后写出工厂文件 |
| `firmware` | 只编译固件，写出镜像和烧录命令：给手上已经有的板子用 |
| `compare` | 把真机串口打印的记录和仿真逐项对比，列出不一致的 |
| `deploy` | 核对工厂文件确实是检查过的那一份，并准备下单说明；下单由人来做 |
| `decompile` | 把一块现有电路板的工厂文件还原成项目 |
| `view` | 给人看的网页 |
| `diff` | 比较一个项目的两个版本：哪些承诺变松、变紧或没了，价格、尺寸、元件、接线、固件各变了什么；`--measured` 再把两边都仿真一遍，对比实测数字 |
| `parts` | 按类别和参数找元件：`nihilo parts "transistor volts>=60V amps>=20A"` |
| `solids` | 把源文件里的支架、连杆、外壳做成 STEP 和 STL |
| `fit` | 从机器人的运行记录（指令和角度）反推关节的刚度、摩擦、惯量、延时，并给出不确定度 |
| `explain` | 查诊断代码、元件和文档 |
| `step` | 让外面的程序按步推进仿真（训练、闭环控制）；`python/nihilo_gym` 用它做成 Gymnasium 环境 |
| `mcp` | 供智能体调用的 MCP 服务 |

每个命令加上 `--json` 就输出一个 JSON 对象。

## 交给智能体

`nihilo init` 会在项目里写一份 `AGENTS.md`，说明怎样从一句话走到工厂文件。智能体可以直接用命令行，也可以通过 MCP：

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

## 现在的范围

- 能仿真的单片机有七种：CH32V003、ESP32-C3（直接启动、串口、USB 串口、单线半双工、SPI、CAN、灯带、定时回调、掉电不丢的设置、引脚中断、PWM、I2C、模拟输入和计时；自己的无线不用，联网可以外接一个刷了 AT 固件的模块）、STM32G031、STM32G431、STM32G474、STM32F405 和 RP2354A（后五种没做的外设见 docs/LIMITS.md）。一台设备里可以有几颗，各跑各的固件；几台设备加上线缆和关节可以组成一台机器，一起检查、仿真、出文件。没有市电。
- 电路板两层、四层或六层，外壳和结构件用 3D 打印。工厂文件按嘉立创（JLCPCB）的规则做；四层和六层的价格是估计，还没有人用我们的文件订过。
- 元件库约 600 个能直接下单的型号，每个写明手册出处和哪一天的价格：电源、电池、电机和驱动、编码器、传感器、逻辑、通信、存储、接插件，加上只在仿真里出现的外部设备（USB 主机、串口终端、台式电源、负载）。常用的整段电路（RS-485、CAN、3.3 V 供电等）也做成了包，一行就能用。缺的可以在项目里自己写，`nihilo explain model` 有说明。
- 不联网：价格和库存是元件包里写明日期的那一天的，下单也不会自动发生。
- 项目就是程序：项目里自带的元件模型是 C 代码，仿真时在你的电脑上编译并运行。别人的项目，看过再跑。

更细的清单在 [docs/STATUS.md](docs/STATUS.md) 和 [docs/LIMITS.md](docs/LIMITS.md)。整个项目要去哪里，写在 [CHARTER.md](CHARTER.md)。

## 仓库里有什么

| 目录 | 内容 |
|---|---|
| `crates/` | 编译器本身，分工见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| `registry/` | 元件包：电气类型、封装、价格、仿真模型、固件驱动 |
| `examples/sentinel/` | 样例设备 |
| `examples/truth/` | 在真芯片上自己测自己的程序、真芯片的回答，以及买哪块板子、怎么测 |
| `examples/wifi-lamp/` | 样例联网设备：服务器通过无线网络开关一盏灯（没有实物验证过） |
| `examples/room-climate/` | 样例联网设备：把室温和湿度用 MQTT 报给服务器（没有实物验证过） |
| `examples/brain/` | 样例主控板：四层，载一块树莓派 CM5，两路 CAN FD、USB、惯性传感器、急停，24 V 供电（没有实物验证过） |
| `examples/lever/` | 样例整机：两块板、一根线、一个关节 |
| `examples/arm-driver/` | 桌面机械臂 SO-101 的控制板：六只总线舵机、急停；开源机器人软件 LeRobot 不用改就能带动它的仿真手臂（没有实物验证过） |
| `examples/joint24/` | 一个 24 V 的机器人关节：无刷电机、磁编码器、CAN FD，四层板（没有实物验证过，工厂文件还没有全部通过） |
| `examples/arm6/` | 六轴机械臂：三个上面那种关节、三只总线舵机、一块集线板；整机仿真与 MuJoCo 比对过，比现实慢几百倍；急停后它会倒下（没有实物验证过） |
| `examples/walker/` | 十个总线舵机的双足：MuJoCo 管身体和地面，舵机、总线、板子和固件在这里跑（没有实物验证过） |
| `docs/` | 语言、架构、工厂规则、物理模型、诊断代码、现状，以及[一个控制器在整条手臂上的表现](docs/CONTROLLER.md) |

```bash
cargo test --workspace
```

ngspice、QEMU、KiCad、gerbv 和 OpenCASCADE 只在测试里当裁判；没有装的话，相应的测试会说明并跳过（`cargo test --workspace -- --show-output` 能看到）。

## 许可证

Nihilo 用 [Apache License 2.0](LICENSE)：谁都可以免费使用、修改、拿去做生意；转发时带上许可证和 [NOTICE](NOTICE)，改过的文件注明改过。作者不提供任何担保。来自别人的部分和它们各自的许可证，逐条写在 NOTICE 里。

你用它做的设备不必因此公开：设备的源文件和工厂文件怎么处理由你决定。固件里会编进 `registry/` 的驱动，它们也是 Apache-2.0，发布固件时附上许可证和 NOTICE。
