<!-- translation-source: 1b752facd971251e27c212d5b0de29f20b9dbfa1 -->
> **注意**：本文档翻译自英文源提交 [1b752fa](https://github.com/alex09x/xref/blob/1b752facd971251e27c212d5b0de29f20b9dbfa1/README.md)；最新的权威文档请参阅 [英文 README](https://github.com/alex09x/xref/blob/main/README.md)。

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | **[简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md)** | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**面向 ELF、Mach-O 和 PE 二进制文件（x86-64、arm64、i386）、.NET 程序集和 Unity IL2CPP 游戏的极速逆向工程工具。**

查找交叉引用、恢复结构体布局、进行程序切片并查看结构化伪 C。也可以结合相同的静态分析证据检查正在运行的 Linux x86-64 进程。

基于纯安全 Rust（`#![forbid(unsafe_code)]`）实现零索引二进制分析。函数边界直接提取自 `.eh_frame` 栈展开表（附带基于跨度的回退机制），针对整个二进制文件的分析查询在毫秒级内即可在所有 CPU 核心上完成并行解码——即使在符号表完全为空的 stripped Rust 发布版二进制上亦是如此。

<br/>

[**交互式工作台 (xrefcode.com)**](https://xrefcode.com) · 作者：[Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**为何选择**](#why) · [**安装指南**](#installation) · [**快速上手**](#quick-start) · [**实录示例**](#recorded-examples) · [**命令参考**](#command-reference) · [**架构设计**](#architecture) · [**基准测试**](#recorded-performance) · [**局限说明**](#scope--limitations) · [**学术引用**](#citation)

</div>

---

<a name="why"></a>
## 为何选择

传统的逆向工程套件通常假定用户是一位愿意在提出第一个查询前、先等待数分钟完成全程序数据库预导入的交互式分析师。在被剥离符号（stripped）的 Rust 二进制文件中，情况更为严峻：符号信息荡然无存，字符串是位于 `.rodata` 内存池中非以 NUL 结尾的 `(ptr, len)` 切片，而越界检查引发的 panic 会将循环破碎为冷边（cold edges），导致朴素的反编译器生成难以阅读的 `goto` 意大利面式混乱代码。

**XRef**（`xref`）专为逆向工程师与自主 AI Agent 的快速迭代探索而设计：

- **无需预建索引，没有过期缓存。** 分析命令将 ELF 映像映射到内存，从 `.eh_frame` 展开记录中提取精确的函数范围（带自动跨度回退），并通过 `rayon` 并行扫描函数。`xref field` 是例外：它保留一个可选的磁盘索引，与输入文件和 xref 可执行文件的内容绑定；还可能重放已保存的报告或询问后台 field daemon，这两者与规范文件路径及其元数据（设备、inode、大小、修改时间和状态变更时间）绑定。任何变更都会使它们被重建或绕过。
- **原生结构化类型化伪 C（`xref c`）。** 无需外部工具，直接将 x86-64 机器码提升为可读的 C 代码——恢复不可变的 `arg_0..arg_5` 参数签名、SSA 活跃区间网络（`ptr_*`、`v_*`、`slot_*`）、基于元素索引的 SIB 数组寻址、使用 128 位中间值的单操作数扩展乘除法（`mul`/`imul`/`div`/`idiv`）、多精度进位/借位链（`adc`/`sbb`）、有符号算术溢出内部函数，以及结构化的 `if`/`else`/`while`/`do-while`/`switch` 区域。 还恢复标量 SSE/AVX 浮点运算（`f32`/`f64` 参数、返回值和调用结果），以及通过常量 vtable 的间接调用，并列出选择各目标的分支条件。 它还识别库代码：获取或计算 `HashMap` 条目的被调用函数，以及按输入命名的内联 chrono `timestamp_millis`。从 v0.14.8 起，调用会显示仍留在寄存器中或位于栈上的参数，以及函数指针和导入函数接收并返回的 `double` 值。
- **感知 Rust 特性的剥离二进制恢复。** 识别被剥离符号的 Rust 运行时辅助函数（`rust_panic_bounds_check`、`rust_slice_index_fail`、`rust_capacity_overflow`），切片出精确的 `(ptr, len)` `&str` 字面量，将 `core::panic::Location`（`file:line:col`）描述符映射回原始 crate 源代码路径，并解析 `Display` 跳转表分支。
- **切片与跨构建差异对比（`xref slice`、`xref match`、`xref diff-c`）。** 隔离到达特定调用或指令 IP 的平衡语句与控制守卫条件，在多次构建之间重定位发生偏移的剥离函数，并在抽象掉易变的十六进制地址后对归一化的伪 C 进行 diff 对比。从 v0.14.7 起，切片会跨循环跟踪值：其中包含一次迭代留给下一次迭代的值，以及决定目标是否执行的每个 `return`、`break` 或 `goto`。
- **序列化字段搜索（`xref field`）。** 将序列化的键字符串与结构体字段偏移关联起来并给出指令证据，同时对写入这些字段的候选函数进行排序，可选择只保留通过返回值、参数或加载的指针写入的函数（`--writer-root`）。结果是附带证据的候选，而不是源类型的证明。
- **错误来源与常量参数（`xref origin`、`xref callargs`）。** `origin` 从错误消息出发，列出构造该消息的代码：值、宽度和布局匹配的枚举标签写入、由内向外的转换、将标签传给写入操作的调用，以及保护各位置的条件。它追踪传入标签经过被调用者保存的副本、溢出到栈、栈对象、帧指针、栈参数槽、复制到记录，以及随后按值读取记录的循环。`callargs` 按被调用函数分组列出所有传递常量的调用。位置是附有证据的候选。
- **来源与类型化数据（`xref deps`、`xref data`）。** 读取 [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) 嵌入 Rust 二进制文件的依赖清单（`.dep-v0`）和 Go 模块列表（`.go.buildinfo`），以及编译器/链接器字符串和 Build-ID；`data` 读取虚拟地址处的类型化值（`u8`..`u64`、`f32`/`f64`、字节、字符串）。
- **常量、调用顺序与可达性（`xref const`、`xref calls --order`、`xref path`）。** `const` 按值而非地址查找：数据中对齐的浮点数、整数或字节串副本及加载它们的指令、具有相同位模式的立即数，以及代码比较字节串时使用的各个片段。`calls --order` 将大型函数简化为调用及其所在的循环和条件。`path --to-any` 检查函数可到达多个目标中的哪些；`--via-vtables` 将 `dyn` 调用作为候选边连接到该槽位的所有 vtable 方法，并标记这些边；没有路径时，它会指出无法继续追踪的间接调用。自 v0.14.1 起，`--via-vtables` 也读取 arm64 代码，其中 `dyn` 调用是 `ldr xN, [xM, #off]` 后接 `blr xN`。 自 v0.14.5 起，`refs ADDR` 会标明每个结果是读取、写入还是取地址，并能找到链接到固定地址的代码通过绝对操作数引用的全局变量。自 v0.14.6 起，跳到另一个函数的条件跳转在 `calls`、`path` 和 `c` 中算作调用，`bt`、`tzcnt` 或带 `lock` 的 `cmpxchg` 之后的条件显示为该指令所检查的内容。
- **枚举变体与序列化键（`xref variant`、`xref disp --who-serializes`、`xref layout`）。** `variant` 列出跳转表的所有分支及其调用和字面量，并可使用另一个分派器表中的名称为分支命名（`--names-from`）；`disp --who-serializes` 指出结构体字段序列化时使用的键；`layout` 列出每个字段所比较的常量。
- **Serde 线上格式与错误枚举（`xref schema`、`xref errors`、`xref route`）。** `schema` 读取 serde 派生宏留在二进制文件中的信息，输出每个类型的结构：按声明顺序排列的字段、短输入可以省略的字段和序列化器会跳过的字段、带索引和标记方式的枚举变体，以及 newtype 变体携带的类型；`--diff` 比较两个构建。`errors` 从错误枚举的一条消息出发，列出它的全部变体及各自的消息模板，并对两个构建的行进行配对。`route` 从变体的线上名称出发，找到包含它的枚举、在这些枚举上分派的跳转表以及该分支的处理函数。自 v0.14.1 起，变体被重命名为短键的 enum 会从其分支调用各变体 visitor 的 `match` 中取得键列表，每个键显示在它所构建的 Rust 变体旁边。自 v0.14.2 起，由较旧的 rustc（1.88 及更早版本）构建的二进制文件也能给出其变体列表和字段名。自 v0.14.4 起，`schema` 还会显示每个字段存放的内容：数字的宽度、`option`、带元素的列表、映射或元组，或者在该处读取的类型。对于 rustc 1.101 构建的二进制文件，它从类型派生的 `Debug` 中读取字段顺序。
- **副本、执行与构建间变化（`xref twins`、`xref run`、`xref changes`）。** `twins` 列出同一二进制文件中某个函数的其他单态化副本，并按共享的 panic 位置、字符串、控制流和被调函数打分。`run` 在 x86-64 解释器中以给定的寄存器、内存和桩化的导入执行一个函数，输出其返回值或停止原因；输入的二进制文件本身从不被执行。`changes` 读取两个构建并对差异排序：serde 结构、错误表、常量或控制流发生变化的函数，以及只存在于一个构建中的函数。
- **ARM64 代码（`xref refs`, `xref asm`, `xref c`, `xref match`）。** 从 v0.9.0 开始，aarch64 ELF 和 arm64 Mach-O 二进制也会被解码：每个 `adrp` 页都会被追踪到补全地址的 `add`、加载或存储指令，经由 stub 和 PLT 条目的调用以其导入名称标出，搜索、调用图、列表和源码行命令给出的答案与同一代码的 x86-64 构建相同。从 v0.13.0 起，`c` 和 `args` 按 AAPCS64 提升 AArch64 代码，`callargs`、`card`、`slice`、`dump`、`diff-c`、`path`、`tree`、`imm`、`disp`、`const`、`istr`、`table`、`match` 和 `twins` 也可处理该代码；`match` 将 arm64 构建的函数与相同源码的 x86-64 构建中的函数配对。从 v0.13.1 起，AArch64 上的 `c` 不再显示寄存器名：值会声明并标注类型，先读取后写入的寄存器成为参数（`x8` 作为 `sret`），栈槽根据访问确定类型，C++ 名称也会被还原。 参见 [ARM64 代码分析](https://github.com/alex09x/xref/blob/main/docs/arm64.md)。
- **Free Pascal, Delphi、调试名称与 Windows 输入(`xref classes`, `xref resources`)。** 从 v0.10.0 起，保留了 DWARF 但丢失符号表的二进制也会从 DWARF 中取得函数名、函数范围和源码行。在 Free Pascal 二进制中，`classes` 根据 VMT 列出各个类及其字段、属性和虚函数槽；`c` 为方法所属对象的字段命名（`arg_0->Market->Price`），把字符串常量读作字面量，并在二进制完全没有符号时从 RTTI 取得方法名；`resources` 列出 `fpc.resources` 中的窗体和文件。也会读取 PE32+ x86-64 可执行文件和 DLL。伪 C 把符号掩码和绝对值掩码读作 `-x` 和 `fabs(x)`，把乘以魔数读作 `/` 或 `%`，并读取 x87 代码。从 v0.11.0 起，`c` 还会为记录类型字段内部的字段（`arg_0->Content.Price`）以及经 `as` 转换的对象的字段命名。从 v0.12.0 起，它还会跟随类型化指针字段（`arg_0->Order->Price`），为字段地址命名（`&arg_0->Content`），并按到达每一行的赋值确定临时变量的类型。从 v0.13.0 起，Delphi Win64 可执行文件也以同样方式读取：`classes` 读取 Delphi VMT，无符号二进制的方法从类方法表取得名称，字符串常量读作字面量，`resources` 列出资源目录及其中的窗体，`refs` 查找 UTF-16 文本，RTTI 地址读作 `TypeInfo(Name)`。从 v0.13.1 起，System 单元的辅助函数按其代码的功能命名（`@AsClass`、`@GetMem`、`@UStrClr` 等），`as` 转换结果按其类确定类型，浮点常量输出为数值，`classes` 列出虚方法和已发布属性。从 v0.13.3 起，当类的 VMT 在声明所规定的位置持有抽象存根时，运行时库声明的虚方法会被命名（`TThread.Execute` 及工作线程类中的重写），`System.ErrorAt` 和 `System.Error` 会被命名，用 `pxor` 取反的 double 读作 `-x`。 从 v0.14.0 起，`.symtab` 中经过修饰的 Free Pascal 符号读作单元、类和方法名（两者都有时以 DWARF 名称为准），`refs` 也会找出以立即数形式持有文本或地址值的指令，`sym --data` 列出全局变量，伪 C 在其地址处用名称表示它们，函数返回的对象或动态数组保存的对象按 DWARF 定型。自 v0.14.3 起，`c --type arg_1=TSettings` 可手动指定变量的类；当通过某个参数读取的所有偏移都是同一个类的字段时，头部会提示该类。自 v0.14.5 起，`classes` 还会列出扩展 RTTI 中带有字段名的 Free Pascal 记录及每种类型的全局变量，伪 C 会按名称显示这类变量的字段；对已知类的对象进行虚调用时会给出该类的方法；`classes --exact` 按完整名称匹配。自 v0.14.6 起，`classes` 会列出 `TList<System.LongInt>` 这类泛型类的实例，构造函数创建的对象的字段按名称显示。参见 [来自 DWARF 的名称](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) 和 [PE32+ 输入](https://github.com/alex09x/xref/blob/main/docs/pe.md)。
- **.NET 程序集与 Unity IL2CPP (`xref classes`, `xref c`).** 从 v0.13.0 起，通过元数据和 IL 读取 .NET 程序集：按名称读取类型、方法和字段，`refs` 查询用户字符串及加载每个字符串的 `ldstr`，`callers` 和 `calls` 通过调用令牌查询，`asm` 输出操作数已解析的 IL，`c` 输出伪 C#。程序集旁的 portable PDB 提供源码行和局部名称，ReadyToRun 映像的本机代码则以其编译来源的方法命名。Unity IL2CPP 游戏的 `GameAssembly.dll`、`GameAssembly.dylib` 或 `libil2cpp.so` 从 `global-metadata.dat` 获取方法名、泛型实例、字段偏移和字符串字面量，因此 `classes --fields` 列出布局，`c` 为字段命名。从 v0.13.1 起，`c` 输出结构化 C#（`if`/`else`、循环、`foreach`、`switch`），并且无需运行程序集即可还原常见混淆：折叠常量，将代理桩读作它们转发到的方法，通过求值解密函数解密字符串，并还原混淆器在运行时从加密资源构建的委托映射。当混淆器通过自己的虚拟机解密字符串时，xref 在其 IL 求值器中静态执行该运行时，从而提取密钥和字符串，并根据被混淆器重命名的成员的作用生成名称（`set_Price`、`add_Changed`），标记为生成的名称；`stats` 会提示程序集是否看起来经过混淆以及还剩下哪些混淆。从 v0.13.3 起，只有仅混淆器才会留下的迹象才会触发成员重命名，程序集旁的 portable PDB 会保留真实名称；迭代器的状态机读作 `yield return`；常量读作 `true`、`false` 和枚举成员；库类型的静态属性读作属性；`c --out DIR` 和 `dump --out DIR` 将每个方法写入各自的文件，字符串只为全部方法解密一次。从 v0.14.0 起，`members` 列出映像携带的程序集：.NET 单文件包中的文件，以及解析器从资源中解密的程序集，包括 `AppDomain.ResourceResolve` 处理程序解密并解压的容器中的程序集；每个都可以用 `-b APP!NAME` 作为目标打开。保护器保持加密的方法体通过在求值器中运行其模块初始化器来还原，无论它把方法体写回存根，还是从 `compileMethod` 钩子交给 JIT；静态构造函数设置的解密密钥会被折叠；async 方法的状态机读作 `await`。自 v0.14.4 起，还原出的内容（方法体和程序集）会保存在磁盘上供下一条命令使用，`members --clear-cache` 将其删除，`members --out DIR` 把程序集写入文件。自 v0.14.5 起，`c` 会把在语句修改来源之前读取的值保存在临时变量中，因此 `items[i++] = x` 和混淆代码都按执行顺序呈现；`callers` 会跟踪通过泛型类型实例进行的调用；`classes --fields` 输出枚举成员和常量的值；与枚举值并列的常量读作其成员名。自 v0.14.6 起，`try`、`lock` 或 `foreach` 中的 `return`、`break` 和 `continue` 会原样输出，语句之后的代码也保留在列表中；异步 lambda 和局部函数读作 `await`；`callers` 还会列出通过方法所实现或重写的接口方法或基类方法进行的调用。参见 [.NET 程序集](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32 位 x86 与通用二进制文件 (`xref c`, `xref args`, `--arch`).** 从 v0.13.0 起，可加载 PE32 和 ELF32 i386 映像：搜索、调用图和列表命令解码 32 位代码，`c` 和 `args` 读取 cdecl、stdcall、fastcall 和 thiscall 函数，通过 `ret N` 和函数最先读取的寄存器区分它们。通用（fat）Mach-O 每次读取一个由 `--arch` 选择的切片，仅有 compact unwind 的 x86-64 Mach-O 从函数起点取得函数范围。从 v0.13.1 起，PE32 导入 thunk 是独立函数，通过它的调用会输出导入项及其参数。 参见 [32 位 x86 输入](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [通用二进制文件](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **面向代理的结构化输出（`xref query`、`xref mcp`）。** 为一个不可变映像提供版本化 JSON：`info` 从初步诊断开始（语言、工具链、嵌入的依赖、可直接运行的后续查询），每个答案包含置信等级（`observed`、`derived`、`inferred`）和确定性的证据 ID，二进制内容标记为不可信数据。`--compact` 缩短 MCP 响应。自 v0.14.4 起，Windows x64、32 位 x86 和 .NET 代码在这里的读取方式与命令行一致。更早的版本把它们当作 Linux x86-64 代码读取：请丢弃它们对此类文件给出的 `c` 回答。
- **运行中 Linux 进程检查（`xref live`）。** 将静态视图连接到正在运行的 x86-64 Linux 进程：在其内存中查找值，把运行时指针解析为静态函数，用有界 uprobe 统计调用次数和调用者，用硬件观察点指出写入某个字段的指令，并记录按线程排序的调用窗口（`live trace`）、有界 CPU 剖析（`live profile`，还可以跟随 fork 出的子进程以及以给定名称启动的每个进程）、进程在何处等待（`live sched`：带阻塞栈的 off-CPU 时间、上下文切换、唤醒以及每个系统调用及其延迟）、按调用点统计的内存分配（`live alloc`：次数、字节数以及结束时仍存活的字节数），以及持有匿名内存的调用栈（`live heap`）——每个结果都会说明其覆盖范围和限制。在 Apple Silicon macOS 上，`live profile` 通过系统的 `sample` 工具对进程采样。
- **性能剖析与离线跟踪（`xref profile`、`xref symbolize`、`xref edges`）。** 汇总、标注并比较 `.xprof` 记录，为共享库、内核和 vDSO 中的帧命名，按线程拆分样本，导入 `perf.data`（包括由 `perf record -- CMD` 启动的程序和有界 Intel PT 解码）以及 `perf script` 文本，并把保存的调用栈和观测到的调用边映射到所选可执行文件。`profile diff` 按名称配对库函数和内核函数，因此被移除的 `memset` 会显示为消失。从 v0.13.1 起，`profile report --windows FILE --merge-windows` 将整个窗口日志读成一份报告（`--by-label` 为每个标签生成一份），栈展开通过对 FDE 二分查找各帧的规则，因此大型二进制不再导致报告缓慢。从 v0.13.2 起，多事件记录的行按主导事件排序，`profile report --sort EVENT` 让另一个已记录的事件成为主导：它的列排在最前，`--top` 保留该事件计数最多的行。

欢迎在 **[xrefcode.com](https://xrefcode.com)** 上的纯静态浏览器工作台中探索针对 `xref` 自身剥离版本记录的 **114 个逐字命令行实录**。

---

<a name="installation"></a>
## 安装指南

### 一行安装（Linux 与 macOS）

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

脚本会自行选择安装方式：为当前平台下载发布版二进制并校验其公布的 SHA-256；若没有合适的预编译二进制，则使用 `cargo install xref-code --locked`。`XREF_VERSION=v0.14.19` 可固定版本；`XREF_INSTALL_DIR` 指定安装目录（默认在可写时为 `/usr/local/bin`，否则为 `~/.local/bin`）。如需，可先[阅读脚本](https://xrefcode.com/install.sh)。

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

安装程序默认使用 `%LOCALAPPDATA%\Programs\xref` 并将其加入用户 PATH。使用 `XREF_VERSION` 选择版本，使用 `XREF_INSTALL_DIR` 更改目录。Windows [ZIP](https://github.com/alex09x/xref/releases/latest) 和校验和可在最新版本页面获取。

### Homebrew（Linux 与 macOS）

直接从 [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) tap 安装预构建的 `xref` 二进制程序（无需 Cargo 编译）：

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### 预构建发布包

`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` 的 Unix `.tar.gz` 和 Windows `.zip` 归档包含 `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff`；两个 GNU 目标均需要 `glibc >= 2.34`，musl 支持较旧的 Linux，macOS Intel、Linux ARM64、musl 和 Windows 归档从 v0.14.0 开始提供。

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo 与 `crates.io`（Linux、macOS 与 Windows）

已发布至 [`crates.io`，包名为 `xref-code`](https://crates.io/crates/xref-code)，用于安装 `xref` CLI 二进制程序（因 Edition 2024 `let` chains 语法需要 `rustc 1.88+`；预构建二进制也可通过 [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall) 安装）：

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.19 --locked
```

---

<a name="quick-start"></a>
## 快速上手

在每次命令中传入 `-b <BINARY>`，或为 shell 会话设置 `XREF_BIN=/path/to/binary`。地址为静态映像 VA，使用 `0x` 十六进制或十进制；Mach-O 的 RVA 基址为 `__TEXT.vmaddr`。 从 v0.13.0 起，全局选项 `--arch x86_64|arm64|arm64e`（或 `XREF_ARCH`）选择通用 Mach-O 的切片；默认情况下 xref 读取主机的切片，否则读取唯一可读的切片，`stats` 列出所有切片。 参见 [通用二进制文件](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

```bash
export XREF_BIN=./xref.stripped

xref stats                                      # function count, .text bytes, pointers, panic locations
xref refs "goto L_"                             # code & data references to strings or addresses (--inline)
xref where src/loops.rs                         # stripped function ranges compiled from a Rust source file
xref layout 0xa2270 --reg rsi --callees         # recover struct field offsets, sizes, strides & 1-hop callees
xref c 0x9a8a0 --fields                         # structured typed pseudo-C with inferred ->f_<off> hints
xref c 0x9a8a0 --only-paths-to 0x9a950          # pseudo-C containing only basic blocks that reach ADDR
xref slice 0xc7d60 --to fn_160bb0               # backward slice of statements & guards reaching a target
xref origin "number out of range"               # code that builds an error message: tag stores, conversions, guards
xref deps                                       # embedded cargo-auditable / Go build manifest, toolchains, Build-ID
xref const --f64 1e9                            # a constant by value: copies in data, loads, equal immediates
xref calls 0x9a8a0 --order                      # calls in program order with the loops and conditions around them
xref query '{"operation":"info"}'              # versioned JSON for one immutable image
xref mcp                                       # local read-only stdio MCP server
```

---

## 与 AI 智能体配合使用 (MCP)

`xref mcp` 通过 stdio 为一个二进制文件启动只读 MCP 服务器，并提供 `xref_query` 工具。`tools/call` 的参数把查询放在 `request` 中，因此请从 `{"request":{"operation":"info"}}` 开始。在命令行中，查询不需要这层包装：`xref query '{"operation":"info"}'`。

Claude Code：

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex：将以下内容加入 `~/.codex/config.toml`（或 Codex 主目录中的 `config.toml`）：

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor：将以下内容加入项目的 `.cursor/mcp.json` 或全局的 `~/.cursor/mcp.json`：

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

请参阅 [MCP CLI 参考](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md)和[结构化查询文档](https://github.com/alex09x/xref/blob/main/docs/mcp.md)。

---

<a name="live-analysis-linux-x86-64"></a>
## 在线进程分析 (Linux x86-64)

从 v0.3.0 开始，`xref live` 将正在运行的 Linux x86-64 进程与其验证过的可执行文件的静态分析连接起来。通过 `-b` 传入相同的 ELF；xref 在转换任何地址前都会对照 `/proc/<pid>/exe`（通过 GNU build-id 或 SHA-256）进行验证。

```bash
xref -b ./app live maps --pid PID                        # mappings, binary match, PIE slide
xref -b ./app live memscan --pid PID 0x4441454d4f4e5632  # find u64 values; classify neighbouring words
xref -b ./app live resolve --pid PID 0x55d1c0ffc9d0      # runtime address -> static VA, function, file offset
sudo xref -b ./app live probe --pid PID --callers 0x1f9f0       # bounded uprobe hit counts, callers, registers
sudo xref -b ./app live watch --pid PID 0x55d1e1c3adc8          # DR0-DR3 write watch: writer instruction and value
sudo xref -b ./app live trace --pid PID --start 0x1f9f0 --stop-return 0x1f9f0 --callees-of 0x1f9f0 # ordered per-thread call windows
sudo xref -b ./app live profile --pid PID --duration 10s --out app.xprof # bounded CPU sampling profile
sudo xref -b ./app live profile --pid PID --event cycles --event cache-misses --duration 10s # a column per event, misses per 1k cycles
xref -b ./app profile report app.xprof --by callsite --of '*memcpy*' # the calls into a hot leaf, inline chains, constant lengths
xref -b ./app profile report app.xprof --by line --of scan --exclude 'verify*' # one function's lines and inlined helpers, a pass left out
xref -b ./app args memcpy                                # every call of an import with its constant arguments
sudo xref -b ./app live profile --comm app --follow-children --duration 12s # every instance started, and their forked children
sudo xref -b ./app live sched --pid PID --duration 10s         # off-CPU time, switches, wakeups, syscall latency
sudo xref -b ./app live alloc --pid PID --duration 10s         # malloc/free by call site: allocations, bytes, live bytes
sudo xref -b ./app live heap --pid PID --duration 60s           # call stacks holding the process's anonymous memory
xref live stat --tid TID -e instructions,cycles --json --out a1.json # exact counter totals of one thread, no sampling
xref stat diff a1.json a2.json -- b1.json b2.json        # change of each counter, with each side's spread
xref -b ./app mcp --allow-live-pid PID                   # opt-in xref_live MCP tool pinned to one process
```

- `maps`、`resolve` 和 `memscan` 仅读取 `/proc/<pid>/maps` 与 `/proc/<pid>/mem`（需要对目标进程的 ptrace 权限；目标进程不会被挂起）。
- `probe` 和 `watch` 在目标上开启 perf 事件，需要特权级 perf 访问权限（root 或 `CAP_PERFMON`）。每次命中都会在目标进程中触发陷阱（trap），因此对于高负载进程请保持较短的观察窗口。
- `trace` 使用隔离的 `tracefs` uprobe 实例，需要可写的 tracefs（通常为 root）；其窗口在指定的停止地址或返回处关闭，并在明确的窗口数、事件数和时间上限处停止。`profile` 使用 perf 事件采样，当内核策略不允许所请求的事件时直接报错，而不会静默替换。 `heap` 通过内核跟踪点追踪内存系统调用（`mmap`、`munmap`、`mremap`、`brk`），并在每次调用时展开用户栈；它不挂钩 `malloc`。只有 xref 观察期间映射的内存会被归因，后续 `malloc` 重用的 arena 内存计入最初扩展它的调用栈。
- `profile --follow-children` 还会采样被采样进程 fork 出的进程（包括通过 `fork`、`setsid` 和第二次 `fork` 启动的守护进程）；`--comm NAME` 和 `--argv-match TEXT` 会加入同一可执行文件中以该名称或命令行启动的每个进程，每个进程使用自己的地址布局。
- `sched` 记录上下文切换和 `raw_syscalls` 跟踪点：按线程阻塞时所在栈统计的 off-CPU 时间（包括库调用，例如 `libc.so.6:poll`）、自愿切换和抢占切换、每秒唤醒次数以及每个调用的延迟直方图。`alloc` 在分配器的 `malloc`、`calloc`、`realloc` 和 `free` 上设置 uprobe，并展开每次分配的栈；只计算线程最外层的分配器调用。两者都会写出供 `profile report` 和 `profile diff` 使用的 `.xprof` 记录。
- `stat` 不采样地计数事件，像 `perf stat` 一样为每个线程和事件使用一个 perf 计数器：`--pid` 计数每个线程及其创建的线程，`--tid` 只计数该线程本身。其 JSON 保留每个计数器的启用时间和运行时间，`xref stat diff` 比较两个构建的多次运行并给出每一侧的离散度，可用于 A/B 门禁。
- 重复给出 `--event` 的 `profile` 可在一次会话中采样最多四个事件，每个事件在每个线程上有自己的采样器，报告为每个事件给出一列，并给出每千周期缓存未命中数和每周期指令数。`profile report --by callsite --of FUNCTION` 把 `memcpy` 这类热点叶函数按进入它的调用拆开，每个调用附带 DWARF 中该处的内联链和调用时的常量参数。行按最先记录的事件排序；`profile report --sort instructions` 按另一个事件排序，其列随之排在最前。
- `profile report --of FUNCTION` 读取经过某个函数的样本，并计入 DWARF 中的内联帧：`--by line` 给出该函数自身的各行以及每行内联的泛型实例，`--by caller` 给出调用它的帧（`memcmp` 这类库函数同样适用），`--by caller-path --depth N` 给出其上方的调用链。`--exclude PATTERN` 排除被测路径不会执行的一轮处理，并给出它所占的比例。`profile diff --other` 按符号名配对两个构建的函数，`--windows-before`/`--windows-after` 则按两次运行都覆盖的日志窗口（例如区块高度）比较两次运行。有多个事件时，`--json` 在每一行给出每个事件的计数。`live alloc` 也能通过 mimalloc 或 jemalloc 自身的入口点，跟踪链接进 Rust 程序的这两种分配器。
- 在 macOS（Apple Silicon）上，`live profile` 对进程运行 `/usr/bin/sample` 并检查二进制文件的 `LC_UUID`；arm64 Mach-O 只读取其符号和函数起始地址，因此 `profile report` 和 `profile diff` 可用，而 `annotate` 不可用。
- 结果严格区分实测观测与推导：零次计数仅覆盖指定的时间窗口与线程，报告的写入点是带有显式置信度的候选指令，而丢弃的事件或晚附加的线程会使计数成为下界。

分步实录演示（内存检索 → 静态函数 → 调用计数 → 字段写入指令 → 缓冲区迁移）：**[在线分析实录演练 (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**。规范与限制：[docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md)；MCP：[docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md)。

---

<a name="recorded-examples"></a>
## 实录示例

以下所有输出均为针对 `xref.stripped`（`1,962,608` 字节，`0` 个符号，`sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`）捕获的完整、未经编辑的实际运行结果，并在 CI 中经过严格验证，与 `docs/recorded-data.js` 逐行一致（允许行尾空白字符微调）。

### 1. 包含字段偏移提示的结构化类型化伪 C（`xref c --fields`）

```c
$ xref -b xref.stripped c 0x9a8a0 --fields
/* field offsets: arg_0 [+0x0:u64, +0x8:u64, +0x10:u64, +0x18:u64] */
/*
 * fn_9a8a0 — 0x9a8a0..0x9a97a (218 bytes, 1 direct caller; synthetic FDE entry)
 *   source: src/cfg.rs:154:22, src/cfg.rs:75:25, src/cfg.rs:154:57
 *   params:
 *     arg_0 (rdi): const void * — reads +0x0 (8B), +0x8 (8B), +0x10 (8B), +0x18 (8B)
 *     arg_1 (rsi): unk64 — 64-bit register (signedness unconstrained)
 *     arg_2 (rdx): unk64 — 64-bit register (signedness unconstrained)
 *   return: u8 in rax (consumed by 1/1 direct call site)
 */
u8 fn_9a8a0(const void *arg_0, unk64 arg_1, unk64 arg_2) {
  usize v_1 = arg_1; /* rsi */
  u64 v_6; /* rbx */
  const u8 *ptr_9; /* rax */
  unk64 slot_0; /* [rsp+0x0], addr-taken */
  unk64 slot_8; /* [rsp+0x8] */

  if (v_1 == 0) {
    ptr_9 = 0;
    return ptr_9;
  }
  u64 v_2 = arg_0->f_8;
  if (v_1 >= v_2) {
    usize v_12 = v_1;
    /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
    rust_panic_bounds_check(v_12, v_2, "src/cfg.rs:154:22");
  }
  if (((u64 *)arg_0->f_0)[v_1] != 1) {
    ptr_9 = 0;
    return ptr_9;
  }
  const void *ptr_3 = arg_0->f_18;
  unk64 v_4 = *(u64 *)(arg_0->f_10);
  if (v_1 == v_4 + 2) {
    usize v_5 = (v_4 + 1);
    v_6 = *(u64 *)(ptr_3 + 16);
    if (v_5 >= v_6) {
      /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
      rust_panic_bounds_check(v_5, v_6, "src/cfg.rs:154:57");
    }
    usize v_7 = v_1;
    unk64 v_8 = ((v_5 * 96) + *(u64 *)(ptr_3 + 8));
    slot_8 = arg_2;
    slot_0 = 1;
    /* &slot_0 passes the object stored above: slot_0 = 1, slot_8 = arg_2 */
    ptr_9 = fn_fb8e0(v_8, &slot_0);
    u8 v_10 = ptr_9;
    ptr_9 = 1;
    v_1 = v_7;
    if (v_10 != 0) {
      return ptr_9;
    }
  } else {
    v_6 = *(u64 *)(ptr_3 + 16);
  }
  usize v_11 = (v_1 - 1);
  if (v_11 < v_6) {
    ptr_9 = *(u64 *)(ptr_3 + 8);
    ptr_9 = (((u8 *)ptr_9)[(v_11 * 96)] & 5) != 0;
    return ptr_9;
  }
  usize v_13 = v_11;
  /* [runtime] rust_panic_bounds_check(index, len, loc) -> noreturn */
  rust_panic_bounds_check(v_13, v_6, "src/cfg.rs:75:25");
}
```

### 2. 过程间结构体内存布局恢复（`xref layout --callees`）

```text
$ xref -b xref.stripped layout 0xa2270 --reg rsi --callees
layout of rsi in 0xa2270..0xa2566:
  +0       size  4  u32   r:0  w:2 
  +8       size  8  u64   r:2  w:0 
  +10      size  8  u64   r:2  w:0 
  +20      size  8  u64   r:1  w:0 
  +28      size  8  u64   r:1  w:0   stride=0x8  checks nonzero
5 fields (min span 0x30)
other pointer args: rdi (3 fields), rdx (1 fields)  (use --reg <REG>)
```

### 3. 反向程序切片（`xref slice`）

```c
$ xref -b xref.stripped slice 0xc7d60 --to fn_160bb0
/* slice of 0xc7d60..0xc7fbf -> fn_160bb0 (37/131 lines) */
/* objects that its calls get: &slot_28 up to slot_40 */
void fn_c7d60(void *arg_0, const void *arg_1, usize arg_2) {
  u8 slot_28; /* [rsp+0x28], addr-taken */
  usize slot_30; /* [rsp+0x30] */
  unk64 slot_40; /* [rsp+0x40], addr-taken */
  if (arg_2 == 0) {
    return; /* callers ignore rax */
  }
  const void *ptr_1 = arg_1;
  const void *v_2 = arg_1 + arg_2 * 24;
  void *v_4 = &slot_40;
  do {
    const u8 *ptr_6 = *(u64 *)(ptr_1 + 8);
    usize v_7 = *(u64 *)(ptr_1 + 16);
    /* fn_160550: source core/src/str/pattern.rs:1398; calls rust_slice_index_fail, rust_panic_bounds_check */
    fn_160550(v_4, ptr_6, v_7, "goto L_", 7);
    /* fn_124d50: source core/src/str/pattern.rs:1131; calls fn_160bb0, rust_panic_bounds_check */
    fn_124d50(&slot_28, v_4);
    if (slot_28 != 0) {
      usize v_8 = slot_30;
      usize v_9 = (v_8 + 7);
      if (v_9 != 0) {
        if (v_9 < v_7) {
          if ((i8)((u8 *)ptr_6)[v_9] < -64) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        } else {
          if (v_9 != v_7) {
            /* fn_160bb0: noreturn; source core/src/str/mod.rs:486; calls fn_160bc0 */
            fn_160bb0(ptr_6, v_7, v_9, v_7, "src/loops.rs:45:36");
          }
        }
      }
    }
    ptr_1 = (ptr_1 + 24);
  } while (ptr_1 != v_2);
}
```

### 4. 跨构建重定位与归一化伪 C 差异对比（`xref diff-c`）

下方缩进的 `  ...` 行由 `xref diff-c` 直接输出，用于标记差异块之外未发生变更的归一化代码行：

```diff
$ xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xd57c0
  warning: scores, ratios and pseudo-C similarities are heuristics, not calibrated probabilities or semantic equivalence proof
  warning: candidate list capped at 128 of 397; omitted plausible candidates keep ambiguity
  warning: pseudo-C ordering is heuristic inference; structural scores remain explicit
=== diff 0xd57c0..0xd6301 (current) vs 0xd5530..0xd6071 (other, score 1384: locs:240 strs:0 imms:4 disps:10 nbrs:105 size:0xb41 callees:8 same-code:+1000) ===
  ...
      }
      const void *@var_56 = (@slot_10 + @var_42);
-     usize @var_57 = 0xc2bc;
+     usize @var_57 = 0xc518;
      @var_29 = @slot_9;
      switch (*(u64 *)(@var_56)) {
  ...
```

---

<a name="command-reference"></a>
## 命令参考

[高级选项](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md)介绍栈内存偏移搜索和保留跳转标签的输出模式。

[结构化查询和本地 MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md)为同一分析核心提供机器可读接口。

[有界调查](https://github.com/alex09x/xref/blob/main/docs/investigations.md)串联字符串、引用、调用、参数证据和显式选择的切片，并保留候选项与限制信息。

[字段来源调查](https://github.com/alex09x/xref/blob/main/docs/field-origin.md)区分相对入口寄存器的地址与加载值，并保留内存访问和被调用函数的指令证据。

### 清单、符号与交叉引用

```text
xref -b BIN stats                                    # functions, .text bytes, pointers, imports, panic locations
xref -b BIN sym PATTERN                              # symbol search (non-stripped binaries)
xref -b BIN func 0xa1b50                             # function span containing an address
xref -b BIN refs "goto L_" 0xa1b50                   # .rodata / pointer / code xrefs; an address: who reads and writes it (--inline for mov/movabs stores)
xref -b BIN istr "text"                              # shorthand for refs --inline
xref -b BIN imm 24 --in 0xa1b50                      # immediate constants (--store, --cmp, --in FN)
xref -b BIN find --src src/loops.rs --calls 0x160bb0 # single-pass multi-predicate function search (--any K)
xref -b BIN find --insn 'divsd xmm*' --size 0x10..0x400 # functions containing matching instructions
xref -b BIN classes TShape --fields                  # Pascal and Delphi VMTs and records, .NET and IL2CPP types (--properties, --methods, --exact)
xref -b BIN resources                                # Free Pascal fpc.resources: forms, images, text
xref -b BIN sym Price --data                         # global variables: DWARF variables and .symtab objects
xref -b BIN c 0x401100 --type arg_1=TSettings        # a parameter's fields by name, once its class is stated
xref -b App.exe members                              # files a .NET bundle or resolver carries; open one with -b App.exe!NAME
xref -b App.exe members --out DIR                    # write them to files
```

### 结构体布局、位移与调用图

```text
xref -b BIN disp 0x20 0x28 --all                     # field loads/stores/leas (--write, --lea, --stride, --in FN)
xref -b BIN disp 0x48 --who-serializes               # the serialized key each access of a field is written under
xref -b BIN layout 0xa2270 --reg rsi --callees       # aggregate field offsets, widths, strides & 1-hop callees
xref -b BIN card 0xa2270                             # function summary card: inputs, exits, stores, callees (--json)
xref -b BIN field --keys c,m,e --write --writes-all-of m,e # serialized keys -> field layout & ranked writers
xref -b BIN callers 0xcafb0                          # direct calls/tail-jumps, address-taken & pointer-table xrefs
xref -b BIN calls 0xcafb0                            # outgoing calls and tail-jumps in instruction order
xref -b BIN calls 0xcafb0 --order                    # calls in program order inside their loops and conditions
xref -b BIN args 0xa2270 --max 20                    # constant & symbolic arguments across all call sites
xref -b BIN args 0xa2270 --filter 'rdx == 0'         # preflight probe filter against call-site arguments
xref -b BIN callargs 39 --arg r9                     # every call passing 39 in r9, grouped by callee
xref -b BIN path 0xc7fc0 0x160bb0 --depth 8          # shortest call chains between two functions
xref -b BIN path 0xc7fc0 --to-any 0x160bb0,0xa2270   # which of several targets are reachable within --depth
xref -b BIN path 0xc7fc0 0x160bb0 --via-vtables      # chains also through dyn calls, marked as candidates
xref -b BIN tree 0xd0aa0 --callers --depth 2         # indented caller/callee tree with panic source anchors
```

### 反汇编、伪 C、切片、Crate 导出与差异对比

```text
xref -b BIN asm 0xc7d60 --from A --to B              # annotated Intel disassembly (strings, slots, targets)
xref -b BIN c 0x9a8a0 --fields                       # structured typed pseudo-C (--out DIR for parallel batch export)
xref -b BIN slice 0xc7d60 --to fn_160bb0 --fields    # backward slice to target call, hex IP, offset, or string
xref -b BIN slice 0xc7d60 --to-field "+0x10 of rax@0xc7d60" # slice focused on accesses to a struct field
xref -b BIN dump --out DIR --src src/loops.rs        # parallel modular .c export grouped by panic source paths
xref -b App.dll dump --out DIR                       # every .NET method as pseudo-C#, an obfuscator's strings decrypted once
xref -b BIN match --other OLD_BIN 0xc7d60 --top 3    # relocate shifted stripped functions across two builds
xref -b BIN diff-c --other OLD_BIN 0xd57c0           # normalized cross-build pseudo-C LCS diff
xref -b BIN diff-c 0xd57c0 0xd5a00                   # two functions of one binary, callee names kept
```

### Rust 源代码位置与枚举跳转表

```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### 错误来源、来源信息与类型化数据
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Serde 结构、错误枚举、副本与构建变化
```text
xref -b BIN schema Query                             # serde shape of a type, variant or field and what it reads
xref -b BIN schema --diff OLD_BIN                    # serde fields and variants added, removed or changed
xref -b BIN errors "unclosed character class"        # every variant of an error enum: index, template, placeholders
xref -b BIN errors "queue is full" --diff OLD_BIN    # the same enum in another build: shifted, new, removed rows
xref -b BIN route slice                              # a variant's wire name -> enums, dispatch tables, handlers
xref -b BIN twins 0x18eec0                           # other monomorphized copies of one function, scored
xref -b BIN run 0x1234 --arg edi=0x2003              # run a function in an x86-64 interpreter (--mem, --stub, --cases)
xref changes OLD_BIN NEW_BIN --top 10                # one ranked report of what changed between two builds
```

### 性能剖析与离线跟踪
```text
xref -b BIN profile report app.xprof --by function --top 30 # summarize a recorded or imported profile
xref -b BIN profile annotate app.xprof 0x1234 --c    # sample shares on pseudo-C (or assembly without --c)
xref -b BIN profile diff before.xprof after.xprof    # compare two profiles normalized by their sample counts
xref -b OLD profile diff a.xprof b.xprof --other NEW # two builds, paired by symbol name (--windows-before/--windows-after: the same log blocks)
xref -b BIN profile report app.xprof --by thread     # each thread with its hottest functions
xref -b BIN profile report app.xprof --sort instructions # rows of a several-event recording ranked by another event
xref -b BIN profile report app.xprof --windows slow.txt --merge-windows # every window of a log as one report
xref -b BIN profile import perf.data --out app.xprof --pid PID # native perf.data / perf script import (bounded Intel PT)
xref -b BIN live heap --pid PID --interval 30s --out heap/ # anonymous memory by call stack; snapshots for profile diff
xref -b BIN live sched --pid PID --out wait.xprof    # off-CPU time by blocking stack; profile report / diff read it
xref -b BIN live alloc --pid PID --out alloc/        # alloc.xprof (bytes allocated) and live.xprof (bytes still live)
xref -b BIN symbolize --input addresses.txt --base 0x555555554000 # saved addresses/stacks -> static functions
xref -b BIN edges import --format perf --input stacks.perf.txt --out observed.json # observed call edges for callers/tree/path
```

---

<a name="architecture"></a>
## 架构设计

```mermaid
flowchart LR
    ELF["ELF / Mach-O / PE Image\nx86-64, arm64, i386\n(load maps, unwind, linkage)"] --> Span["Span & Runtime Discovery\n(.eh_frame FDEs + fallback,\npanic Location & helper map)"]
    Span --> Decode["Parallel Decode (rayon)\niced-x86 & AArch64 streams\n& jump-table recovery"]
    Decode --> Xref["Direct Xref & Layout Queries\nrefs / disp / layout / find /\ncallers / args / match"]
    Decode --> CFG["CFG & Region Structurer\nnatural loops, cold noreturn\ninlining & skip-flag guards"]
    CFG --> SSA["SSA Webs & Lifting\n128-bit widening ALU, carry/borrow,\nbidirectional types & SIB arrays"]
    SSA --> Emit["C Emitter, Slicer & Differ\nxref c / slice / dump / diff-c"]
```

---

<a name="recorded-performance"></a>
## 基准测试

由 `xref 0.0.5`（`stderr`）在 `AMD Ryzen 9 9950X`（16 核 / 32 线程，Linux 6.8 `x86_64`，热 OS 页面缓存）上分析剥离二进制 `xref.stripped`（`1.96 MB`，`1,974` 个函数，`0` 个符号）所报告的单次 CLI 执行挂钟时间（wall time）：

| 操作 | 命令 | ELF 加载 | 总耗时 |
|---|---|---:|---:|
| 二进制资产清单（`1,974` 个函数，`588` 处 panic 位置） | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| 全二进制字符串与指针交叉引用扫描 | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| 基于内嵌 panic 位置的 Rust 模块映射 | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| 过程间结构体内存布局恢复（1 跳被调用方） | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| 反向程序切片 + 字段偏移提示 | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| 跨构建函数匹配与归一化伪 C 差异对比 | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## 局限说明

- **支持的主机：** 静态命令可在 x86-64 和 ARM64 的 Linux、macOS、Windows 上运行。`live ...` 和性能分析录制仅适用于 Linux 或 macOS，不会出现在 Windows CLI 中。

- **支持的输入：** `x86-64` ELF 二进制和共享目标文件（`ET_EXEC`、`ET_DYN`）。从 v0.2.0 起还支持带 DWARF 展开信息的 thin 小端 x86-64 Mach-O 可执行文件、dylib 和 bundle；见 [Mach-O 输入](https://github.com/alex09x/xref/blob/main/docs/macho.md)。已发布的 v0.1.0 仅支持 ELF。从 v0.7.0 开始，thin arm64 Mach-O 为剖析而读取（符号和 `LC_FUNCTION_STARTS`，供 macOS 上的 `live profile`、`profile report` 和 `profile diff` 使用）。从 v0.9.0 开始，little-endian aarch64 ELF 和 thin arm64 Mach-O 二进制的代码会被解码，用于 `func`、`sym`、`refs`、`callers`、`calls`、`asm`、`src`、`where`、`files`、`stats`、`deps` 和 `data`；参见 [ARM64 代码分析](https://github.com/alex09x/xref/blob/main/docs/arm64.md)。从 v0.10.0 起也读取 PE32+ x86-64 可执行文件和 DLL：函数来自 `.pdata`，并读取导入、基址重定位和导出；从 v0.12.0 起按 Microsoft x64 调用约定读取其代码。参见 [PE32+ 输入](https://github.com/alex09x/xref/blob/main/docs/pe.md)。从 v0.13.0 起，还读取 PE32 和 ELF32 i386 映像、.NET 程序集、带有 `global-metadata.dat` 的 Unity IL2CPP 二进制、通用（fat）Mach-O 二进制（每次读取一个通过 `--arch` 选择的切片）以及仅有 compact unwind 的 x86-64 Mach-O 二进制。 参见 [32 位 x86 输入](https://github.com/alex09x/xref/blob/main/docs/i386.md), [.NET 程序集](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).在 i386 上，`card`、`callargs` 和其他提升代码的命令仍只读取 x86-64，被混淆器虚拟化的 .NET 方法在计算密钥或字符串时会被执行，但不会被还原为 C#。不支持 Mach-O i386、32 位 ARM 和大端输入。
- **函数边界发现：** 精确的函数跨度直接来源于 `.eh_frame` 栈展开表（在 `x86-64` 平台上，即使执行 `strip --strip-all`，`rustc`、`clang` 与 `gcc` 默认仍会生成该表），在缺失展开项时提供间隙/调用目标跨度回退机制。被完全剥离 `.eh_frame` 的二进制文件（`strip -R .eh_frame`）则依赖启发式跨度边界分析。
- **实时分析：** 仅限 Linux x86-64，每个会话一个目标可执行文件。共享库中的写入指令和调用者会被报告为目标可执行文件之外，不提供静态函数或写入值。`probe`、`watch` 和 `trace` 需要 perf 或 tracefs 的特权访问，并会在被观察进程中加入陷阱。`profile` 能否以非特权方式运行取决于内核的 `perf_event_paranoid` 策略、对目标进程的 ptrace 访问权限以及所选事件；其 `--trigger-probe` 模式需要系统级 perf 访问和可写的 tracefs。 例外是 `live profile`，它也可以通过 `sample` 在 Apple Silicon macOS 上运行（按整秒的定时器样本、帧指针栈、按帧计数）。`--follow-children`、`--comm` 和 `--argv-match` 只会加入同一可执行文件的进程。`sched` 和 `alloc` 需要特权 perf 或 tracefs 访问；`alloc` 每次分配器调用会让线程停下两次，能看到导出 `malloc` 和 `free` 的分配器，或通过符号找到链接进程序的 mimalloc 或 jemalloc。
- **序列化字段搜索：** 写入者排序是基于指令证据的启发式方法，并不能证明某个函数处理特定对象。全映像扫描有界（262,144 个函数、128 MiB 代码、边数和 30 秒预算），达到上限时会在覆盖信息中报告。
- **错误来源：** `origin` 按标签的值、宽度和布局的匹配程度排列候选位置并列出守卫条件；它不证明该位置会执行。传入标签最多追踪 `--arg-depth` 次调用和 64 个函数；由 16 或 32 字节向量加载移动的记录字段在该加载处列出，不再继续追踪。
- **Serde 结构、副本与执行：** `schema` 只识别 serde 派生宏写入的内容（手写的 `Deserialize` 不会留下这些痕迹），输出线上名称以及每个字段的读取代码所接受的值的种类（newtype 显示其包裹的内容，而不是它的 Rust 名称），并将每个字段名恰好作为键写入一次的函数视为序列化器。`route` 通过标签编码或分支数量把跳转表与枚举关联起来，因为去除符号的二进制文件中没有任何信息指明 `match` 所针对的枚举。`twins` 的得分和 related 行都是启发式结果，不能证明某个函数是副本。`run` 只执行单个线程，不支持系统调用、x87、MMX、AVX 以及 `fs`/`gs` 访问；动态加载器本应写入的值会使运行停止，除非用例提供了该值。被重命名为短键的 unit 或 newtype 变体没有 visitor，二进制文件中也不保留其 Rust 名称。
- **间接调用：** `path --via-vtables` 不知道具体类型，因此将存储在调用槽位偏移处的每个 vtable 方法视为可能的被调用函数；这些边是候选项并会被标记。`disp --who-serializes` 和 `variant --names-from` 从代码附近的字面量读取键和名称，因此无法找到运行时构造的键。
- **来源信息：** `deps` 只报告二进制文件嵌入的内容。未使用 `cargo-auditable` 构建的 Rust 二进制文件没有清单，工具不会从字符串猜测 crate；版本是记录的字符串，未与注册表或安全公告数据库核对。
- **静态伪 C 与偏移推断：** 参数签名（`arg_*`）、推断的指针/整数类型（`const void *`、`usize`、`unk64` 等）以及 `--fields` 偏移提示（`->f_<off>`）均为从机器码使用中进行的保守静态重构，并非 DWARF 源代码类型。未建模的 SIMD/系统指令将作为显式 `/* 0xaddr: ... */` 汇编注释内联保留，而绝不会被静默丢弃——请务必使用 `xref asm` 复核关键不变量。

---

<a name="development--testing"></a>
## 开发与测试

贡献指南见 [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md)。

问题或错误结果请以 [GitHub issue](https://github.com/alex09x/xref/issues/new/choose) 报告。从 v0.13.2 起，`xref --version` 会打印这个地址以及 issue 需要的内容：版本行（`xref -V` 只打印这一行）、操作系统、带完整输出的确切命令、你原本期望的结果，以及能复现问题的二进制文件或步骤。私有二进制文件请描述，不要附上。

运行测试时 `PATH` 中必须包含 `rustc`：端到端测试套件会将 `tests/fixtures/sample.rs` 编译为一个临时的 ELF 测试固件，并针对它验证各 CLI 子命令。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## 学术引用

机器可读的软件元数据见 [`CITATION.cff`](../CITATION.cff)。以下条目为最新的归档快照（`v0.14.19`）。

```bibtex
@software{panasenko_2026_25818132,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.19},
  doi          = {10.5281/zenodo.25818132},
  url          = {https://doi.org/10.5281/zenodo.25818132}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.19). Zenodo. https://doi.org/10.5281/zenodo.25818132 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## 许可证

版权所有 © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`)。

采用双重许可，可任选其一：
- **Apache License, Version 2.0**（[`LICENSE-APACHE`](../LICENSE-APACHE) 或 <http://www.apache.org/licenses/LICENSE-2.0>）
- **MIT License**（[`LICENSE-MIT`](../LICENSE-MIT) 或 <http://opensource.org/licenses/MIT>）

可根据您的意愿自由选择。
