<div align="center">

# texpand-vscode

[English](https://github.com/ExplodingKonjac/OITools_Template-Expand/blob/main/texpand-vscode/extension/README.md) | **简体中文**

![icon](./texpand-vscode/extension/assets/icon.png)

</div>

`texpand-vscode` 是 [Template-Expand](https://github.com/ExplodingKonjac/OITools_Template-Expand) 项目的 VSCode 扩展。它能在编辑器中直接展开 C/C++ 源文件的所有本地 `#include` 依赖，将其合并为一份完整的单文件代码，并可选地进行语义安全的代码压缩。

扩展通过 WebAssembly (WASI) 运行底层的 Rust 核心逻辑，无需安装本地 CLI 工具或 Rust 工具链。

## 核心功能

- **一键展开**：通过编辑器标题栏按钮、右键菜单或命令面板，一键展开所有本地头文件依赖。
- **安全压缩**：可选地去除注释和多余空格，同时在词法边界保留必要空格，并正确保留用户定义字面量和宏定义中的关键空格。
- **零外部依赖**：扩展自带 WASM 引擎，无需额外安装任何二进制工具。
- **远程开发兼容**：通过 VSCode 虚拟文件系统工作，完全兼容 Remote-SSH、Dev Containers 和 VSCode for Web。
- **灵活输出**：支持自动复制到剪贴板，或在源文件同级目录生成 `.expanded.cpp` 文件。

## 使用方法

安装后，在任意 C/C++ 文件中可以：

1. **编辑器标题栏**：点击右上角的文件图标按钮，一键展开并复制到剪贴板。
2. **右键菜单**：右键点击编辑器，在 **Texpand** 子菜单中选择操作。
3. **命令面板**：按 `Ctrl+Shift+P` / `Cmd+Shift+P`，输入 `Texpand` 查看所有命令。
4. **状态栏**：点击右下角的 **Texpand** 按钮，快速切换压缩开关和输出模式。

## 扩展设置

在 VSCode 设置中搜索 `texpand` 即可配置：

| 设置项 | 类型 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `texpand.includePaths` | `string[]` | `["./"]` | 头文件搜索路径。支持工作区相对路径或系统绝对路径。 |
| `texpand.defaultCompression` | `boolean` | `false` | 展开时是否默认开启代码压缩。 |
| `texpand.outputMode` | `"clipboard"` / `"newFile"` | `"clipboard"` | 展开结果的输出方式：复制到剪贴板，或生成新文件。 |
| `texpand.saveBeforeExpansion` | `boolean` | `true` | 展开前是否先保存当前文件，确保 WASM 进程读取到最新内容。 |

## 命令列表

| 命令 | 说明 |
| :--- | :--- |
| **Texpand: Expand Current File (Default)** | 根据设置的输出方式展开代码。 |
| **Texpand: Expand and Copy to Clipboard** | 展开并复制到剪贴板。 |
| **Texpand: Expand to New File** | 展开并在同级目录生成新文件。 |

## 已知问题

无保护的本地头文件会在每次包含时展开。只需包含一次的头文件请使用 `#pragma once` 或传统的 include guard。条件包含可能生成 `TX0` 等保护宏，编译参数和系统头应避开这些名称。

宏生成的包含路径、缺失的本地依赖、直接使用 `__LINE__` 和 `__has_include` 等依赖原始位置或文件布局的写法会产生诊断。压缩会保留预处理指令和可能影响宏实参的空白，并拒绝括号不配对的宏替换列表。

## 更新日志

### 0.3.0

- 条件编译中的头文件按 `#pragma once` 和传统 include guard 去重。无保护头文件和系统头保留原始包含顺序和次数。
- 修复压缩时运算符粘连、字符串内容改变、预处理指令断行和宏字符串化结果改变的问题。
- 无法解析本地依赖或遇到不支持的位置相关表达式时，报告出错位置和原因。

### 0.2.2

- 修复：压缩展开时会保留对象宏中的关键空格，避免 `#define LC (i << 1)` 被误压缩成函数宏。
- 修复：独立压缩与展开时压缩现在共享同一套 token 输出逻辑，包括用户定义字面量处理。
- 维护：Rust crate manifest、VS Code 扩展 manifest 和 npm lockfile 的版本均已对齐到 `0.2.2`。

### 0.2.0

- 特性：增加了一个配置项 `saveBeforeExpansion`，用于控制是否在展开代码前保存当前文件。默认值为 `true`。

### 0.1.2

- 修复：用户定义字面量（例如 `123_km`）在压缩时不再被错误插入空格。

### 0.1.0

初始发布，支持基础展开、压缩、剪贴板与文件输出。
