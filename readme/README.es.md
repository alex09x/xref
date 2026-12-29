<!-- translation-source: 189ef84346a4e8bee048308e49402da1048d677f -->
> Este documento es una traducción de la versión en inglés disponible en el commit [`189ef84`](https://github.com/alex09x/xref/blob/189ef84346a4e8bee048308e49402da1048d677f/README.md). La versión canónica y más actualizada siempre se encuentra en el [README en inglés](https://github.com/alex09x/xref/blob/main/README.md).

<div align="center">

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [**Español**](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

</div>

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**Herramienta ultrarrápida de ingeniería inversa para binarios ELF, Mach-O y PE (x86-64, arm64, i386), ensamblados .NET y juegos Unity IL2CPP.**

Encuentra referencias cruzadas, recupera la disposición de las estructuras, genera cortes de programas y lee pseudo-C estructurado. Usa la misma evidencia del análisis estático para examinar procesos en ejecución en Linux x86-64.

Análisis de binarios sin indexación previa en Rust seguro puro (`#![forbid(unsafe_code)]`). Los límites de funciones se obtienen directamente de las tablas de desenrollado `.eh_frame` (con alternativa basada en tramos de código) y las consultas sobre binarios completos se decodifican a través de todos los núcleos de CPU en milisegundos — incluso en binarios de Rust optimizados totalmente despojados de símbolos (*stripped*), donde las tablas de símbolos están vacías.

<br/>

[**Banco de pruebas interactivo (xrefcode.com)**](https://xrefcode.com) · Por [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**Por qué**](#why) · [**Instalación**](#installation) · [**Inicio rápido**](#quick-start) · [**Ejemplos grabados**](#recorded-examples) · [**Referencia de comandos**](#command-reference) · [**Arquitectura**](#architecture) · [**Rendimiento**](#recorded-performance) · [**Limitaciones**](#scope--limitations) · [**Cita**](#citation)

</div>

---

<a name="why"></a>
## Por qué

Las suites tradicionales de ingeniería inversa asumen la presencia de un analista interactivo dispuesto a esperar minutos a que se complete una importación previa de la base de datos de todo el programa antes de hacer la primera pregunta. Los binarios de Rust sin símbolos (*stripped*) empeoran esto: los símbolos desaparecen, las cadenas son fragmentos `(ptr, len)` no terminados en NUL alojados en bloques de `.rodata`, y los pánicos por comprobación de límites fracturan los bucles en ramificaciones frías que convierten a los descompiladores ingenuos en un espagueti ilegible de `goto`.

**XRef** (`xref`) está diseñado para una investigación iterativa y rápida, tanto por especialistas en ingeniería inversa como por agentes autónomos de IA:

- **Sin índice previo ni caché obsoleta.** Los comandos de análisis mapean la imagen ELF en memoria, extraen rangos exactos de funciones de los registros de desenrollado `.eh_frame` (con respaldo automático de límites) y recorren las funciones en paralelo mediante `rayon`. La excepción es `xref field`: mantiene un índice opcional en disco vinculado al contenido de la entrada y del ejecutable de xref, y puede reproducir un informe guardado o consultar a un field daemon en segundo plano, ambos vinculados a la ruta canónica del archivo y a sus metadatos (dispositivo, inodo, tamaño, tiempos de modificación y de cambio). Cualquier cambio los reconstruye o los omite.
- **Pseudo-C nativo estructurado y tipado (`xref c`).** Eleva el código máquina x86-64 directamente a C legible sin herramientas externas — recuperando firmas inmutables `arg_0..arg_5`, redes de rangos de vida SSA (`ptr_*`, `v_*`, `slot_*`), arrays con direccionamiento SIB e indexación por elementos, operaciones de ensanchamiento de 1 operando de `128-bit` `mul`/`imul`/`div`/`idiv`, cadenas de acarreo/préstamo de precisión múltiple `adc`/`sbb`, intrínsecos de desbordamiento aritmético con signo y regiones estructuradas `if`/`else`/`while`/`do-while`/`switch`. También recupera operaciones escalares SSE/AVX de punto flotante (parámetros, retornos y resultados de llamada `f32`/`f64`) y llamadas indirectas mediante vtables constantes, con la condición de rama que selecciona cada destino. También reconoce código de bibliotecas: una función llamada que obtiene o calcula una entrada de `HashMap` y un `timestamp_millis` de chrono insertado en línea, nombrado con sus entradas. Desde v0.14.8, las llamadas muestran los argumentos que siguen en un registro o están en la pila, y los `double` que reciben y devuelven los punteros a función y las importaciones.
- **Recuperación informada para binarios Rust sin símbolos.** Reconoce las funciones auxiliares en tiempo de ejecución de Rust despojadas de símbolos (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), segmenta literales exactos `&str` de tipo `(ptr, len)`, mapea descriptores `core::panic::Location` (`file:line:col`) a las rutas de los crates originales y resuelve las ramas de tablas de salto para `Display`.
- **Segmentación y comparación entre compilaciones (`xref slice`, `xref match`, `xref diff-c`).** Aísla instrucciones balanceadas y condiciones de control que alcanzan una llamada o IP de instrucción exacta, reubica funciones sin símbolos desplazadas entre distintas compilaciones y compara mediante diff el pseudo-C normalizado abstrayendo las direcciones hexadecimales volátiles. Desde v0.14.7, un slice sigue los valores a través de los bucles: contiene lo que una pasada deja para la siguiente y cada `return`, `break` o `goto` que decide si el objetivo se ejecuta.
- **Búsqueda de campos serializados (`xref field`).** Relaciona cadenas de claves serializadas con desplazamientos de campos de estructuras mediante instrucciones testigo y clasifica funciones candidatas que escriben esos campos, opcionalmente solo las que escriben a través de un puntero devuelto, de argumento o cargado (`--writer-root`). Los resultados son candidatos con su evidencia, no una prueba del tipo fuente.
- **Orígenes de errores y argumentos constantes (`xref origin`, `xref callargs`).** `origin` parte de un mensaje de error y enumera el código que lo construye: escrituras de su etiqueta de enum con valor, ancho y diseño coincidentes, conversiones de dentro hacia fuera, llamadas que pasan la etiqueta a la escritura y condiciones que protegen cada sitio. Sigue la etiqueta a través de copias preservadas por el callee, derrames, objetos y punteros de pila, posiciones de argumentos en pila, copias en registros y bucles que luego leen esos registros por valor. `callargs` enumera cada llamada que pasa una constante, agrupada por función llamada. Los sitios son candidatos con su evidencia.
- **Procedencia y datos tipados (`xref deps`, `xref data`).** Lee el manifiesto de dependencias que [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) incrusta en binarios Rust (`.dep-v0`) y la lista de módulos Go (`.go.buildinfo`), junto con cadenas del compilador/enlazador y el Build-ID; `data` lee valores tipados (`u8`..`u64`, `f32`/`f64`, bytes, cadenas) en una dirección virtual.
- **Constantes, orden de llamadas y alcanzabilidad (`xref const`, `xref calls --order`, `xref path`).** `const` busca un valor en vez de su dirección: copias alineadas de un número flotante, entero o cadena de bytes en los datos con las instrucciones que las cargan, inmediatos con los mismos bits y fragmentos con los que el código compara una cadena de bytes. `calls --order` reduce una función grande a sus llamadas dentro de los bucles y condiciones que las rodean. `path --to-any` comprueba a cuáles de varios destinos llega una función; `--via-vtables` añade llamadas `dyn` como aristas candidatas a cada método de vtable en esa ranura y las marca como tales; si no hay ruta, indica las llamadas indirectas que no pudo seguir. Desde v0.14.1, `--via-vtables` también lee código arm64, donde una llamada `dyn` es `ldr xN, [xM, #off]` seguida de `blr xN`. Desde v0.14.5, `refs ADDR` dice si cada resultado lee, escribe o toma la dirección, y encuentra las variables globales que el código enlazado en una dirección fija nombra con operandos absolutos. Desde v0.14.6, un salto condicional a otra función es una llamada en `calls`, `path` y `c`, y una condición tras `bt`, `tzcnt` o un `cmpxchg` con `lock` se lee como lo que comprobó esa instrucción.
- **Variantes de enum y claves serializadas (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` enumera cada rama de una tabla de saltos con sus llamadas y literales, y puede nombrarlas a partir de la tabla de otro despachador (`--names-from`); `disp --who-serializes` indica la clave bajo la que se serializa un campo de una estructura; `layout` enumera las constantes con las que se compara cada campo.
- **Formatos de serde y enums de error (`xref schema`, `xref errors`, `xref route`).** `schema` lee lo que las macros derive de serde dejan en un binario e imprime la forma de cada tipo: los campos en orden de declaración, los que una entrada corta puede omitir y los que el serializador omite, las variantes de un enum con sus índices y su etiquetado, y lo que transporta una variante newtype; `--diff` compara dos compilaciones. `errors` lista todas las variantes de un enum de error a partir de uno de sus mensajes, con la plantilla de mensaje de cada una, y empareja las filas de dos compilaciones. `route` va del nombre de una variante en el formato de transmisión a los enums que la contienen, las tablas de saltos que despachan sobre ellos y los manejadores de su rama. Desde v0.14.1, un enum cuyas variantes se renombran a claves cortas obtiene su lista de claves del `match` cuyas ramas llaman a los visitors de sus variantes, de modo que cada clave aparece junto a la variante de Rust que construye. Desde v0.14.2, un binario compilado con un rustc más antiguo (1.88 o anterior) también da sus listas de variantes y nombres de campos. Desde v0.14.4, `schema` también muestra qué contiene cada campo: el ancho de un número, un `option`, una lista, mapa o tupla con sus elementos, o el tipo que se lee ahí. En un binario compilado con rustc 1.101 lee el orden de los campos del `Debug` derivado del tipo.
- **Copias, ejecución y cambios entre compilaciones (`xref twins`, `xref run`, `xref changes`).** `twins` lista las demás copias monomorfizadas de una función en el mismo binario, puntuadas por las ubicaciones de pánico, cadenas, flujo de control y funciones llamadas que comparten. `run` ejecuta una función en un intérprete x86-64 con los registros, la memoria y las importaciones simuladas que se le den, e imprime lo que devuelve o por qué se detuvo; el binario de entrada nunca se ejecuta. `changes` lee dos compilaciones y ordena lo que difiere: formas de serde, tablas de errores, funciones cuyas constantes o flujo de control cambiaron y funciones que solo están en una compilación.
- **Código ARM64 (`xref refs`, `xref asm`, `xref c`, `xref match`).** Desde v0.9.0 también se decodifican binarios aarch64 ELF y Mach-O arm64: cada página `adrp` se sigue hasta el `add`, la carga o el almacenamiento que completa la dirección, las llamadas a través de stubs y entradas PLT se nombran por sus importaciones, y los comandos de búsqueda, grafo de llamadas, listado y líneas de código fuente dan las mismas respuestas que en una compilación x86-64 del mismo código. Desde v0.13.0, `c` y `args` traducen código AArch64 según AAPCS64, y `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` y `twins` también funcionan con él; `match` empareja las funciones de una compilación arm64 con las de una compilación x86-64 del mismo código fuente. Desde v0.13.1, `c` en AArch64 no muestra nombres de registros: declara y tipa los valores, los registros leídos antes de escribirse son los parámetros (`x8` como `sret`), las posiciones de pila se tipan según sus accesos y se desmanglan los nombres de C++. Consulte [Análisis de código ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, nombres de depuración y entradas de Windows (`xref classes`, `xref resources`).** Desde v0.10.0, un binario que conservó su DWARF pero perdió su tabla de símbolos toma del DWARF los nombres de sus funciones, sus rangos y sus líneas de código fuente. En un binario de Free Pascal, `classes` lista las clases a partir de sus VMT con sus campos, propiedades y ranuras virtuales; `c` nombra los campos del objeto de un método (`arg_0->Market->Price`), lee las constantes de cadena como literales y, cuando el binario no tiene ningún símbolo, nombra los métodos a partir de la RTTI; `resources` lista los formularios y archivos de `fpc.resources`. También se leen ejecutables y DLL PE32+ x86-64. El pseudo-C lee las máscaras de signo y de valor absoluto como `-x` y `fabs(x)`, una multiplicación por un número mágico como `/` o `%`, y el código x87. Desde v0.11.0, `c` también nombra los campos dentro de un campo de tipo registro (`arg_0->Content.Price`) y los de un objeto convertido con `as`. Desde v0.12.0 también sigue los campos de puntero tipado (`arg_0->Order->Price`), nombra las direcciones de campos (`&arg_0->Content`) y tipa una variable temporal según la asignación que llega a cada línea. Desde v0.13.0, los ejecutables Delphi Win64 se leen del mismo modo: `classes` lee las VMT de Delphi, los métodos de un binario sin símbolos se nombran a partir de las tablas de métodos de clase, las constantes de cadena se leen como literales, `resources` lista el directorio de recursos y sus formularios, `refs` encuentra texto UTF-16 y una dirección RTTI se lee como `TypeInfo(Name)`. Desde v0.13.1, las funciones auxiliares de la unidad System se nombran según lo que hace su código (`@AsClass`, `@GetMem`, `@UStrClr` y otras), el resultado de una conversión `as` recibe el tipo de su clase, las constantes flotantes se imprimen como valores y `classes` lista métodos virtuales y propiedades publicadas. Desde v0.13.3, los métodos virtuales que declara la biblioteca en tiempo de ejecución reciben nombre cuando la VMT de la clase tiene el stub abstracto donde lo pone la declaración (`TThread.Execute` y su redefinición en una clase de trabajo), `System.ErrorAt` y `System.Error` reciben nombre, y un double negado con `pxor` se lee como `-x`. A partir de v0.14.0, los símbolos decorados de Free Pascal en `.symtab` se leen como nombres de unidad, clase y método (donde existen ambos, ganan los nombres de DWARF), `refs` también encuentra las instrucciones que llevan el valor de un texto o de una dirección como inmediato, `sym --data` lista las variables globales y el pseudo-C las nombra en sus direcciones, y el objeto que devuelve una función o contiene un array dinámico se tipa desde DWARF. Desde v0.14.3, `c --type arg_1=TSettings` indica a mano la clase de una variable, y la cabecera sugiere una clase cuando todos los desplazamientos leídos a través de un parámetro son campos suyos. Desde v0.14.5, `classes` también lista los registros de Free Pascal cuya RTTI extendida nombra sus campos, con las variables globales de cada tipo, y el pseudo-C nombra los campos de esas variables; una llamada virtual sobre un objeto de clase conocida nombra el método de esa clase; y `classes --exact` toma un nombre completo. Desde v0.14.6, `classes` lista las instancias de clases genéricas como `TList<System.LongInt>`, y los campos de un objeto creado por un constructor se leen por su nombre. Consulta [nombres desde DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) y [entradas PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **Ensamblados .NET y Unity IL2CPP (`xref classes`, `xref c`).** Desde v0.13.0, un ensamblado .NET se lee mediante sus metadatos e IL: tipos, métodos y campos por nombre, `refs` sobre las cadenas de usuario y cada `ldstr` que las carga, `callers` y `calls` mediante tokens de llamada, `asm` como IL con operandos resueltos y `c` como pseudo-C#. Un PDB portable junto al ensamblado añade líneas de código fuente y nombres locales, y el código nativo de una imagen ReadyToRun recibe los nombres de los métodos de los que se compiló. Los nombres de métodos, instancias genéricas, desplazamientos de campos y literales de cadena de `GameAssembly.dll`, `GameAssembly.dylib` o `libil2cpp.so` de un juego Unity IL2CPP se obtienen de `global-metadata.dat`, de modo que `classes --fields` lista las estructuras y `c` nombra los campos. Desde v0.13.1, `c` imprime C# estructurado (`if`/`else`, bucles, `foreach`, `switch`) y deshace formas comunes de ofuscación sin ejecutar el ensamblado: pliega constantes, lee los stubs proxy como los métodos a los que redirigen, descifra cadenas evaluando el descifrador y recupera los mapas de delegados que un ofuscador construye en ejecución a partir de un recurso cifrado. Cuando un ofuscador descifra sus cadenas mediante su propia máquina virtual, xref ejecuta ese entorno de forma estática en su evaluador de IL para extraer las claves y cadenas. Los miembros renombrados por un ofuscador reciben nombres generados según su función (`set_Price`, `add_Changed`), marcados como generados; `stats` indica si un ensamblado parece ofuscado y qué queda por resolver. Desde v0.13.3, solo una señal que deja únicamente un ofuscador renombra miembros, y un PDB portable junto al ensamblado conserva los nombres reales; la máquina de estados de un iterador se lee como `yield return`; las constantes se leen como `true`, `false` y miembros de enumeraciones; una propiedad estática de un tipo de biblioteca se lee como propiedad; y `c --out DIR` y `dump --out DIR` escriben cada método en su propio archivo, con las cadenas descifradas una sola vez para todos. A partir de v0.14.0, `members` lista los ensamblados que lleva una imagen: los archivos de un bundle .NET de un solo archivo y los ensamblados que un resolver descifra de recursos, también de un contenedor que un manejador de `AppDomain.ResourceResolve` descifra y descomprime; cada uno se abre como objetivo con `-b APP!NAME`. Los cuerpos de método que un protector mantiene cifrados se restauran ejecutando su inicializador de módulo en el evaluador, tanto si los escribe sobre sus stubs como si se los entrega al JIT desde un hook de `compileMethod`; las claves de un descifrador que fija un constructor estático se pliegan; y la máquina de estados de un método async se lee como `await`. Desde v0.14.4, lo recuperado (los cuerpos de método y los ensamblados) se guarda en disco para el siguiente comando, `members --clear-cache` lo borra y `members --out DIR` escribe los ensamblados en archivos. Desde v0.14.5, `c` guarda en una variable temporal el valor leído antes de que una instrucción cambie su origen, así `items[i++] = x` y el código ofuscado se leen en el orden en que se ejecutan; `callers` sigue las llamadas a través de una instancia de un tipo genérico; `classes --fields` muestra los valores de los miembros de enum y de las constantes; y una constante junto a un valor enum se lee como su miembro. Desde v0.14.6, un `return`, `break` o `continue` dentro de un `try`, `lock` o `foreach` se imprime como tal y el código que sigue a la instrucción queda en el listado; las lambdas asíncronas y las funciones locales se leen como `await`; y `callers` lista también las llamadas a través del método de interfaz o de la clase base que un método implementa o redefine. Consulta [ensamblados .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **x86 de 32 bits y binarios universales (`xref c`, `xref args`, `--arch`).** Desde v0.13.0 se cargan imágenes PE32 y ELF32 i386: los comandos de búsqueda, grafo de llamadas y listado decodifican código de 32 bits, y `c` y `args` leen funciones cdecl, stdcall, fastcall y thiscall, distinguiéndolas por `ret N` y por los registros que la función lee primero. Un Mach-O universal (fat) se lee una sección a la vez, elegida con `--arch`, y un Mach-O x86-64 con solo compact unwind obtiene los rangos de funciones de sus inicios. Desde v0.13.1, un thunk de importación PE32 es una función independiente y una llamada a través de él muestra la importación con sus argumentos. Consulta [entrada x86 de 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [binarios universales](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Salida estructurada para agentes (`xref query`, `xref mcp`).** JSON versionado para una imagen inmutable: `info` comienza con un diagnóstico inicial (lenguaje, herramientas, dependencias incrustadas y consultas siguientes listas para ejecutar), cada respuesta incluye un nivel de confianza (`observed`, `derived`, `inferred`) y un ID de evidencia determinista, y el contenido binario se marca como datos no fiables. `--compact` acorta las respuestas MCP. Desde v0.14.4, el código de Windows x64, x86 de 32 bits y .NET se lee aquí igual que en la línea de comandos. Las versiones anteriores lo leían como código x86-64 de Linux: descarte las respuestas de `c` que dieron sobre esos archivos.
- **Inspección de procesos Linux en ejecución (`xref live`).** Conecta la vista estática con un proceso Linux x86-64 en ejecución: encuentra valores en su memoria, resuelve punteros de tiempo de ejecución a funciones estáticas, cuenta llamadas y llamadores con uprobes acotadas, nombra la instrucción que escribe un campo mediante watchpoints de hardware y registra ventanas de llamadas ordenadas por hilo (`live trace`), perfiles de CPU acotados (`live profile`, que también puede seguir a los hijos creados con fork y a cada proceso iniciado con un nombre dado), dónde espera un proceso (`live sched`: tiempo fuera de CPU con las pilas en las que se bloqueó, cambios de contexto, despertares y cada llamada al sistema con su latencia), asignaciones por punto de llamada (`live alloc`: cantidad, bytes y bytes aún vivos al final) y las pilas de llamadas que retienen memoria anónima (`live heap`); cada resultado indica su cobertura y sus límites. En macOS con Apple Silicon, `live profile` muestrea un proceso mediante la herramienta `sample` del sistema.
- **Perfiles y trazas sin conexión (`xref profile`, `xref symbolize`, `xref edges`).** Resume, anota y compara grabaciones `.xprof`, nombra marcos en bibliotecas compartidas, el kernel y el vDSO, divide las muestras por hilo, importa `perf.data` (incluidos programas iniciados con `perf record -- CMD` y la decodificación acotada de Intel PT) y texto de `perf script`, y asigna pilas guardadas y aristas de llamada observadas al ejecutable seleccionado. `profile diff` empareja funciones de bibliotecas y del kernel por nombre, de modo que un `memset` eliminado aparece como desaparecido. Desde v0.13.1, `profile report --windows FILE --merge-windows` lee todo un registro de ventanas como un informe (`--by-label` genera uno por etiqueta), y el desenrollado encuentra las reglas de cada marco mediante búsqueda binaria en los FDE, por lo que un binario grande ya no ralentiza el informe. Desde v0.13.2, las filas de una grabación de varios eventos se ordenan por el evento principal, y `profile report --sort EVENT` hace principal a otro evento grabado: su columna va primero y `--top` conserva las filas que ese evento más cuenta.

Explore **114 ejecuciones CLI grabadas textualmente** contra el propio `xref` sin símbolos en el banco de pruebas web estático en **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## Instalación

### En una línea (Linux y macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

El script elige el método por sí mismo: el binario publicado para tu plataforma, verificado con su SHA-256 publicado, o `cargo install xref-code --locked` cuando no hay binario precompilado adecuado. `XREF_VERSION=v0.14.17` fija una versión; `XREF_INSTALL_DIR` elige el directorio (por defecto `/usr/local/bin` si se puede escribir, si no `~/.local/bin`). Si lo prefieres, [lee el script](https://xrefcode.com/install.sh) antes.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

El instalador usa `%LOCALAPPDATA%\Programs\xref` por defecto y lo añade al PATH del usuario. `XREF_VERSION` selecciona la versión y `XREF_INSTALL_DIR` el directorio. El [ZIP](https://github.com/alex09x/xref/releases/latest) de Windows y sus sumas están en la página de la última versión.

### Homebrew (Linux y macOS)

Instala el binario precompilado de `xref` directamente desde el tap [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) (no se requiere compilación con Cargo):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Archivos precompilados

Los archivos para `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` contienen `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` en paquetes Unix `.tar.gz` y Windows `.zip`; ambos destinos GNU requieren `glibc >= 2.34`, musl admite Linux anteriores y los archivos de macOS Intel, Linux ARM64, musl y Windows están disponibles desde v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.17/xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.17/xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo y `crates.io` (Linux, macOS y Windows)

Publicado en [`crates.io` como `xref-code`](https://crates.io/crates/xref-code), lo cual instala el binario CLI `xref` (requiere `rustc 1.88+` para las cadenas `let` de la Edición 2024; los binarios precompilados también funcionan mediante [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.17 --locked
```

---

<a name="quick-start"></a>
## Inicio rápido

Pase `-b <BINARY>` en cada comando o configure `XREF_BIN=/path/to/binary` por sesión. Las direcciones son VA estáticas en hexadecimal `0x` o decimal; la base de RVA de Mach-O es `__TEXT.vmaddr`. Desde v0.13.0, la opción global `--arch x86_64|arm64|arm64e` (o `XREF_ARCH`) elige la sección de un Mach-O universal; por defecto xref lee la sección del equipo anfitrión o, en su defecto, la única legible, y `stats` lista todas las secciones. Consulta [binarios universales](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## Uso con agentes de IA (MCP)

`xref mcp` ejecuta un servidor MCP de solo lectura por stdio para un archivo binario y ofrece la herramienta `xref_query`. En los argumentos de `tools/call` la consulta va dentro de `request`, así que comience con `{"request":{"operation":"info"}}`. En la línea de comandos la consulta se escribe sin ese envoltorio: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: añada esto a `~/.codex/config.toml` (o a `config.toml` en el directorio de inicio de Codex):

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: añada esto a `.cursor/mcp.json` en el proyecto o a `~/.cursor/mcp.json` globalmente:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

Consulte la [referencia de MCP CLI](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) y la [documentación de consultas estructuradas](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## Análisis en vivo (Linux x86-64)

A partir de v0.3.0, `xref live` conecta un proceso Linux x86-64 en ejecución con el análisis estático de su ejecutable verificado. Pase el mismo ELF con `-b`; xref lo valida contra `/proc/<pid>/exe` (GNU build-id o SHA-256) antes de traducir cualquier dirección.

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

- `maps`, `resolve` y `memscan` solo leen `/proc/<pid>/maps` y `/proc/<pid>/mem` (se requiere acceso ptrace al objetivo; el proceso no se detiene).
- `probe` y `watch` abren eventos perf en el objetivo y requieren acceso privilegiado perf (root o `CAP_PERFMON`). Cada impacto supone una trampa (trap) en el objetivo, por lo que se recomienda mantener ventanas de observación breves en procesos activos.
- `trace` usa una instancia aislada de uprobes en `tracefs` y requiere tracefs con permiso de escritura (normalmente root); sus ventanas se cierran en la dirección de parada o el retorno indicados y se detienen en límites explícitos de ventanas, eventos y tiempo. `profile` muestrea con eventos perf y falla cuando la política del kernel no permite los eventos solicitados, en lugar de sustituirlos silenciosamente. `heap` sigue las llamadas al sistema de memoria (`mmap`, `munmap`, `mremap`, `brk`) mediante puntos de trazado del kernel y desenrolla la pila de usuario en cada una; no intercepta `malloc`. Solo se atribuye la memoria mapeada mientras xref observa, y la memoria de arena reutilizada por un `malloc` posterior cuenta para la pila que la amplió inicialmente.
- `profile --follow-children` también muestrea los procesos que crea con fork un proceso muestreado (incluido un demonio iniciado con `fork`, `setsid` y un segundo `fork`); `--comm NAME` y `--argv-match TEXT` añaden cada proceso del mismo ejecutable que se inicia con ese nombre o línea de comandos, cada uno con su propia disposición de direcciones.
- `sched` registra los cambios de contexto y los tracepoints `raw_syscalls`: tiempo fuera de CPU por la pila en la que se bloqueó el hilo (incluida la llamada de biblioteca, como `libc.so.6:poll`), cambios voluntarios y por expropiación, despertares por segundo e histogramas de latencia por llamada. `alloc` coloca uprobes en `malloc`, `calloc`, `realloc` y `free` del asignador y desenrolla la pila de cada asignación; solo cuenta la llamada más externa al asignador de cada hilo. Ambos escriben grabaciones `.xprof` para `profile report` y `profile diff`.
- `stat` cuenta eventos sin muestreo, con un contador perf por hilo y evento, como `perf stat`: `--pid` cuenta cada hilo con los hilos que crea y `--tid` solo ese hilo. Su JSON guarda el tiempo habilitado y el tiempo en ejecución de cada contador, y `xref stat diff` compara ejecuciones de dos builds con la dispersión de cada lado, para una puerta A/B.
- `profile` con `--event` repetido muestrea hasta cuatro eventos en una sesión, cada uno con su propio muestreador por hilo, y los informes dan una columna por evento con fallos de caché por mil ciclos e instrucciones por ciclo. `profile report --by callsite --of FUNCTION` atribuye una función hoja caliente como `memcpy` a las llamadas que entraron en ella, cada una con la cadena inline en la llamada según DWARF y los argumentos constantes con que se hizo. Las filas se ordenan por el primer evento grabado; `profile report --sort instructions` las ordena por otro, cuya columna pasa a ir primero.
- `profile report --of FUNCTION` lee las muestras que pasan por una función, contando los marcos inline de DWARF: `--by line` da sus propias líneas con la instancia genérica insertada en cada una, `--by caller` el marco que la llamó (también para una función de biblioteca como `memcmp`) y `--by caller-path --depth N` las cadenas por encima. `--exclude PATTERN` deja fuera una pasada que el camino medido no ejecuta e indica cuánto suponía. `profile diff --other` empareja dos compilaciones por nombre de símbolo, y `--windows-before`/`--windows-after` comparan dos ejecuciones sobre las ventanas del log que ambas cubren, como alturas de bloque. Con varios eventos, `--json` da en cada fila los recuentos de cada evento. `live alloc` también traza mimalloc o jemalloc enlazados en un programa Rust, por sus propios puntos de entrada.
- En macOS (Apple Silicon), `live profile` ejecuta `/usr/bin/sample` sobre el proceso y comprueba el `LC_UUID` del binario; de un Mach-O arm64 solo se leen sus símbolos y los inicios de funciones, por lo que `profile report` y `profile diff` funcionan y `annotate` no.
- Los resultados distinguen la observación directa de la inferencia: un conteo cero solo abarca la ventana y los hilos indicados, un escritor reportado es un candidato con confianza explícita, y los eventos descartados o los hilos acoplados tardíamente hacen que los conteos representen un límite inferior.

Sesión grabada paso a paso (búsqueda en memoria → función estática → conteo de llamadas → escritor de campo → traslado de búfer): **[Tutorial de análisis en vivo (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. Contrato y límites: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## Ejemplos grabados

Todas las salidas mostradas a continuación corresponden a ejecuciones completas y no editadas capturadas contra `xref.stripped` (`1,962,608` bytes, `0` símbolos, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) y verificadas en CI para coincidir línea por línea con `docs/recorded-data.js` (salvo espacios en blanco finales).

### 1. Pseudo-C estructurado y tipado con sugerencias de desplazamiento de campos (`xref c --fields`)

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

### 2. Recuperación interprocedimental del diseño de estructuras (`xref layout --callees`)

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

### 3. Segmentación retrospectiva de programas (`xref slice`)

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

### 4. Reubicación entre compilaciones y comparación de pseudo-C normalizado (`xref diff-c`)

Las líneas indentadas con `  ...` que aparecen a continuación son emitidas directamente por `xref diff-c` para marcar fragmentos normalizados sin cambios fuera del bloque de diferencias:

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
## Referencia de comandos

Las [opciones avanzadas](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) explican la búsqueda de desplazamientos en la pila y la salida que conserva las etiquetas de salto.

Las [consultas estructuradas y MCP local](https://github.com/alex09x/xref/blob/main/docs/mcp.md) ofrecen acceso programático al mismo núcleo de análisis.

Las [investigaciones acotadas](https://github.com/alex09x/xref/blob/main/docs/investigations.md) enlazan cadenas, referencias, llamadas, evidencias de argumentos y un corte elegido explícitamente, conservando alternativas y límites.

Las [investigaciones del origen de campos](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) distinguen direcciones relativas al registro de entrada de valores cargados e incluyen pruebas de instrucciones de memoria y funciones llamadas.

### Inventario, símbolos y referencias cruzadas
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

### Diseños de estructuras, desplazamientos y grafos de llamadas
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

### Desensamblado, pseudo-C, segmentación, exportación de crates y diferencias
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

### Ubicaciones de código fuente de Rust y tablas de salto de enums
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Orígenes de errores, procedencia y datos tipados
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Formas de serde, enums de error, copias y cambios entre compilaciones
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

### Perfiles y trazas sin conexión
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
## Arquitectura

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
## Rendimiento registrado

Tiempos transcurridos reales de ejecución en CLI en una sola pasada reportados por `xref 0.0.5` (`stderr`) en un `AMD Ryzen 9 9950X` (16 núcleos / 32 hilos, Linux 6.8 `x86_64`, caché de páginas del SO caliente) analizando `xref.stripped` (`1.96 MB`, `1,974` funciones, `0` símbolos):

| Operación | Comando | Carga de ELF | Tiempo total |
|---|---|---:|---:|
| Inventario del binario (`1,974` funciones, `588` ubicaciones de pánico) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Escaneo de referencias cruzadas de cadenas y punteros en todo el binario | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Mapeo de módulos de Rust a partir de ubicaciones de pánico incrustadas | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Recuperación interprocedimental del diseño de estructuras (llamadas directas a 1 salto) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Segmentación retrospectiva de programa + sugerencias de desplazamiento de campos | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Emparejamiento de funciones entre compilaciones y diff de pseudo-C normalizado | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## Alcance y limitaciones

- **Sistemas compatibles:** Los comandos estáticos funcionan en Linux, macOS y Windows sobre x86-64 y ARM64. `live ...` y la grabación de perfiles solo están disponibles en Linux o macOS y no aparecen en la CLI de Windows.

- **Entrada compatible:** binarios y objetos compartidos ELF `x86-64` (`ET_EXEC`, `ET_DYN`). A partir de v0.2.0, xref también admite ejecutables, dylibs y bundles Mach-O thin x86-64 little-endian con DWARF unwind; véase [entradas Mach-O](https://github.com/alex09x/xref/blob/main/docs/macho.md). La v0.1.0 publicada solo admite ELF. Desde v0.7.0, un Mach-O arm64 thin se lee para perfiles (símbolos y `LC_FUNCTION_STARTS`, para `live profile` en macOS, `profile report` y `profile diff`). Desde v0.9.0, el código de los binarios aarch64 ELF little-endian y Mach-O arm64 thin se decodifica para `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` y `data`; consulte [Análisis de código ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md). Desde v0.10.0 se leen ejecutables y DLL PE32+ x86-64, con funciones de `.pdata`, importaciones, reubicaciones base y exportaciones; desde v0.12.0 su código se lee con la convención de llamada Microsoft x64. Consulta [entradas PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md). Desde v0.13.0 también se leen imágenes PE32 y ELF32 i386, ensamblados .NET, binarios Unity IL2CPP con su `global-metadata.dat`, binarios Mach-O universales (fat) (una sección a la vez, elegida con `--arch`) y binarios Mach-O x86-64 con solo compact unwind. Consulta [entrada x86 de 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md), [ensamblados .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). En i386, `card`, `callargs` y los demás comandos que traducen código siguen leyendo solo x86-64, y un método .NET virtualizado por un ofuscador se ejecuta cuando calcula claves o cadenas, pero no se traduce de nuevo a C#. Mach-O i386, ARM de 32 bits y entradas big-endian no están admitidos.
- **Detección de límites de funciones:** Los rangos exactos de funciones se derivan de las tablas de desenrollado `.eh_frame` (emitidas por defecto por `rustc`, `clang` y `gcc` en `x86-64` incluso tras `strip --strip-all`), recurriendo a un mecanismo de reserva por huecos/destinos de llamadas cuando no hay entradas de desenrollado. Los binarios desprovistos de `.eh_frame` (`strip -R .eh_frame`) dependen de límites heurísticos basados en intervalos.
- **Análisis en vivo:** solo Linux x86-64, un ejecutable objetivo por sesión. Las instrucciones de escritura y los llamadores dentro de bibliotecas compartidas se informan como externos al ejecutable objetivo, sin función estática ni valor escrito. `probe`, `watch` y `trace` requieren acceso privilegiado a perf o tracefs y añaden trampas al proceso observado. Que `profile` funcione sin privilegios depende de la política del kernel `perf_event_paranoid`, del acceso ptrace al objetivo y de los eventos elegidos; su modo `--trigger-probe` necesita acceso a perf en todo el sistema y tracefs con permiso de escritura. La excepción es `live profile`, que también funciona en macOS con Apple Silicon mediante `sample` (muestras por temporizador en segundos completos, pilas por punteros de marco, recuentos por marco). `--follow-children`, `--comm` y `--argv-match` solo añaden procesos del mismo ejecutable. `sched` y `alloc` requieren acceso privilegiado a perf o tracefs; `alloc` detiene un hilo dos veces por cada llamada al asignador y ve un asignador que exporte `malloc` y `free`, o mimalloc o jemalloc enlazados en el programa, que encuentra por sus símbolos.
- **Búsqueda de campos serializados:** la clasificación de escritores es una heurística sobre evidencia de instrucciones, no una prueba de que una función maneje un objeto dado. Los escaneos de la imagen completa están acotados (262.144 funciones, 128 MiB de código, presupuestos de aristas y de 30 segundos) e indican en su cobertura cuándo se alcanzó un límite.
- **Orígenes de errores:** `origin` enumera sitios candidatos ordenados por la coincidencia del valor, ancho y diseño de la etiqueta, con sus condiciones; no demuestra que se ejecuten. Sigue una etiqueta pasada como máximo por `--arg-depth` llamadas y 64 funciones; un campo de registro movido por una carga vectorial de 16 o 32 bytes se muestra en esa carga y no se sigue más.
- **Formas de serde, copias y ejecución:** `schema` solo reconoce lo que escriben las macros derive de serde (un `Deserialize` escrito a mano no deja nada de eso), imprime los nombres de transmisión y la clase de valor que acepta el lector de cada campo (un newtype muestra lo que envuelve, no su nombre en Rust), y toma como serializador la función que escribe cada nombre de campo una sola vez como clave. `route` vincula una tabla de saltos con un enum por la codificación de su etiqueta o por su número de ramas, ya que nada en un binario sin símbolos nombra el enum sobre el que actúa un `match`. La puntuación de `twins` y las filas relacionadas son heurísticas y no prueban que una función sea una copia. `run` ejecuta un solo hilo sin llamadas al sistema, x87, MMX, AVX ni accesos por `fs`/`gs`; un valor que escribiría el cargador dinámico detiene la ejecución salvo que el caso lo proporcione. Una variante unit o newtype renombrada a una clave corta no tiene visitor, y el binario no guarda su nombre de Rust.
- **Llamadas indirectas:** `path --via-vtables` considera posible función llamada cada método de vtable almacenado en el desplazamiento de la ranura de una llamada, sin conocer el tipo concreto; esas aristas son candidatas y se marcan. `disp --who-serializes` y `variant --names-from` leen claves y nombres de literales junto al código, por lo que no encuentran una clave construida en tiempo de ejecución.
- **Procedencia:** `deps` solo informa de lo incrustado en el binario. Un binario Rust compilado sin `cargo-auditable` no tiene manifiesto y no se adivinan crates a partir de cadenas; las versiones son las cadenas registradas, sin comprobar contra registros o bases de avisos.
- **Pseudo-C estático e inferencia de desplazamientos:** Las firmas de parámetros (`arg_*`), los tipos de punteros/enteros inferidos (`const void *`, `usize`, `unk64`, etc.) y las sugerencias de desplazamiento de `--fields` (`->f_<off>`) son reconstrucciones estáticas conservadoras a partir de los usos en código máquina, no tipos de origen DWARF. Las instrucciones del sistema/SIMD no modeladas se preservan en línea como comentarios explícitos de ensamblador `/* 0xaddr: ... */` en lugar de omitirse silenciosamente; compruebe siempre las invariantes críticas con `xref asm`.

---

<a name="development--testing"></a>
## Desarrollo y pruebas

Consulte [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) para contribuir.

Informe de un problema o de un resultado incorrecto en un [issue de GitHub](https://github.com/alex09x/xref/issues/new/choose). Desde v0.13.2, `xref --version` imprime esa dirección y lo que necesita un issue: la línea de versión (`xref -V` la imprime sola), el sistema operativo, el comando exacto con su salida completa, lo que esperaba en su lugar y un binario o los pasos que reproducen el problema. Describa un binario privado en lugar de adjuntarlo.

`rustc` debe estar disponible en el `PATH` al ejecutar las pruebas: la suite de pruebas de extremo a extremo compila `tests/fixtures/sample.rs` en un archivo binario ELF temporal y verifica los subcomandos de la CLI con él.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## Cita

Los metadatos legibles por máquina están en [`CITATION.cff`](../CITATION.cff). La entrada a continuación es la instantánea archivada más reciente (`v0.14.17`).

```bibtex
@software{panasenko_2026_25762173,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.17},
  doi          = {10.5281/zenodo.25762173},
  url          = {https://doi.org/10.5281/zenodo.25762173}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.17). Zenodo. https://doi.org/10.5281/zenodo.25762173 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## Licencia

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Bajo doble licencia según cualquiera de las siguientes opciones:
- **Licencia Apache, Versión 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) o http://www.apache.org/licenses/LICENSE-2.0)
- **Licencia MIT** ([`LICENSE-MIT`](../LICENSE-MIT) o http://opensource.org/licenses/MIT)

a su elección.
