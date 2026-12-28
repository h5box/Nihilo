# Nihilo

给 AI 智能体用的硬件编译器。一台设备，或者由几块板、几个电机和几个关节组成的一台机器，全都写成文本：电路、电路板、外壳、连杆、线束、固件，还有它必须做到的事。`nihilo` 把文本变成两样东西：

- **一个能跑的程序**，行为和成品一样。真实固件跑在仿真电路上，电机会转，胳膊会动；每条要求都是一个会失败的测试。
- **一个交给工厂的文件夹**：电路板文件、物料和贴片清单、外壳和结构件、固件、测试治具和检验报告。

没有画图界面。智能体改文本、看诊断、再编译；人看结果，决定要不要花钱下单。

![温湿度监测仪、机器人关节的驱动板、六轴机械臂](docs/pictures/front.jpg)

从左到右：温湿度监测仪、一个机器人关节的驱动板、六轴机械臂。三张图是 `nihilo view` 和 `nihilo motion` 从文本画出来的，不是照片，还没有一件做成实物。

> **In English.** Nihilo turns a text that describes an electronic device or a robot into a program that behaves like the finished thing, with its real firmware running in it, and into the files a factory needs to build it.
> No board made with it has been through a factory yet. How to install it, a walk through it and all commands: [README.en.md](README.en.md).

## 什么是真的，什么只在电脑里

| | |
|---|---|
| 在真芯片上跑过 | ESP32-C3，一块买来的开发板：32 份记录；六次长跑，一共 14.1 小时，固件不全是同一版。还有一块 RP2040 小板（26 日，程序只进它的内存）：67 段短指令，头一次有 51 段和仿真一拍不差，照它的回答改过模型以后 67 段全对；它的驱动（延时、PWM、串口、半双工、SPI、USB 串口）第一次上真芯片就没有错一个字节。机械臂控制板的固件在上面回答了 27 个问题，和仿真一个字节不差。真芯片也查出过一个仿真里全对、实际却丢数据的驱动，见 [docs/TRUTH.md](docs/TRUTH.md) |
| 在真电脑上跑过 | Linux（x86-64），和一台 Windows 11：试了 13 步，包括一次完整的 `fab`、实时运行、带空格和中文的文件夹名，写出的 201 个文件和 Linux 上一个字节不差（那时有 3 份报告的最后几位数字不同，原因后来去掉了）。这 13 步里没有带 Arm 芯片（STM32、RP2350）的设备。在 GitHub 的机器上，八台示例在 Windows、macOS（ARM）和两种 Linux（x86-64、ARM）上各跑了一遍，带 Arm 芯片的板子和六轴臂都在内：668 个文件，四种系统一个字节不差。macOS 只在 GitHub 的机器上跑过 |
| 和别人的东西对过 | 电路对 ngspice，指令对 QEMU，电路板对 KiCad，三维零件对 OpenCASCADE，手臂对 MuJoCo，还有别人公布的实测。ODrive、moteus、KRC 三家电机控制器公开发布的固件，还有雅特力给 AT32M412 写的电机程序，一个字不改就能让仿真里的电机转起来；机器人软件 LeRobot 一个字不改就能带动仿真手臂 |
| **还没有过** | **没有一块我们自己的板子进过工厂。** CH32V003、RP2354A、四种 STM32 和两种 AT32 的固件没有在真芯片上跑过；电机、手臂和整机只在仿真里动过 |

没有建模的写在 [docs/LIMITS.md](docs/LIMITS.md)，估计的数字写在 [docs/ESTIMATES.md](docs/ESTIMATES.md)，试过什么、没试过什么写在 [docs/STATUS.md](docs/STATUS.md)。下单前请先读。

## 装

固件和仿真程序都用 clang 编译，先装 18 以上的 clang 和 lld：

| 系统 | 命令 |
|---|---|
| Ubuntu 24.04 | `sudo apt install clang lld` |
| Windows 10、11 | `winget install LLVM.LLVM` |
| macOS | `brew install llvm lld`；Xcode 自带的 clang 编不了单片机的固件 |

装在别处的，用环境变量 `NIHILO_CLANG` 指过去。

再装 `nihilo` 本身。[发行页](../../releases)上有对应系统的压缩包时，下载、解开就能用。没有就把这个仓库克隆下来，在它的目录里自己编译。需要 Rust 1.89 以上，在 Windows 上还要 Visual Studio 生成工具里的 C++ 部分，Rust 的安装程序会带你装：

```bash
cargo install --locked --path crates/nihilo
```

编译要几分钟。`nihilo` 是一个单独的程序，元件库和文档都在里面。

## 走一遍

照着一台现成的样例建一个项目。它是 USB-C 供电的温湿度监测仪，带屏幕、蜂鸣器、按键和串口：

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

真实固件跑在仿真电路上，逐条核对要求。第一次要先编译仿真程序，等半分钟：

```bash
nihilo sim
```

```text
boot         passed   2.5 s simulated, 18 times real time
  ok    expect volts V3V3 3.2V..3.4V from 400ms  3.301V
  ok    expect term "monitor 0.1.0" by 1s        at 169.983ms
  ok    expect term "T=23.0" by 2s               at 259.111ms
  ok    expect lit oled 200..                    1066 pixels
  ok    expect term never "ERR"                  not received
  ok    expect frequency tone ..1Hz              0Hz
too-hot      passed   5 s simulated, 5.4 times real time
  ok    expect term "ALARM" by 2.8s          at 2.231607s
  ok    expect term "MUTED" by 3.8s          at 3.521268s
  ...
```

边改边看用这一条。它打印一个本机地址，用浏览器打开；以后每存一次盘，它就检查、编译、从刚才的状态接着跑，网页不用刷新，调过的温度、按过的开关都还在。写错了，上一个能用的版本接着跑，毛病直接写在画面上：

```bash
nihilo dev
```

外面的程序走同一个地址，比如给机器人当“脑子”的那个，见 [docs/DEV.md](docs/DEV.md)。只认串口的程序（比如 LeRobot）用 `nihilo dev --ports`，仿真的串口就成了这台电脑上的端口。它不下判断，判断的是 `sim` 和下面的 `fab`。

布局布线、外壳、攻击测试、产线测试，全部通过才会写出工厂文件；没有场景能看出结果的攻击，记作 `not judged`（未判定），不算失败。小板子要几分钟，机器人的板子要几个小时：

```bash
nihilo fab
```

```text
...
monitor 0.1.0: 8 scenarios passed, 25 promises kept
attacks   303 survived, 2 not judged
          judged by scenario `boot`, 2.5 s long, unless a finding names another
          ...
heat      usb.ldo at 62 C inside, with 50 C around the device
test      finds 81 % of 220 assembly mistakes in 91 s, with 8 contacts and 2 plugs
          94 % of the 190 that an instrument can show; only looking finds 26
          a board passes even without buzzer.dfly, drx, dtx, usb.tvs
outside   54.8 x 42.8 x 14.9 mm, and 1.0 mm stand out of the lid, no lower because of oled; ...
weight    21 to 50 g
cost      5.73 USD per device at 100 pieces, the work of printing, shipping and taxes not included
          parts 3.70, bare boards 0.33, set-up and stencil 0.34, feeders 0.34, surface joints 0.48, joints by hand 0.17, printed plastic 0.35, screws 0.03

build/fab: 48 files; order.md says how to order, `nihilo deploy` prepares it
```

只想先看看，用 `nihilo fab --draft`。小板子不到一分钟就有电路板的图、尺寸和价格；接着算产线测试能查出多少装配错误；估计要一分钟以上时不算，那要等 `nihilo fab`。

看结果。这一条生成一个网页 `build/view.html`，里面有三维的板子和外壳、波形、成本，以及没有人验证过的地方：

```bash
nihilo view
```

想从别的样子开始：不带 `--from` 是一盏会闪的灯，`battery` 是锂电池供电、带屏的温湿度计（仿真全过，但 `fab` 现在还不给它工厂文件：有人在电池座上接了 9 V 或 12 V，稳压芯片会烧掉），`wifi` 是联网的灯（`check` 会提醒：无线模块的厂家不再推荐新设计用它），`lever` 是两块板、一根线、一个关节的小机器。

## 命令

| 命令 | 做什么 |
|---|---|
| `init` | 新建项目：一台已经能跑的小设备，加一份写给智能体的说明 |
| `parts` | 按能力找元件：`nihilo parts "transistor volts>=60V amps>=20A"` |
| `add` | 从元件库加一个元件，电源和总线按电气类型自动接好 |
| `check` | 静态检查：电压、电流、总线、引脚、尺寸，还有按下急停以后有没有什么还可能带电 |
| `sim` | 真实固件跑在仿真电路上，逐条核对要求；`--live` 按真实时间跑，串口能接别的程序 |
| `dev` | 边改边跑：存一次盘，就检查、编译、从刚才的状态接着跑；网页和外面的程序看着、操作着同一台设备 |
| `small` | 把一块仿真过的板子自动变成跑得快的小模型：固件不动，只把电路算粗；每个情景完整地、用小模型各跑一遍，列出哪里不一样 |
| `evolve` | 在允许的范围里换元件、换数值，列出没有被别的方案全面胜过的那些 |
| `redteam` | 攻击仿真设备：电源波动、静电、冷热、断电、总线干扰、接错线、开机 49.7 天后时钟归零；对整机还有断线、松脱、卡住关节、按急停 |
| `faults` | 让每个零件各坏一次，看 `safety` 里的承诺破没破、有没有人被告知 |
| `firmware` | 只编译固件，写出镜像和烧录命令：给手上已经有的板子用 |
| `fab` | 从布局到治具全部做完、全部检查，然后写出工厂文件 |
| `deploy` | 核对工厂文件确实是检查过的那一份，并准备下单说明；下单由人来做 |
| `view` | 给人看的网页；`view --page` 是能上手玩的那种：设备跑的是真固件和自动化简的电路，机器的关节能拉能摆，按钮、插头、旋钮、屏幕、灯和声音都从源文件里认出来；一个文件，不联网，手机也能开 |
| `diff` | 比较一个项目的两个版本：承诺、价格、尺寸、元件、接线、固件各变了什么；`--measured` 再把两边都仿真一遍，对比实测数字 |
| `solids` | 把支架、连杆、外壳做成 STEP 和 STL |
| `motion` | 算出每个关节要扛多大的力，并把机器写成 MuJoCo 和 URDF 文件 |
| `step` | 让外面的程序按步推进仿真，训练和闭环控制用；`python/nihilo_gym` 用它做成 Gymnasium 环境 |
| `fit` | 从机器人的运行记录反推关节的刚度、摩擦、惯量、延时，并给出不确定度 |
| `compare` | 把真设备在串口上说的话和仿真逐行对比，列出不一致的 |
| `replay` | 把真机“黑匣子”的记录放给仿真设备重演，指出从哪一刻、哪个量开始不一样，以及设计里哪个数字最能解释 |
| `decompile` | 把一块现有电路板的工厂文件还原成项目 |
| `import` | 用 KiCad 的符号和封装、SPICE 的 `.model` 起一个新元件包，并说出还缺什么 |
| `explain` | 查诊断代码、元件、语言里的词、固件头文件、命令和文档 |
| `mcp` | 供智能体调用的 MCP 服务 |

每个命令加上 `--help` 说明用法，加上 `--json` 就输出一个 JSON 对象。

## 交给智能体

`nihilo init` 会在项目里写一份 `AGENTS.md`，说明怎样从一句话走到工厂文件。智能体可以直接用命令行，也可以通过 MCP，除了 `step`，每个命令都是一个工具：

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

先读 `nihilo explain workflow`，再读 `nihilo explain language`；库里没有的元件要自己写，先读 `nihilo explain packages`。

## 机器人和整机的例子

没有一台做成过实物。急停按下以后，没有东西托住手臂：六轴的那台由继电器把电机变成刹车，慢慢沉下来；桌面的那台会倒下来。

| | 是什么 | 做到哪一步 |
|---|---|---|
| [arm-driver](examples/arm-driver) | 桌面机械臂 SO-101 的控制板：六只总线舵机，USB 接电脑，急停不靠固件 | 27 日整套 `fab` 跑完，工厂文件齐了：576 次攻击扛住 572 次，另 4 次没有情景能判。急停有两路，各有自己的触点、驱动和开关管：单个零件的 596 种坏法，没有一种让急停失灵，其中 153 种没有情景看得出来，2 种没试成。出厂测试查得出 56 % 的装配错误。急停按钮要两组常闭触点，四根线 |
| [joint24](examples/joint24) | 24 V 的关节：无刷电机、磁编码器、CAN FD，持续 10 A，四层板 | `check`、`sim` 全过。没有供电或不许动的时候，两只继电器把电机的三根线接在一起，关节就慢慢沉下来，不会自由落下。277 种攻击里 240 种毫无影响，34 种过后恢复工作，3 种判不了，没有一种造成损坏。加继电器以前的那一版写出过工厂文件；加上以后 `fab` 拒过一次：三处是仿真算错（比如触点断开时没有电弧，算出 1100 伏），一处是板子的真毛病（三根信号线电平偏低），都已经改好，但改好以后还没有从头跑完。先不要下单。做好的板子由 `test.py` 测，好的全都放过，888 种装配错误查得出 56 %；它从不让电机转，也不碰急停：电机、总线和急停，每块板都要人亲手试 |
| [arm6](examples/arm6) | 六轴机械臂：三个上面那种关节、三只舵机、一块集线板 | `check` 通过，`sim` 跑的是整条手臂：四块板和固件、电机、连杆、线。按下急停后，底座 0.1 秒内停住，手臂慢慢沉下来，手碰到桌面时每秒 0.25 到 0.6 米；没有继电器时是每秒 4 米。底座、大臂、小臂按下以后会不会还有电，`check` 现在说它判断不了（J024）；手腕可能还会推一会儿。集线板的 `fab` 没有跑完过 |
| [brain](examples/brain) | 主控板：载一块树莓派 CM5，两路 CAN FD、USB、惯性传感器、急停，24 V 供电 | `check`、`sim` 全过，CM5 本身只是由仿真扮演。355 种攻击里没有一种打坏零件，30 种判不了：姿态传感器的读数没有场景在看。每个零件各坏一次，有一种会让急停失灵：急停插座的两只脚碰在一起。整包还没有跑完过，先不要下单 |
| [walker](examples/walker) | 十个总线舵机的双足：MuJoCo 管身体和地面，舵机、总线、板子和固件在这里跑 | 仿真里 8 秒走 0.42 米，没有摔倒。没有可以照着做的文件 |
| [duck](examples/duck) | 会走路的鸭子：十四只总线舵机，公开项目 Open Duck Mini v2 的打印骨架，自己的主板和 49 件打印外壳 | `check` 通过：零件都装得到位，每个关节单独转遍全程互不相碰。穿着外壳、由自己的主板带着，仿真里走了一分钟，5.6 米，还能原地转圈，没有摔倒。站着松开关节它会嘴朝下倒，要先让它自己躺下。主板的整套 `fab` 27 日跑完，工厂文件齐了，可以下单：674 次攻击，没有一次弄坏不该坏的东西，其中 61 次没有情景能判；出厂测试查得出多少装配错误还在算。外壳没有打印过，也没有人照着装过一只 |
| [busbars](examples/busbars) | 套在一起的机器：六十只母线测温模块分三排，接在一根 60 米的线上，柜门上一块显示板轮流读它们 | `check` 把 62 块板当一台机器查，全过。跑过仿真的只有同样接法的四块模块；六十块一起还没有跑过 |
| [blower](examples/blower) | 手持小风机：2306 无刷电机带一只 52 毫米的风轮，电机背后一块圆板不用传感器就让它转；手柄里一块板管三节电池、USB-C 充电、按键和五盏灯 | 两块板都布通了，`check` 把整机当一台机器查，全过。整机里跑过的只有一个场景：按一下按键，0.6 秒后风轮到约 8000 转。手柄板的 53 个场景全部通过（充电、短路、断线、电芯接反、电机板上一只管子坏了一半）；电机板的还没有全部跑完。两块板的整套 `fab` 都没有跑过，先不要下单。风有多大没有人量过 |

一套控制程序在整条手臂上表现如何，见 [docs/CONTROLLER.md](docs/CONTROLLER.md)。

## 能做什么，不能做什么

- 单片机十一种：CH32V003、ESP32-C3、STM32G031、STM32G431、STM32G474、STM32F103、STM32F405、AT32M412、AT32M416、RP2040、RP2354A。一台设备里可以有几颗，各跑各的固件。ESP32-C3 自己的无线不用，联网靠外接一个自带固件的模块。不做市电。
- 电路板两层、四层或六层；外壳和结构件 3D 打印或机加工。工厂文件按嘉立创（JLCPCB）的规则做；四层和六层的价格是估计，还没有人用这些文件订过。
- 元件库有 971 个能直接下单的型号，每个写明手册出处和哪一天的价格：电源、电池、电机、舵机、减速器、驱动、编码器、传感器、逻辑、通信、存储、接插件；还有只在仿真里出现的 USB 主机、串口终端、路由器、负载。常用的整段电路（RS-485、CAN、3.3 V 供电等）一行就能用。缺的可以在项目里自己写，先读 `nihilo explain packages`，仿真模型怎么写见 `nihilo explain model`。
- 急停：Nihilo 会找按下以后还有没有办法让什么东西继续带电；找不到，就只说没有找到。这不能代替懂安全的人。会动的机器第一次通电，人离远一点，手放在电源开关上。
- 整机仿真比现实慢：六轴机械臂的一秒，一个核大约要算 100 秒，一个关节 15 秒，一块舵机控制板 2 秒。
- 不联网：价格和库存是元件包里写明日期的那一天的，下单也不会自动发生。
- 项目就是程序：项目里自带的元件模型是 C 代码，仿真时在你的电脑上编译并运行。别人的项目，看过再跑。

整个项目要去哪里，写在 [CHARTER.md](CHARTER.md)。

## 仓库里有什么

| 目录 | 内容 |
|---|---|
| `crates/` | 编译器本身，分工见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| `registry/` | 元件包：电气类型、封装、价格、仿真模型、固件驱动 |
| `examples/` | 上面的机器；`sentinel`（上面走一遍的那台）、`wifi-lamp`（服务器开关的灯）和 `room-climate`（用 MQTT 报室温）、`lever`（两块板、一个关节）、`gripper`（一个舵机的夹爪）、`arm`（三个舵机的小臂）、`two-legs`（四个舵机、两条腿走路，`--from walker`）；`blocks`（用现成的整段电路拼成的小设备）；`truth`（在真芯片上自己测自己的程序，和真芯片的回答）；[`blind`](examples/blind)（没见过 Nihilo 的智能体照一段话做出来、再由别的智能体判过的设备） |
| `python/` | 给训练用的 Python 接口 |
| `docs/` | [语言](docs/LANGUAGE.md)、[元件包](docs/PACKAGES.md)、架构、[工厂规则](docs/FAB.md)、[物理模型](docs/PHYSICS.md)、[诊断代码](docs/DIAGNOSTICS.md)、现状、没有建模的、估计的数字、真芯片的测量（英文） |

只想用 Nihilo 的人不用跑测试。改代码的人：

```bash
cargo test --workspace
```

四核电脑上编译约八分钟，测试要几个小时；平时用 `-p` 和 `--test` 只跑有关的那一个。ngspice、QEMU、KiCad、MuJoCo、gerbv 和 OpenCASCADE 只在测试里当裁判，`tools/setup.sh` 在 Ubuntu 上装好它们；没有装的，相应的测试会说明并跳过（加上 `-- --show-output` 能看到）。

## 许可证

Nihilo 用 [Apache License 2.0](LICENSE)：谁都可以免费使用、修改、拿去做生意；转发时带上许可证和 [NOTICE](NOTICE)，改过的文件注明改过。作者不提供任何担保。来自别人的部分和它们各自的许可证，逐条写在 NOTICE 里。

你用它做的设备不必因此公开：设备的源文件和工厂文件怎么处理由你决定。固件里会编进 `registry/` 的驱动，它们也是 Apache-2.0，发布固件时附上许可证和 NOTICE。
