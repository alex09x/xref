<!-- translation-source: 1b752facd971251e27c212d5b0de29f20b9dbfa1 -->

> [!NOTE]
> Это перевод официальной англоязычной документации [коммита 1b752fa](https://github.com/alex09x/xref/blob/1b752facd971251e27c212d5b0de29f20b9dbfa1/README.md). Каноническая и самая актуальная версия всегда доступна на [английском языке](https://github.com/alex09x/xref/blob/main/README.md).

<div align="center">

[English](https://github.com/alex09x/xref/blob/main/README.md) | **[Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md)** | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

<br/>

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**Сверхбыстрый инструмент для реверс-инжиниринга бинарных файлов ELF, Mach-O и PE (x86-64, arm64, i386), сборок .NET и игр Unity IL2CPP.**

Находите перекрёстные ссылки, восстанавливайте раскладку структур, стройте срезы программ и читайте структурированный псевдо‑C. Те же данные статического анализа помогают исследовать запущенные процессы в Linux x86-64.

Анализ бинарных файлов без предварительной индексации на чистом безопасном Rust (`#![forbid(unsafe_code)]`). Границы функций извлекаются напрямую из таблиц раскрутки стека `.eh_frame` (с запасным вычислением диапазонов), а запросы по всему бинарному файлу декодируются на всех ядрах процессора за считанные миллисекунды — даже для полностью очищенных (stripped) релизных сборок Rust, где таблицы символов пусты.

<br/>

[**Интерактивный верстак (xrefcode.com)**](https://xrefcode.com) · Автор: [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**Почему**](#why) · [**Установка**](#installation) · [**Быстрый старт**](#quick-start) · [**Записанные примеры**](#recorded-examples) · [**Справочник CLI**](#command-reference) · [**Архитектура**](#architecture) · [**Производительность**](#recorded-performance) · [**Ограничения**](#scope--limitations) · [**Цитирование**](#citation)

</div>

---

<a name="why"></a>
## Почему

Классические инструменты реверс-инжиниринга ориентированы на работу одного аналитика-человека, готового перед первым запросом ждать минуты, пока вся программа импортируется в базу данных. С бинарными файлами Rust, из которых удалены символы (stripped), ситуация ещё сложнее: символы удалены, строки представлены не завершающимися нулём срезами `(ptr, len)` в пулах `.rodata`, а паники при проверке границ массива дробят циклы на холодные рёбра графа управления, превращая вывод наивных декомпиляторов в нечитаемое спагетти из `goto`.

**XRef** (`xref`) создан для быстрого итеративного анализа как исследователями, так и автономными ИИ-агентами:

- **Без предварительного индекса и устаревающего кэша.** Команды анализа отображают ELF-образ в память, извлекают точные диапазоны функций из записей раскрутки `.eh_frame` (с автоматическим резервным определением границ) и сканируют функции параллельно через `rayon`. Исключение — `xref field`: он хранит необязательный индекс на диске, привязанный к содержимому входного файла и исполняемого файла xref, а также может воспроизвести сохранённый отчёт или обратиться к фоновому field daemon; оба привязаны к каноническому пути файла и его метаданным (устройство, inode, размер, время изменения содержимого и метаданных). Любое изменение приводит к их перестройке или обходу.
- **Нативный структурированный типизированный псевдо-C (`xref c`).** Поднимает машинный код x86-64 напрямую в читаемый C без внешних инструментов — восстанавливая неизменяемые сигнатуры параметров `arg_0..arg_5`, группы значений SSA с разделёнными диапазонами жизни (`ptr_*`, `v_*`, `slot_*`), поэлементную индексацию при адресации SIB, расширяющие однооперандные операции с 128-битными промежуточными значениями `mul`/`imul`/`div`/`idiv`, многоразрядные цепочки переноса/заёма `adc`/`sbb`, операции проверки переполнения знаковой арифметики и структурированные конструкции `if`/`else`/`while`/`do-while`/`switch`. Также восстанавливает скалярные операции SSE/AVX с плавающей точкой (параметры, возвраты и результаты вызовов `f32`/`f64`) и косвенные вызовы через постоянные vtable с условием выбора каждой цели. Распознаёт также библиотечный код: вызываемую функцию получения или вычисления записи `HashMap` и встроенный вызов chrono `timestamp_millis`, именуемый с его входными данными. Начиная с v0.14.8 в вызовах видны аргументы, которые остались в регистре или лежат на стеке, и числа `double`, которые принимают и возвращают указатели на функции и импорты.
- **Восстановление с учётом специфики очищенных бинарников Rust.** Распознаёт вспомогательные функции среды выполнения Rust в бинарниках без символов (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), вырезает точные строковые литералы `&str` `(ptr, len)`, сопоставляет дескрипторы `core::panic::Location` (`файл:строка:колонка`) с исходными путями в крейтах и восстанавливает ветви таблиц переходов `Display`.
- **Слайсинг и межсборочное сравнение (`xref slice`, `xref match`, `xref diff-c`).** Изолирует сбалансированные инструкции и условия ветвления, ведущие к определённому вызову или адресу инструкции IP, находит смещённые очищенные функции между сборками и сравнивает нормализованный псевдо-C с абстрагированием изменяющихся шестнадцатеричных адресов. Начиная с v0.14.7 срез прослеживает значения через циклы: в нём есть то, что один проход оставляет следующему, и каждый `return`, `break` или `goto`, от которого зависит, выполнится ли цель.
- **Поиск сериализованных полей (`xref field`).** Связывает строки сериализованных ключей со смещениями полей структуры с подтверждающими инструкциями и ранжирует функции-кандидаты, записывающие эти поля, при необходимости только через возвращённый, аргументный или загруженный указатель (`--writer-root`). Результаты — кандидаты с доказательствами, а не доказательство исходного типа.
- **Источники ошибок и константные аргументы (`xref origin`, `xref callargs`).** `origin` начинает с сообщения об ошибке и перечисляет код его построения: записи тега enum с совпадающими значением, шириной и расположением, преобразования изнутри наружу, вызовы, передающие тег в запись, и условия каждой точки. Переданный тег прослеживается через сохраняемые вызываемой функцией копии, вытеснения, объекты и указатели стека, позиции аргументов в стеке, копии в записи и циклы, позднее читающие эти записи по значению. `callargs` перечисляет вызовы с константой, группируя их по вызываемой функции. Точки являются кандидатами с доказательствами.
- **Происхождение и типизированные данные (`xref deps`, `xref data`).** Читает манифест зависимостей, встроенный [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) в бинарники Rust (`.dep-v0`), и список модулей Go (`.go.buildinfo`), а также строки компилятора/компоновщика и Build-ID; `data` читает типизированные значения (`u8`..`u64`, `f32`/`f64`, байты, строки) по виртуальному адресу.
- **Константы, порядок вызовов и достижимость (`xref const`, `xref calls --order`, `xref path`).** `const` ищет значение, а не его адрес: выровненные копии числа с плавающей точкой, целого числа или строки байтов в данных с инструкциями их загрузки, непосредственные значения с теми же битами и фрагменты, по которым код сравнивает строку байтов. `calls --order` сводит большую функцию к вызовам внутри окружающих их циклов и условий. `path --to-any` проверяет, каких из нескольких целей достигает функция; `--via-vtables` добавляет вызовы `dyn` как помеченные кандидатные рёбра ко всем методам vtable в этом слоте; если пути нет, команда называет косвенные вызовы, которые не удалось проследить. Начиная с v0.14.1 `--via-vtables` читает и код arm64, где вызов `dyn` выглядит как `ldr xN, [xM, #off]`, а затем `blr xN`. Начиная с v0.14.5 `refs ADDR` говорит о каждом совпадении, читает оно, пишет или берёт адрес, и находит глобальные переменные, к которым код с фиксированным адресом загрузки обращается через абсолютные операнды. Начиная с v0.14.6 условный переход в другую функцию считается вызовом в `calls`, `path` и `c`, а условие после `bt`, `tzcnt` или `cmpxchg` с `lock` читается как то, что проверила эта инструкция.
- **Варианты enum и ключи сериализации (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` перечисляет все ветви таблицы переходов с их вызовами и литералами и может взять имена ветвей из таблицы другого диспетчера (`--names-from`); `disp --who-serializes` называет ключ, под которым сериализуется поле структуры; `layout` перечисляет константы, с которыми сравнивается каждое поле.
- **Форматы serde и перечисления ошибок (`xref schema`, `xref errors`, `xref route`).** `schema` читает то, что derive-макросы serde оставляют в бинарном файле, и выводит форму каждого типа: поля в порядке объявления, поля, которые короткий ввод может опустить, и поля, которые сериализатор пропускает, варианты enum с индексами и способом тегирования, а также то, что несёт newtype-вариант; `--diff` сравнивает две сборки. `errors` по одному сообщению перечисляет все варианты enum ошибок с шаблоном сообщения каждого и сопоставляет строки двух сборок. `route` ведёт от имени варианта в протоколе к enum, которые его содержат, к таблицам переходов, диспетчеризующим по ним, и к обработчикам его ветви. Начиная с v0.14.1 enum, чьи варианты переименованы в короткие ключи, получает список ключей из `match`, ветки которого вызывают visitor его вариантов, и каждый ключ стоит рядом с вариантом Rust, который он строит. Начиная с v0.14.2 списки вариантов и имена полей находятся и в бинарнике, собранном старым rustc (1.88 и раньше). Начиная с v0.14.4 `schema` показывает и то, что хранит каждое поле: ширину числа, `option`, список, отображение или кортеж с их элементами либо тип, который там читается. Для сборки rustc 1.101 порядок полей берётся из derive `Debug` типа.
- **Копии, исполнение и изменения между сборками (`xref twins`, `xref run`, `xref changes`).** `twins` перечисляет другие мономорфизированные копии функции в том же бинарном файле с оценкой по общим местам паники, строкам, графу управления и вызываемым функциям. `run` исполняет одну функцию в интерпретаторе x86-64 на заданных регистрах, памяти и заглушках импортов и выводит, что она вернула или почему остановилась; сам входной бинарный файл никогда не запускается. `changes` читает две сборки и ранжирует различия: формы serde, таблицы ошибок, функции, у которых изменились константы или граф управления, и функции, найденные только в одной сборке.
- **Код ARM64 (`xref refs`, `xref asm`, `xref c`, `xref match`).** Начиная с v0.9.0 декодируются и бинарники aarch64 ELF и arm64 Mach-O: каждая страница `adrp` прослеживается до `add`, загрузки или записи, которая достраивает адрес, вызовы через stubs и записи PLT называются по импортам, а команды поиска, графа вызовов, листинга и строк исходника дают те же ответы, что на x86-64 сборке того же кода. Начиная с v0.13.0, `c` и `args` преобразуют код AArch64 по соглашению AAPCS64, а `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` и `twins` также работают с ним; `match` сопоставляет функции сборки arm64 с функциями сборки x86-64 из того же исходного кода. Начиная с v0.13.1, `c` на AArch64 не выводит имена регистров: значения объявляются с типами, регистры, прочитанные до записи, становятся параметрами (`x8` как `sret`), типы ячеек стека определяются по обращениям к ним, а имена C++ деманглируются. См. [анализ кода ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, имена из отладочной информации и вход Windows (`xref classes`, `xref resources`).** Начиная с v0.10.0 бинарник, сохранивший DWARF, но потерявший таблицу символов, получает имена функций, их границы и строки исходника из DWARF. В бинарнике Free Pascal `classes` перечисляет классы по их VMT с полями, свойствами и виртуальными слотами; `c` называет поля объекта метода (`arg_0->Market->Price`), читает строковые константы как литералы и, когда символов нет совсем, берёт имена методов из RTTI; `resources` перечисляет формы и файлы в `fpc.resources`. Читаются и исполняемые файлы и DLL PE32+ x86-64. Псевдо-C читает маски знака и модуля как `-x` и `fabs(x)`, умножение на магическое число как `/` или `%`, а также код x87. Начиная с v0.11.0, `c` также называет поля внутри поля-записи (`arg_0->Content.Price`) и поля объекта, приведённого через `as`. С v0.12.0 он также проходит по полям-указателям (`arg_0->Order->Price`), называет адреса полей (`&arg_0->Content`) и определяет тип временной переменной по присваиванию, которое доходит до каждой строки. Начиная с v0.13.0 исполняемые файлы Delphi Win64 читаются так же: `classes` читает VMT Delphi, для бинарника без символов имена методов берутся из таблиц методов классов, строковые константы читаются как литералы, `resources` перечисляет каталог ресурсов и формы в нём, `refs` находит текст UTF-16, а адрес RTTI читается как `TypeInfo(Name)`. Начиная с v0.13.1 вспомогательные функции модуля System получают имена по тому, что делает их код (`@AsClass`, `@GetMem`, `@UStrClr` и другие), результат приведения `as` получает тип своего класса, константы с плавающей точкой выводятся как значения, а `classes` перечисляет виртуальные методы и опубликованные свойства. Начиная с v0.13.3, виртуальные методы, объявленные библиотекой времени выполнения, получают имена, когда VMT класса содержит абстрактную заглушку там, где её ставит объявление (`TThread.Execute` и переопределение в классе-воркере), получают имена `System.ErrorAt` и `System.Error`, а double, чей знак меняет `pxor`, читается как `-x`. Начиная с v0.14.0, искажённые символы Free Pascal из `.symtab` читаются как имена модулей, классов и методов (где есть оба, побеждают имена из DWARF), `refs` находит и инструкции, которые держат значение текста или адреса как непосредственный операнд, `sym --data` перечисляет глобальные переменные, а псевдо-C называет их по адресам, и объект, который возвращает функция или хранит динамический массив, типизируется по DWARF. Начиная с v0.14.3 `c --type arg_1=TSettings` задаёт класс переменной вручную, а заголовок подсказывает класс, если все смещения, читаемые через параметр, являются его полями. Начиная с v0.14.5 `classes` показывает и записи Free Pascal, поля которых названы в расширенной RTTI, с глобальными переменными каждого типа, а псевдокод называет поля таких переменных; виртуальный вызов на объекте известного класса называет метод этого класса; `classes --exact` принимает имя целиком. Начиная с v0.14.6 `classes` показывает экземпляры обобщённых классов, например `TList<System.LongInt>`, а поля объекта, созданного конструктором, читаются по именам. См. [имена из DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) и [входы PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **Сборки .NET и Unity IL2CPP (`xref classes`, `xref c`).** Начиная с v0.13.0 сборка .NET читается по метаданным и IL: типы, методы и поля по именам, `refs` по пользовательским строкам и загружающим их `ldstr`, `callers` и `calls` по токенам вызовов, `asm` как IL с разрешёнными операндами, а `c` как псевдо-C#. Portable PDB рядом со сборкой добавляет строки исходника и локальные имена, а машинный код образа ReadyToRun получает имена методов, из которых он скомпилирован. В `GameAssembly.dll`, `GameAssembly.dylib` или `libil2cpp.so` игры Unity IL2CPP имена методов, экземпляры обобщённых типов, смещения полей и строковые литералы берутся из `global-metadata.dat`, поэтому `classes --fields` перечисляет структуры, а `c` называет поля. Начиная с v0.13.1, `c` выводит структурированный C# (`if`/`else`, циклы, `foreach`, `switch`), а распространённые приёмы обфускации устраняются без запуска сборки: константы сворачиваются, прокси-стабы читаются как методы, которым они передают вызов, строки расшифровываются вычислением дешифратора, а карты делегатов восстанавливаются из зашифрованного ресурса, используемого обфускатором во время выполнения. Если обфускатор расшифровывает строки через собственную виртуальную машину, xref статически выполняет эту среду в своём вычислителе IL, извлекая ключи и строки. Члены, переименованные обфускатором, получают имена по их роли (`set_Price`, `add_Changed`) с пометкой о том, что имена сгенерированы; `stats` сообщает, если сборка выглядит обфусцированной, и что осталось. Начиная с v0.13.3, имена членов заменяет только признак, который оставляет лишь обфускатор, а portable PDB рядом со сборкой сохраняет настоящие имена; машина состояний итератора читается как `yield return`; константы читаются как `true`, `false` и члены перечислений; статическое свойство библиотечного типа читается как свойство; `c --out DIR` и `dump --out DIR` пишут каждый метод в отдельный файл, расшифровывая строки один раз для всех. Начиная с v0.14.0, `members` перечисляет сборки, которые несёт образ: файлы однофайлового бандла .NET и сборки, которые резолвер расшифровывает из ресурсов, в том числе из контейнера, который расшифровывает и распаковывает обработчик `AppDomain.ResourceResolve`; каждая открывается как цель через `-b APP!NAME`. Тела методов, которые протектор держит зашифрованными, восстанавливаются запуском его инициализатора модуля в вычислителе, пишет ли он их поверх заглушек или отдаёт JIT из перехвата `compileMethod`; ключи расшифровщика, которые задаёт статический конструктор, сворачиваются; а машина состояний async-метода читается как `await`. Начиная с v0.14.4 восстановленное (тела методов и сборки) хранится на диске для следующей команды, `members --clear-cache` удаляет его, а `members --out DIR` записывает сборки в файлы. Начиная с v0.14.5 `c` сохраняет во временной переменной значение, прочитанное до того, как инструкция изменит его источник, поэтому `items[i++] = x` и обфусцированный код читаются в порядке выполнения; `callers` находит вызовы через экземпляр обобщённого типа; `classes --fields` печатает значения членов enum и констант; константа рядом со значением enum читается как его член. Начиная с v0.14.6 `return`, `break` и `continue` внутри `try`, `lock` или `foreach` печатаются как есть, а код после такой инструкции остаётся в листинге; асинхронные лямбды и локальные функции читаются как `await`; `callers` показывает и вызовы через метод интерфейса или базового класса, который метод реализует или переопределяет. См. [сборки .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32-битный x86 и универсальные бинарники (`xref c`, `xref args`, `--arch`).** Начиная с v0.13.0 загружаются образы PE32 и ELF32 i386: команды поиска, графа вызовов и листинга декодируют 32-битный код, а `c` и `args` читают функции cdecl, stdcall, fastcall и thiscall, различая их по `ret N` и регистрам, которые функция читает первыми. Универсальный (fat) Mach-O читается по одному срезу, выбранному через `--arch`, а x86-64 Mach-O только с compact unwind получает границы функций из начал функций. Начиная с v0.13.1 импортный thunk PE32 считается отдельной функцией, а вызов через него выводит импорт с аргументами. См. [32-битный x86](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [универсальные бинарники](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Структурированный вывод для агентов (`xref query`, `xref mcp`).** Версионированный JSON для одного неизменяемого образа: `info` начинает с первичного анализа (язык, инструменты сборки, встроенные зависимости, готовые следующие запросы), каждый ответ содержит уровень уверенности (`observed`, `derived`, `inferred`) и детерминированный ID доказательства, а содержимое бинарника помечается как недоверенные данные. `--compact` сокращает ответы MCP. Начиная с v0.14.4 код Windows x64, 32-битный x86 и .NET читается здесь так же, как в командной строке. Прежние версии читали его как код Linux x86-64: ответы `c`, полученные от них на таких файлах, не используйте.
- **Анализ запущенных процессов Linux (`xref live`).** Привязывает статический анализ к работающему процессу Linux x86-64: находит значения в его памяти, сопоставляет указатели времени выполнения со статическими функциями, подсчитывает вызовы и вызывающих с помощью ограниченных uprobes, называет инструкцию, которая пишет в поле, с помощью аппаратных точек наблюдения, записывает упорядоченные окна вызовов по потокам (`live trace`), ограниченные профили CPU (`live profile`, который также может следовать за порождёнными дочерними процессами и за каждым процессом, запущенным с заданным именем), показывает, где процесс ждёт (`live sched`: время вне CPU со стеками, в которых он заблокировался, переключения контекста, пробуждения и каждый системный вызов с его задержкой), выделения памяти по местам вызова (`live alloc`: число, байты и байты, всё ещё занятые к концу) и стеки вызовов, удерживающие анонимную память (`live heap`), — каждый результат указывает своё покрытие и ограничения. На macOS с Apple Silicon `live profile` снимает профиль процесса через системную утилиту `sample`.
- **Профили и офлайн-трассы (`xref profile`, `xref symbolize`, `xref edges`).** Сводит, аннотирует и сравнивает записи `.xprof`, называет кадры в разделяемых библиотеках, ядре и vDSO, разбивает сэмплы по потокам, импортирует `perf.data` (включая программы, запущенные через `perf record -- CMD`, и ограниченное декодирование Intel PT) и текст `perf script`, а также сопоставляет сохранённые стеки и наблюдённые рёбра вызовов с выбранным исполняемым файлом. `profile diff` сопоставляет функции библиотек и ядра по имени, поэтому удалённый `memset` показан как исчезнувший. Начиная с v0.13.1, `profile report --windows FILE --merge-windows` читает весь журнал окон как один отчёт (`--by-label` создаёт отдельный отчёт для каждой метки), а раскрутка стека ищет правила каждого кадра бинарным поиском по FDE, поэтому большой бинарник больше не замедляет отчёт. Начиная с v0.13.2, строки записи нескольких событий ранжируются по ведущему событию, а `profile report --sort EVENT` делает ведущим другое записанное событие: его столбец идёт первым, а `--top` оставляет строки, в которых у него больше всего отсчётов.

Ознакомьтесь со **114 неизменёнными записями запусков CLI** для самого очищенного `xref` на статическом интерактивном стенде на сайте **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## Установка

### Одной командой (Linux и macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

Скрипт сам выбирает способ: готовый бинарь для вашей платформы с проверкой опубликованного SHA-256 или `cargo install xref-code --locked`, если готового бинаря нет. `XREF_VERSION=v0.14.19` фиксирует релиз; `XREF_INSTALL_DIR` задаёт каталог (по умолчанию `/usr/local/bin`, если он доступен на запись, иначе `~/.local/bin`). При желании [прочитайте скрипт](https://xrefcode.com/install.sh) заранее.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

По умолчанию установщик использует `%LOCALAPPDATA%\Programs\xref` и добавляет его в пользовательский PATH. Переменная `XREF_VERSION` выбирает выпуск, а `XREF_INSTALL_DIR` задаёт каталог. Windows [ZIP](https://github.com/alex09x/xref/releases/latest) и контрольные суммы доступны на странице последнего выпуска.

### Homebrew (Linux и macOS)

Устанавливает предварительно скомпилированный бинарный файл `xref` напрямую из tap-репозитория [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) (компиляция через Cargo не требуется):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Готовые архивы релизов

Готовые архивы для `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` содержат `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` в Unix `.tar.gz` и Windows `.zip`; обе сборки GNU требуют `glibc >= 2.34`, musl подходит для старых Linux, а архивы macOS Intel, Linux ARM64, musl и Windows доступны начиная с v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo и `crates.io` (Linux, macOS и Windows)

Опубликовано на [`crates.io` под именем `xref-code`](https://crates.io/crates/xref-code), устанавливает бинарный CLI `xref` (требуется `rustc 1.88+` для цепочек `let` в редакции 2024; готовые бинарники также доступны через [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.19 --locked
```

---

<a name="quick-start"></a>
## Быстрый старт

Передавайте `-b <BINARY>` в каждой команде или задайте `XREF_BIN=/path/to/binary` для сессии оболочки. Адреса — статические VA образа в шестнадцатеричном виде с `0x` или десятичном; база RVA Mach-O — `__TEXT.vmaddr`. Начиная с v0.13.0 глобальная опция `--arch x86_64|arm64|arm64e` (или `XREF_ARCH`) выбирает срез универсального Mach-O; по умолчанию xref читает срез хоста, иначе единственный читаемый срез, а `stats` перечисляет все срезы. См. [универсальные бинарники](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## Использование с ИИ-агентами (MCP)

`xref mcp` запускает MCP-сервер только для чтения через stdio для одного бинарного файла и предоставляет инструмент `xref_query`. В аргументах `tools/call` запрос вложен в `request`, поэтому начните с `{"request":{"operation":"info"}}`. В командной строке запрос пишется без этой обёртки: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: добавьте это в `~/.codex/config.toml` (или в `config.toml` домашнего каталога Codex):

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: добавьте это в `.cursor/mcp.json` проекта или в глобальный `~/.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

См. [справочник MCP CLI](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) и [документацию по структурированным запросам](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## Живой анализ (Linux x86-64)

Начиная с версии v0.3.0, `xref live` связывает работающий процесс Linux x86-64 со статическим анализом его проверенного исполняемого файла. Передайте тот же ELF-файл через `-b`; xref проверяет его соответствие с `/proc/<pid>/exe` (по GNU build-id или SHA-256) перед преобразованием любых адресов.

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

- `maps`, `resolve` и `memscan` только читают `/proc/<pid>/maps` и `/proc/<pid>/mem` (требуются права ptrace к целевому процессу; сам процесс не останавливается).
- `probe` и `watch` открывают perf-события для целевого процесса и требуют привилегированного доступа perf (root или `CAP_PERFMON`). Каждое срабатывание является ловушкой (trap) внутри целевого процесса, поэтому держите окна наблюдения короткими на высоконагруженных процессах.
- `trace` использует изолированный экземпляр uprobe в `tracefs` и требует записываемого tracefs (обычно root); его окна закрываются на заданном адресе остановки или возврате и останавливаются по явным лимитам окон, событий и времени. `profile` собирает выборки через perf-события и завершается ошибкой, если политика ядра не разрешает запрошенные события, а не подменяет их молча. `heap` отслеживает системные вызовы управления памятью (`mmap`, `munmap`, `mremap`, `brk`) через точки трассировки ядра и разворачивает пользовательский стек при каждом вызове; он не перехватывает `malloc`. Учитывается только память, отображённая во время наблюдения xref, а память арены, повторно используемая последующим `malloc`, относится к стеку, который первоначально её расширил.
- `profile --follow-children` также снимает процессы, которые порождает (fork) профилируемый процесс (включая демон, запущенный через `fork`, `setsid` и второй `fork`); `--comm NAME` и `--argv-match TEXT` добавляют каждый процесс того же исполняемого файла, который запускается с таким именем или командной строкой, каждый со своей раскладкой адресов.
- `sched` записывает переключения контекста и точки трассировки `raw_syscalls`: время вне CPU по стеку, в котором поток заблокировался (включая библиотечный вызов, например `libc.so.6:poll`), добровольные и вытесненные переключения, пробуждения в секунду и гистограммы задержек по вызовам. `alloc` ставит uprobes на `malloc`, `calloc`, `realloc` и `free` аллокатора и раскручивает стек каждого выделения; учитывается только внешний вызов аллокатора в потоке. Оба пишут записи `.xprof` для `profile report` и `profile diff`.
- `stat` считает события без сэмплирования, одним счётчиком perf на поток и событие, как `perf stat`: `--pid` считает каждый поток вместе с потоками, которые он создаёт, `--tid` только сам поток. Его JSON хранит время включения и работы каждого счётчика, а `xref stat diff` сравнивает прогоны двух сборок с разбросом каждой стороны, для A/B-проверки.
- `profile` с повторённым `--event` записывает до четырёх событий за одну сессию, у каждого свой сэмплер на поток, а отчёты дают по колонке на событие, промахи кэша на тысячу циклов и инструкции на цикл. `profile report --by callsite --of FUNCTION` раскладывает горячую leaf-функцию вроде `memcpy` по вызовам, которые в неё вошли: у каждого inline-цепочка из DWARF и константные аргументы вызова. Строки ранжируются по первому записанному событию; `profile report --sort instructions` ранжирует их по другому, и тогда его столбец идёт первым.
- `profile report --of FUNCTION` читает сэмплы, прошедшие через одну функцию, с учётом inline-кадров из DWARF: `--by line` даёт её собственные строки с обобщённым экземпляром, встроенным на каждой, `--by caller` даёт вызвавший её кадр (в том числе для библиотечной функции вроде `memcmp`), а `--by caller-path --depth N` даёт цепочки над ней. `--exclude PATTERN` убирает проход, которого нет на измеряемом пути, и сообщает, сколько он занимал. `profile diff --other` сопоставляет две сборки по именам символов, а `--windows-before`/`--windows-after` сравнивают два прогона по окнам лога, которые есть у обоих, например по высотам блоков. При нескольких событиях `--json` даёт в каждой строке счётчики каждого события. `live alloc` также трассирует mimalloc или jemalloc, слинкованные в Rust-программу, по их собственным точкам входа.
- На macOS (Apple Silicon) `live profile` запускает `/usr/bin/sample` для процесса и проверяет `LC_UUID` бинарного файла; из arm64 Mach-O читаются только символы и начала функций, поэтому `profile report` и `profile diff` работают, а `annotate` — нет.
- Результаты чётко разделяют наблюдение и логический вывод: нулевое число событий охватывает только указанное окно и потоки, найденная инструкция записи является кандидатом с явным уровнем достоверности, а отброшенные события или поздно подключённые потоки делают счётчики нижней оценкой.

Пошаговая записанная сессия (поиск в памяти → статическая функция → счётчики вызовов → запись в поле → перемещение буфера): **[Интерактивный сценарий живого анализа (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. Контракт и ограничения: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## Записанные примеры

Все приведённые ниже примеры представляют собой полные, неотредактированные запуски, снятые на файле `xref.stripped` (`1 962 608` байт, `0` символов, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) и проверенные в CI на построчное совпадение с `docs/recorded-data.js` (с точностью до пробелов в концах строк).

### 1. Структурированный типизированный псевдо-C с подсказками смещений полей (`xref c --fields`)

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

### 2. Межпроцедурное восстановление раскладки структур (`xref layout --callees`)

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

### 3. Обратный срез программы (`xref slice`)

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

### 4. Межсборочное сопоставление и сравнение нормализованного псевдо-C (`xref diff-c`)

Строки с отступом `  ...` ниже выводятся непосредственно командой `xref diff-c` для обозначения неизменённых нормализованных строк вне фрагмента диффа:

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
## Справочник команд

[Дополнительные режимы](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md): поиск стековых смещений и вывод с сохранением меток переходов.

[Структурированные запросы и локальный MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md) дают программный доступ к тому же ядру анализа.

[Ограниченные расследования](https://github.com/alex09x/xref/blob/main/docs/investigations.md) связывают строки, ссылки, вызовы, данные об аргументах и явно выбранный срез, сохраняя альтернативы и ограничения.

[Исследование происхождения полей](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) различает адреса относительно входного регистра и загруженные значения, сохраняя инструкции обращений к памяти и вызываемых функций.

### Инвентаризация, символы и перекрёстные ссылки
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

### Раскладка структур, смещения и графы вызовов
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

### Дизассемблирование, псевдо-C, срезы, экспорт крейта и сравнение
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

### Исходные файлы Rust и таблицы переходов enum
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Источники ошибок, происхождение и типизированные данные
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Формы serde, перечисления ошибок, копии и изменения между сборками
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

### Профили и офлайн-трассы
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
## Архитектура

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
## Измеренная производительность

Реальное время выполнения команд CLI (по данным `stderr`), зарегистрированное версией `xref 0.0.5` на процессоре `AMD Ryzen 9 9950X` (16 ядер / 32 потока, Linux 6.8 `x86_64`, прогретый страничный кэш ОС) при анализе очищенного бинарного файла `xref.stripped` (`1.96 MB`, `1 974` функции, `0` символов):

| Операция | Команда | Загрузка ELF | Общее время |
|---|---|---:|---:|
| Инвентаризация бинарника (`1 974` функции, `588` мест паник) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Поиск перекрёстных ссылок на строки и указатели по всему файлу | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Сопоставление модулей Rust по встроенным дескрипторам паник | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Межпроцедурное восстановление раскладки структур (1 уровень вызовов) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Обратный срез программы + подсказки смещений полей | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Сопоставление функций между сборками и дифф нормализованного псевдо-C | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## Область применения и ограничения

- **Поддерживаемые системы:** Статические команды работают в Linux, macOS и Windows на x86-64 и ARM64. `live ...` и запись профилей доступны только в Linux или macOS и отсутствуют в Windows CLI.

- **Поддерживаемый вход:** исполняемые файлы и библиотеки `x86-64` ELF (`ET_EXEC`, `ET_DYN`). Начиная с v0.2.0 поддерживаются тонкие little-endian x86-64 Mach-O: executables, dylibs и bundles с DWARF unwind; см. [входы Mach-O](https://github.com/alex09x/xref/blob/main/docs/macho.md). Опубликованная v0.1.0 поддерживает только ELF. Начиная с v0.7.0 тонкий arm64 Mach-O читается для профилей (символы и `LC_FUNCTION_STARTS`, для `live profile` на macOS, `profile report` и `profile diff`). Начиная с v0.9.0 код little-endian aarch64 ELF и тонких arm64 Mach-O декодируется для `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` и `data`; см. [анализ кода ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md). Начиная с v0.10.0 читаются исполняемые файлы и DLL PE32+ x86-64: функции из `.pdata`, импорты, базовые релокации и экспорты; начиная с v0.12.0 их код читается по соглашению о вызовах Microsoft x64. См. [входы PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md). Начиная с v0.13.0 также читаются образы PE32 и ELF32 i386, сборки .NET, бинарники Unity IL2CPP с `global-metadata.dat`, универсальные (fat) Mach-O (по одному срезу, выбранному через `--arch`) и x86-64 Mach-O только с compact unwind. См. [32-битный x86](https://github.com/alex09x/xref/blob/main/docs/i386.md), [сборки .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). На i386 `card`, `callargs` и другие команды преобразования кода по-прежнему читают только x86-64, а метод .NET, виртуализированный обфускатором, выполняется, если он вычисляет ключи или строки, но не преобразуется обратно в C#. Mach-O i386, 32-битный ARM и big-endian не поддерживаются.
- **Определение границ функций:** точные границы функций извлекаются из таблиц раскрутки стека `.eh_frame` (генерируются по умолчанию компиляторами `rustc`, `clang` и `gcc` под `x86-64` даже при запуске `strip --strip-all`), с переходом на эвристический расчёт интервалов по промежуткам и адресам вызовов при их отсутствии. Для бинарников, из которых секция `.eh_frame` удалена принудительно (`strip -R .eh_frame`), границы определяются эвристически.
- **Живой анализ:** только Linux x86-64, один целевой исполняемый файл на сессию. Инструкции записи и вызывающие функции внутри разделяемых библиотек помечаются как находящиеся вне целевого исполняемого файла, без статической функции и записанного значения. `probe`, `watch` и `trace` требуют привилегированного доступа к perf или tracefs и добавляют ловушки в наблюдаемый процесс. Может ли `profile` работать без привилегий, зависит от политики ядра `perf_event_paranoid`, ptrace-доступа к целевому процессу и выбранных событий; режиму `--trigger-probe` нужен системный доступ к perf и записываемый tracefs. Исключение — `live profile`, который также работает на macOS с Apple Silicon через `sample` (сэмплы по таймеру за целые секунды, стеки по указателям кадров, счётчики на кадр). `--follow-children`, `--comm` и `--argv-match` добавляют процессы только того же исполняемого файла. `sched` и `alloc` требуют привилегированного доступа к perf или tracefs; `alloc` останавливает поток дважды на каждый вызов аллокатора и видит аллокатор, экспортирующий `malloc` и `free`, или mimalloc и jemalloc, слинкованные в программу, которые он находит по символам.
- **Поиск сериализованных полей:** ранжирование записывающих функций — эвристика по свидетельствам инструкций, а не доказательство того, что функция работает с данным объектом. Сканирование всего образа ограничено (262 144 функции, 128 МиБ кода, бюджеты рёбер и 30 секунд) и сообщает в покрытии, если лимит был достигнут.
- **Источники ошибок:** `origin` перечисляет кандидатов, ранжированных по совпадению значения, ширины и расположения тега, с условиями их выполнения; это не доказывает выполнение точки. Переданный тег отслеживается не более чем через `--arg-depth` вызовов и 64 функции; поле записи, перемещённое 16- или 32-байтовой векторной загрузкой, указывается в ней и далее не отслеживается.
- **Формы serde, копии и исполнение:** `schema` распознаёт только то, что пишут derive-макросы serde (написанный вручную `Deserialize` ничего из этого не оставляет), выводит имена в протоколе и вид значения, которое принимает читатель поля (newtype показан как его содержимое, без имени в Rust), и считает сериализатором функцию, которая записывает каждое имя поля ровно один раз как ключ. `route` связывает таблицу переходов с enum по кодированию тега или по числу ветвей, поскольку в бинарном файле без символов ничто не называет enum, по которому идёт `match`. Оценка `twins` и строки related эвристические и не доказывают, что функция является копией. `run` исполняет один поток без системных вызовов, x87, MMX, AVX и обращений через `fs`/`gs`; значение, которое записал бы динамический загрузчик, останавливает выполнение, если его не задаёт сам случай. У варианта unit или newtype, переименованного в короткий ключ, нет своего visitor, и имени Rust для него в бинарнике нет.
- **Косвенные вызовы:** `path --via-vtables` считает каждый метод vtable, хранящийся по смещению слота вызова, возможной вызываемой функцией, не зная конкретного типа; такие рёбра помечаются как кандидаты. `disp --who-serializes` и `variant --names-from` читают ключи и имена из литералов рядом с кодом, поэтому ключ, созданный во время выполнения, не обнаруживается.
- **Происхождение:** `deps` сообщает только встроенное в бинарник. В бинарнике Rust, собранном без `cargo-auditable`, манифеста нет, и крейты не угадываются по строкам; версии — записанные строки без проверки по реестру или базе предупреждений.
- **Статический псевдо-C и вывод смещений:** сигнатуры параметров (`arg_*`), выведенные типы указателей/целых чисел (`const void *`, `usize`, `unk64` и т. д.) и подсказки смещений флага `--fields` (`->f_<off>`) представляют собой консервативные статические реконструкции на основе использования в машинном коде, а не отладочные типы DWARF. Несмоделированные инструкции SIMD и системные команды сохраняются как явные комментарии на ассемблере вида `/* 0xaddr: ... */`, а не отбрасываются — обязательно перепроверяйте критически важные инварианты с помощью `xref asm`.

---

<a name="development--testing"></a>
## Разработка и тестирование

Правила участия описаны в [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md).

О проблеме или неверном результате сообщайте в [GitHub issue](https://github.com/alex09x/xref/issues/new/choose). Начиная с v0.13.2, `xref --version` печатает этот адрес и то, что нужно в issue: строку версии (`xref -V` печатает только её), операционную систему, точную команду с полным выводом, что вы ожидали вместо этого, и бинарник или шаги, которые воспроизводят проблему. Приватный бинарник опишите, а не прикладывайте.

При запуске тестов компилятор `rustc` должен быть доступен в переменной окружения `PATH`: сквозной набор тестов компилирует `tests/fixtures/sample.rs` во временный тестовый ELF-файл и проверяет подкоманды CLI на нём.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## Цитирование

Запись ниже представляет собой последний заархивированный снимок (`v0.14.18`).

```bibtex
@software{panasenko_2026_25769052,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.18},
  doi          = {10.5281/zenodo.25769052},
  url          = {https://doi.org/10.5281/zenodo.25769052}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.18). Zenodo. https://doi.org/10.5281/zenodo.25769052 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## Лицензия

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Распространяется по двойной лицензии на выбор:
- **Лицензия Apache, версия 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) или http://www.apache.org/licenses/LICENSE-2.0)
- **Лицензия MIT** ([`LICENSE-MIT`](../LICENSE-MIT) или http://opensource.org/licenses/MIT)

по вашему выбору.
