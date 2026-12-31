<!-- translation-source: 1b752facd971251e27c212d5b0de29f20b9dbfa1 -->
> Ce document est une traduction de la version anglaise disponible au commit [`1b752fa`](https://github.com/alex09x/xref/blob/1b752facd971251e27c212d5b0de29f20b9dbfa1/README.md). La version canonique et à jour se trouve toujours sur le [README en anglais](https://github.com/alex09x/xref/blob/main/README.md).

<div align="center">

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [**Français**](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

</div>

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**Outil de rétro-ingénierie ultrarapide pour les binaires ELF, Mach-O et PE (x86-64, arm64, i386), les assemblies .NET et les jeux Unity IL2CPP.**

Trouvez les références croisées, reconstituez la disposition des structures, effectuez des coupes de programme et lisez du pseudo-C structuré. Utilisez les mêmes éléments issus de l’analyse statique pour examiner des processus en cours d’exécution sous Linux x86-64.

Analyse de binaires sans index préalable en Rust pur et sûr (`#![forbid(unsafe_code)]`). Les délimitations des fonctions proviennent directement des tables de déroulement `.eh_frame` (avec repli automatique sur les intervalles) et les requêtes portant sur l'ensemble du binaire sont décodées sur tous les cœurs du processeur en quelques millisecondes — même sur les binaires de production Rust entièrement dépouillés (*stripped*), où les tables de symboles sont vides.

<br/>

[**Atelier interactif (xrefcode.com)**](https://xrefcode.com) · Par [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**Pourquoi**](#why) · [**Installation**](#installation) · [**Démarrage rapide**](#quick-start) · [**Exemples enregistrés**](#recorded-examples) · [**Référence des commandes**](#command-reference) · [**Architecture**](#architecture) · [**Performances**](#recorded-performance) · [**Limites**](#scope--limitations) · [**Citation**](#citation)

</div>

---

<a name="why"></a>
## Pourquoi

Les suites d'ingénierie inverse traditionnelles présupposent un analyste interactif disposé à attendre plusieurs minutes pour l'importation préalable d'une base de données du programme complet avant de poser la première question. Les binaires Rust dépouillés (*stripped*) aggravent cela : les symboles disparaissent, les chaînes deviennent des segments `(ptr, len)` non terminés par un NUL dans les zones `.rodata`, et les paniques de contrôle de limites fragmentent les boucles en embranchements froids qui transforment les décompilateurs naïfs en un enchevêtrement illisible de `goto`.

**XRef** (`xref`) est conçu pour une investigation itérative rapide, aussi bien pour les ingénieurs en rétro-ingénierie que pour les agents d'IA autonomes :

- **Pas d'index préalable, pas de cache obsolète.** Les commandes d'analyse projettent l'image ELF en mémoire, extraient les plages exactes des fonctions depuis les enregistrements de déroulement `.eh_frame` (avec repli automatique sur les bornes) et parcourent les fonctions en parallèle via `rayon`. `xref field` fait exception : il conserve un index optionnel sur disque lié au contenu de l'entrée et de l'exécutable xref, et peut rejouer un rapport enregistré ou interroger un field daemon en arrière-plan, tous deux liés au chemin canonique du fichier et à ses métadonnées (périphérique, inode, taille, dates de modification et de changement). Toute modification entraîne leur reconstruction ou leur contournement.
- **Pseudo-C natif structuré et typé (`xref c`).** Convertit le code machine x86-64 directement en langage C lisible sans outil externe — reconstituant les signatures immuables `arg_0..arg_5`, les réseaux SSA de définitions et d'utilisations (`ptr_*`, `v_*`, `slot_*`), les tableaux SIB indexés par élément, les opérations d'élargissement à 1 opérande de `128-bit` `mul`/`imul`/`div`/`idiv`, les chaînes de retenue/emprunt multi-précision `adc`/`sbb`, les intrinsèques de débordement arithmétique signé et les blocs structurés `if`/`else`/`while`/`do-while`/`switch`. Il reconstitue aussi les opérations flottantes scalaires SSE/AVX (paramètres, retours et résultats d’appel `f32`/`f64`) et les appels indirects via des vtables constantes, avec la condition de branchement sélectionnant chaque cible. Il reconnaît aussi du code de bibliothèque : une fonction appelée qui obtient ou calcule une entrée de `HashMap`, et un `timestamp_millis` de chrono intégré en ligne, nommé avec ses entrées. Depuis v0.14.8, les appels montrent les arguments restés dans un registre ou placés sur la pile, ainsi que les `double` que reçoivent et renvoient les pointeurs de fonction et les imports.
- **Reconstruction adaptée aux binaires Rust dépouillés.** Reconnaît les fonctions d'assistance de runtime Rust dépouillées (`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`), extrait les littéraux `&str` sous forme de segments `(ptr, len)` exacts, relie les descripteurs `core::panic::Location` (`file:line:col`) aux chemins d'origine des crates et résout les branches des tables de saut pour `Display`.
- **Découpage de programme et comparaison entre versions (`xref slice`, `xref match`, `xref diff-c`).** Isole les instructions équilibrées et les conditions de contrôle atteignant un appel ou un pointeur d'instruction (IP) précis, relocalise les fonctions dépouillées déplacées entre différentes compilations et compare le pseudo-C normalisé en éliminant les adresses hexadécimales volatiles. Depuis v0.14.7, une tranche suit les valeurs à travers les boucles : elle contient ce qu'une itération laisse à la suivante, ainsi que chaque `return`, `break` ou `goto` qui décide si la cible s'exécute.
- **Recherche de champs sérialisés (`xref field`).** Relie des chaînes de clés sérialisées à des décalages de champs de structure avec des instructions témoins et classe les fonctions candidates qui écrivent ces champs, éventuellement seulement celles qui écrivent via un pointeur retourné, d'argument ou chargé (`--writer-root`). Les résultats sont des candidats avec leurs preuves, pas une preuve du type source.
- **Origines des erreurs et arguments constants (`xref origin`, `xref callargs`).** `origin` part d’un message d’erreur et liste le code qui le construit : écritures de son tag d’enum dont la valeur, la largeur et la disposition correspondent, conversions de l’intérieur vers l’extérieur, appels passant le tag à l’écriture et conditions protégeant chaque site. Le tag transmis est suivi à travers les copies préservées par l’appelé, les spills, objets et pointeurs de pile, emplacements d’arguments sur la pile, copies dans des enregistrements et boucles qui lisent ensuite ces enregistrements par valeur. `callargs` liste chaque appel passant une constante, regroupé par fonction appelée. Les sites sont des candidats accompagnés de leurs preuves.
- **Provenance et données typées (`xref deps`, `xref data`).** Lit le manifeste des dépendances incorporé par [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) dans les binaires Rust (`.dep-v0`) et la liste des modules Go (`.go.buildinfo`), avec les chaînes du compilateur/éditeur de liens et le Build-ID ; `data` lit des valeurs typées (`u8`..`u64`, `f32`/`f64`, octets, chaînes) à une adresse virtuelle.
- **Constantes, ordre des appels et accessibilité (`xref const`, `xref calls --order`, `xref path`).** `const` cherche une valeur plutôt que son adresse : copies alignées d’un flottant, d’un entier ou d’une chaîne d’octets dans les données avec les instructions qui les chargent, valeurs immédiates aux mêmes bits et fragments utilisés par le code pour comparer une chaîne d’octets. `calls --order` réduit une grande fonction à ses appels dans les boucles et conditions qui les entourent. `path --to-any` vérifie quelles cibles parmi plusieurs une fonction atteint ; `--via-vtables` ajoute les appels `dyn` comme arêtes candidates vers chaque méthode de vtable à cet emplacement, en les marquant comme telles ; en l’absence de chemin, il indique les appels indirects qu’il n’a pas pu suivre. Depuis v0.14.1, `--via-vtables` lit aussi le code arm64, où un appel `dyn` est `ldr xN, [xM, #off]` suivi de `blr xN`. Depuis v0.14.5, `refs ADDR` dit si chaque résultat lit, écrit ou prend l’adresse, et trouve les variables globales que le code lié à une adresse fixe désigne par des opérandes absolus. Depuis v0.14.6, un saut conditionnel vers une autre fonction est un appel dans `calls`, `path` et `c`, et une condition après `bt`, `tzcnt` ou un `cmpxchg` avec `lock` se lit comme ce que cette instruction a testé.
- **Variantes d’enum et clés sérialisées (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant` énumère chaque branche d’une table de sauts avec ses appels et littéraux et peut nommer les branches à partir de la table d’un autre répartiteur (`--names-from`) ; `disp --who-serializes` indique la clé sous laquelle un champ de structure est sérialisé ; `layout` énumère les constantes auxquelles chaque champ est comparé.
- **Formats serde et enums d'erreur (`xref schema`, `xref errors`, `xref route`).** `schema` lit ce que les macros derive de serde laissent dans un binaire et affiche la forme de chaque type : les champs dans l'ordre de déclaration, ceux qu'une entrée courte peut omettre et ceux que le sérialiseur omet, les variantes d'enum avec leurs indices et leur étiquetage, et ce que porte une variante newtype ; `--diff` compare deux builds. `errors` liste toutes les variantes d'un enum d'erreur à partir de l'un de ses messages, avec le modèle de message de chacune, et apparie les lignes de deux builds. `route` mène du nom d'une variante sur le fil aux enums qui la contiennent, aux tables de saut qui dispatchent sur eux et aux gestionnaires de sa branche. Depuis v0.14.1, un enum dont les variantes sont renommées en clés courtes obtient sa liste de clés à partir du `match` dont les branches appellent les visitors de ses variantes, et chaque clé apparaît à côté de la variante Rust qu’elle construit. Depuis v0.14.2, un binaire compilé par un rustc plus ancien (1.88 et avant) donne aussi ses listes de variantes et ses noms de champs. Depuis v0.14.4, `schema` montre aussi ce que contient chaque champ : la largeur d'un nombre, une `option`, une liste, une map ou un tuple avec ses éléments, ou le type qui y est lu. Pour un binaire compilé par rustc 1.101, il lit l'ordre des champs dans le `Debug` dérivé du type.
- **Copies, exécution et changements entre builds (`xref twins`, `xref run`, `xref changes`).** `twins` liste les autres copies monomorphisées d'une fonction dans le même binaire, notées selon les emplacements de panic, les chaînes, le flot de contrôle et les fonctions appelées qu'elles partagent. `run` exécute une fonction dans un interpréteur x86-64 avec les registres, la mémoire et les stubs d'imports donnés, et affiche ce qu'elle renvoie ou pourquoi elle s'est arrêtée ; le binaire d'entrée lui-même n'est jamais exécuté. `changes` lit deux builds et classe ce qui diffère : formes serde, tables d'erreurs, fonctions dont les constantes ou le flot de contrôle ont changé, et fonctions présentes dans un seul build.
- **Code ARM64 (`xref refs`, `xref asm`, `xref c`, `xref match`).** Depuis v0.9.0, les binaires aarch64 ELF et Mach-O arm64 sont aussi décodés : chaque page `adrp` est suivie jusqu'au `add`, au chargement ou au stockage qui complète l'adresse, les appels via les stubs et les entrées PLT sont nommés d'après leurs imports, et les commandes de recherche, de graphe d'appels, de listing et de lignes source donnent les mêmes réponses que sur une compilation x86-64 du même code. Depuis v0.13.0, `c` et `args` traduisent le code AArch64 selon AAPCS64, et `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match` et `twins` fonctionnent aussi sur ce code ; `match` associe les fonctions d’une compilation arm64 à celles d’une compilation x86-64 du même code source. Depuis v0.13.1, `c` sur AArch64 ne nomme aucun registre : les valeurs sont déclarées et typées, les registres lus avant écriture sont les paramètres (`x8` comme `sret`), les emplacements de pile sont typés selon leurs accès et les noms C++ sont démanglés. Voir [Analyse du code ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi, noms de débogage et entrées Windows (`xref classes`, `xref resources`).** Depuis v0.10.0, un binaire qui a gardé son DWARF mais perdu sa table des symboles prend dans le DWARF les noms de ses fonctions, leurs bornes et ses lignes de source. Dans un binaire Free Pascal, `classes` liste les classes à partir de leurs VMT avec leurs champs, propriétés et emplacements virtuels ; `c` nomme les champs de l'objet d'une méthode (`arg_0->Market->Price`), lit les constantes de chaîne comme des littéraux et, quand le binaire n'a aucun symbole, nomme les méthodes à partir de la RTTI ; `resources` liste les formulaires et fichiers de `fpc.resources`. Les exécutables et DLL PE32+ x86-64 sont aussi lus. Le pseudo-C lit les masques de signe et de valeur absolue comme `-x` et `fabs(x)`, une multiplication par un nombre magique comme `/` ou `%`, et le code x87. Depuis v0.11.0, `c` nomme aussi les champs à l'intérieur d'un champ de type record (`arg_0->Content.Price`) et ceux d'un objet converti avec `as`. Depuis v0.12.0, il suit aussi les champs de pointeur typé (`arg_0->Order->Price`), nomme les adresses de champs (`&arg_0->Content`) et type une variable temporaire selon l'affectation qui atteint chaque ligne. Depuis v0.13.0, les exécutables Delphi Win64 sont lus de la même manière : `classes` lit les VMT Delphi, les méthodes d’un binaire sans symboles sont nommées à partir des tables de méthodes des classes, les constantes de chaîne sont lues comme des littéraux, `resources` liste le répertoire de ressources et ses formulaires, `refs` trouve le texte UTF-16 et une adresse RTTI est lue comme `TypeInfo(Name)`. Depuis v0.13.1, les fonctions auxiliaires de l’unité System sont nommées selon ce que fait leur code (`@AsClass`, `@GetMem`, `@UStrClr` et autres), le résultat d’une conversion `as` reçoit le type de sa classe, les constantes flottantes sont affichées comme des valeurs et `classes` liste les méthodes virtuelles et les propriétés publiées. Depuis v0.13.3, les méthodes virtuelles que déclare la bibliothèque d'exécution sont nommées quand la VMT de la classe contient le stub abstrait là où la déclaration le place (`TThread.Execute` et sa redéfinition dans une classe de travail), `System.ErrorAt` et `System.Error` sont nommées, et un double rendu négatif avec `pxor` se lit comme `-x`. À partir de v0.14.0, les symboles Free Pascal décorés de `.symtab` se lisent comme des noms d'unité, de classe et de méthode (les noms DWARF l'emportent quand les deux existent), `refs` trouve aussi les instructions qui portent la valeur d'un texte ou d'une adresse en immédiat, `sym --data` liste les variables globales et le pseudo-C les nomme à leurs adresses, et l'objet qu'une fonction renvoie ou qu'un tableau dynamique contient est typé depuis DWARF. Depuis v0.14.3, `c --type arg_1=TSettings` indique à la main la classe d’une variable, et l’en-tête suggère une classe lorsque tous les décalages lus à travers un paramètre sont ses champs. Depuis v0.14.5, `classes` liste aussi les enregistrements Free Pascal dont la RTTI étendue nomme les champs, avec les variables globales de chaque type, et le pseudo-C nomme les champs d’une telle variable ; un appel virtuel sur un objet de classe connue nomme la méthode de cette classe ; et `classes --exact` prend un nom entier. Depuis v0.14.6, `classes` liste les instances de classes génériques comme `TList<System.LongInt>`, et les champs d’un objet créé par un constructeur se lisent par leur nom. Voir [noms depuis DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) et [entrées PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **Assemblies .NET et Unity IL2CPP (`xref classes`, `xref c`).** Depuis v0.13.0, un assembly .NET est lu à travers ses métadonnées et son IL : types, méthodes et champs par nom, `refs` sur les chaînes utilisateur et chaque `ldstr` qui les charge, `callers` et `calls` via les jetons d’appel, `asm` comme IL aux opérandes résolus et `c` comme pseudo-C#. Un PDB portable à côté de l’assembly ajoute les lignes source et les noms locaux, et le code natif d’une image ReadyToRun porte le nom des méthodes dont il a été compilé. Les noms de méthodes, instances génériques, décalages de champs et chaînes littérales de `GameAssembly.dll`, `GameAssembly.dylib` ou `libil2cpp.so` d’un jeu Unity IL2CPP proviennent de `global-metadata.dat`, de sorte que `classes --fields` liste les structures et `c` nomme les champs. Depuis v0.13.1, `c` affiche du C# structuré (`if`/`else`, boucles, `foreach`, `switch`) et défait les formes courantes d’obfuscation sans exécuter l’assembly : les constantes sont réduites, les stubs proxy sont lus comme les méthodes auxquelles ils transmettent les appels, les chaînes sont déchiffrées par évaluation du déchiffreur et les tables de délégués construites à l’exécution par un obfuscateur à partir d’une ressource chiffrée sont reconstituées. Lorsqu’un obfuscateur déchiffre ses chaînes avec sa propre machine virtuelle, xref exécute cet environnement de façon statique dans son évaluateur IL pour en extraire les clés et les chaînes. Les membres renommés par un obfuscateur reçoivent des noms générés selon leur rôle (`set_Price`, `add_Changed`), signalés comme générés ; `stats` indique si un assembly semble obfusqué et ce qui reste à traiter. Depuis v0.13.3, seul un signe que laisse uniquement un obfuscateur renomme les membres, et un PDB portable à côté de l'assembly garde les vrais noms ; la machine à états d'un itérateur se lit comme `yield return` ; les constantes se lisent comme `true`, `false` et membres d'énumération ; une propriété statique d'un type de bibliothèque se lit comme une propriété ; `c --out DIR` et `dump --out DIR` écrivent chaque méthode dans son propre fichier, les chaînes déchiffrées une seule fois pour toutes. À partir de v0.14.0, `members` liste les assemblies qu'une image transporte : les fichiers d'un bundle .NET à fichier unique, et les assemblies qu'un résolveur déchiffre depuis des ressources, y compris depuis un conteneur qu'un gestionnaire `AppDomain.ResourceResolve` déchiffre et décompresse ; chacune s'ouvre comme cible avec `-b APP!NAME`. Les corps de méthode qu'un protecteur garde chiffrés sont restaurés en exécutant son initialiseur de module dans l'évaluateur, qu'il les écrive sur leurs stubs ou les donne au JIT depuis un hook `compileMethod` ; les clés d'un déchiffreur qu'un constructeur statique fixe sont repliées ; et la machine à états d'une méthode async se lit comme `await`. Depuis v0.14.4, ce qui a été restauré (les corps de méthode et les assemblies) est conservé sur disque pour la commande suivante, `members --clear-cache` le supprime et `members --out DIR` écrit les assemblies dans des fichiers. Depuis v0.14.5, `c` garde dans une variable temporaire une valeur lue avant qu’une instruction ne modifie sa source, si bien que `items[i++] = x` et le code obfusqué se lisent dans l’ordre d’exécution ; `callers` suit les appels passant par une instance d’un type générique ; `classes --fields` affiche les valeurs des membres d’enum et des constantes ; et une constante à côté d’une valeur enum se lit comme son membre. Depuis v0.14.6, un `return`, `break` ou `continue` dans un `try`, `lock` ou `foreach` s’affiche comme tel et le code qui suit l’instruction reste dans le listing ; les lambdas asynchrones et les fonctions locales se lisent comme `await` ; et `callers` liste aussi les appels par la méthode d’interface ou de classe de base qu’une méthode implémente ou redéfinit. Voir [assemblies .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **x86 32 bits et binaires universels (`xref c`, `xref args`, `--arch`).** Depuis v0.13.0, les images PE32 et ELF32 i386 sont chargées : les commandes de recherche, de graphe d’appels et de listing décodent le code 32 bits, et `c` et `args` lisent les fonctions cdecl, stdcall, fastcall et thiscall en les distinguant par `ret N` et les registres lus en premier par la fonction. Un Mach-O universel (fat) est lu une tranche à la fois, choisie avec `--arch`, et un Mach-O x86-64 avec uniquement compact unwind tire les bornes de ses fonctions de leurs points de départ. Depuis v0.13.1, un thunk d’import PE32 est une fonction à part entière, et un appel qui le traverse affiche l’import avec ses arguments. Voir [entrée x86 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [binaires universels](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **Sortie structurée pour les agents (`xref query`, `xref mcp`).** JSON versionné pour une image immuable : `info` commence par un premier diagnostic (langage, chaînes d’outils, dépendances incorporées, prochaines requêtes prêtes à exécuter), chaque réponse porte un niveau de confiance (`observed`, `derived`, `inferred`) et un identifiant de preuve déterministe, et le contenu binaire est marqué comme donnée non fiable. `--compact` raccourcit les réponses MCP. Depuis v0.14.4, le code Windows x64, x86 32 bits et .NET se lit ici comme en ligne de commande. Les versions précédentes le lisaient comme du code Linux x86-64 : écartez les réponses de `c` qu'elles ont données sur ces fichiers.
- **Inspection de processus Linux en cours d'exécution (`xref live`).** Relie la vue statique à un processus Linux x86-64 en cours d'exécution : trouve des valeurs dans sa mémoire, résout les pointeurs d'exécution en fonctions statiques, compte les appels et les appelants avec des uprobes bornées, nomme l'instruction qui écrit un champ grâce aux watchpoints matériels et enregistre des fenêtres d'appels ordonnées par thread (`live trace`), des profils CPU bornés (`live profile`, qui peut aussi suivre les enfants créés par fork et chaque processus lancé sous un nom donné), l'endroit où un processus attend (`live sched` : temps hors CPU avec les piles où il s'est bloqué, changements de contexte, réveils et chaque appel système avec sa latence), les allocations par site d'appel (`live alloc` : nombre, octets et octets encore vivants à la fin) et les piles d'appels qui retiennent de la mémoire anonyme (`live heap`) — chaque résultat indique sa couverture et ses limites. Sur macOS avec Apple Silicon, `live profile` échantillonne un processus avec l'outil système `sample`.
- **Profils et traces hors ligne (`xref profile`, `xref symbolize`, `xref edges`).** Résume, annote et compare des enregistrements `.xprof`, nomme les frames dans les bibliothèques partagées, le noyau et le vDSO, répartit les échantillons par thread, importe `perf.data` (y compris les programmes lancés par `perf record -- CMD` et le décodage Intel PT borné) et le texte de `perf script`, et rattache les piles enregistrées et les arêtes d'appel observées à l'exécutable choisi. `profile diff` apparie les fonctions des bibliothèques et du noyau par leur nom, si bien qu'un `memset` supprimé apparaît comme disparu. Depuis v0.13.1, `profile report --windows FILE --merge-windows` lit tout un journal de fenêtres comme un seul rapport (`--by-label` en produit un par étiquette), et le déroulement de pile trouve les règles de chaque frame par recherche binaire dans les FDE, si bien qu’un gros binaire ne ralentit plus le rapport. Depuis v0.13.2, les lignes d'un enregistrement de plusieurs événements sont classées par l'événement principal, et `profile report --sort EVENT` rend principal un autre événement enregistré : sa colonne vient en premier et `--top` garde les lignes que cet événement compte le plus.

Découvrez **114 exécutions CLI enregistrées textuellement** sur le binaire dépouillé d'`xref` lui-même dans l'atelier web statique à l'adresse **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## Installation

### En une ligne (Linux et macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

Le script choisit lui-même la méthode : le binaire publié pour votre plateforme, vérifié avec son SHA-256 publié, ou `cargo install xref-code --locked` lorsqu’aucun binaire précompilé ne convient. `XREF_VERSION=v0.14.19` fixe une version ; `XREF_INSTALL_DIR` choisit le répertoire (par défaut `/usr/local/bin` s’il est accessible en écriture, sinon `~/.local/bin`). Si vous préférez, [lisez le script](https://xrefcode.com/install.sh) avant.

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

Le programme installe par défaut dans `%LOCALAPPDATA%\Programs\xref` et ajoute ce dossier au PATH utilisateur. `XREF_VERSION` choisit la version et `XREF_INSTALL_DIR` le dossier. Le [ZIP](https://github.com/alex09x/xref/releases/latest) Windows et les sommes de contrôle figurent sur la page de la dernière version.

### Homebrew (Linux et macOS)

Installe le binaire précompilé `xref` directement depuis le tap [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) (aucune compilation Cargo requise) :

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### Archives précompilées

Les archives pour `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` contiennent `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` dans des fichiers Unix `.tar.gz` et Windows `.zip` ; les deux cibles GNU exigent `glibc >= 2.34`, musl prend en charge les anciens Linux et les archives macOS Intel, Linux ARM64, musl et Windows sont disponibles depuis v0.14.0.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo & `crates.io` (Linux, macOS et Windows)

Publié sur [`crates.io` sous le nom `xref-code`](https://crates.io/crates/xref-code), ce qui installe le binaire CLI `xref` (nécessite `rustc 1.88+` pour les chaînes de `let` de l'édition 2024 ; les binaires précompilés fonctionnent également via [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)) :

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.19 --locked
```

---

<a name="quick-start"></a>
## Démarrage rapide

Indiquez `-b <BINARY>` à chaque commande ou définissez `XREF_BIN=/path/to/binary` par session. Les adresses sont des VA statiques en hexadécimal `0x` ou en décimal ; la base des RVA Mach-O est `__TEXT.vmaddr`. Depuis v0.13.0, l’option globale `--arch x86_64|arm64|arm64e` (ou `XREF_ARCH`) choisit la tranche d’un Mach-O universel ; par défaut, xref lit la tranche de la machine hôte ou, à défaut, la seule tranche lisible, et `stats` liste toutes les tranches. Voir [binaires universels](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## Utilisation avec les agents IA (MCP)

`xref mcp` lance un serveur MCP en lecture seule sur stdio pour un fichier binaire et fournit l’outil `xref_query`. Dans les arguments de `tools/call`, la requête est placée dans `request` : commencez donc par `{"request":{"operation":"info"}}`. En ligne de commande, la requête s’écrit sans cette enveloppe : `xref query '{"operation":"info"}'`.

Claude Code :

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex : ajoutez ceci à `~/.codex/config.toml` (ou à `config.toml` dans le répertoire personnel de Codex) :

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor : ajoutez ceci à `.cursor/mcp.json` dans le projet ou à `~/.cursor/mcp.json` pour tous les projets :

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

Voir la [référence CLI MCP](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) et la [documentation des requêtes structurées](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## Analyse en direct (Linux x86-64)

À partir de la version v0.3.0, `xref live` connecte un processus Linux x86-64 en cours d'exécution à l'analyse statique de son exécutable vérifié. Passez le même binaire ELF avec `-b` ; xref le valide par rapport à `/proc/<pid>/exe` (GNU build-id ou SHA-256) avant de traduire la moindre adresse.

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

- `maps`, `resolve` et `memscan` lisent uniquement `/proc/<pid>/maps` et `/proc/<pid>/mem` (l'accès ptrace à la cible est requis ; le processus n'est pas interrompu).
- `probe` et `watch` ouvrent des événements perf sur la cible et nécessitent un accès privilégié perf (root ou `CAP_PERFMON`). Chaque déclenchement constitue une interruption (trap) dans la cible, gardez donc des fenêtres d'observation courtes sur les processus très sollicités.
- `trace` utilise une instance uprobe `tracefs` isolée et nécessite un tracefs accessible en écriture (normalement root) ; ses fenêtres se ferment à l'adresse d'arrêt ou au retour indiqués et s'arrêtent à des limites explicites de fenêtres, d'événements et de temps. `profile` échantillonne avec des événements perf et échoue lorsque la politique du noyau n'autorise pas les événements demandés, au lieu de les remplacer silencieusement. `heap` suit les appels système mémoire (`mmap`, `munmap`, `mremap`, `brk`) via les points de trace du noyau et déroule la pile utilisateur à chacun ; il n’intercepte pas `malloc`. Seule la mémoire mappée pendant l’observation par xref est attribuée, et la mémoire d’arène réutilisée par un `malloc` ultérieur est comptée pour la pile qui l’a initialement agrandie.
- `profile --follow-children` échantillonne aussi les processus qu'un processus échantillonné crée par fork (y compris un démon lancé par `fork`, `setsid` et un second `fork`) ; `--comm NAME` et `--argv-match TEXT` ajoutent chaque processus du même exécutable qui démarre avec ce nom ou cette ligne de commande, chacun avec sa propre disposition d'adresses.
- `sched` enregistre les changements de contexte et les tracepoints `raw_syscalls` : temps hors CPU par pile où le thread s'est bloqué (y compris l'appel de bibliothèque, comme `libc.so.6:poll`), changements volontaires et préemptés, réveils par seconde et histogrammes de latence par appel. `alloc` place des uprobes sur `malloc`, `calloc`, `realloc` et `free` de l'allocateur et déroule la pile de chaque allocation ; seul l'appel le plus externe à l'allocateur d'un thread compte. Les deux écrivent des enregistrements `.xprof` pour `profile report` et `profile diff`.
- `stat` compte des événements sans échantillonnage, avec un compteur perf par thread et par événement, comme `perf stat` : `--pid` compte chaque thread avec les threads qu'il crée, `--tid` un thread seul. Son JSON garde le temps activé et le temps d'exécution de chaque compteur, et `xref stat diff` compare des exécutions de deux builds avec la dispersion de chaque côté, pour un contrôle A/B.
- `profile` avec `--event` répété échantillonne jusqu'à quatre événements dans une session, chacun avec son propre échantillonneur par thread, et les rapports donnent une colonne par événement avec les défauts de cache par millier de cycles et les instructions par cycle. `profile report --by callsite --of FUNCTION` attribue une fonction feuille chaude comme `memcpy` aux appels qui y sont entrés, chacun avec la chaîne inline à l'appel tirée de DWARF et les arguments constants de l'appel. Les lignes sont classées par le premier événement enregistré ; `profile report --sort instructions` les classe par un autre, dont la colonne vient alors en premier.
- `profile report --of FUNCTION` lit les échantillons qui passent par une fonction, cadres inline comptés depuis DWARF : `--by line` donne ses propres lignes avec l'instance générique insérée sur chacune, `--by caller` le cadre qui l'a appelée (y compris une fonction de bibliothèque comme `memcmp`) et `--by caller-path --depth N` les chaînes au-dessus. `--exclude PATTERN` écarte une passe que le chemin mesuré n'exécute pas et indique sa part. `profile diff --other` apparie deux builds par nom de symbole, et `--windows-before`/`--windows-after` comparent deux exécutions sur les fenêtres de journal que les deux couvrent, comme des hauteurs de bloc. Avec plusieurs événements, `--json` donne dans chaque ligne les comptes de chaque événement. `live alloc` trace aussi mimalloc ou jemalloc liés dans un programme Rust, par leurs propres points d'entrée.
- Sur macOS (Apple Silicon), `live profile` exécute `/usr/bin/sample` sur le processus et vérifie le `LC_UUID` du binaire ; d'un Mach-O arm64, seuls les symboles et les débuts de fonctions sont lus, donc `profile report` et `profile diff` fonctionnent, mais pas `annotate`.
- Les résultats distinguent rigoureusement l'observation de l'inférence : un décompte nul ne couvre que la fenêtre et les threads déclarés, une instruction d'écriture signalée est une candidate assortie d'un indice de confiance explicite, et les événements perdus ou les threads attachés tardivement font des compteurs une borne inférieure.

Session enregistrée pas à pas (recherche en mémoire → fonction statique → comptage des appels → écriture de champ → déplacement de tampon) : **[Guide interactif d'analyse en direct (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. Spécifications et limites : [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md) ; MCP : [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## Exemples enregistrés

Toutes les sorties ci-dessous proviennent d'exécutions complètes et non modifiées capturées sur `xref.stripped` (`1,962,608` octets, `0` symbole, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) et vérifiées en intégration continue (CI) pour correspondre ligne par ligne avec `docs/recorded-data.js` (aux espaces de fin de ligne près).

### 1. Pseudo-C structuré et typé avec indices de décalage de champs (`xref c --fields`)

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

### 2. Reconstruction interprocédurale de l'agencement de structures (`xref layout --callees`)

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

### 3. Découpage rétrospectif de programme (`xref slice`)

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

### 4. Relocalisation entre versions & comparaison de pseudo-C normalisé (`xref diff-c`)

Les lignes indentées avec `  ...` ci-dessous sont générées directement par `xref diff-c` pour indiquer les zones normalisées inchangées en dehors du bloc de diff :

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
## Référence des commandes

Les [options avancées](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) décrivent la recherche de déplacements sur la pile et la sortie conservant les étiquettes de saut.

Les [requêtes structurées et le MCP local](https://github.com/alex09x/xref/blob/main/docs/mcp.md) donnent un accès programmatique au même moteur d’analyse.

Les [investigations bornées](https://github.com/alex09x/xref/blob/main/docs/investigations.md) relient chaînes, références, appels, preuves des arguments et tranche choisie explicitement, en conservant les alternatives et les limites.

Les [investigations sur l’origine des champs](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) distinguent les adresses relatives au registre d’entrée des valeurs chargées et fournissent les instructions d’accès mémoire et des fonctions appelées.

### Inventaire, symboles et références croisées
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

### Agencements de structures, déplacements et graphes d'appels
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

### Désassemblage, pseudo-C, découpage, export de crate et différences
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

### Emplacements du code source Rust et tables de saut d'énumérations
```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### Origines des erreurs, provenance et données typées
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### Formes serde, enums d'erreur, copies et changements entre builds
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

### Profils et traces hors ligne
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
## Architecture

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
## Performances enregistrées

Temps d'exécution réels en ligne de commande pour une passe unique rapportés par `xref 0.0.5` (`stderr`) sur `AMD Ryzen 9 9950X` (16 cœurs / 32 threads, Linux 6.8 `x86_64`, cache de pages système chaud) lors de l'analyse du binaire dépouillé `xref.stripped` (`1.96 MB`, `1,974` fonctions, `0` symbole) :

| Opération | Commande | Chargement ELF | Temps total |
|---|---|---:|---:|
| Inventaire du binaire (`1,974` fonctions, `588` emplacements de panique) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| Recherche globale de références croisées de chaînes et pointeurs | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| Correspondance des modules Rust depuis les emplacements de panique | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| Reconstruction interprocédurale de l'agencement de structures (appels directs à 1 saut) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| Découpage rétrospectif de programme + indices de décalage de champs | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| Correspondance de fonctions entre builds et diff de pseudo-C normalisé | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## Portée et limites

- **Systèmes pris en charge :** Les commandes statiques fonctionnent sous Linux, macOS et Windows sur x86-64 et ARM64. `live ...` et l’enregistrement de profils ne sont disponibles que sous Linux ou macOS et sont absents de la CLI Windows.

- **Entrées prises en charge :** binaires et objets partagés ELF `x86-64` (`ET_EXEC`, `ET_DYN`). Depuis v0.2.0, xref accepte aussi les exécutables, dylibs et bundles Mach-O thin x86-64 little-endian avec DWARF unwind ; voir [entrées Mach-O](https://github.com/alex09x/xref/blob/main/docs/macho.md). La v0.1.0 publiée reste limitée à ELF. Depuis v0.7.0, un Mach-O arm64 thin est lu pour les profils (symboles et `LC_FUNCTION_STARTS`, pour `live profile` sur macOS, `profile report` et `profile diff`). Depuis v0.9.0, le code des binaires aarch64 ELF little-endian et Mach-O arm64 thin est décodé pour `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps` et `data` ; voir [Analyse du code ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md). Depuis v0.10.0, les exécutables et DLL PE32+ x86-64 sont lus, avec les fonctions de `.pdata`, les imports, les relocalisations de base et les exports ; depuis v0.12.0, leur code est lu avec la convention d'appel Microsoft x64. Voir [entrées PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md). Depuis v0.13.0 sont aussi lus les images PE32 et ELF32 i386, les assemblies .NET, les binaires Unity IL2CPP avec leur `global-metadata.dat`, les binaires Mach-O universels (fat) (une tranche à la fois, choisie avec `--arch`) et les binaires Mach-O x86-64 avec uniquement compact unwind. Voir [entrée x86 32 bits](https://github.com/alex09x/xref/blob/main/docs/i386.md), [assemblies .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). Sur i386, `card`, `callargs` et les autres commandes qui traduisent le code ne lisent toujours que x86-64, et une méthode .NET virtualisée par un obfuscateur est exécutée lorsqu’elle calcule des clés ou des chaînes, mais n’est pas retraduite en C#. Les entrées Mach-O i386, ARM 32 bits et big-endian ne sont pas prises en charge.
- **Détection des délimitations de fonctions :** Les plages exactes de fonctions proviennent des tables de déroulement `.eh_frame` (émises par défaut par `rustc`, `clang` et `gcc` sur `x86-64` même après `strip --strip-all`), avec un mécanisme de secours par intervalle/cible d'appel en cas d'absence d'entrées de déroulement. Les binaires dépourvus de `.eh_frame` (`strip -R .eh_frame`) reposent sur des frontières d'intervalles heuristiques.
- **Analyse en direct :** Linux x86-64 uniquement, un exécutable cible par session. Les instructions d'écriture et les appelants situés dans des bibliothèques partagées sont signalés comme extérieurs à l'exécutable cible, sans fonction statique ni valeur écrite. `probe`, `watch` et `trace` nécessitent un accès privilégié à perf ou à tracefs et ajoutent des interruptions au processus observé. Le fonctionnement de `profile` sans privilèges dépend de la politique du noyau `perf_event_paranoid`, de l'accès ptrace à la cible et des événements choisis ; son mode `--trigger-probe` nécessite un accès perf à l'échelle du système et un tracefs accessible en écriture. L'exception est `live profile`, qui fonctionne aussi sur macOS avec Apple Silicon via `sample` (échantillons par minuterie sur des secondes entières, piles par pointeurs de frame, comptes par frame). `--follow-children`, `--comm` et `--argv-match` n'ajoutent que des processus du même exécutable. `sched` et `alloc` exigent un accès privilégié à perf ou à tracefs ; `alloc` arrête un thread deux fois par appel à l'allocateur et voit un allocateur qui exporte `malloc` et `free`, ou mimalloc ou jemalloc liés dans le programme, trouvés par leurs symboles.
- **Recherche de champs sérialisés :** le classement des écrivains est une heuristique fondée sur des preuves d'instructions, pas une preuve qu'une fonction manipule un objet donné. Les analyses de l'image entière sont bornées (262 144 fonctions, 128 Mio de code, budgets d'arêtes et de 30 secondes) et signalent dans leur couverture qu'une limite a été atteinte.
- **Origines des erreurs :** `origin` liste les sites candidats classés selon la correspondance de la valeur, de la largeur et de la disposition du tag, avec leurs conditions ; il ne prouve pas qu’un site s’exécute. Un tag transmis est suivi sur au plus `--arg-depth` appels et 64 fonctions ; un champ d’enregistrement déplacé par un chargement vectoriel de 16 ou 32 octets est listé à ce chargement et n’est pas suivi plus loin.
- **Formes serde, copies et exécution :** `schema` ne reconnaît que ce qu'écrivent les macros derive de serde (un `Deserialize` écrit à la main n'en laisse rien), affiche les noms sur le fil et le genre de valeur qu'accepte le lecteur de chaque champ (un newtype montre ce qu'il enveloppe, pas son nom Rust), et prend pour sérialiseur la fonction qui écrit chaque nom de champ une seule fois comme clé. `route` rattache une table de saut à un enum par l'encodage de son tag ou par son nombre de branches, car rien dans un binaire sans symboles ne nomme l'enum sur lequel porte un `match`. Le score de `twins` et une ligne apparentée sont des heuristiques et ne prouvent pas qu'une fonction est une copie. `run` exécute un seul thread sans appels système, x87, MMX, AVX ni accès via `fs`/`gs` ; une valeur que le chargeur dynamique écrirait arrête l'exécution, sauf si le cas la fournit. Une variante unit ou newtype renommée en clé courte n’a pas de visitor, et le binaire ne garde pas son nom Rust.
- **Appels indirects :** `path --via-vtables` considère chaque méthode de vtable stockée au décalage de l’emplacement d’un appel comme fonction appelée possible, sans connaître le type concret ; ces arêtes sont candidates et marquées comme telles. `disp --who-serializes` et `variant --names-from` lisent les clés et noms dans les littéraux proches du code : une clé construite à l’exécution n’est donc pas trouvée.
- **Provenance :** `deps` ne rapporte que ce que le binaire incorpore. Un binaire Rust construit sans `cargo-auditable` n’a pas de manifeste et les crates ne sont pas devinés à partir des chaînes ; les versions sont les chaînes enregistrées, sans vérification auprès d’un registre ou d’une base d’avis.
- **Pseudo-C statique et inférence de décalages :** Les signatures de paramètres (`arg_*`), les types inférés de pointeurs/entiers (`const void *`, `usize`, `unk64`, etc.) et les indices de décalage de `--fields` (`->f_<off>`) sont des reconstitutions statiques prudentes déduites de l'utilisation en code machine, et non des types sources DWARF. Les instructions SIMD/système non modélisées sont conservées en ligne sous forme de commentaires d'assemblage explicites `/* 0xaddr: ... */` au lieu d'être ignorées silencieusement — contre-vérifiez toujours les invariants critiques avec `xref asm`.

---

<a name="development--testing"></a>
## Développement et tests

Consultez [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) pour contribuer.

Signalez un problème ou un résultat faux dans une [issue GitHub](https://github.com/alex09x/xref/issues/new/choose). Depuis v0.13.2, `xref --version` affiche cette adresse et ce qu'il faut dans une issue : la ligne de version (`xref -V` l'affiche seule), le système d'exploitation, la commande exacte avec sa sortie complète, ce que vous attendiez à la place, et un binaire ou les étapes qui reproduisent le problème. Décrivez un binaire privé au lieu de le joindre.

`rustc` doit être accessible dans le `PATH` lors de l'exécution des tests : la suite de tests de bout en bout compile `tests/fixtures/sample.rs` en un binaire ELF temporaire et vérifie les sous-commandes CLI sur celui-ci.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## Citation

L'entrée ci-dessous correspond au dernier instantané archivé (`v0.14.19`).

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
## Licence

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

Distribué sous double licence au choix :
- **Licence Apache, Version 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) ou http://www.apache.org/licenses/LICENSE-2.0)
- **Licence MIT** ([`LICENSE-MIT`](../LICENSE-MIT) ou http://opensource.org/licenses/MIT)

selon votre convenance.
