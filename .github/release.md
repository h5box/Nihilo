给 AI 智能体用的硬件编译器。一台设备或一台机器写成文本，`nihilo` 把它变成一个行为和成品一样的程序，和一个交给工厂的文件夹。

**没有一块用它做的板子进过工厂。** 什么在真芯片和真电脑上试过、什么只在仿真里对过，写在 README.md 的头一张表里；没有建模的写在 docs/LIMITS.md。下单前请先读。

| 你的电脑 | 下载 |
|---|---|
| Windows（x86-64，在一台 Windows 11 上试过） | `nihilo-x86_64-pc-windows-msvc.zip` |
| Mac（苹果芯片，只在 GitHub 的机器上试过） | `nihilo-aarch64-apple-darwin.tar.gz` |
| Linux（x86-64） | `nihilo-x86_64-unknown-linux-gnu.tar.gz` |
| Linux（ARM） | `nihilo-aarch64-unknown-linux-gnu.tar.gz` |

解开就能用，元件库和文档都在程序里：`nihilo explain` 列出有什么可读。它用 clang 编译固件和仿真程序，要另外装 18 以上的 clang 和 lld，怎么装见 README.md。

```bash
nihilo init monitor --from sentinel
```

```bash
nihilo -C monitor sim
```

程序没有签名。macOS 说“无法验证开发者”时，用 `xattr -d com.apple.quarantine nihilo` 去掉下载的标记。四个压缩包的校验和在 `SHA256SUMS` 里。

---

A hardware compiler for AI agents. A device or a machine is written as text; `nihilo` turns it into a program that behaves like the finished thing, and into the files a factory needs.

**No board made with it has been through a factory yet.** What ran on real chips and computers and what only in a simulation stands in the first table of README.en.md, what is not modelled in docs/LIMITS.md. Read them before you order anything.

Take the archive for your system from the table above (the one for Windows was tried on one computer with Windows 11, the one for macOS only on GitHub's machines) and unpack it: all parts and documents are inside the program, and `nihilo explain` lists what there is to read. Firmware and simulator are compiled with clang and lld, version 18 or later, which you install yourself; README.en.md says how. The program is not signed: if macOS cannot verify its developer, `xattr -d com.apple.quarantine nihilo` takes off the mark of the download. `SHA256SUMS` has the sums of the four archives.
