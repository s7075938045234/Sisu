# Sisu 语言工具集

Sisu 是一门以中文关键字书写、面向脚本与小工具的语言。它的解释器用 C11
写成，词法分析、语法分析、求值、交互环境和内置函数都放在一个源文件中，
编译后是一个本机可执行程序。

Loimu 是同一套工具链里的界面语言。它的浏览器自己解析页面、自己计算布局、
自己把像素画到窗口上；页面文件不经过 HTML、CSS 或 JavaScript。

仓库分成两个部分：

| 目录 | 内容 |
|---|---|
| [`Sisu/`](Sisu/) | Sisu 语言、C 解释器、语法规则、示例与测试 |
| [`Loimu/`](Loimu/) | Loimu 界面语言、浏览器、语法规则与示例 |

## 快速开始

运行 Sisu 脚本：

```bash
cd Sisu/解释器/可执行程序
./sisu ../../示例/01-你好.sisu
```

进入交互环境：

```bash
./sisu
```

在 macOS 上也可以双击 `Sisu 解释器.app`，它会打开终端并进入交互环境。

用 Loimu 浏览器把一个页面渲染成图片：

```bash
cd Loimu/浏览器/可执行程序
./loimu kuvaa ../../示例/01-问候.loimu -o 问候.png
```

在窗口中打开页面：

```bash
./loimu avaa ../../示例/02-卡片.loimu
```

## 运行环境

- Sisu 解释器：macOS arm64 的预编译程序；其他平台用同一份 `sisu.c` 重新编译。
- Loimu 浏览器：macOS arm64，使用系统自带的 AppKit 与 CoreGraphics。
- 两者都是本机可执行程序；运行时不需要额外的语言运行时或数据库服务。

## 从源码构建

Sisu 只需要一个 C11 编译器：

```bash
cd Sisu/解释器/C语言版
make
make check
```

Loimu 需要 Rust 工具链：

```bash
cd Loimu/浏览器/源代码
cargo build --release
```

构建说明、依赖和测试方法分别写在 `Sisu/解释器/README.md` 与
`Loimu/浏览器/README.md`。

## 文档

- [Sisu 语法规则](Sisu/文档/语法规则.md)
- [Sisu 内置函数](Sisu/文档/内置函数.md)
- [Sisu 快速开始](Sisu/文档/快速开始.md)
- [Sisu 解释器实现](Sisu/文档/实现说明.md)
- [Loimu 语言规则](Loimu/文档/语言规则.md)
- [Loimu 浏览器说明](Loimu/文档/浏览器.md)
- [Loimu 快速开始](Loimu/文档/快速开始.md)

## 许可

本项目使用 Apache License 2.0，全文见 [LICENSE](LICENSE)。
