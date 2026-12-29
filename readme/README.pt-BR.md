<!-- translation-source: 31b09e848795bd62a70346fd6ec15e4119f588f9 -->
> Este documento é uma tradução da versão em inglês disponível no commit [`31b09e8`](https://github.com/alex09x/xref/blob/31b09e848795bd62a70346fd6ec15e4119f588f9/README.md). A versão canônica e mais atualizada está sempre no [README em inglês](https://github.com/alex09x/xref/blob/main/README.md).

<div align="center">

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [**Português (Brasil)**](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

</div>

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**Ferramenta ultrarrápida de engenharia reversa para binários ELF, Mach-O e PE (x86-64, arm64, i386), assemblies .NET e jogos Unity IL2CPP.**

Encontre referências cruzadas, recupere o layout de structs, faça fatiamento de programas e leia pseudo-C estruturado. Use as mesmas evidências da análise estática para inspecionar processos em execução no Linux x86-64.

Análise binária com índice zero em Rust seguro puro (`#![forbid(unsafe_code)]`). Os limites de funções são obtidos diretamente das tabelas de desenrolamento `.eh_frame` (com fallback automático baseado em intervalos) e consultas em binários inteiros decodificam em todos os núcleos da CPU em milissegundos — mesmo em binários de release Rust totalmente despidos de símbolos (*stripped*), onde as tabelas de símbolos estão vazias.

<br/>

[**Bancada interativa (xrefcode.com)**](https://xrefcode.com) · Por [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**Por que**](#why) · [**Instalação**](#installation) · [**Início Rápido**](#quick-start) · [**Exemplos Gravados**](#recorded-examples) · [**Referência de Comandos**](#command-reference) · [**Arquitetura**](#architecture) · [**Desempenho**](#recorded-performance) · [**Limitações**](#scope--limitations) · [**Citação**](#citation)

</div>

---

<a name="why"></a>
## Por que

As suítes tradicionais de engenharia reversa assumem um analista interativo disposto a esperar minutos pela importação prévia de um banco de dados do programa inteiro antes de fazer a primeira pergunta. Binários Rust despidos de símbolos (*stripped*) pioram isso: os símbolos desaparecem, strings tornam-se fatias `(ptr, len)` sem terminação NUL em pools de `.rodata`, e pânicos de verificação de limites despedaçam laços em ramificações frias que transformam descompiladores ingênuos em um espaguete ilegível de `goto`.

O **XRef** (`xref`) foi desenvolvido para uma investigação iterativa rápida tanto por engenheiros reversos quanto por agentes autônomos de IA:

- **Sem índice prévio, sem cache desatualizado.** Os comandos de análise mapeiam a imagem ELF na memória, extraem os intervalos exatos das funções dos registros de desenrolamento `.eh_frame` (com fallback automático de limites) e varrem as funções em paralelo via `rayon`. A exceção é o `xref field`: ele mantém um índice opcional em disco vinculado ao conteúdo da entrada e do executável do xref, e pode reproduzir um relatório salvo ou consultar um field daemon em segundo plano, ambos vinculados ao caminho canônico do arquivo e a seus metadados (dispositivo, inode, tamanho, horários de modificação e de alteração). Qualquer alteração faz com que sejam reconstruídos ou ignorados.
- **Pseudo-C nativo estruturado e tipado (`xref c`).** Eleva código de máquina x86-64 diretamente para C legível sem ferramentas externas — recuperando assinaturas imutáveis `arg_0..arg_5`, redes SSA de intervalos de vida (`ptr_*`, `v_*`, `slot_*`), arrays SIB indexados por elementos, operações de alargamento de 1 operando de `128-bit` `mul`/`imul`/`div`/`idiv`, cadeias de carry/borrow para aritmética de múltipla precisão `adc`/`sbb`, operações intrínsecas de detecção de overflow da aritmética com sinal e regiões estruturadas `if`/`else`/`while`/`do-while`/`switch`. Também recupera ponto flutuante escalar SSE/AVX (parâmetros, retornos e resultados de chamadas `f32`/`f64`) e chamadas indiretas por vtables constantes, com a condição de desvio que seleciona cada destino. Também reconhece código de bibliotecas: uma função chamada que obtém ou calcula uma entrada de `HashMap` e um `timestamp_millis` do chrono incorporado em linha, nomeado com suas entradas. A partir da v0.14.8, as chamadas mostram os argumentos que ficaram em um registrador ou estão na pilha, e os `double` que ponteiros de função e importações recebem e devolvem.
- **Recuperação consciente de binários Rust sem símbolos.** Reconhece auxiliares de tempo de execução de Rust despidos (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), extrai literais `&str` exatos de `(ptr, len)`, mapeia descritores `core::panic::Location` (`file:line:col`) de volta para caminhos originais dos crates e resolve braços de tabelas de salto para `Display`.
- **Fatiamento e comparação entre builds (`xref slice`, `xref match`, `xref diff-c`).** Isola instruções balanceadas e condições de controle que atingem uma chamada ou IP de instrução exata, realoca funções despidas deslocadas entre builds e compara pseudo-C normalizado com endereços hexadecimais voláteis abstraídos. A partir da v0.14.7, uma fatia segue os valores pelos laços: ela contém o que uma passagem deixa para a próxima e cada `return`, `break` ou `goto` que decide se o alvo é executado.
- **Busca de campos serializados (`xref field`).** Relaciona strings de chaves serializadas a deslocamentos de campos de structs com instruções de evidência e classifica funções candidatas que escrevem esses campos, opcionalmente apenas as que escrevem por meio de um ponteiro retornado, de argumento ou carregado (`--writer-root`). Os resultados são candidatos com suas evidências, não prova do tipo de origem.
- **Origens de erros e argumentos constantes (`xref origin`, `xref callargs`).** `origin` parte de uma mensagem de erro e lista o código que a constrói: gravações da tag de enum com valor, largura e layout correspondentes, conversões de dentro para fora, chamadas que passam a tag à gravação e condições que protegem cada local. A tag é seguida por cópias preservadas pelo callee, spills, objetos e ponteiros de pilha, posições de argumentos na pilha, cópias em registros e laços que depois leem esses registros por valor. `callargs` lista cada chamada que passa uma constante, agrupada pela função chamada. Os locais são candidatos com suas evidências.
- **Proveniência e dados tipados (`xref deps`, `xref data`).** Lê o manifesto de dependências que [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) incorpora em binários Rust (`.dep-v0`) e a lista de módulos Go (`.go.buildinfo`), com strings do compilador/linker e o Build-ID; `data` lê valores tipados (`u8`..`u64`, `f32`/`f64`, bytes, strings) em um endereço virtual.
- **Constantes, ordem de chamadas e alcançabilidade (`xref const`, `xref calls --order`, `xref path`).** `const` busca um valor em vez de seu endereço: cópias alinhadas de um ponto flutuante, inteiro ou sequência de bytes nos dados com as instruções que as carregam, imediatos com os mesmos bits e os trechos pelos quais o código compara uma sequência de bytes. `calls --order` reduz uma função grande às chamadas dentro dos laços e condições que as cercam. `path --to-any` verifica quais de vários destinos uma função alcança; `--via-vtables` adiciona chamadas `dyn` como arestas candidatas para cada método de vtable naquele slot, marcadas como tais; quando não há caminho, informa as chamadas indiretas que não conseguiu seguir. A partir da v0.14.1, `--via-vtables` também lê código arm64, em que uma chamada `dyn` é `ldr xN, [xM, #off]` seguida de `blr xN`. A partir da v0.14.5, `refs ADDR` diz se cada resultado lê, grava ou toma o endereço, e encontra as variáveis globais que o código ligado em um endereço fixo nomeia por operandos absolutos. A partir da v0.14.6, um salto condicional para outra função é uma chamada em `calls`, `path` e `c`, e uma condição depois de `bt`, `tzcnt` ou um `cmpxchg` com `lock` é lida como aquilo que a instrução testou.
- **Variantes de enum e chaves serializadas (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` lista cada ramo de uma tabela de saltos com suas chamadas e literais e pode nomear os ramos a partir da tabela de outro despachante (`--names-from`); `disp --who-serializes` informa a chave sob a qual um campo de struct é serializado; `layout` lista as constantes comparadas com cada campo.
- **Formatos do serde e enums de erro (`xref schema`, `xref errors`, `xref route`).** `schema` lê o que as macros derive do serde deixam em um binário e imprime a forma de cada tipo: os campos na ordem de declaração, os que uma entrada curta pode omitir e os que o serializador omite, as variantes de um enum com seus índices e sua marcação, e o que uma variante newtype carrega; `--diff` compara dois builds. `errors` lista todas as variantes de um enum de erro a partir de uma de suas mensagens, com o modelo de mensagem de cada uma, e emparelha as linhas de dois builds. `route` vai do nome de uma variante no formato de transmissão aos enums que a contêm, às tabelas de salto que despacham sobre eles e aos manipuladores do seu ramo. A partir da v0.14.1, um enum cujas variantes são renomeadas para chaves curtas obtém sua lista de chaves do `match` cujos ramos chamam os visitors de suas variantes, e cada chave aparece ao lado da variante Rust que ela constrói. A partir da v0.14.2, um binário compilado por um rustc mais antigo (1.88 ou anterior) também fornece suas listas de variantes e nomes de campos. A partir da v0.14.4, `schema` também mostra o que cada campo contém: a largura de um número, um `option`, uma lista, mapa ou tupla com seus elementos, ou o tipo lido ali. Em um binário compilado com rustc 1.101, a ordem dos campos vem do `Debug` derivado do tipo.
- **Cópias, execução e mudanças entre builds (`xref twins`, `xref run`, `xref changes`).** `twins` lista as outras cópias monomorfizadas de uma função no mesmo binário, pontuadas pelos locais de pânico, strings, fluxo de controle e funções chamadas em comum. `run` executa uma função em um interpretador x86-64 com os registradores, a memória e os stubs de importações informados, e imprime o que ela retorna ou por que parou; o binário de entrada nunca é executado. `changes` lê dois builds e classifica o que difere: formas do serde, tabelas de erros, funções cujas constantes ou fluxo de controle mudaram e funções presentes em apenas um build.
- **Código ARM64 (`xref refs`, `xref asm`, `xref c`, `xref match`).** A partir da v0.9.0, binários aarch64 ELF e Mach-O arm64 também são decodificados: cada página `adrp` é seguida até o `add`, a leitura ou a escrita que completa o endereço, chamadas por stubs e entradas PLT são nomeadas pelos seus imports, e os comandos de busca, grafo de chamadas, listagem e linhas de código-fonte dão as mesmas respostas que numa compilação x86-64 do mesmo código. A partir da v0.13.0, `c` e `args` traduzem código AArch64 segundo AAPCS64, e `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` e `twins` também funcionam com ele; `match` associa as funções de uma compilação arm64 às de uma compilação x86-64 do mesmo código-fonte. A partir da v0.13.1, `c` em AArch64 não mostra nomes de registradores: os valores são declarados e tipados, os registradores lidos antes de serem escritos são os parâmetros (`x8` como `sret`), as posições da pilha são tipadas pelos acessos e os nomes C++ são demanglados. Veja [Análise de código ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, nomes de depuração e entradas do Windows (`xref classes`, `xref resources`).** A partir da v0.10.0, um binário que manteve seu DWARF mas perdeu a tabela de símbolos obtém do DWARF os nomes das funções, seus intervalos e as linhas do código-fonte. Em um binário Free Pascal, `classes` lista as classes a partir de suas VMTs com campos, propriedades e slots virtuais; `c` nomeia os campos do objeto de um método (`arg_0->Market->Price`), lê constantes de string como literais e, quando o binário não tem nenhum símbolo, nomeia métodos a partir da RTTI; `resources` lista os formulários e arquivos de `fpc.resources`. Executáveis e DLLs PE32+ x86-64 também são lidos. O pseudo-C lê máscaras de sinal e de valor absoluto como `-x` e `fabs(x)`, uma multiplicação por um número mágico como `/` ou `%`, e código x87. A partir da v0.11.0, `c` também nomeia os campos dentro de um campo do tipo record (`arg_0->Content.Price`) e os de um objeto convertido com `as`. A partir da v0.12.0, também segue campos de ponteiro tipado (`arg_0->Order->Price`), nomeia endereços de campos (`&arg_0->Content`) e tipa uma variável temporária pela atribuição que alcança cada linha. A partir da v0.13.0, executáveis Delphi Win64 são lidos da mesma forma: `classes` lê as VMTs do Delphi, métodos de um binário sem símbolos recebem nomes das tabelas de métodos das classes, constantes de string são lidas como literais, `resources` lista o diretório de recursos e seus formulários, `refs` encontra texto UTF-16 e um endereço RTTI é lido como `TypeInfo(Name)`. A partir da v0.13.1, as funções auxiliares da unidade System são nomeadas pelo que seu código faz (`@AsClass`, `@GetMem`, `@UStrClr` e outras), o resultado de uma conversão `as` recebe o tipo de sua classe, constantes de ponto flutuante são exibidas como valores e `classes` lista métodos virtuais e propriedades publicadas. A partir da v0.13.3, os métodos virtuais que a biblioteca de tempo de execução declara recebem nome quando a VMT da classe tem o stub abstrato onde a declaração o coloca (`TThread.Execute` e a sobrescrita numa classe de trabalho), `System.ErrorAt` e `System.Error` recebem nome, e um double negado com `pxor` é lido como `-x`. A partir da v0.14.0, os símbolos decorados do Free Pascal em `.symtab` são lidos como nomes de unidade, classe e método (onde existem os dois, vencem os nomes do DWARF), `refs` também encontra as instruções que carregam o valor de um texto ou de um endereço como imediato, `sym --data` lista as variáveis globais e o pseudo-C as nomeia em seus endereços, e o objeto que uma função retorna ou que um array dinâmico guarda é tipado a partir do DWARF. A partir da v0.14.3, `c --type arg_1=TSettings` informa manualmente a classe de uma variável, e o cabeçalho sugere uma classe quando todos os deslocamentos lidos por um parâmetro são campos dela. A partir da v0.14.5, `classes` também lista os registros do Free Pascal cuja RTTI estendida nomeia os campos, com as variáveis globais de cada tipo, e o pseudo-C nomeia os campos dessas variáveis; uma chamada virtual em um objeto de classe conhecida nomeia o método dessa classe; e `classes --exact` recebe um nome inteiro. A partir da v0.14.6, `classes` lista instâncias de classes genéricas como `TList<System.LongInt>`, e os campos de um objeto criado por um construtor são lidos pelo nome. Veja [nomes a partir do DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) e [entradas PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **Assemblies .NET e Unity IL2CPP (`xref classes`, `xref c`).** A partir da v0.13.0, um assembly .NET é lido por seus metadados e IL: tipos, métodos e campos por nome, `refs` sobre as strings de usuário e cada `ldstr` que as carrega, `callers` e `calls` por tokens de chamada, `asm` como IL com operandos resolvidos e `c` como pseudo-C#. Um PDB portátil ao lado do assembly acrescenta linhas do código-fonte e nomes locais, e o código nativo de uma imagem ReadyToRun recebe os nomes dos métodos dos quais foi compilado. Os nomes de métodos, instâncias genéricas, deslocamentos de campos e strings literais de `GameAssembly.dll`, `GameAssembly.dylib` ou `libil2cpp.so` de um jogo Unity IL2CPP vêm de `global-metadata.dat`, de modo que `classes --fields` lista os layouts e `c` nomeia os campos. A partir da v0.13.1, `c` exibe C# estruturado (`if`/`else`, laços, `foreach`, `switch`) e desfaz formas comuns de ofuscação sem executar o assembly: constantes são reduzidas, stubs proxy são lidos como os métodos para os quais encaminham chamadas, strings são descriptografadas pela avaliação do descriptografador e mapas de delegados construídos em tempo de execução por um ofuscador a partir de um recurso criptografado são recuperados. Quando um ofuscador descriptografa suas strings por meio de sua própria máquina virtual, xref executa esse ambiente estaticamente em seu avaliador de IL para extrair as chaves e strings. Os membros renomeados por um ofuscador recebem nomes gerados conforme suas funções (`set_Price`, `add_Changed`), marcados como gerados; `stats` informa quando um assembly parece ofuscado e o que ainda resta. A partir da v0.13.3, só um sinal que apenas um ofuscador deixa renomeia membros, e um PDB portátil ao lado do assembly mantém os nomes reais; a máquina de estados de um iterador é lida como `yield return`; constantes são lidas como `true`, `false` e membros de enum; uma propriedade estática de um tipo de biblioteca é lida como propriedade; e `c --out DIR` e `dump --out DIR` gravam cada método em seu próprio arquivo, com as strings descriptografadas uma única vez para todos. A partir da v0.14.0, `members` lista os assemblies que uma imagem carrega: os arquivos de um bundle .NET de arquivo único e os assemblies que um resolver descriptografa de recursos, inclusive de um contêiner que um manipulador de `AppDomain.ResourceResolve` descriptografa e descomprime; cada um abre como alvo com `-b APP!NAME`. Os corpos de método que um protetor mantém criptografados são restaurados executando seu inicializador de módulo no avaliador, quer ele os grave sobre seus stubs, quer os entregue ao JIT a partir de um hook de `compileMethod`; as chaves de um descriptografador definidas por um construtor estático são dobradas; e a máquina de estados de um método async é lida como `await`. A partir da v0.14.4, o que foi recuperado (corpos de método e assemblies) fica em disco para o próximo comando, `members --clear-cache` apaga isso e `members --out DIR` grava os assemblies em arquivos. A partir da v0.14.5, `c` guarda em uma variável temporária o valor lido antes que uma instrução altere a sua origem, então `items[i++] = x` e código ofuscado são lidos na ordem em que executam; `callers` segue chamadas por uma instância de um tipo genérico; `classes --fields` mostra os valores dos membros de enum e das constantes; e uma constante ao lado de um valor enum é lida como o membro dele. A partir da v0.14.6, um `return`, `break` ou `continue` dentro de um `try`, `lock` ou `foreach` é impresso como tal e o código depois da instrução permanece na listagem; lambdas assíncronas e funções locais são lidas como `await`; e `callers` lista também as chamadas pelo método de interface ou da classe base que um método implementa ou sobrescreve. Veja [assemblies .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **x86 de 32 bits e binários universais (`xref c`, `xref args`, `--arch`).** A partir da v0.13.0, imagens PE32 e ELF32 i386 são carregadas: os comandos de busca, grafo de chamadas e listagem decodificam código de 32 bits, e `c` e `args` leem funções cdecl, stdcall, fastcall e thiscall, distinguindo-as por `ret N` e pelos registradores que a função lê primeiro. Um Mach-O universal (fat) é lido uma fatia por vez, escolhida com `--arch`, e um Mach-O x86-64 somente com compact unwind obtém os intervalos de funções de seus inícios. A partir da v0.13.1, um thunk de importação PE32 é uma função própria, e uma chamada por ele exibe a importação com seus argumentos. Veja [entrada x86 de 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [binários universais](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Saída estruturada para agentes (`xref query`, `xref mcp`).** JSON versionado para uma imagem imutável: `info` começa com uma triagem inicial (linguagem, toolchains, dependências incorporadas e próximas consultas prontas para executar), cada resposta traz um nível de confiança (`observed`, `derived`, `inferred`) e um ID de evidência determinístico, e o conteúdo binário é marcado como dado não confiável. `--compact` mantém respostas MCP curtas. A partir da v0.14.4, código Windows x64, x86 de 32 bits e .NET é lido aqui como na linha de comando. As versões anteriores o liam como código x86-64 de Linux: descarte as respostas de `c` que elas deram sobre esses arquivos.
- **Inspeção de processos Linux em execução (`xref live`).** Conecta a visão estática a um processo Linux x86-64 em execução: encontra valores na sua memória, resolve ponteiros de tempo de execução para funções estáticas, conta chamadas e chamadores com uprobes limitadas, aponta a instrução que escreve um campo com watchpoints de hardware e grava janelas de chamadas ordenadas por thread (`live trace`), perfis de CPU limitados (`live profile`, que também pode seguir filhos criados com fork e cada processo iniciado com um determinado nome), onde um processo espera (`live sched`: tempo fora da CPU com as pilhas em que bloqueou, trocas de contexto, despertares e cada chamada de sistema com sua latência), alocações por ponto de chamada (`live alloc`: contagens, bytes e bytes ainda vivos no fim) e as pilhas de chamadas que retêm memória anônima (`live heap`) — cada resultado informa sua cobertura e seus limites. No macOS com Apple Silicon, `live profile` amostra um processo pela ferramenta `sample` do sistema.
- **Perfis e traces offline (`xref profile`, `xref symbolize`, `xref edges`).** Resume, anota e compara gravações `.xprof`, nomeia frames em bibliotecas compartilhadas, no kernel e no vDSO, divide amostras por thread, importa `perf.data` (incluindo programas iniciados com `perf record -- CMD` e decodificação limitada de Intel PT) e texto de `perf script`, e mapeia pilhas salvas e arestas de chamada observadas para o executável selecionado. `profile diff` pareia funções de bibliotecas e do kernel pelo nome, então um `memset` removido aparece como ausente. A partir da v0.13.1, `profile report --windows FILE --merge-windows` lê um log inteiro de janelas como um relatório (`--by-label` gera um por rótulo), e o desenrolamento encontra as regras de cada frame por busca binária nos FDEs, de modo que um binário grande não deixa mais o relatório lento. A partir da v0.13.2, as linhas de uma gravação de vários eventos são ordenadas pelo evento principal, e `profile report --sort EVENT` torna principal outro evento gravado: sua coluna vem primeiro e `--top` mantém as linhas que esse evento mais conta.

Explore **114 execuções de CLI gravadas literalmente** contra o próprio `xref` sem símbolos no ambiente interativo estático do navegador em **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## Instalação

### Em uma linha (Linux & macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

O script escolhe o método sozinho: o binário publicado para a sua plataforma, conferido com o SHA-256 publicado, ou `cargo install xref-code --locked` quando nenhum binário pré-compilado serve. `XREF_VERSION=v0.14.18` fixa uma versão; `XREF_INSTALL_DIR` define o diretório (padrão `/usr/local/bin` quando gravável, senão `~/.local/bin`). Se preferir, [leia o script](https://xrefcode.com/install.sh) antes.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

O instalador usa `%LOCALAPPDATA%\Programs\xref` por padrão e o adiciona ao PATH do usuário. `XREF_VERSION` escolhe a versão e `XREF_INSTALL_DIR` altera o diretório. O [ZIP](https://github.com/alex09x/xref/releases/latest) do Windows e as somas estão na página da versão mais recente.

### Homebrew (Linux & macOS)

Instala o binário pré-compilado do `xref` diretamente do tap [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) (sem necessidade de compilação pelo Cargo):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Arquivos pré-compilados

Os arquivos para `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` contêm `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` em pacotes Unix `.tar.gz` e Windows `.zip`; ambos os destinos GNU exigem `glibc >= 2.34`, musl atende versões antigas do Linux e os arquivos para macOS Intel, Linux ARM64, musl e Windows estão disponíveis desde v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.18/xref-v0.14.18-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.18/xref-v0.14.18-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.18-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.18-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo & `crates.io` (Linux, macOS & Windows)

Publicado no [`crates.io` como `xref-code`](https://crates.io/crates/xref-code), que instala o binário CLI `xref` (requer `rustc 1.88+` para encadeamento `let` da Edição 2024; binários pré-compilados também funcionam via [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.18 --locked
```

---

<a name="quick-start"></a>
## Início Rápido

Passe `-b <BINARY>` em cada comando ou defina `XREF_BIN=/path/to/binary` por sessão. Os endereços são VAs estáticos em hexadecimal `0x` ou decimal; a base de RVA do Mach-O é `__TEXT.vmaddr`. A partir da v0.13.0, a opção global `--arch x86_64|arm64|arm64e` (ou `XREF_ARCH`) escolhe a fatia de um Mach-O universal; por padrão xref lê a fatia do host ou, caso contrário, a única legível, e `stats` lista todas as fatias. Veja [binários universais](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## Uso com agentes de IA (MCP)

`xref mcp` inicia um servidor MCP somente de leitura via stdio para um arquivo binário e disponibiliza a ferramenta `xref_query`. Nos argumentos de `tools/call`, a consulta fica dentro de `request`, então comece com `{"request":{"operation":"info"}}`. Na linha de comando, a consulta é escrita sem esse invólucro: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: adicione isto a `~/.codex/config.toml` (ou a `config.toml` no diretório inicial do Codex):

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: adicione isto a `.cursor/mcp.json` no projeto ou a `~/.cursor/mcp.json` globalmente:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

Consulte a [referência do MCP CLI](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) e a [documentação de consultas estruturadas](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## Análise ao vivo (Linux x86-64)

A partir da versão v0.3.0, o `xref live` conecta um processo Linux x86-64 em execução à análise estática de seu executável verificado. Passe o mesmo ELF com `-b`; o xref o valida contra `/proc/<pid>/exe` (GNU build-id ou SHA-256) antes de traduzir qualquer endereço.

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

- `maps`, `resolve` e `memscan` apenas leem `/proc/<pid>/maps` e `/proc/<pid>/mem` (é necessário acesso ptrace ao alvo; o processo não é interrompido).
- `probe` e `watch` abrem eventos perf no alvo e exigem acesso perf privilegiado (root ou `CAP_PERFMON`). Cada ocorrência gera uma interrupção (trap) no alvo; mantenha janelas de observação curtas em processos com alta carga.
- `trace` usa uma instância isolada de uprobes em `tracefs` e exige tracefs gravável (normalmente root); suas janelas fecham no endereço de parada ou retorno informado e param em limites explícitos de janelas, eventos e tempo. `profile` amostra com eventos perf e falha quando a política do kernel não permite os eventos solicitados, em vez de substituí-los silenciosamente. `heap` acompanha as chamadas de sistema de memória (`mmap`, `munmap`, `mremap`, `brk`) por tracepoints do kernel e desenrola a pilha de usuário em cada uma; não intercepta `malloc`. Apenas a memória mapeada enquanto o xref observa é atribuída, e a memória de arena reutilizada por um `malloc` posterior conta para a pilha que primeiro a expandiu.
- `profile --follow-children` também amostra os processos que um processo amostrado cria com fork (incluindo um daemon iniciado com `fork`, `setsid` e um segundo `fork`); `--comm NAME` e `--argv-match TEXT` adicionam cada processo do mesmo executável que inicia com esse nome ou linha de comando, cada um com seu próprio layout de endereços.
- `sched` grava trocas de contexto e os tracepoints `raw_syscalls`: tempo fora da CPU pela pilha em que a thread bloqueou (incluindo a chamada de biblioteca, como `libc.so.6:poll`), trocas voluntárias e por preempção, despertares por segundo e histogramas de latência por chamada. `alloc` coloca uprobes em `malloc`, `calloc`, `realloc` e `free` do alocador e desenrola a pilha de cada alocação; só conta a chamada mais externa ao alocador de cada thread. Ambos gravam `.xprof` para `profile report` e `profile diff`.
- `stat` conta eventos sem amostragem, com um contador perf por thread e evento, como o `perf stat`: `--pid` conta cada thread com as threads que ela cria, `--tid` apenas a própria thread. Seu JSON guarda o tempo habilitado e o tempo em execução de cada contador, e `xref stat diff` compara execuções de dois builds com a dispersão de cada lado, para um gate A/B.
- `profile` com `--event` repetido amostra até quatro eventos em uma sessão, cada um com seu próprio amostrador por thread, e os relatórios dão uma coluna por evento com falhas de cache por mil ciclos e instruções por ciclo. `profile report --by callsite --of FUNCTION` atribui uma função folha quente como `memcpy` às chamadas que entraram nela, cada uma com a cadeia inline na chamada vinda do DWARF e os argumentos constantes da chamada. As linhas são ordenadas pelo primeiro evento gravado; `profile report --sort instructions` as ordena por outro, cuja coluna passa a vir primeiro.
- `profile report --of FUNCTION` lê as amostras que passam por uma função, contando os quadros inline do DWARF: `--by line` dá as próprias linhas dela com a instância genérica inserida em cada uma, `--by caller` o quadro que a chamou (também para uma função de biblioteca como `memcmp`) e `--by caller-path --depth N` as cadeias acima dela. `--exclude PATTERN` deixa de fora uma passagem que o caminho medido não executa e diz quanto ela representava. `profile diff --other` emparelha duas compilações pelo nome do símbolo, e `--windows-before`/`--windows-after` comparam duas execuções sobre as janelas do log que ambas cobrem, como alturas de bloco. Com vários eventos, `--json` traz em cada linha as contagens de cada evento. `live alloc` também rastreia mimalloc ou jemalloc ligados a um programa Rust, pelos próprios pontos de entrada.
- No macOS (Apple Silicon), `live profile` executa `/usr/bin/sample` no processo e verifica o `LC_UUID` do binário; de um Mach-O arm64 são lidos apenas os símbolos e os inícios de funções, então `profile report` e `profile diff` funcionam e `annotate` não.
- Os resultados distinguem rigorosamente observação de inferência: contagem zero cobre estritamente a janela e os threads informados, uma instrução gravadora reportada é uma candidata com confiança explícita, e eventos descartados ou threads anexados tardiamente tornam as contagens um limite inferior.

Sessão gravada passo a passo (busca em memória → função estática → contagens de chamadas → gravador de campo → deslocamento de buffer): **[Guia passo a passo de análise ao vivo (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. Contrato e limites: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## Exemplos Gravados

Todas as saídas abaixo são execuções completas e não editadas capturadas contra o `xref.stripped` (`1,962,608` bytes, `0` símbolos, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) e verificadas em CI para corresponder linha por linha com `docs/recorded-data.js` (a menos de espaços em branco ao final das linhas).

### 1. Pseudo-C Estruturado e Tipado com Dicas de Deslocamento de Campos (`xref c --fields`)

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

### 2. Recuperação Interprocedural de Layout de Structs (`xref layout --callees`)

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

### 3. Fatiamento Retrospectivo de Programas (`xref slice`)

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

### 4. Realocação Entre Builds & Diferenças em Pseudo-C Normalizado (`xref diff-c`)

As linhas indentadas com `  ...` abaixo são emitidas diretamente por `xref diff-c` para indicar trechos normalizados sem alterações fora do bloco de diferenças:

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
## Referência de Comandos

As [opções avançadas](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) explicam a busca de deslocamentos na pilha e a saída que preserva os rótulos de salto.

As [consultas estruturadas e o MCP local](https://github.com/alex09x/xref/blob/main/docs/mcp.md) oferecem acesso programático ao mesmo núcleo de análise.

As [investigações delimitadas](https://github.com/alex09x/xref/blob/main/docs/investigations.md) conectam strings, referências, chamadas, evidências dos argumentos e um recorte escolhido explicitamente, preservando alternativas e limites.

As [investigações da origem dos campos](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) distinguem endereços relativos ao registrador de entrada de valores carregados e incluem evidências das instruções de memória e das funções chamadas.

### Inventário, Símbolos e Referências Cruzadas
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

### Layouts de Structs, Deslocamentos e Grafos de Chamadas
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

### Desmontagem, Pseudo-C, Fatiamento, Exportação de Crate e Diff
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

### Localizações no Código-Fonte Rust & Tabelas de Salto de Enums
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Origens de erros, proveniência e dados tipados
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Formas do serde, enums de erro, cópias e mudanças entre builds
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

### Perfis e traces offline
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
## Arquitetura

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
## Desempenho Registrado

Tempos de execução decorridos de comando único da CLI relatados pelo `xref 0.0.5` (`stderr`) em um `AMD Ryzen 9 9950X` (16 núcleos / 32 threads, Linux 6.8 `x86_64`, cache de páginas aquecido) analisando o binário despido `xref.stripped` (`1.96 MB`, `1,974` funções, `0` símbolos):

| Operação | Comando | Carga de ELF | Tempo Total |
|---|---|---:|---:|
| Inventário binário (`1,974` funções, `588` locais de pânico) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Varredura de referências cruzadas de strings e ponteiros em todo o binário | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Mapeamento de módulos Rust a partir de locais de pânico embutidos | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Recuperação interprocedural de layout de structs (callees diretos a 1 salto) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Fatiamento retrospectivo de programa + dicas de deslocamento de campos | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Correspondência de funções entre builds e diff de pseudo-C normalizado | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## Escopo e Limitações

- **Sistemas compatíveis:** Os comandos estáticos funcionam no Linux, macOS e Windows em x86-64 e ARM64. `live ...` e a gravação de perfis estão disponíveis apenas no Linux ou macOS e não aparecem na CLI do Windows.

- **Entrada suportada:** binários e objetos compartilhados ELF `x86-64` (`ET_EXEC`, `ET_DYN`). A partir da v0.2.0, xref também suporta executáveis, dylibs e bundles Mach-O thin x86-64 little-endian com DWARF unwind; veja [entradas Mach-O](https://github.com/alex09x/xref/blob/main/docs/macho.md). A v0.1.0 publicada suporta apenas ELF. A partir da v0.7.0, um Mach-O arm64 thin é lido para perfis (símbolos e `LC_FUNCTION_STARTS`, para `live profile` no macOS, `profile report` e `profile diff`). A partir da v0.9.0, o código de binários aarch64 ELF little-endian e Mach-O arm64 thin é decodificado para `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` e `data`; veja [Análise de código ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md). A partir da v0.10.0, executáveis e DLLs PE32+ x86-64 são lidos, com funções do `.pdata`, importações, realocações de base e exportações; a partir da v0.12.0, o código é lido com a convenção de chamada Microsoft x64. Veja [entradas PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md). A partir da v0.13.0 também são lidas imagens PE32 e ELF32 i386, assemblies .NET, binários Unity IL2CPP com seu `global-metadata.dat`, binários Mach-O universais (fat) (uma fatia por vez, escolhida com `--arch`) e binários Mach-O x86-64 somente com compact unwind. Veja [entrada x86 de 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md), [assemblies .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). Em i386, `card`, `callargs` e os outros comandos que traduzem código ainda leem apenas x86-64, e um método .NET virtualizado por um ofuscador é executado quando calcula chaves ou strings, mas não é traduzido de volta para C#. Mach-O i386, ARM de 32 bits e entradas big-endian não são suportados.
- **Descoberta de limites de funções:** Intervalos exatos de funções vêm das tabelas de desenrolamento `.eh_frame` (emitidas por padrão por `rustc`, `clang` e `gcc` em `x86-64`, mesmo após `strip --strip-all`), com fallback por lacuna/alvo de chamada quando entradas de desenrolamento estiverem ausentes. Binários sem `.eh_frame` (`strip -R .eh_frame`) dependem de limites heurísticos baseados em intervalos.
- **Análise ao vivo:** apenas Linux x86-64, um executável alvo por sessão. Instruções de escrita e chamadores dentro de bibliotecas compartilhadas são reportados como fora do executável alvo, sem função estática ou valor escrito. `probe`, `watch` e `trace` exigem acesso privilegiado a perf ou tracefs e adicionam traps ao processo observado. Se `profile` roda sem privilégios depende da política do kernel `perf_event_paranoid`, do acesso ptrace ao alvo e dos eventos escolhidos; o modo `--trigger-probe` exige acesso a perf em todo o sistema e tracefs gravável. A exceção é `live profile`, que também roda no macOS com Apple Silicon via `sample` (amostras por temporizador em segundos inteiros, pilhas por ponteiro de frame, contagens por frame). `--follow-children`, `--comm` e `--argv-match` adicionam apenas processos do mesmo executável. `sched` e `alloc` exigem acesso privilegiado a perf ou tracefs; `alloc` para uma thread duas vezes por chamada ao alocador e enxerga um alocador que exporte `malloc` e `free`, ou mimalloc ou jemalloc ligados ao programa, encontrados pelos símbolos.
- **Busca de campos serializados:** a classificação de escritores é uma heurística sobre evidências de instruções, não prova de que uma função manipula determinado objeto. As varreduras da imagem inteira são limitadas (262.144 funções, 128 MiB de código, orçamentos de arestas e de 30 segundos) e informam na cobertura quando um limite foi atingido.
- **Origens de erros:** `origin` lista locais candidatos classificados pela correspondência do valor, largura e layout da tag, com suas condições; não prova que um local seja executado. Uma tag passada é seguida por no máximo `--arg-depth` chamadas e 64 funções; um campo de registro movido por uma carga vetorial de 16 ou 32 bytes é listado nessa carga e não é seguido adiante.
- **Formas do serde, cópias e execução:** `schema` reconhece apenas o que as macros derive do serde escrevem (um `Deserialize` escrito à mão não deixa nada disso), imprime os nomes de transmissão e o tipo de valor que o leitor de cada campo aceita (um newtype mostra o que envolve, não seu nome em Rust), e considera serializador a função que escreve cada nome de campo uma única vez como chave. `route` associa uma tabela de salto a um enum pela codificação da tag ou pelo número de ramos, pois nada em um binário sem símbolos nomeia o enum sobre o qual um `match` opera. A pontuação do `twins` e as linhas relacionadas são heurísticas e não provam que uma função é uma cópia. `run` executa uma única thread sem chamadas de sistema, x87, MMX, AVX ou acessos via `fs`/`gs`; um valor que o carregador dinâmico escreveria interrompe a execução, a menos que o caso o forneça. Uma variante unit ou newtype renomeada para uma chave curta não tem visitor, e o binário não guarda seu nome Rust.
- **Chamadas indiretas:** `path --via-vtables` trata cada método de vtable armazenado no deslocamento do slot de uma chamada como possível função chamada, sem conhecer o tipo concreto; essas arestas são candidatas e são marcadas. `disp --who-serializes` e `variant --names-from` leem chaves e nomes de literais próximos ao código, portanto uma chave construída em tempo de execução não é encontrada.
- **Proveniência:** `deps` informa apenas o que o binário incorpora. Um binário Rust compilado sem `cargo-auditable` não tem manifesto, e crates não são inferidos de strings; versões são as strings registradas, sem consulta a registro ou banco de alertas.
- **Pseudo-C estático & inferência de deslocamentos:** Assinaturas de parâmetros (`arg_*`), tipos inferidos de ponteiros/inteiros (`const void *`, `usize`, `unk64`, etc.) e dicas de deslocamento de `--fields` (`->f_<off>`) são reconstruções estáticas conservadoras baseadas em usos no código de máquina, não tipos DWARF originais. Instruções SIMD/sistema não modeladas são preservadas inline como comentários explícitos em assembly `/* 0xaddr: ... */` em vez de serem silenciosamente omitidas — sempre verifique invariantes críticas com `xref asm`.

---

<a name="development--testing"></a>
## Desenvolvimento e Testes

Consulte [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) para orientações de contribuição.

Relate um problema ou um resultado errado em uma [issue no GitHub](https://github.com/alex09x/xref/issues/new/choose). A partir da v0.13.2, `xref --version` imprime esse endereço e o que uma issue precisa: a linha de versão (`xref -V` imprime só ela), o sistema operacional, o comando exato com a saída completa, o que você esperava no lugar e um binário ou os passos que reproduzem o problema. Descreva um binário privado em vez de anexá-lo.

O `rustc` precisa estar disponível no `PATH` ao executar os testes: a suíte de testes ponta a ponta compila `tests/fixtures/sample.rs` em um binário ELF temporário e valida os subcomandos da CLI contra ele.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## Citação

A entrada abaixo corresponde à versão arquivada mais recente (`v0.14.18`).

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
## Licença

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Sob licença dupla sob qualquer uma das opções:
- **Licença Apache, Versão 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) ou http://www.apache.org/licenses/LICENSE-2.0)
- **Licença MIT** ([`LICENSE-MIT`](../LICENSE-MIT) ou http://opensource.org/licenses/MIT)

à sua escolha.
