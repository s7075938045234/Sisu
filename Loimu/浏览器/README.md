# Loimu 浏览器

`可执行程序/loimu` 是编译好的浏览器，`源代码/` 是完整的 Rust 工程。

## 运行

```bash
cd 可执行程序
./loimu ohje
./loimu kuvaa ../../示例/01-问候.loimu -o 问候.png
./loimu avaa ../../示例/02-卡片.loimu
```

命令说明见 `../文档/浏览器.md`。

## 构建

需要 Rust 工具链和 macOS 的 AppKit、CoreGraphics 框架。

```bash
cd 源代码
cargo build --release
```

产物：`target/release/loimu`。

首次构建需要从 crates.io 下载依赖。依赖列表在 `Cargo.lock` 里，版本已经
固定。除系统框架外没有其他本地依赖。

## 工程结构

```text
源代码/
├── Cargo.toml
├── Cargo.lock
├── kenttakieli/        词法、语法、语义检查
├── nayttokoodi/        .loimub 显示码
├── piirtomoottori/     布局、字体、栅格化、窗口、事件
├── selain/             命令行入口
├── kuljetus/           Yhteys 帧
└── sopimukset/         .yhteys 契约
```

各 crate 的依赖关系：

```text
selain
  ├── kenttakieli
  │     ├── nayttokoodi
  │     └── sopimukset
  ├── nayttokoodi
  └── piirtomoottori
        ├── nayttokoodi
        └── kuljetus
```

`piirtomoottori` 里的平台相关代码用 `#[cfg(target_os = "macos")]` 隔离。
布局、字体度量和像素绘制本身不依赖 macOS。

## 测试

```bash
cargo test
```

测试覆盖：

- 词法分析：中文、芬兰语标识符、符号、字符串转义；
- 语法分析：页面、材质、状态、消息、各种节点；
- 显示码：写入、读取、CRC32、错误版本；
- 栅格化：文字宽度、行高、PNG 输出；
- 契约：操作名和参数校验。

`piirtomoottori/tests/piirto.rs` 会生成像素面并检查尺寸和颜色，
`nayttokoodi/tests/koodi.rs` 检查二进制往返。

## 窗口

窗口用 AppKit 的 `NSView` 显示一张 `NSImage`，像素来自 Loimu 自己的
`tiny-skia` 栅格化。鼠标和键盘事件由 `NSResponder` 转发给布局树。
没有 WebView，没有 DOM，没有 CSS 引擎。

## 依赖

| 依赖 | 用途 |
|---|---|
| `tiny-skia` | 像素栅格化 |
| `ttf-parser` | 读取系统字体轮廓 |
| `png` | PNG 编码 |
| `libc` | 少量 C 接口 |
| `objc2`、`objc2-app-kit`、`objc2-foundation`、`objc2-core-graphics` | macOS 窗口与图像 |
| `block2`、`dispatch2` | 定时器与主线程调度 |

这些是界面与图像基础设施，不是 HTML、CSS 或 JavaScript 引擎。

## 平台

只在 macOS arm64 上验证。布局和显示码部分与平台无关，移植到其他平台
需要替换 `ikkuna.rs` 里的窗口与事件循环。

## 许可

Apache License 2.0。
