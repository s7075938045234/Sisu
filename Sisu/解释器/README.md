# Sisu 解释器

`C语言版/` 是完整的 C11 实现，`可执行程序/` 是编译产物。解释器没有外部
运行时依赖，词法、语法、求值、内置函数和交互环境都在一个源文件里。

## 目录

```text
解释器/
├── README.md
├── C语言版/
│   ├── sisu.c          全部实现
│   ├── Makefile        构建、测试、打包
│   └── Info.plist      macOS 应用包的配置
└── 可执行程序/
    ├── sisu            命令行与交互式解释器
    └── Sisu 解释器.app  双击打开终端的应用包
```

## 运行

```bash
cd 可执行程序
./sisu                     # 交互环境
./sisu 脚本.sisu           # 执行脚本
./sisu -e '打印⟨1 + 2⟩'    # 执行一段代码
./sisu --check 脚本.sisu   # 只检查语法
```

macOS 上可以双击 `Sisu 解释器.app`。应用包里只有同一个可执行文件和
`Info.plist`，启动后打开终端窗口进入交互环境。

如果 Finder 提示无法打开，在终端执行一次：

```bash
chmod +x sisu
```

## 构建

```bash
cd C语言版
make            # 发布版 + 应用包
make debug      # 带调试信息的版本
make check      # 语法检查 + 测试
make clean
```

`make` 使用 `cc`，也可以指定编译器：

```bash
make CC=clang
```

不经过 Makefile：

```bash
cc -std=c11 -O2 -Wall -Wextra -o sisu sisu.c -lm
```

## 两个构建版本

| 目标 | 产物 | 用途 |
|---|---|---|
| `make` | `可执行程序/sisu` | 日常使用，`-O2` |
| `make debug` | `可执行程序/sisu-debug` | 调试，`-g -O0` |

两者来自同一份 `sisu.c`，行为一致。

## 测试

```bash
make check
```

测试脚本在 `../测试/`，覆盖基础语法、表达式与集合、控制流、接口入口。
`../测试/测试记录.md` 记录了交互环境、管道、命令行参数和应用包的验证
过程。

## 平台与限制

- 预编译程序：macOS arm64。
- 源码：POSIX C11，Linux 上可直接编译；Windows 需要替换少量终端和文件
  状态调用。
- 递归深度上限 256。
- 单文件实现，没有模块系统、字节码缓存和并发支持。

## 版本

1.0.0
