# Template-Expand

Template-Expand 是一个专为 C/C++ Competitive Programming 设计的本地模板自动展开工具。包含 VSCode 扩展和本地 CLI 工具 `texpand`。

它会在原来的 `#include` 位置展开本地头文件，保留条件编译结构，生成一份可提交到 OJ 的源文件。CLI 和 VSCode 扩展使用同一套 Rust 核心。

## 展开与去重规则

- `#include "x.h"` 先从当前包含者所在目录查找，再按顺序搜索配置的目录。CLI 从标准输入读取时以当前工作目录为起点。嵌套头文件需要搜索入口目录时，请显式添加该目录。
- `#include <...>` 保留原始顺序和次数。无保护的本地文件按每次包含展开，因此可以用不同的宏定义多次引入同一份 X 宏列表。
- `#pragma once` 从该指令实际生效的位置开始保护文件。所有可达分支都已执行过该指令时，后续包含直接省略。只有部分分支执行过时，展开器按需生成保护宏。名称从 `TX0` 开始，避开输入中的同名标识符。请避免通过编译参数、系统头或宏拼接占用这些名称。
- 常见的 `#ifndef H` 或 `#if !defined(H)` 文件保护结构会保留。确定保护宏已定义时可以省略重复包含，`#undef` 后可以再次展开。保护已生效的循环包含会被跳过，其他循环会报告包含链。
- `#if 0` 等确定失效的分支无需提供依赖。对于未知条件，所有可能生效的分支都需要能解析其本地依赖。

例如下面的两次包含都需要保留。定义了 `LOCAL` 时，头文件中的声明必须在 `debug()` 之前出现。没有定义时，第二处包含才会生效。

```cpp
#ifdef LOCAL
#include "debug.h"
void run() { debug(); }
#endif
#include "debug.h"
```

如果 `debug.h` 使用 `#pragma once`，展开器会用同一个宏标记第一处包含，并在第二处检查该标记。普通的无条件菱形依赖只会输出一份受保护的公共头文件，不需要额外的宏。

## 压缩和支持范围

开启 `-c` 后，工具会删除普通代码中的注释和可省略的空白。预处理指令保留完整逻辑行和续行，字面量保持原值。压缩器检查相邻 token 能否安全拼接，例如 `x + ++y` 会变成 `x+ ++y`。为保留宏字符串化结果，可能作为宏实参的表达式会保留必要的空白。

工具按 UTF-8 源码和预处理 token 工作，不执行完整的宏展开。无法静态解析的 `#include HEADER`、缺失的本地头文件，以及直接使用 `__FILE__`、`__LINE__`、`__INCLUDE_LEVEL__`、`__has_include` 等依赖原始位置或文件布局的写法会产生诊断。压缩还会拒绝括号不配对的宏替换列表。编译器扩展、外部宏间接构造的指令或位置相关表达式不在保证范围内。WASI 按挂载内规范化后的路径识别文件，不能保证识别符号链接或硬链接别名。

## 基础架构概览

项目采用 monorepo 架构：
- **`texpand-core`**：底层核心处理库，纯计算模块，负责预处理词法分析、条件分支去重和代码压缩。
- **`texpand-cli`**：命令行前端，负责读取本地文件系统。
- **`texpand-vscode`**：编辑器前端，通过 WebAssembly 调用核心库，读取编辑器工作区文件。

## 配置文件文档

在用户配置目录 `~/.config/` 目录下创建 `texpand.toml` 进行自定义配置，使用 TOML 格式。

```toml
# 本地头文件搜索路径列表，按顺序查找
include_paths = [
    "./templates",
    "/home/user/algo/cpp_lib"
]

# 默认是否开启代码压缩
default_compress = false
```

## 命令行工具文档

### 安装

确保已安装 Rust 工具链，然后在项目根目录执行：

```bash
cargo install --path texpand-cli
```

Cargo 安装的可执行文件名为 `texpand-cli`。下文使用 `texpand` 作为命令名，可将其替换为 `texpand-cli`。

### 基本用法

```bash
# 展开 main.cpp 并将结果输出到标准输出
texpand main.cpp

# 展开 main.cpp，开启代码压缩，并保存到 output.cpp
texpand main.cpp -c -o output.cpp

# 展开 main.cpp，使用自定义头文件搜索路径
texpand main.cpp -i ./templates -i ~/cp-lib

# 展开 main.cpp，开启压缩，并将结果复制到剪贴板
texpand main.cpp -c -C

# 从标准输入读取源代码
cat main.cpp | texpand - -c

# 使用自定义配置文件
texpand main.cpp --config /path/to/my-config.toml
```

### 参数说明

- `[INPUT]`：必填，需要展开的 C/C++ 源文件路径。传 `-` 表示从标准输入 (stdin) 读取。
- `-c, --compress`：开启 Token 级别的代码压缩（去除注释和无用空格）。会覆盖配置文件中的 `default_compress`。
- `--no-compress`：禁用代码压缩。会覆盖配置文件中的 `default_compress`。
- `-i, --include <PATH>`：可重复使用，添加头文件搜索路径。指定了任何 `-i` 后，配置文件中的 `include_paths` 将被忽略。
- `-o, --output <FILE>`：将展开结果输出到指定文件。不指定则输出到标准输出。
- `-C, --clipboard`：将展开结果复制到系统剪贴板（跨平台：Windows/macOS/Linux）。
- `--config <FILE>`：指定配置文件路径。默认读取 `~/.config/texpand.toml`。

## VSCode 扩展文档

`texpand-vscode` 是 `texpand` 项目的编辑器前端扩展。它通过 WebAssembly (WASM) 直接运行底层的 Rust 核心解析逻辑，在 VSCode 中提供一键展开 C/C++ 本地模板、安全压缩代码并输出到剪贴板的功能。该扩展在独立的虚拟文件系统中运行，完全不依赖本地的 `texpand-cli` 可执行文件。

以下是用于 `texpand-vscode` 子目录的详细扩展开发与使用文档。

### 核心功能

- **右键/快捷键触发**：在打开的 C/C++ 源文件中，通过命令面板或右键菜单一键展开当前代码的所有本地 `#include` 依赖。
- **零外部依赖**：无需在操作系统中配置 Rust 环境或安装额外的二进制 CLI 工具，扩展自带 WASM 核心引擎。
- **虚拟文件系统兼容**：直接调用 VSCode 的 `workspace.fs` API 读取文件，完全兼容远程开发 (Remote-SSH) 和 Web 端工作区 (VSCode for Web)。
- **智能剪贴板注入**：展开及压缩完成后，自动将最终的单文件代码写入系统剪贴板，可直接粘贴至各大 OJ (Online Judge) 平台。

### 扩展配置项

可以在 VSCode 的 `settings.json` 中搜索 `texpand` 进行自定义配置。这些配置会在执行命令时动态传递给 WASM 核心。

| 配置项键名 | 类型 | 默认值 | 作用说明 |
| :--- | :--- | :--- | :--- |
| `texpand.includePaths` | `string[]` | `["./"]` | 本地模板头文件的搜索路径。支持相对于当前工作区根目录的相对路径，或系统的绝对路径。 |
| `texpand.defaultCompression` | `boolean` | `false` | 展开代码时，是否默认开启去注释、去多余空格的 Token 级安全压缩。 |
| `texpand.outputMode` | `enum` | `"clipboard"` | 结果输出方式。可选值：`"clipboard"` (复制到剪贴板)、`"newFile"` (在当前目录下生成 `.expanded.cpp` 文件)。 |
| `texpand.saveBeforeExpansion` | `boolean` | `true` | 展开前是否先保存当前编辑器文件，确保 WASM 进程读取到最新内容。 |

### 注册命令 (Commands)

扩展向命令面板 (`Ctrl+Shift+P` / `Cmd+Shift+P`) 注册了以下指令：

1. **Texpand: Expand Current File (Default)**
    使用设置中的 `texpand.outputMode` 决定输出去向。
2. **Texpand: Expand and Copy to Clipboard**
    强制展开并复制到剪贴板。
3. **Texpand: Expand to New File**
    强制展开并在同级目录生成新文件。

### 技术架构与本地构建指南

执行 `cargo test --workspace` 会同时运行差分测试，需要安装支持 C17 和 C++23 的 GCC 和 Clang。测试会把输出放在没有本地头文件的目录中，分别编译运行原程序、展开结果和压缩结果，比较退出码和标准输出。

```bash
# 单独运行差分测试
cargo test -p texpand-cli --test differential

# 已安装 wasm32-wasip1 目标和 Wasmtime 时，还可以比较 CLI 和 WASI 的输出
cargo build -p texpand-vscode --release --target wasm32-wasip1
TEXPAND_TEST_WASM="$PWD/target/wasm32-wasip1/release/texpand-vscode.wasm" cargo test -p texpand-cli --test differential
```

### 0.3.0 核心库 API 变更

`expand`、`ExpandOptions` 和 `FileResolver` 的调用方式不变。独立压缩改用 `texpand_core::compressor::compress(source: &str) -> anyhow::Result<String>`。核心库已移除 Tree-sitter 依赖及对应的公开 AST 接口、`CompressorState` 和 `compress_stripped`。需要处理头文件时请调用 `expand`。
