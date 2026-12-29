<!-- translation-source: 4c1d43dce3bd3079fb32198ddc63aaf64b694b5e -->

> [!NOTE]
> Dies ist eine Übersetzung der englischen Originaldokumentation für [Commit 4c1d43d](https://github.com/alex09x/xref/blob/4c1d43dce3bd3079fb32198ddc63aaf64b694b5e/README.md). Die kanonische und aktuellste Version ist stets auf [Englisch](https://github.com/alex09x/xref/blob/main/README.md) verfügbar.

<div align="center">

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | **[Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md)** | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

<br/>

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**Ultraschnelles Reverse-Engineering-Werkzeug für ELF-, Mach-O- und PE-Binärdateien (x86-64, arm64, i386), .NET-Assemblies und Unity-IL2CPP-Spiele.**

Finde Querverweise, rekonstruiere Struktur-Layouts, bilde Programmschnitte und lies strukturierten Pseudo-C-Code. Dieselben Ergebnisse der statischen Analyse helfen bei der Untersuchung laufender Prozesse unter Linux x86-64.

Binäranalyse ohne Vorindizierung in reinem, sicherem Rust (`#![forbid(unsafe_code)]`). Funktionsgrenzen stammen direkt aus `.eh_frame`-Unwind-Tabellen (mit heuristischem Fallback) und binärweite Abfragen dekodieren über alle CPU-Kerne in Millisekunden — selbst bei vollständig gestrippten Rust-Release-Binärdateien ohne Symboltabellen.

<br/>

[**Interaktive Workbench (xrefcode.com)**](https://xrefcode.com) · Von [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**Warum**](#why) · [**Installation**](#installation) · [**Schnellstart**](#quick-start) · [**Aufgezeichnete Beispiele**](#recorded-examples) · [**CLI-Referenz**](#command-reference) · [**Architektur**](#architecture) · [**Performance**](#recorded-performance) · [**Einschränkungen**](#scope--limitations) · [**Zitierung**](#citation)

</div>

---

<a name="why"></a>
## Warum

Klassische Reverse-Engineering-Suites setzen einen interaktiven Analysten voraus, der bereit ist, vor der ersten Frage minutenlang auf den vorab durchgeführten Import der gesamten Binärdatei in eine Datenbank zu warten. Bei gestrippten Rust-Binärdateien verschärft sich das Problem: Symbole fehlen, Zeichenketten sind nicht nullterminierte `(ptr, len)`-Slices in `.rodata`-Pools, und Bounds-Check-Panics zerlegen Schleifen in kalte Pfade, die einfache Decompiler in unleserliches `goto`-Spaghetti verwandeln.

**XRef** (`xref`) wurde für die schnelle iterative Analyse sowohl durch Reverse Engineers als auch durch autonome KI-Agenten entwickelt:

- **Kein vorab erstellter Index, kein veralteter Cache.** Analysebefehle bilden das ELF-Image im Speicher ab, ermitteln exakte Funktionsbereiche aus `.eh_frame`-Unwind-Einträgen (mit automatischem Span-Fallback) und durchsuchen Funktionen parallel über `rayon`. Ausnahme ist `xref field`: Es hält einen optionalen Index auf der Festplatte, der an die Inhalte der Eingabe und der xref-Programmdatei gebunden ist, und kann einen gespeicherten Bericht wiedergeben oder einen Hintergrund-Field-Daemon fragen; beide sind an den kanonischen Dateipfad und dessen Metadaten (Gerät, Inode, Größe, Änderungs- und Statuszeit) gebunden. Jede Änderung führt zu Neuaufbau oder Umgehung.
- **Natives strukturiertes, typisiertes Pseudo-C (`xref c`).** Hebt x86-64-Maschinencode direkt und ohne externe Tools in lesbares C an — inklusive unveränderlicher `arg_0..arg_5`-Signaturen, SSA-Lebensdauer-Netzen (`ptr_*`, `v_*`, `slot_*`), elementindizierter SIB-Arrays, 1-Operand-`128-Bit`-Erweiterungen bei `mul`/`imul`/`div`/`idiv`, mehrgliedriger `adc`/`sbb`-Übertragsketten, Überlauf-Intrinsics für vorzeichenbehaftete Arithmetik sowie strukturierter `if`/`else`/`while`/`do-while`/`switch`-Blöcke. Es rekonstruiert auch skalare SSE/AVX-Gleitkommaoperationen (`f32`/`f64`-Parameter, Rückgabe- und Aufrufergebnisse) und indirekte Aufrufe über konstante Vtables mit der Verzweigungsbedingung für jedes Ziel. Es erkennt auch Bibliothekscode: eine aufgerufene Funktion zum Abrufen oder Berechnen eines `HashMap`-Eintrags und ein inline eingefügtes chrono-`timestamp_millis`, das mit seinen Eingaben benannt wird. Ab v0.14.8 zeigen Aufrufe die Argumente, die in einem Register geblieben sind oder auf dem Stack liegen, und die `double`-Werte, die Funktionszeiger und Importe annehmen und zurückgeben.
- **Rust-spezifische Rekonstruktion gestrippter Binärdateien.** Erkennt Laufzeit-Helfer gestrippter Rust-Programme (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), schneidet exakte `(ptr, len)`-`&str`-Literale aus, ordnet `core::panic::Location`-Deskriptoren (`datei:zeile:spalte`) den ursprünglichen Crate-Pfaden zu und löst `Display`-Sprungtabellenzweige auf.
- **Slicing & binärübergreifendes Diffing (`xref slice`, `xref match`, `xref diff-c`).** Isoliert balancierte Anweisungen und Kontrollbedingungen, die einen bestimmten Aufruf oder Befehls-IP erreichen, findet verschobene gestrippte Funktionen zwischen Builds wieder und vergleicht normalisiertes Pseudo-C unter Abstraktion volatiler Hex-Adressen. Ab v0.14.7 verfolgt ein Slice Werte durch Schleifen: Es enthält, was ein Durchlauf dem nächsten hinterlässt, und jedes `return`, `break` oder `goto`, das entscheidet, ob das Ziel ausgeführt wird.
- **Suche nach serialisierten Feldern (`xref field`).** Verknüpft serialisierte Schlüssel-Strings mit Struct-Feld-Offsets samt Instruktionsbelegen und ordnet Kandidatenfunktionen ein, die diese Felder schreiben – optional nur solche, die über einen zurückgegebenen, Argument- oder geladenen Zeiger schreiben (`--writer-root`). Ergebnisse sind Kandidaten mit ihren Belegen, kein Beweis für einen Quelltyp.
- **Fehlerursprünge und konstante Argumente (`xref origin`, `xref callargs`).** `origin` beginnt bei einer Fehlermeldung und listet den Code, der sie erzeugt: Schreibzugriffe auf ihren Enum-Tag mit passendem Wert, passender Breite und Layout, Konvertierungen von innen nach außen, Aufrufe, die den Tag an den Schreibzugriff übergeben, und die Bedingungen an jeder Stelle. Ein übergebener Tag wird durch vom Aufgerufenen erhaltene Kopien, Spills, Stack-Objekte und Frame-Pointer, Stack-Argumentplätze, Kopien in Datensätze und Schleifen verfolgt, die diese später nach Wert lesen. `callargs` listet jeden Aufruf mit einer Konstante, gruppiert nach aufgerufener Funktion. Die Stellen sind Kandidaten mit Belegen.
- **Provenienz und typisierte Daten (`xref deps`, `xref data`).** Liest das von [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) in Rust-Binärdateien eingebettete Abhängigkeitsmanifest (`.dep-v0`) und die Go-Modulliste (`.go.buildinfo`) samt Compiler-/Linker-Strings und Build-ID; `data` liest typisierte Werte (`u8`..`u64`, `f32`/`f64`, Bytes, Strings) an einer virtuellen Adresse.
- **Konstanten, Aufrufreihenfolge und Erreichbarkeit (`xref const`, `xref calls --order`, `xref path`).** `const` sucht einen Wert statt seiner Adresse: ausgerichtete Kopien einer Gleitkommazahl, Ganzzahl oder Bytefolge in den Daten samt den ladenden Instruktionen, unmittelbare Werte mit denselben Bits und die Teile, anhand derer der Code eine Bytefolge vergleicht. `calls --order` reduziert eine große Funktion auf ihre Aufrufe innerhalb der umgebenden Schleifen und Bedingungen. `path --to-any` prüft, welche von mehreren Zieladressen eine Funktion erreicht; `--via-vtables` ergänzt `dyn`-Aufrufe als entsprechend markierte Kandidatenkanten zu jeder Vtable-Methode in diesem Slot; ohne Pfad nennt es die indirekten Aufrufe, denen es nicht folgen konnte. Ab v0.14.1 liest `--via-vtables` auch arm64-Code, in dem ein `dyn`-Aufruf aus `ldr xN, [xM, #off]` gefolgt von `blr xN` besteht. Ab v0.14.5 sagt `refs ADDR` bei jedem Treffer, ob er liest, schreibt oder die Adresse nimmt, und findet die globalen Variablen, die an eine feste Adresse gelinkter Code über absolute Operanden anspricht. Ab v0.14.6 zählt ein bedingter Sprung in eine andere Funktion in `calls`, `path` und `c` als Aufruf, und eine Bedingung nach `bt`, `tzcnt` oder einem `cmpxchg` mit `lock` liest sich als das, was diese Instruktion geprüft hat.
- **Enum-Varianten und serialisierte Schlüssel (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` listet jeden Zweig einer Sprungtabelle mit Aufrufen und Literalen auf und kann die Zweige anhand der Tabelle eines anderen Dispatchers benennen (`--names-from`); `disp --who-serializes` nennt den Schlüssel, unter dem ein Struct-Feld serialisiert wird; `layout` listet die Konstanten auf, gegen die jedes Feld geprüft wird.
- **Serde-Wire-Formate & Fehler-Enums (`xref schema`, `xref errors`, `xref route`).** `schema` liest, was die Derive-Makros von serde in einem Binary hinterlassen, und gibt die Form jedes Typs aus: Felder in Deklarationsreihenfolge, die Felder, die eine kurze Eingabe weglassen darf, und die, die der Serializer auslässt, Enum-Varianten mit Index und Tagging sowie den Inhalt einer Newtype-Variante; `--diff` vergleicht zwei Builds. `errors` listet ausgehend von einer Meldung jede Variante eines Fehler-Enums mit ihrer Meldungsvorlage auf und ordnet die Zeilen zweier Builds einander zu. `route` führt vom Wire-Namen einer Variante zu den Enums, die sie enthalten, zu den Sprungtabellen, die über sie verzweigen, und zu den Handlern ihres Arms. Ab v0.14.1 erhält ein Enum, dessen Varianten in kurze Schlüssel umbenannt sind, seine Schlüsselliste aus dem `match`, dessen Zweige die Visitor seiner Varianten aufrufen, sodass jeder Schlüssel neben der Rust-Variante steht, die er erzeugt. Ab v0.14.2 liefert auch ein Binary, das ein älterer rustc (1.88 und früher) gebaut hat, seine Variantenlisten und Feldnamen. Ab v0.14.4 zeigt `schema` auch, was jedes Feld enthält: die Breite einer Zahl, eine `option`, eine Liste, Map oder ein Tupel mit seinen Elementen oder den Typ, der dort gelesen wird. Bei einem Build von rustc 1.101 liest es die Feldreihenfolge aus dem abgeleiteten `Debug` des Typs.
- **Kopien, Ausführung & Änderungen zwischen Builds (`xref twins`, `xref run`, `xref changes`).** `twins` listet die anderen monomorphisierten Kopien einer Funktion im selben Binary auf, bewertet nach gemeinsamen Panic-Stellen, Strings, Kontrollfluss und aufgerufenen Funktionen. `run` führt eine Funktion in einem x86-64-Interpreter mit vorgegebenen Registern, Speicher und Stubs für Importe aus und gibt aus, was sie zurückgibt oder warum sie angehalten hat; das Eingabe-Binary selbst wird nie ausgeführt. `changes` liest zwei Builds und ordnet die Unterschiede nach Rang: serde-Formen, Fehlertabellen, Funktionen mit geänderten Konstanten oder geändertem Kontrollfluss und Funktionen, die nur in einem Build vorkommen.
- **ARM64-Code (`xref refs`, `xref asm`, `xref c`, `xref match`).** Ab v0.9.0 werden auch aarch64-ELF- und arm64-Mach-O-Binärdateien dekodiert: Jede `adrp`-Seite wird bis zum `add`, Load oder Store verfolgt, der die Adresse vervollständigt, Aufrufe über Stubs und PLT-Einträge werden nach ihren Importen benannt, und die Befehle für Suche, Aufrufgraph, Listing und Quellzeilen liefern dieselben Antworten wie auf einem x86-64-Build desselben Codes. Ab v0.13.0 übersetzen `c` und `args` AArch64-Code nach AAPCS64, und auch `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` und `twins` arbeiten damit; `match` ordnet die Funktionen eines arm64-Builds denen eines x86-64-Builds desselben Quellcodes zu. Ab v0.13.1 zeigt `c` auf AArch64 keine Registernamen: Werte werden deklariert und typisiert, vor dem Schreiben gelesene Register sind die Parameter (`x8` als `sret`), Stackplätze erhalten ihre Typen aus den Zugriffen und C++-Namen werden demangelt. Siehe [ARM64-Codeanalyse](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, Debug-Namen und Windows-Eingaben (`xref classes`, `xref resources`).** Ab v0.10.0 nimmt eine Binärdatei, die ihr DWARF behalten, aber ihre Symboltabelle verloren hat, Funktionsnamen, Funktionsgrenzen und Quellzeilen aus dem DWARF. In einer Free-Pascal-Binärdatei listet `classes` die Klassen aus ihren VMTs mit Feldern, Properties und virtuellen Slots; `c` benennt die Felder des Objekts einer Methode (`arg_0->Market->Price`), liest String-Konstanten als Literale und nimmt, wenn die Binärdatei gar keine Symbole hat, Methodennamen aus der RTTI; `resources` listet die Formulare und Dateien in `fpc.resources`. Auch PE32+-x86-64-Programme und -DLLs werden gelesen. Der Pseudo-C-Code liest Vorzeichen- und Betragsmasken als `-x` und `fabs(x)`, eine Multiplikation mit einer magischen Zahl als `/` oder `%` sowie x87-Code. Ab v0.11.0 benennt `c` auch die Felder innerhalb eines Record-Felds (`arg_0->Content.Price`) und die eines mit `as` umgewandelten Objekts. Ab v0.12.0 folgt er auch typisierten Zeigerfeldern (`arg_0->Order->Price`), benennt Feldadressen (`&arg_0->Content`) und bestimmt den Typ einer temporären Variable nach der Zuweisung, die jede Zeile erreicht. Ab v0.13.0 werden Delphi-Win64-Programme auf dieselbe Weise gelesen: `classes` liest Delphi-VMTs, Methoden einer Binärdatei ohne Symbole werden anhand der Methodenlisten der Klassen benannt, Stringkonstanten als Literale gelesen, `resources` listet das Ressourcenverzeichnis und seine Formulare auf, `refs` findet UTF-16-Text und eine RTTI-Adresse wird als `TypeInfo(Name)` gelesen. Ab v0.13.1 werden die Hilfsfunktionen der Unit System nach der Funktion ihres Codes benannt (`@AsClass`, `@GetMem`, `@UStrClr` und weitere), das Ergebnis einer `as`-Umwandlung erhält den Typ seiner Klasse, Gleitkommakonstanten werden als Werte ausgegeben und `classes` listet virtuelle Methoden und veröffentlichte Eigenschaften auf. Ab v0.13.3 werden die virtuellen Methoden, die die Laufzeitbibliothek deklariert, benannt, wenn die VMT der Klasse den abstrakten Stub dort hat, wo die Deklaration ihn vorsieht (`TThread.Execute` und die Überschreibung in einer Worker-Klasse), `System.ErrorAt` und `System.Error` werden benannt, und ein mit `pxor` negiertes Double liest sich als `-x`. Ab v0.14.0 lesen sich die verstümmelten Free-Pascal-Symbole aus `.symtab` als Unit-, Klassen- und Methodennamen (wo beide vorhanden sind, gewinnen die DWARF-Namen), `refs` findet auch die Instruktionen, die den Wert eines Textes oder einer Adresse als Immediate tragen, `sym --data` listet globale Variablen, und der Pseudo-C benennt sie an ihren Adressen; das Objekt, das eine Funktion zurückgibt oder ein dynamisches Array enthält, wird aus DWARF typisiert. Ab v0.14.3 gibt `c --type arg_1=TSettings` die Klasse einer Variablen von Hand an, und der Kopf schlägt eine Klasse vor, wenn jeder über einen Parameter gelesene Offset eines ihrer Felder ist. Ab v0.14.5 listet `classes` auch Free-Pascal-Records, deren erweiterte RTTI ihre Felder benennt, mit den globalen Variablen jedes Typs, und der Pseudo-C-Code benennt die Felder einer solchen Variablen; ein virtueller Aufruf auf einem Objekt bekannter Klasse nennt die Methode dieser Klasse; und `classes --exact` nimmt einen vollständigen Namen. Ab v0.14.6 listet `classes` Instanzen generischer Klassen wie `TList<System.LongInt>` auf, und die Felder eines Objekts, das ein Konstruktor erzeugt, lesen sich mit Namen. Siehe [Namen aus DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) und [PE32+-Eingaben](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **.NET-Assemblies und Unity IL2CPP (`xref classes`, `xref c`).** Ab v0.13.0 wird ein .NET-Assembly anhand seiner Metadaten und IL gelesen: Typen, Methoden und Felder nach Namen, `refs` über Benutzerstrings und das jeweilige ladende `ldstr`, `callers` und `calls` über Aufruf-Token, `asm` als IL mit aufgelösten Operanden und `c` als Pseudo-C#. Eine portable PDB neben dem Assembly ergänzt Quellzeilen und lokale Namen; der native Code eines ReadyToRun-Images erhält die Namen der Methoden, aus denen er kompiliert wurde. `GameAssembly.dll`, `GameAssembly.dylib` oder `libil2cpp.so` eines Unity-IL2CPP-Spiels bezieht Methodennamen, generische Instanzen, Feldoffsets und Stringliterale aus `global-metadata.dat`, sodass `classes --fields` die Layouts auflistet und `c` die Felder benennt. Ab v0.13.1 gibt `c` strukturiertes C# aus (`if`/`else`, Schleifen, `foreach`, `switch`) und macht gängige Verschleierungen ohne Ausführung des Assemblys rückgängig: Konstanten werden zusammengefasst, Proxy-Stubs als die weitergeleiteten Methoden gelesen, Strings durch Auswertung des Entschlüsselers entschlüsselt und Delegate-Maps aus einer verschlüsselten Ressource rekonstruiert, die ein Obfuskator zur Laufzeit daraus erstellt. Entschlüsselt ein Obfuskator seine Strings mit einer eigenen virtuellen Maschine, führt xref diese Laufzeitumgebung statisch im IL-Auswerter aus und gewinnt so Schlüssel und Strings. Von einem Obfuskator umbenannte Member erhalten aus ihrer Rolle generierte Namen (`set_Price`, `add_Changed`), die als generiert gekennzeichnet sind; `stats` meldet, wenn ein Assembly verschleiert aussieht und was noch verbleibt. Ab v0.13.3 benennt nur ein Merkmal, das allein ein Obfuscator hinterlässt, Member um, und ein portables PDB neben der Assembly behält die echten Namen; die Zustandsmaschine eines Iterators liest sich als `yield return`; Konstanten lesen sich als `true`, `false` und Enum-Member; eine statische Eigenschaft eines Bibliothekstyps liest sich als Eigenschaft; `c --out DIR` und `dump --out DIR` schreiben jede Methode in eine eigene Datei und entschlüsseln die Strings einmal für alle. Ab v0.14.0 listet `members` die Assemblies, die ein Image mitbringt: die Dateien eines .NET-Single-File-Bundles und die Assemblies, die ein Resolver aus Ressourcen entschlüsselt, auch aus einem Container, den ein `AppDomain.ResourceResolve`-Handler entschlüsselt und entpackt; jede öffnet sich mit `-b APP!NAME` als Ziel. Methodenrümpfe, die ein Protector verschlüsselt hält, werden wiederhergestellt, indem sein Modulinitialisierer im Evaluator läuft, ob er sie über ihre Stubs schreibt oder dem JIT aus einem `compileMethod`-Hook übergibt; Schlüssel eines Decryptors, die ein statischer Konstruktor setzt, werden gefaltet; und die Zustandsmaschine einer async-Methode liest sich als `await`. Ab v0.14.4 bleibt das Wiederhergestellte (Methodenkörper und Assemblies) für den nächsten Befehl auf der Platte, `members --clear-cache` löscht es, und `members --out DIR` schreibt die Assemblies in Dateien. Ab v0.14.5 hält `c` einen Wert, der gelesen wurde, bevor eine Anweisung seine Quelle ändert, in einer temporären Variablen, sodass sich `items[i++] = x` und obfuskierter Code in der Reihenfolge ihrer Ausführung lesen; `callers` folgt Aufrufen über eine Instanz eines generischen Typs; `classes --fields` gibt die Werte von Enum-Mitgliedern und Konstanten aus; und eine Konstante neben einem Enum-Wert liest sich als dessen Mitglied. Ab v0.14.6 erscheinen `return`, `break` und `continue` in einem `try`, `lock` oder `foreach` als solche, und der Code hinter der Anweisung bleibt im Listing; asynchrone Lambdas und lokale Funktionen lesen sich als `await`; und `callers` listet auch die Aufrufe über die Interface- oder Basismethode auf, die eine Methode implementiert oder überschreibt. Siehe [.NET-Assemblies](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32-Bit-x86 und universelle Binärdateien (`xref c`, `xref args`, `--arch`).** Ab v0.13.0 werden PE32- und ELF32-i386-Images geladen: Such-, Aufrufgraph- und Listing-Befehle dekodieren 32-Bit-Code, und `c` und `args` lesen cdecl-, stdcall-, fastcall- und thiscall-Funktionen und unterscheiden sie anhand von `ret N` und der zuerst gelesenen Register. Ein universelles (fat) Mach-O wird abschnittsweise gelesen, wobei `--arch` den Abschnitt auswählt; ein x86-64-Mach-O nur mit compact unwind bezieht seine Funktionsbereiche aus den Funktionsanfängen. Ab v0.13.1 ist ein PE32-Import-Thunk eine eigene Funktion, und ein Aufruf darüber gibt den Import mit seinen Argumenten aus. Siehe [32-Bit-x86-Eingaben](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [universelle Binärdateien](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Strukturierte Ausgabe für Agenten (`xref query`, `xref mcp`).** Versioniertes JSON für ein unveränderliches Image: `info` beginnt mit einer Ersteinschätzung (Sprache, Toolchains, eingebettete Abhängigkeiten, ausführbare Folgeabfragen), jede Antwort enthält eine Vertrauensstufe (`observed`, `derived`, `inferred`) und eine deterministische Beleg-ID; Binärinhalte werden als nicht vertrauenswürdige Daten markiert. `--compact` hält MCP-Antworten kurz. Ab v0.14.4 wird Code von Windows x64, 32-Bit-x86 und .NET hier so gelesen wie auf der Kommandozeile. Frühere Versionen lasen ihn als Linux-x86-64-Code: Verwerfen Sie deren `c`-Antworten zu solchen Dateien.
- **Inspektion laufender Linux-Prozesse (`xref live`).** Verbindet die statische Sicht mit einem laufenden x86-64-Linux-Prozess: findet Werte in seinem Speicher, löst Laufzeitzeiger zu statischen Funktionen auf, zählt Aufrufe und Aufrufer mit begrenzten Uprobes, benennt mit Hardware-Watchpoints die Instruktion, die ein Feld schreibt, und zeichnet geordnete Aufruffenster pro Thread (`live trace`), begrenzte CPU-Profile (`live profile`, das auch geforkten Kindprozessen und jedem mit einem bestimmten Namen gestarteten Prozess folgen kann), die Stellen, an denen ein Prozess wartet (`live sched`: Off-CPU-Zeit mit den Stacks, in denen er blockierte, Kontextwechsel, Aufweckungen und jeder Systemaufruf mit seiner Latenz), Allokationen nach Aufrufstelle (`live alloc`: Anzahl, Bytes und am Ende noch belegte Bytes) sowie die Call-Stacks auf, die anonymen Speicher halten (`live heap`) — jedes Ergebnis nennt seine Abdeckung und Grenzen. Auf macOS mit Apple Silicon sampelt `live profile` einen Prozess über das Systemwerkzeug `sample`.
- **Profile und Offline-Traces (`xref profile`, `xref symbolize`, `xref edges`).** Fasst `.xprof`-Aufzeichnungen zusammen, annotiert und vergleicht sie, benennt Frames in Shared Libraries, im Kernel und im vDSO, teilt Samples nach Threads auf, importiert `perf.data` (einschließlich Programmen, die mit `perf record -- CMD` gestartet wurden, und begrenzter Intel-PT-Dekodierung) sowie `perf script`-Text und ordnet gespeicherte Stacks und beobachtete Aufrufkanten der gewählten ausführbaren Datei zu. `profile diff` paart Bibliotheks- und Kernelfunktionen über den Namen, sodass ein entferntes `memset` als verschwunden erscheint. Ab v0.13.1 liest `profile report --windows FILE --merge-windows` ein ganzes Fensterprotokoll als einen Bericht (`--by-label` erzeugt einen pro Label), und das Stack-Unwinding findet die Regeln jedes Frames per Binärsuche über die FDEs, sodass eine große Binärdatei den Bericht nicht mehr verlangsamt. Ab v0.13.2 werden die Zeilen einer Aufnahme mehrerer Ereignisse nach dem führenden Ereignis sortiert, und `profile report --sort EVENT` macht ein anderes aufgenommenes Ereignis zum führenden: Seine Spalte steht vorn, und `--top` behält die Zeilen, die es am häufigsten zählt.

Erkunden Sie **114 unveränderte, aufgezeichnete CLI-Durchläufe** an der gestrippten `xref`-Binärdatei selbst in der statischen Browser-Workbench unter **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## Installation

### In einer Zeile (Linux & macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

Das Skript wählt die Methode selbst: das Release-Binary für Ihre Plattform, geprüft gegen die veröffentlichte SHA-256, oder `cargo install xref-code --locked`, wenn kein vorgefertigtes Binary passt. `XREF_VERSION=v0.14.15` legt ein Release fest; `XREF_INSTALL_DIR` bestimmt das Verzeichnis (Standard `/usr/local/bin`, falls beschreibbar, sonst `~/.local/bin`). Wer möchte, [liest das Skript](https://xrefcode.com/install.sh) vorher.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

Das Installationsprogramm verwendet standardmäßig `%LOCALAPPDATA%\Programs\xref` und ergänzt den Benutzer PATH. `XREF_VERSION` wählt die Version und `XREF_INSTALL_DIR` das Verzeichnis. Das Windows [ZIP](https://github.com/alex09x/xref/releases/latest) und die Prüfsummen stehen auf der aktuellen Release Seite.

### Homebrew (Linux & macOS)

Installiert die vorkompilierte `xref`-Binärdatei direkt aus dem [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps)-Tap (keine Cargo-Kompilierung erforderlich):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Vorkompilierte Release-Archive

Die Archive für `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` enthalten `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` in Unix `.tar.gz` und Windows `.zip`; beide GNU Ziele benötigen `glibc >= 2.34`, musl unterstützt ältere Linux Systeme und die Archive für macOS Intel, Linux ARM64, musl und Windows gibt es seit v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.15/xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.15/xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo & `crates.io` (Linux, macOS & Windows)

Veröffentlicht auf [`crates.io` als `xref-code`](https://crates.io/crates/xref-code), was das CLI-Programm `xref` installiert (erfordert `rustc 1.88+` für Edition 2024 `let`-Chains; vorkompilierte Binärdateien funktionieren auch via [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.15 --locked
```

---

<a name="quick-start"></a>
## Schnellstart

Übergeben Sie `-b <BINARY>` bei jedem Befehl oder setzen Sie `XREF_BIN=/path/to/binary` pro Shell-Sitzung. Adressen sind statische Image-VAs in `0x`-Hexadezimal- oder Dezimalschreibweise; die Mach-O-RVA-Basis ist `__TEXT.vmaddr`. Ab v0.13.0 wählt die globale Option `--arch x86_64|arm64|arm64e` (oder `XREF_ARCH`) den Abschnitt eines universellen Mach-O; standardmäßig liest xref den Abschnitt des Hosts, sonst den einzigen lesbaren, und `stats` listet alle Abschnitte auf. Siehe [universelle Binärdateien](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## Verwendung mit KI-Agenten (MCP)

`xref mcp` startet einen schreibgeschützten MCP-Server über stdio für eine Binärdatei und stellt das Werkzeug `xref_query` bereit. In den Argumenten von `tools/call` steht die Abfrage unter `request`; beginnen Sie also mit `{"request":{"operation":"info"}}`. Auf der Kommandozeile entfällt diese Hülle: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: Fügen Sie dies in `~/.codex/config.toml` ein (oder in `config.toml` im Codex-Heimatverzeichnis):

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: Fügen Sie dies in `.cursor/mcp.json` im Projekt oder global in `~/.cursor/mcp.json` ein:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

Siehe [MCP-CLI-Referenz](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) und [Dokumentation zu strukturierten Abfragen](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## Live-Prozessanalyse (Linux x86-64)

Ab v0.3.0 verbindet `xref live` einen laufenden Linux-x86-64-Prozess mit der statischen Analyse seiner verifizierten Binärdatei. Übergeben Sie dieselbe ELF-Datei mit `-b`; xref prüft diese vor jeder Adressauflösung gegen `/proc/<pid>/exe` (GNU build-id oder SHA-256).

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

- `maps`, `resolve` und `memscan` lesen ausschließlich `/proc/<pid>/maps` und `/proc/<pid>/mem` (ptrace-Zugriff auf das Ziel ist erforderlich; der Prozess wird nicht angehalten).
- `probe` und `watch` öffnen perf-Events auf dem Ziel und erfordern privilegierten perf-Zugriff (root oder `CAP_PERFMON`). Jeder Treffer erzeugt einen Trap im Zielprozess; halten Sie Beobachtungsfenster bei ausgelasteten Prozessen kurz.
- `trace` verwendet eine isolierte `tracefs`-Uprobe-Instanz und benötigt beschreibbares tracefs (normalerweise root); seine Fenster schließen an der angegebenen Stopp-Adresse oder Rückkehr und enden an expliziten Fenster-, Ereignis- und Zeitlimits. `profile` sampelt mit perf-Ereignissen und schlägt fehl, wenn die Kernel-Richtlinie die angeforderten Ereignisse nicht erlaubt, statt sie stillschweigend zu ersetzen. `heap` verfolgt Speicher-Systemaufrufe (`mmap`, `munmap`, `mremap`, `brk`) über Kernel-Tracepoints und wickelt bei jedem den Benutzerstack ab; `malloc` wird nicht abgefangen. Nur während der Beobachtung durch xref gemappter Speicher wird zugeordnet; Arena-Speicher, den ein späteres `malloc` wiederverwendet, zählt für den Stack, der ihn zuerst erweitert hat.
- `profile --follow-children` sampelt auch die Prozesse, die ein gesampelter Prozess forkt (einschließlich eines Daemons, der mit `fork`, `setsid` und einem zweiten `fork` gestartet wird); `--comm NAME` und `--argv-match TEXT` fügen jeden Prozess derselben ausführbaren Datei hinzu, der mit diesem Namen oder dieser Befehlszeile startet, jeweils mit seinem eigenen Adresslayout.
- `sched` zeichnet Kontextwechsel und die `raw_syscalls`-Tracepoints auf: Off-CPU-Zeit nach dem Stack, in dem der Thread blockierte (einschließlich des Bibliotheksaufrufs, etwa `libc.so.6:poll`), freiwillige und verdrängte Wechsel, Aufweckungen pro Sekunde und Latenzhistogramme pro Aufruf. `alloc` setzt Uprobes auf `malloc`, `calloc`, `realloc` und `free` des Allokators und entrollt den Stack jeder Allokation; gezählt wird nur der äußerste Allokatoraufruf eines Threads. Beide schreiben `.xprof`-Aufzeichnungen für `profile report` und `profile diff`.
- `stat` zählt Ereignisse ohne Sampling, mit einem perf-Zähler pro Thread und Ereignis, wie `perf stat`: `--pid` zählt jeden Thread mit den Threads, die er erzeugt, `--tid` nur den Thread selbst. Sein JSON enthält die aktivierte und die laufende Zeit jedes Zählers, und `xref stat diff` vergleicht Läufe zweier Builds mit der Streuung jeder Seite, für ein A/B-Gate.
- `profile` mit wiederholtem `--event` tastet bis zu vier Ereignisse in einer Sitzung ab, jedes mit eigenem Sampler pro Thread, und die Berichte geben eine Spalte pro Ereignis mit Cache-Misses pro tausend Zyklen und Instruktionen pro Zyklus. `profile report --by callsite --of FUNCTION` ordnet eine heiße Blattfunktion wie `memcpy` den Aufrufen zu, die sie betreten haben, jeden mit der Inline-Kette am Aufruf aus DWARF und den konstanten Argumenten des Aufrufs. Die Zeilen sind nach dem zuerst aufgenommenen Ereignis sortiert; `profile report --sort instructions` sortiert sie nach einem anderen, dessen Spalte dann vorn steht.
- `profile report --of FUNCTION` liest die Samples, die durch eine Funktion laufen, Inline-Frames aus DWARF mitgezählt: `--by line` gibt ihre eigenen Zeilen mit der dort eingebetteten generischen Instanz, `--by caller` den aufrufenden Frame (auch für eine Bibliotheksfunktion wie `memcmp`) und `--by caller-path --depth N` die Ketten darüber. `--exclude PATTERN` lässt einen Durchlauf weg, den der gemessene Pfad nicht ausführt, und sagt, wie viel er ausmachte. `profile diff --other` paart zwei Builds über Symbolnamen, und `--windows-before`/`--windows-after` vergleichen zwei Läufe über die Log-Fenster, die beide abdecken, etwa Blockhöhen. Bei mehreren Ereignissen gibt `--json` in jeder Zeile die Zählwerte jedes Ereignisses. `live alloc` verfolgt außerdem mimalloc oder jemalloc, die in ein Rust-Programm gelinkt sind, über deren eigene Einstiegspunkte.
- Auf macOS (Apple Silicon) führt `live profile` `/usr/bin/sample` für den Prozess aus und prüft die `LC_UUID` der Binärdatei; ein arm64-Mach-O wird nur für seine Symbole und Funktionsanfänge gelesen, daher funktionieren `profile report` und `profile diff`, `annotate` jedoch nicht.
- Die Ergebnisse unterscheiden Beobachtung von Inferenz: Ein Zähler von null gilt nur für das angegebene Zeitfenster und die erfassten Threads, gemeldete Schreiber sind Kandidaten mit explizitem Konfidenzwert, und verworfene Events oder spät verbundene Threads machen Zähler zu einer unteren Schranke.

Schrittweise aufgezeichnete Sitzung (Speichersuche → statische Funktion → Aufrufzähler → Feldschreiber → Pufferverschiebung): **[Live-Analyse-Leitfaden (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. Vertrag und Grenzen: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## Aufgezeichnete Beispiele

Alle nachfolgenden Ausgaben sind vollständige, ungekürzte Durchläufe gegen `xref.stripped` (`1.962.608` Bytes, `0` Symbole, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`), die in CI zeilengetreu mit `docs/recorded-data.js` (abgesehen von nachgestellten Leerzeichen am Zeilenende) abgeglichen werden.

### 1. Strukturierter, typisierter Pseudo-C-Code mit Feld-Offset-Hinweisen (`xref c --fields`)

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

### 2. Interprozedurale Struct-Layout-Rekonstruktion (`xref layout --callees`)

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

### 3. Rückwärts gerichtetes Program-Slicing (`xref slice`)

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

### 4. Build-übergreifende Relokation & Diff von normalisiertem Pseudo-C (`xref diff-c`)

Die nachfolgend eingerückten `  ...`-Zeilen werden direkt von `xref diff-c` ausgegeben, um unveränderte normalisierte Zeilen außerhalb des Diff-Hunks zu markieren:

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
## Befehlsreferenz

Die [erweiterten Optionen](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) beschreiben die Suche nach Stack-Offsets und die Ausgabe mit erhaltenen Sprungmarken.

[Strukturierte Abfragen und lokales MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md) ermöglichen den programmatischen Zugriff auf denselben Analysekern.

[Begrenzte Untersuchungen](https://github.com/alex09x/xref/blob/main/docs/investigations.md) verbinden Zeichenketten, Referenzen, Aufrufe, Argumentbelege und einen ausdrücklich gewählten Slice und erhalten dabei Alternativen und Grenzen.

[Untersuchungen zur Feldherkunft](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) unterscheiden Adressen relativ zum Eingangsregister von geladenen Werten und liefern Belege aus Speicherzugriffen und aufgerufenen Funktionen.

### Inventarisierung, Symbole & Querverweise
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

### Struct-Layouts, Displacements & Aufruf-Graphen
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

### Disassemblierung, Pseudo-C, Slicing, Crate-Export & Diffing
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

### Rust-Quellcode-Orte & Enum-Sprungtabellen
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Fehlerursprünge, Provenienz und typisierte Daten
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Serde-Formen, Fehler-Enums, Kopien & Änderungen zwischen Builds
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

### Profile & Offline-Traces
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
## Architektur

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
## Gemessene Performance

Reale CLI-Laufzeiten laut Ausgabe von `xref 0.0.5` (`stderr`) auf einem `AMD Ryzen 9 9950X` (16 Kerne / 32 Threads, Linux 6.8 `x86_64`, warmer OS-Seitencache) bei der Analyse von gestripptem `xref.stripped` (`1.96 MB`, `1.974` Funktionen, `0` Symbole):

| Vorgang | Befehl | ELF-Ladezeit | Gesamtdauer |
|---|---|---:|---:|
| Binärdateiinventur (`1.974` Funktionen, `588` Panic-Positionen) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Binärweiter Querverweisscan nach Zeichenketten und Zeigern | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Rust-Modulabbildung aus eingebetteten Panic-Positionen | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Interprozedurale Struct-Layout-Rekonstruktion (1-Hop-Callees) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Rückwärts gerichteter Program-Slice + Feld-Offset-Hinweise | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Funktionsabgleich über Builds hinweg & Diff von normalisiertem Pseudo-C | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## Anwendungsbereich & Einschränkungen

- **Unterstützte Systeme:** Statische Befehle laufen unter Linux, macOS und Windows auf x86-64 und ARM64. `live ...` und Profilaufzeichnungen sind nur unter Linux oder macOS verfügbar und fehlen in der Windows-CLI.

- **Unterstützte Eingaben:** `x86-64`-ELF-Binärdateien und Shared Objects (`ET_EXEC`, `ET_DYN`). Ab v0.2.0 werden auch unterstützt: dünne Little-Endian-x86-64-Mach-O-Programme, dylibs und bundles mit DWARF-Unwind-Daten; siehe [Mach-O-Eingaben](https://github.com/alex09x/xref/blob/main/docs/macho.md). Die veröffentlichte v0.1.0 unterstützt nur ELF. Ab v0.7.0 wird ein thin arm64-Mach-O für Profile gelesen (Symbole und `LC_FUNCTION_STARTS`, für `live profile` auf macOS, `profile report` und `profile diff`). Ab v0.9.0 wird der Code von Little-Endian-aarch64-ELF- und thin arm64-Mach-O-Binärdateien für `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` und `data` dekodiert; siehe [ARM64-Codeanalyse](https://github.com/alex09x/xref/blob/main/docs/arm64.md). Ab v0.10.0 werden PE32+-x86-64-Programme und -DLLs gelesen, mit Funktionen aus `.pdata`, Importen, Basisrelokationen und Exporten; ab v0.12.0 wird ihr Code mit der Aufrufkonvention von Microsoft x64 gelesen. Siehe [PE32+-Eingaben](https://github.com/alex09x/xref/blob/main/docs/pe.md). Ab v0.13.0 werden auch PE32- und ELF32-i386-Images, .NET-Assemblies, Unity-IL2CPP-Binärdateien mit ihrer `global-metadata.dat`, universelle (fat) Mach-O-Binärdateien (jeweils ein mit `--arch` ausgewählter Abschnitt) und x86-64-Mach-O-Binärdateien nur mit compact unwind gelesen. Siehe [32-Bit-x86-Eingaben](https://github.com/alex09x/xref/blob/main/docs/i386.md), [.NET-Assemblies](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). Auf i386 lesen `card`, `callargs` und die anderen Befehle zur Codeübersetzung weiterhin nur x86-64, und eine von einem Obfuskator virtualisierte .NET-Methode wird ausgeführt, wenn sie Schlüssel oder Strings berechnet, aber nicht zurück nach C# übersetzt. Mach-O i386, 32-Bit-ARM und Big-Endian-Eingaben werden nicht unterstützt.
- **Ermittlung von Funktionsgrenzen:** Exakte Funktionsbereiche stammen aus `.eh_frame`-Unwind-Tabellen (standardmäßig erzeugt von `rustc`, `clang` und `gcc` auf `x86-64`, selbst nach `strip --strip-all`), mit Fallback auf Lücken/Aufrufziele bei fehlenden Unwind-Einträgen. Binärdateien ohne `.eh_frame` (`strip -R .eh_frame`) stützen sich auf heuristische Grenzen.
- **Live-Analyse:** nur Linux x86-64, eine Ziel-Programmdatei pro Sitzung. Schreibende Instruktionen und Aufrufer in Shared Libraries werden als außerhalb der Ziel-Programmdatei gemeldet, ohne statische Funktion oder geschriebenen Wert. `probe`, `watch` und `trace` benötigen privilegierten perf- oder tracefs-Zugriff und fügen dem beobachteten Prozess Traps hinzu. Ob `profile` ohne Privilegien läuft, hängt von der Kernel-Richtlinie `perf_event_paranoid`, dem ptrace-Zugriff auf das Ziel und den gewählten Ereignissen ab; der Modus `--trigger-probe` benötigt systemweiten perf-Zugriff und beschreibbares tracefs. Ausnahme ist `live profile`, das über `sample` auch auf macOS mit Apple Silicon läuft (Timer-Samples über ganze Sekunden, Stacks über Framepointer, Zählungen pro Frame). `--follow-children`, `--comm` und `--argv-match` fügen nur Prozesse derselben ausführbaren Datei hinzu. `sched` und `alloc` benötigen privilegierten perf- oder tracefs-Zugriff; `alloc` hält einen Thread pro Allokatoraufruf zweimal an und sieht einen Allokator, der `malloc` und `free` exportiert, oder ein in das Programm gelinktes mimalloc oder jemalloc, das er über dessen Symbole findet.
- **Suche nach serialisierten Feldern:** Die Rangfolge der Schreiber ist eine Heuristik über Instruktionsbelege, kein Beweis, dass eine Funktion ein bestimmtes Objekt bearbeitet. Scans des gesamten Images sind begrenzt (262.144 Funktionen, 128 MiB Code, Kanten- und 30-Sekunden-Budgets) und melden in ihrer Abdeckung, wenn ein Limit erreicht wurde.
- **Fehlerursprünge:** `origin` listet Kandidaten nach Übereinstimmung von Wert, Breite und Layout des Tags samt Bedingungen; es beweist nicht, dass eine Stelle ausgeführt wird. Ein übergebener Tag wird durch höchstens `--arg-depth` Aufrufe und 64 Funktionen verfolgt; ein durch einen 16- oder 32-Byte-Vektorladebefehl bewegtes Datensatzfeld wird dort aufgeführt und nicht weiterverfolgt.
- **Serde-Formen, Kopien & Ausführung:** `schema` erkennt nur, was die Derive-Makros von serde schreiben (ein handgeschriebenes `Deserialize` hinterlässt nichts davon), gibt Wire-Namen und die Art des Werts aus, den der Leser jedes Feldes annimmt (ein Newtype zeigt seinen Inhalt, nicht seinen Rust-Namen), und hält die Funktion für den Serializer, die jeden Feldnamen genau einmal als Schlüssel schreibt. `route` ordnet eine Sprungtabelle einem Enum über die Kodierung des Tags oder die Anzahl der Arme zu, da in einem gestrippten Binary nichts das Enum benennt, über das ein `match` läuft. Ein `twins`-Score und eine verwandte Zeile sind Heuristiken und kein Beweis für eine Kopie. `run` führt einen Thread ohne Systemaufrufe, x87, MMX, AVX oder `fs`/`gs`-Zugriffe aus; ein Wert, den der dynamische Lader schreiben würde, hält den Lauf an, sofern der Fall ihn nicht vorgibt. Eine Unit- oder Newtype-Variante, die in einen kurzen Schlüssel umbenannt ist, hat keinen Visitor, und das Binary enthält keinen Rust-Namen für sie.
- **Indirekte Aufrufe:** `path --via-vtables` betrachtet jede am Slot-Offset eines Aufrufs gespeicherte Vtable-Methode als möglichen Aufgerufenen, ohne den konkreten Typ zu kennen; diese Kanten sind Kandidaten und werden markiert. `disp --who-serializes` und `variant --names-from` lesen Schlüssel und Namen aus Literalen neben dem Code, daher wird ein zur Laufzeit erzeugter Schlüssel nicht gefunden.
- **Provenienz:** `deps` meldet nur im Binärprogramm Eingebettetes. Ein ohne `cargo-auditable` gebautes Rust-Programm hat kein Manifest; Crates werden nicht aus Strings erraten. Versionen sind aufgezeichnete Strings, nicht gegen Registry oder Hinweis-Datenbank geprüft.
- **Statisches Pseudo-C & Offset-Inferenz:** Parametersignaturen (`arg_*`), abgeleitete Zeiger-/Ganzzahltypen (`const void *`, `usize`, `unk64` usw.) und Feld-Offset-Hinweise mit `--fields` (`->f_<off>`) sind konservative statische Rekonstruktionen aus Maschinencode-Verwendungen und keine DWARF-Quelltypen. Nicht modellierte SIMD-/Systeminstruktionen bleiben als explizite Assembler-Kommentare `/* 0xaddr: ... */` inline erhalten, anstatt verworfen zu werden — kritische Invarianten sollten stets mit `xref asm` gegenprüft werden.

---

<a name="development--testing"></a>
## Entwicklung & Testen

Hinweise zum Mitwirken stehen in [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md).

Melden Sie ein Problem oder ein falsches Ergebnis als [GitHub-Issue](https://github.com/alex09x/xref/issues/new/choose). Ab v0.13.2 gibt `xref --version` diese Adresse aus und nennt, was ein Issue braucht: die Versionszeile (`xref -V` gibt nur sie aus), das Betriebssystem, den genauen Befehl mit seiner vollständigen Ausgabe, was Sie stattdessen erwartet haben, und eine Binärdatei oder die Schritte, die das Problem reproduzieren. Beschreiben Sie eine private Binärdatei, statt sie anzuhängen.

`rustc` muss während der Testausführung im `PATH` verfügbar sein: Die End-to-End-Testsuite kompiliert `tests/fixtures/sample.rs` in ein temporäres ELF-Fixture und validiert die CLI-Unterbefehle daran.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## Zitierung

Maschinenlesbare Software-Metadaten stehen in [`CITATION.cff`](../CITATION.cff). Der folgende Eintrag ist der neueste archivierte Stand (`v0.14.15`).

```bibtex
@software{panasenko_2026_25748059,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.15},
  doi          = {10.5281/zenodo.25748059},
  url          = {https://doi.org/10.5281/zenodo.25748059}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.15). Zenodo. https://doi.org/10.5281/zenodo.25748059 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## Lizenz

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Zweifach lizenziert unter wahlweise:
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) oder http://www.apache.org/licenses/LICENSE-2.0)
- **MIT License** ([`LICENSE-MIT`](../LICENSE-MIT) oder http://opensource.org/licenses/MIT)

nach Ihrer Wahl.
