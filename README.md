<p align="center"><img src="docs/pictures/hero.webp" width="100%" alt="nihilo：面向 AI 智能体的硬件编译器。画面是一台双足机器人在仿真中行走，外壳透明，旁边是髋、膝、踝的关节角"></p>

<h3 align="center">面向 AI 智能体的硬件编译器</h3>

<p align="center">
  电路、PCB、结构件、固件与验收条件，写在同一份文本源里。<br>
  编译得到一台可执行的仿真设备，和一套完整的生产资料。
</p>

<p align="center">
  <a href="https://github.com/h5box/nihilo/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/h5box/nihilo/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="LICENSE"><img alt="Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-ee8423"></a>
  <img alt="Linux, macOS, Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-22272e">
  <img alt="Rust 1.89" src="https://img.shields.io/badge/Rust-1.89%2B-5b8db8">
</p>

<p align="center">
  <a href="#快速开始"><b>快速开始</b></a> ·
  <a href="docs/LANGUAGE.md">语言</a> ·
  <a href="examples/README.md">参考设计</a> ·
  <a href="docs/ARCHITECTURE.md">架构</a> ·
  <a href="#文档">文档</a> ·
  <a href="README.en.md">English</a>
</p>

## 概览

<img src="docs/pictures/flow.webp" width="100%" alt="左：源文件 hw/main.nhl；中：nihilo sim，I²C 总线波形和逐条通过的验收条件；右：nihilo fab，四层电路板的铜皮">

```text
hw/main.nhl ─┐             ┌─► check                    static rules, in milliseconds
fw/*.c      ─┼─► netlist ──┼─► sim · redteam · faults   real firmware on the solved circuit
registry/   ─┘             ├─► fab                      Gerber, BOM, STEP, STL, firmware, test jig
                           ├─► motion                   MJCF, URDF
                           └─► dev · step · mcp         browser, controllers, agents
```

## 核心能力

| 特性 | 说明 |
|---|---|
| **固件在环** | 未经修改的 C 固件，运行在逐元件求解的电路上。支持 11 种 MCU，可多机联合仿真 |
| **可执行规格** | 需求写成 `expect`，与源码一起版本化；每一条都是会失败的测试 |
| **静态检查** | 电平、电流、引脚复用、总线冲突、急停通路，毫秒级给出诊断码、位置与修改建议 |
| **故障注入** | 电源跌落、静电、高低温、断电、误接线、单元件失效，自动遍历并给出判定 |
| **物理后端** | 自研布局布线、DRC、热与压降分析，外壳与测试治具直接输出 STEP / STL |
| **机器人** | 无刷电机、总线舵机、连杆与线束整机仿真；对接 MuJoCo、LeRobot、Gymnasium |
| **确定性构建** | 相同输入产生逐字节相同的输出，与线程数无关 |
| **零 EDA 依赖** | 运行时只需要 clang。ngspice、QEMU、KiCad、MuJoCo、OpenCASCADE 仅在测试中用作对照 |

## 参考设计

<table>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/duck"><img src="docs/pictures/examples/duck.webp" alt="duck"></a><br><a href="examples/duck"><code>duck</code></a><br><sub>双足机器人 · 14 自由度 · 总线舵机</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/arm6"><img src="docs/pictures/examples/arm.webp" alt="arm6"></a><br><a href="examples/arm6"><code>arm6</code></a><br><sub>六轴机械臂 · CAN FD · 四块控制板</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blower"><img src="docs/pictures/examples/blower.webp" alt="blower"></a><br><a href="examples/blower"><code>blower</code></a><br><sub>无刷手持风机 · 无感驱动 · 3S 锂电</sub></td>
</tr>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/blind/gripper-board"><img src="docs/pictures/examples/gripper.webp" alt="gripper-board"></a><br><a href="examples/blind/gripper-board"><code>gripper-board</code></a><br><sub>夹爪控制器 · 双总线舵机</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/turtle-car"><img src="docs/pictures/examples/car.webp" alt="turtle-car"></a><br><a href="examples/blind/turtle-car"><code>turtle-car</code></a><br><sub>差速小车底盘 · STM32G4 · USB-C</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/busbar-thermometer"><img src="docs/pictures/examples/thermo.webp" alt="busbar-thermometer"></a><br><a href="examples/blind/busbar-thermometer"><code>busbar-thermometer</code></a><br><sub>母线测温节点 · CH32V003 · Modbus RTU</sub></td>
</tr>
<tr>
<td width="33%" align="center" valign="top"><a href="examples/sentinel"><img src="docs/pictures/examples/sentinel.webp" alt="sentinel"></a><br><a href="examples/sentinel"><code>sentinel</code></a><br><sub>温湿度监测 · CH32V003 · OLED</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/window-reminder"><img src="docs/pictures/examples/reminder.webp" alt="window-reminder"></a><br><a href="examples/blind/window-reminder"><code>window-reminder</code></a><br><sub>CO₂ 监测 · STM32G0 · 温湿度 · OLED</sub></td>
<td width="33%" align="center" valign="top"><a href="examples/blind/light-bar"><img src="docs/pictures/examples/lightbar.webp" alt="light-bar"></a><br><a href="examples/blind/light-bar"><code>light-bar</code></a><br><sub>USB 灯条 · ESP32-C3 · 12 × WS2812B</sub></td>
</tr>
</table>

<p align="center"><sub>以上均为 Nihilo 由源文件直接渲染，尚未制成实物。<a href="examples/README.md">各设计的验证状态 →</a></sub></p>

## 快速开始

安装 clang 和 lld，从[发行页](../../releases)下载对应平台的压缩包，把其中的 `nihilo` 放进 `PATH` 中的目录。各平台命令与自行编译的方法见下方“安装”。

以 `sentinel` 为模板新建工程：

```bash
nihilo init monitor --from sentinel
cd monitor
nihilo dev     # 浏览器实时预览，保存即重新编译
nihilo sim     # 运行全部场景，逐条核对验收条件
nihilo fab     # 全部检查通过后，输出生产资料到 build/fab
```

```text
$ nihilo sim boot
boot         passed   2.5 s simulated, 23 times real time
  ok    expect volts V3V3 3.2V..3.4V from 400ms  3.301V
  ok    expect term "sentinel 0.1.0" by 1s       at 170.07ms
  ok    expect term "T=23.0" by 2s               at 260.112ms
  ok    expect lit oled 200..                    1084 pixels
  ok    expect term never "ERR"                  not received
  firmware  9016 of 16384 bytes flash, 728 of 2048 bytes RAM (448 of them stack)
```

把传感器误接到 5 V，编译器会指出它抬高了总线电平，超出屏幕的耐压：

```text
error[C009]: these cannot share the bus bus: env.SDA needs 3.5V for a high level, oled.SDA survives 3.6V
  --> hw/main.nhl:47:9
    |
 47 |     mcu.i2c(bus) -- env.i2c
    |         ^^^
  help: supply them alike, or give one of them a bus of its own
```

<details>
<summary><b>安装</b></summary>

固件和仿真程序都用 clang 编译，先装 18 以上的 clang 和 lld：

| 系统 | 命令 |
|---|---|
| Ubuntu 24.04 | `sudo apt install clang lld` |
| Windows 10、11 | `winget install LLVM.LLVM` |
| macOS | `brew install llvm lld`；Xcode 自带的 clang 不支持单片机目标 |

安装在其他位置时，用环境变量 `NIHILO_CLANG` 指定。

`nihilo` 可从[发行页](../../releases)下载对应平台的压缩包（如有），解压后只需其中的 `nihilo` 一个文件，把它放进 `PATH` 中的目录，Linux 和 macOS 上例如 `sudo install nihilo /usr/local/bin/`。压缩包里没有 `docs/` 和 `examples/`，本页指向它们的链接打不开，文档用 `nihilo explain` 查看。也可克隆本仓库自行编译，需要 Rust 1.89 或更高版本，Windows 上另需 Visual Studio 生成工具的 C++ 组件：

```bash
cargo install --locked --path crates/nihilo
```

编译需要几分钟。产物是单个可执行文件，内含元件库与全部文档。

</details>

<details>
<summary><b>完整示例</b></summary>

以 `sentinel` 为模板新建工程：USB-C 供电的温湿度监测仪，带 OLED、蜂鸣器、按键与串口。

```bash
nihilo init monitor --from sentinel
```

```bash
cd monitor
```

静态检查，耗时几十毫秒：

```bash
nihilo check
```

运行仿真并核对验收条件。首次运行需先编译仿真程序，约半分钟：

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

实时预览。命令打印一个本机地址，在浏览器中打开；此后每次保存都会触发检查、编译与热重载，并保留当前状态（温度设定、开关位置等）。编译失败时，上一个可用版本继续运行，诊断信息直接显示在页面上：

```bash
nihilo dev
```

外部控制器使用同一地址接入，见 [docs/DEV.md](docs/DEV.md)。仅支持串口的程序（如 LeRobot）可用 `nihilo dev --ports`，将仿真串口映射为本机端口。`dev` 不做判定，判定由 `sim` 与 `fab` 完成。

布局布线、外壳、攻击测试与产线测试规划。全部通过后才会写出生产资料；没有场景可以判定结果的攻击记为 `not judged`，不计为失败。小型电路板需要几分钟，机器人控制板需要数小时：

```bash
nihilo fab
```

```text
...
monitor 0.1.0: 9 scenarios passed, 32 promises kept
attacks   303 survived, 2 not judged
          judged by scenario `boot`, 2.5 s long, unless a finding names another
          ...
heat      usb.ldo at 62 C inside, with 50 C around the device
test      finds 81 % of 220 assembly mistakes in 92 s, with 9 contacts and 2 plugs
          94 % of the 190 that an instrument can show; only looking finds 26
          a board passes even without buzzer.dfly, drx, dtx, usb.tvs
outside   54.8 x 42.8 x 14.9 mm, and 1.0 mm stand out of the lid, no lower because of oled; ...
weight    21 to 50 g
cost      5.73 USD per device at 100 pieces, the work of printing, shipping and taxes not included
          parts 3.70, bare boards 0.33, set-up and stencil 0.34, feeders 0.34, surface joints 0.48, joints by hand 0.17, printed plastic 0.35, screws 0.03

build/fab: 49 files; order.md says how to order, `nihilo deploy` prepares it
```

需要快速预估时使用 `nihilo fab --draft`：小型电路板不到一分钟即可得到版图、尺寸与成本；产线测试覆盖率预计超过一分钟时略过，由完整的 `nihilo fab` 给出。

生成结果报告 `build/view.html`，包含三维视图、波形、成本，以及尚未验证的项目：

```bash
nihilo view
```

其他模板：不带 `--from` 为 LED 闪烁最小工程；`battery` 为锂电池供电的温湿度计（仿真全部通过，但 `fab` 目前拒绝输出：电池座误接 9 V 或 12 V 时稳压芯片会损坏）；`wifi` 为联网灯；`lever` 为两块板、一条线缆、一个关节的最小机器。

</details>

<details>
<summary><b>命令参考</b></summary>

**日常使用**，从预览版起保持稳定（[版本承诺](docs/PROMISES.md)）：

| 命令 | 说明 |
|---|---|
| `init` | 新建工程：可直接运行的最小设备，附智能体说明 `AGENTS.md` |
| `add` | 添加元件，并按电气类型自动连接电源与总线 |
| `update` | 接受新版本元件包并更新 `nihilo.lock`；`--show` 仅列出差异 |
| `dev` | 实时预览：保存即检查、编译并保留状态热重载；浏览器与外部程序共享同一台设备 |
| `check` | 静态检查：电压、电流、总线、引脚、尺寸，以及急停后是否仍可能带电 |
| `sim` | 在仿真电路上运行真实固件，逐条核对验收条件；`--live` 以实时速度运行并开放串口 |
| `view` | 生成结果报告；`view --page` 生成可交互的单文件网页，设备运行真实固件与简化电路，可离线使用，支持手机 |
| `fab` | 完成布局至治具的全部步骤与检查，输出生产资料 |
| `deploy` | 校验生产资料与已验证版本一致，并准备订单说明；下单由人工完成 |
| `explain` | 查询诊断码、元件、语言关键字、固件头文件、命令与文档 |

**其他**，用法仍可能调整：

| 命令 | 说明 |
|---|---|
| `parts` | 按参数检索元件：`nihilo parts "transistor volts>=60V amps>=20A"` |
| `small` | 自动生成电路板的快速模型：固件不变，仅简化电路；逐场景对比完整模型并列出差异 |
| `evolve` | 在允许范围内搜索元件与参数，输出帕累托前沿 |
| `redteam` | 攻击测试：电源、静电、温度、断电、总线干扰、误接线、49.7 天计时回绕；整机另含断线、松脱、关节卡滞与急停 |
| `faults` | 单点失效分析：逐个元件注入故障，检查 `safety` 约束是否被破坏、是否有告警 |
| `firmware` | 仅编译固件，输出镜像与烧录命令，用于已有的电路板 |
| `diff` | 比较工程的两个版本：验收条件、成本、尺寸、元件、连接、固件；`--measured` 另对比仿真实测值 |
| `solids` | 将支架、连杆与外壳输出为 STEP 和 STL |
| `motion` | 计算各关节载荷，并输出 MJCF 与 URDF |
| `step` | 单步推进仿真，用于训练与闭环控制；`python/nihilo_gym` 据此提供 Gymnasium 环境 |
| `fit` | 由运行记录辨识关节的刚度、摩擦、惯量与延时，并给出不确定度 |
| `compare` | 逐行对比真实设备与仿真的串口输出 |
| `replay` | 在仿真中重放真实设备的运行记录，定位首个偏差的时刻与变量，以及最能解释偏差的设计参数 |
| `decompile` | 将现有电路板的生产资料还原为工程 |
| `import` | 由 KiCad 符号与封装、SPICE `.model` 建立元件包，并列出缺失信息 |
| `mcp` | MCP 服务器，供智能体调用 |

`--help` 查看用法，`--json` 输出单个 JSON 对象。

</details>

<details>
<summary><b>规格与限制</b></summary>

- **MCU**：CH32V003、ESP32-C3、STM32G031、STM32G431、STM32G474、STM32F103、STM32F405、AT32M412、AT32M416、RP2040、RP2354A。单台设备可含多颗，各自运行固件。ESP32-C3 的片上无线未建模，联网使用自带固件的外接模块
- **电路板**：2 / 4 / 6 层，生产资料遵循嘉立创（JLCPCB）规则；4、6 层价格为估算，尚无实际订单
- **结构件**：3D 打印或机加工，输出 STEP / STL
- **元件库**：1594 个可直接订购的型号，均注明数据手册出处与价格日期；另有仅用于仿真的 USB 主机、串口终端、路由器与负载，以及 RS-485、CAN、3.3 V 电源等可复用电路模块。扩展方法见 `nihilo explain packages` 与 `nihilo explain model`
- **仿真速度**：小型设备快于实时。整机仿真 1 秒的单核耗时：六轴机械臂约 100 秒，单关节 15 秒，舵机控制板 2 秒
- **急停分析**：搜索急停后仍可能带电的路径。未找到路径不构成安全证明，不能替代功能安全工程师。首次上电时人员应远离，并可随时切断电源
- **网络**：离线运行。价格与库存以元件包标注日期为准，不会自动下单
- **代码执行**：工程内的元件模型为 C 代码，仿真时在本机编译并执行。运行他人的工程前请先审阅
- **不支持**：市电输入

项目目标见 [CHARTER.md](CHARTER.md)。

</details>

<details>
<summary><b>仓库结构与测试</b></summary>

| 目录 | 内容 |
|---|---|
| `crates/` | 编译器源码，结构见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| `registry/` | 元件包：电气类型、封装、价格、仿真模型、固件驱动 |
| `examples/` | [参考设计](examples/README.md)；另有入门工程 `sentinel`、`wifi-lamp`、`room-climate`（MQTT）、`lever`、`gripper`、`arm`、`two-legs`（`--from walker`），夹爪臂取杯子 [`fetch`](examples/fetch)，LeRobot 驱动的 [`so101`](examples/so101)，电路模块示例 `blocks`，真实芯片测量程序 `truth`，以及由需求文字生成的 [`blind`](examples/blind) |
| `python/` | 训练接口 |
| `docs/` | [语言](docs/LANGUAGE.md)、[元件包](docs/PACKAGES.md)、架构、[工厂规则](docs/FAB.md)、[物理模型](docs/PHYSICS.md)、[诊断代码](docs/DIAGNOSTICS.md)、现状、模型边界、估算值、真实芯片测量（英文） |

使用 Nihilo 无需运行测试。参与开发时：

```bash
cargo test --workspace
```

四核机器上编译约八分钟，全部测试需数小时；日常开发用 `-p` 与 `--test` 运行相关部分。ngspice、QEMU、KiCad、MuJoCo、gerbv 与 OpenCASCADE 仅在测试中用作对照，可由 `tools/setup.sh` 在 Ubuntu 上安装；缺失时相应测试会说明并跳过（`-- --show-output` 可见）。

</details>

## 智能体接入

命令行支持 `--json` 输出，并内置 MCP 服务器：

```json
{ "mcpServers": { "nihilo": { "command": "nihilo", "args": ["mcp"] } } }
```

`nihilo init` 会在工程中生成 `AGENTS.md`，描述从需求到生产资料的完整流程。建议智能体先读取 `nihilo explain workflow`、`nihilo explain example`（一个可照抄的完整器件）与 `nihilo explain language`；扩展元件库见 `nihilo explain packages`。

## 文档

| 文档 | 内容 |
|---|---|
| [参考设计](examples/README.md) | 各设计的规格与验证状态；[由一段需求文字生成的九台设备](examples/blind) |
| [语言](docs/LANGUAGE.md) · [元件包](docs/PACKAGES.md) · [诊断代码](docs/DIAGNOSTICS.md) | 语法、元件包规范、全部诊断码 |
| [实时预览](docs/DEV.md) · [单步接口](docs/STEP.md) · [控制器](docs/CONTROLLER.md) | 浏览器界面、外部控制器、真实设备、训练环境 |
| [工厂规则](docs/FAB.md) · [物理模型](docs/PHYSICS.md) · [架构](docs/ARCHITECTURE.md) | 设计规则、热与电的计算方法、内部结构 |
| [现状](docs/STATUS.md) · [模型边界](docs/LIMITS.md) · [真实芯片对照](docs/TRUTH.md) · [版本承诺](docs/PROMISES.md) | 已验证与未验证的范围。**下单或上电前请先阅读** |
| [愿景](CHARTER.md) | 项目目标 |

## 许可证

[Apache License 2.0](LICENSE)。可自由使用、修改与商用；再分发时需附带许可证与 [NOTICE](NOTICE)，并标注修改过的文件。不提供任何担保。第三方内容及其许可证列于 NOTICE。

使用 Nihilo 制作的设备归您所有，没有义务公开其源文件或生产资料。固件会包含 `registry/` 中的驱动（Apache-2.0），发布固件时请附带许可证与 NOTICE。
