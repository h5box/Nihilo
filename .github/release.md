**首个预览版。** Nihilo 是面向 AI 智能体的硬件编译器：一份文本源文件，编译为行为与成品一致的仿真程序，以及交付工厂的全部生产资料。[English below](#english)

### 安装

Linux、macOS：

```bash
curl -fsSL https://raw.githubusercontent.com/h5box/nihilo/main/install.sh | sh
```

Windows（PowerShell）：

```powershell
irm https://raw.githubusercontent.com/h5box/nihilo/main/install.ps1 | iex
```

固件与仿真程序由 clang 编译，需要 clang 与 lld 18 或更高版本。Ubuntu：`sudo apt install clang lld`；Windows：`winget install LLVM.LLVM`；macOS：`brew install llvm lld`。

```bash
nihilo init monitor --from sentinel
nihilo -C monitor dev      # 浏览器实时预览，保存即重新编译
nihilo -C monitor sim      # 全部场景，逐条核对验收条件
nihilo -C monitor fab      # 布局布线、检查、生产资料
```

元件库与全部文档随程序分发：`nihilo explain` 列出主题，智能体可直接读取。

### 平台

| 系统 | 压缩包 |
|---|---|
| Windows 10、11，x86-64 | `nihilo-x86_64-pc-windows-msvc.zip` |
| macOS，Apple 芯片 | `nihilo-aarch64-apple-darwin.tar.gz` |
| Linux，x86-64，glibc 2.35 及以上 | `nihilo-x86_64-unknown-linux-gnu.tar.gz` |
| Linux，ARM64，glibc 2.35 及以上 | `nihilo-aarch64-unknown-linux-gnu.tar.gz` |

校验和见 `SHA256SUMS`，安装脚本会自动核对。程序未签名：手动下载后若 macOS 提示无法验证开发者，执行 `xattr -d com.apple.quarantine nihilo`。

### 验证范围

- **尚无电路板实际投产。** 生产资料经自身规则与 KiCad 等程序对照，未经工厂验证。下单前请阅读[现状](https://github.com/h5box/nihilo/blob/main/docs/STATUS.md)，首批建议五片。
- 固件仅在 ESP32-C3 与 RP2040 两款真实芯片上运行过，见[真实芯片对照](https://github.com/h5box/nihilo/blob/main/docs/TRUTH.md)；其余型号只在仿真中验证。
- 未建模的现象见[模型边界](https://github.com/h5box/nihilo/blob/main/docs/LIMITS.md)。急停分析不构成安全证明。

### 兼容性

源文件、元件包、锁文件、固件接口与九个日常命令自本版起保持兼容，细则见[版本承诺](https://github.com/h5box/nihilo/blob/main/docs/PROMISES.md)。

---

### English

**First preview.** Nihilo is a hardware compiler for AI agents: one text source becomes a program that behaves like the finished device, and everything a factory needs to build it.

Linux and macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/h5box/nihilo/main/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/h5box/nihilo/main/install.ps1 | iex
```

Firmware and simulator are compiled with clang and lld, version 18 or later, which you install yourself: `sudo apt install clang lld`, `winget install LLVM.LLVM` or `brew install llvm lld`. Then `nihilo init monitor --from sentinel` and `nihilo -C monitor dev`. All parts and documents are inside the program; `nihilo explain` lists them.

- **No board made with it has been through a factory yet.** Read [Status](https://github.com/h5box/nihilo/blob/main/docs/STATUS.md) before you order anything, and order five pieces first.
- Firmware has run on two real chips, an ESP32-C3 and an RP2040 ([Truth](https://github.com/h5box/nihilo/blob/main/docs/TRUTH.md)); for all others there is only the simulation. What is not modelled stands in [Limits](https://github.com/h5box/nihilo/blob/main/docs/LIMITS.md). The analysis of the emergency stop is no proof of safety.
- Sources, packages, lock files, the interface of firmware and nine commands stay compatible from this version on: [What stays](https://github.com/h5box/nihilo/blob/main/docs/PROMISES.md).

The program is not signed. If macOS cannot verify its developer after a download by hand, `xattr -d com.apple.quarantine nihilo` takes off the mark. `SHA256SUMS` has the sums of the four archives, and the installers compare them.
