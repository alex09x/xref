<!-- translation-source: 23a588b1b3de87e05c69e6e376185c0df31d81af -->
> **注意**: このドキュメントは英語版コミット [23a588b](https://github.com/alex09x/xref/blob/23a588b1b3de87e05c69e6e376185c0df31d81af/README.md) からの翻訳です。最新の公式ドキュメントは [英語の README](https://github.com/alex09x/xref/blob/main/README.md) を参照してください。

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | **[日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md)** | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**ELF、Mach-O、PE バイナリ（x86-64、arm64、i386）、.NET アセンブリ、Unity IL2CPP ゲーム向けの超高速リバースエンジニアリングツール。**

クロスリファレンスの検索、構造体レイアウトの復元、プログラムスライシング、構造化擬似 C の表示ができます。同じ静的解析の情報を使って Linux x86-64 で実行中のプロセスも調べられます。

純粋で安全な Rust（`#![forbid(unsafe_code)]`）によるゼロインデックス・バイナリ解析。関数境界は `.eh_frame` のアンワインドテーブルから直接取得され（スパンフォールバック機能付き）、シンボルテーブルが完全に空である stripped 状態の Rust リリースバイナリであっても、バイナリ全体のクエリを全 CPU コアで数ミリ秒以内に並列デコードします。

<br/>

[**インタラクティブ・ワークベンチ (xrefcode.com)**](https://xrefcode.com) · 開発者: [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**選ばれる理由**](#why) · [**インストール**](#installation) · [**クイックスタート**](#quick-start) · [**実例ログ**](#recorded-examples) · [**コマンドリファレンス**](#command-reference) · [**アーキテクチャ**](#architecture) · [**ベンチマーク**](#recorded-performance) · [**制約事項**](#scope--limitations) · [**文献引用**](#citation)

</div>

---

<a name="why"></a>
## 選ばれる理由

従来のリバースエンジニアリング・スイートは、最初の質問を投げかける前に、プログラム全体のデータベース事前インポートに数分間待機できる人間の対話型アナリストを前提としています。シンボルが除去（stripped）された Rust バイナリでは状況はさらに悪化します。シンボルは完全に消去され、文字列は `.rodata` プール内の NUL 終端を持たない `(ptr, len)` スライスであり、境界チェックのパニックによってループはコールドエッジ（cold edges）によって分断され、単純な逆コンパイラでは読むに耐えない `goto` スパゲッティコードへと変貌してしまいます。

**XRef**（`xref`）は、リバースエンジニアおよび自律型 AI エージェントの双方が迅速かつ反復的な調査を行えるよう設計されています：

- **事前インデックスなし、古いキャッシュなし。** 解析コマンドは ELF イメージをメモリにマップし、`.eh_frame` アンワインドレコード（自動スパンフォールバック付き）から正確な関数範囲を抽出し、`rayon` で関数を並列スキャンします。例外は `xref field` です。入力と xref 実行ファイルの内容に紐づくオプションのディスク上インデックスを保持し、保存済みレポートの再生やバックグラウンドの field daemon への問い合わせも行います。後者 2 つは正規化されたファイルパスとそのメタデータ（デバイス、inode、サイズ、変更時刻と状態変更時刻）に紐づきます。変更があれば再構築またはバイパスされます。
- **ネイティブで構造化された型付き疑似 C 言語（`xref c`）。** 外部ツールを一切使用せず、x86-64 マシン語を直接読みやすい C 言語へとリフト（引き上げ）します。不変の `arg_0..arg_5` シグネチャ、SSA ライブレンジウェブ（`ptr_*`, `v_*`, `slot_*`）、要素インデックス付き SIB 配列、128 ビットの中間値を用いる1オペランド拡張 `mul`/`imul`/`div`/`idiv`、多倍長精度の `adc`/`sbb` キャリー／ボローチェーン、符号付き算術オーバーフロー組み込み関数、そして構造化された `if`/`else`/`while`/`do-while`/`switch` 領域を復元します。 スカラー SSE/AVX 浮動小数点演算（`f32`/`f64` の引数、戻り値、呼び出し結果）と定数 vtable を介した間接呼び出しも復元し、各ターゲットを選ぶ分岐条件を表示します。 ライブラリコードも認識します。具体的には、`HashMap` のエントリを取得または計算する呼び出し先と、入力を含む名前が付けられたインライン展開済み chrono `timestamp_millis` です。v0.14.8 からは、レジスタに残っている引数やスタック上の引数、そして関数ポインタやインポートが受け取り返す `double` 値も呼び出しに表示されます。
- **Rust 特有のパターンを考慮した stripped バイナリ復元。** シンボル除去された Rust ランタイムヘルパー（`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`）を認識し、正確な `(ptr, len)` の `&str` リテラルをスライスし、`core::panic::Location`（`file:line:col`）記述子を元のクレートソースパスへと逆マッピングし、`Display` ジャンプテーブルのアームを解決します。
- **スライシングとビルド間差分比較（`xref slice`, `xref match`, `xref diff-c`）。** 特定の呼び出しまたは命令 IP に到達する平衡化された文および制御ガードを分離し、ビルド間でアドレスがシフトした stripped 関数を再配置（リロケート）し、変動しやすい 16 進アドレスを抽象化した正規化疑似 C の diff を出力します。v0.14.7 からは、スライスがループをまたいで値を追跡します。ある反復が次の反復に残す値と、ターゲットが実行されるかどうかを決める `return`、`break`、`goto` がすべて含まれます。
- **シリアライズ済みフィールド検索（`xref field`）。** シリアライズされたキー文字列を、根拠となる命令とともに構造体のフィールドオフセットに対応付け、それらのフィールドに書き込む候補関数をランク付けします。必要に応じて、戻り値・引数・ロードされたポインタ経由で書き込むものだけに絞れます（`--writer-root`）。結果は根拠付きの候補であり、ソース型の証明ではありません。
- **エラーの起源と定数引数（`xref origin`、`xref callargs`）。** `origin` はエラーメッセージから出発し、それを構築するコードを列挙します。値・幅・レイアウトが一致する enum タグの書き込み、内側から外側への変換、タグを書き込みに渡す呼び出し、各箇所を守る条件が対象です。渡されたタグは、被呼び出し側が保存するコピー、スピル、スタックオブジェクト、フレームポインタ、スタック引数スロット、レコードへのコピー、後にレコードを値渡しで読むループを通して追跡されます。`callargs` は定数を渡す全呼び出しを被呼び出し関数ごとに列挙します。箇所は根拠付きの候補です。
- **来歴と型付きデータ（`xref deps`、`xref data`）。** [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) が Rust バイナリに埋め込む依存関係マニフェスト（`.dep-v0`）と Go モジュール一覧（`.go.buildinfo`）、コンパイラ／リンカの文字列と Build-ID を読みます。`data` は仮想アドレスの型付き値（`u8`..`u64`、`f32`/`f64`、バイト、文字列）を読みます。
- **定数、呼び出し順序、到達可能性（`xref const`、`xref calls --order`、`xref path`）。** `const` はアドレスではなく値を検索します。データ内でアラインされた浮動小数点数、整数、バイト列のコピーとそれぞれを読み込む命令、同じビットを持つ即値、コードがバイト列を比較する際の各部分を示します。`calls --order` は大きな関数を、周囲のループと条件の中にある呼び出しに絞ります。`path --to-any` は複数の対象のうち関数が到達するものを調べます。`--via-vtables` は `dyn` 呼び出しをそのスロットの全 vtable メソッドへの候補エッジとして追加し、候補と明示します。経路がない場合、追跡できなかった間接呼び出しを示します。v0.14.1 以降、`--via-vtables` は arm64 コードも読みます。arm64 の `dyn` 呼び出しは `ldr xN, [xM, #off]` に続く `blr xN` です。 v0.14.5 以降、`refs ADDR` は各ヒットが読み取り、書き込み、アドレス取得のどれかを示し、固定アドレスにリンクされたコードが絶対オペランドで指すグローバル変数も見つけます。v0.14.6 以降、別の関数への条件付きジャンプは `calls`、`path`、`c` で呼び出しとして扱われ、`bt`、`tzcnt`、`lock` 付き `cmpxchg` の後の条件はその命令が調べた内容として読めます。
- **enum のバリアントとシリアライズされたキー（`xref variant`、`xref disp --who-serializes`、`xref layout`）。** `variant` はジャンプテーブルの各分岐を呼び出しとリテラルとともに列挙し、別のディスパッチャのテーブルから分岐に名前を付けることもできます（`--names-from`）。`disp --who-serializes` は構造体フィールドがシリアライズされる際のキーを示し、`layout` は各フィールドとの比較に使われる定数を列挙します。
- **serde のワイヤ形式とエラー enum（`xref schema`、`xref errors`、`xref route`）。** `schema` は serde の derive マクロがバイナリに残す情報を読み取り、各型の形を出力します。宣言順のフィールド、短い入力で省略できるフィールドとシリアライザが省略するフィールド、インデックスとタグ付け方式を伴う enum のバリアント、newtype バリアントが運ぶ型です。`--diff` は 2 つのビルドを比較します。`errors` はエラー enum のメッセージの 1 つから、すべてのバリアントをそれぞれのメッセージテンプレートとともに一覧表示し、2 つのビルドの行を対応付けます。`route` はバリアントのワイヤ上の名前から、それを持つ enum、それらをディスパッチするジャンプテーブル、そのアームのハンドラまでをたどります。v0.14.1 以降、バリアントが短いキーにリネームされた enum は、各バリアントの visitor を呼び出す `match` のアームからキーの一覧を得て、各キーをそれが構築する Rust バリアントの隣に表示します。v0.14.2 以降、古い rustc（1.88 以前）でビルドされたバイナリからもバリアントの一覧とフィールド名を得られます。v0.14.4 以降、`schema` は各フィールドが保持する内容も示します。数値の幅、`option`、要素付きのリスト・マップ・タプル、またはそこで読み取られる型です。rustc 1.101 でビルドされたバイナリでは、型の派生 `Debug` からフィールドの順序を読み取ります。
- **コピー、実行、ビルド間の変更（`xref twins`、`xref run`、`xref changes`）。** `twins` は同じバイナリ内にある関数の他の単相化コピーを、共通するパニック位置、文字列、制御フロー、呼び出し先でスコア付けして一覧表示します。`run` は指定したレジスタ、メモリ、スタブ化したインポートで 1 つの関数を x86-64 インタプリタ上で実行し、戻り値または停止理由を出力します。入力バイナリ自体が実行されることはありません。`changes` は 2 つのビルドを読み、差分を順位付けします。対象は serde の形、エラーテーブル、定数や制御フローが変わった関数、一方のビルドにしかない関数です。
- **ARM64 コード（`xref refs`, `xref asm`, `xref c`, `xref match`）。** v0.9.0 以降、aarch64 ELF と arm64 Mach-O バイナリもデコードされます。各 `adrp` ページはアドレスを完成させる `add`、ロード、ストアまで追跡され、stub と PLT エントリ経由の呼び出しはインポート名で示され、検索、コールグラフ、リスティング、ソース行のコマンドは同じコードの x86-64 ビルドと同じ答えを返します。v0.13.0 からは、`c` と `args` が AAPCS64 に従って AArch64 コードをリフトし、`callargs`、`card`、`slice`、`dump`、`diff-c`、`path`、`tree`、`imm`、`disp`、`const`、`istr`、`table`、`match`、`twins` もそのコードに対応します。`match` は arm64 ビルドの関数と同じソースの x86-64 ビルドの関数を対応付けます。v0.13.1 から、AArch64 の `c` はレジスタ名を出力しません。値は宣言されて型が付き、書き込み前に読み込まれるレジスタがパラメータとなり（`x8` は `sret`）、スタックスロットはアクセスに応じて型が付き、C++ 名はデマングルされます。 [ARM64 コード解析](https://github.com/alex09x/xref/blob/main/docs/arm64.md)を参照してください。
- **Free Pascal, Delphi、デバッグ名、Windows 入力(`xref classes`, `xref resources`)。** v0.10.0 からは、DWARF を残したままシンボルテーブルを失ったバイナリでも、関数名、関数範囲、ソース行を DWARF から取得します。Free Pascal のバイナリでは、`classes` が VMT からクラスを一覧し、フィールド、プロパティ、仮想スロットを示します。`c` はメソッドのオブジェクトのフィールドに名前を付け（`arg_0->Market->Price`）、文字列定数をリテラルとして読み、シンボルがまったくないときは RTTI からメソッド名を付けます。`resources` は `fpc.resources` のフォームとファイルを一覧します。PE32+ x86-64 の実行ファイルと DLL も読み込みます。疑似 C は符号マスクと絶対値マスクを `-x` と `fabs(x)` として、マジックナンバーによる乗算を `/` または `%` として読み、x87 のコードも読みます。v0.11.0 からは、`c` はレコード型フィールドの中のフィールド（`arg_0->Content.Price`）と、`as` でキャストしたオブジェクトのフィールドにも名前を付けます。v0.12.0 からは、型付きポインタのフィールド（`arg_0->Order->Price`）をたどり、フィールドのアドレス（`&arg_0->Content`）に名前を付け、一時変数の型を各行に届く代入から決めます。v0.13.0 からは Delphi Win64 の実行ファイルも同じように読みます。`classes` は Delphi の VMT を読み、シンボルのないバイナリのメソッドにはクラスのメソッドテーブルから名前を付け、文字列定数をリテラルとして読みます。`resources` はリソースディレクトリとその中のフォームを一覧し、`refs` は UTF-16 テキストを検索し、RTTI アドレスは `TypeInfo(Name)` として読みます。v0.13.1 から、System ユニットの補助関数はコードの動作に応じて名前が付き（`@AsClass`、`@GetMem`、`@UStrClr` など）、`as` によるキャストの結果にはそのクラスの型が付き、浮動小数点定数は値として出力され、`classes` は仮想メソッドと公開プロパティを一覧します。v0.13.3 から、クラスの VMT が宣言どおりの位置に抽象スタブを持つとき、ランタイムライブラリが宣言する仮想メソッドに名前が付き（`TThread.Execute` とワーカークラスでのオーバーライド）、`System.ErrorAt` と `System.Error` に名前が付き、`pxor` で符号を反転した double は `-x` として読めます。 v0.14.0 からは、`.symtab` にある Free Pascal のマングルされたシンボルがユニット名・クラス名・メソッド名として読めます（両方ある場合は DWARF の名前を優先）。`refs` はテキストやアドレスの値を即値として持つ命令も見つけ、`sym --data` はグローバル変数を一覧し、疑似 C はそれらをアドレスの位置で名前で示します。関数が返すオブジェクトや動的配列が持つオブジェクトは DWARF から型付けされます。v0.14.3 以降、`c --type arg_1=TSettings` で変数のクラスを手動で指定でき、引数を通して読まれるオフセットがすべてあるクラスのフィールドである場合、ヘッダーがそのクラスを提案します。 v0.14.5 以降、`classes` は拡張 RTTI がフィールド名を持つ Free Pascal のレコードと、その型のグローバル変数も一覧し、疑似 C はそのような変数のフィールドを名前で示します。クラスが分かっているオブジェクトの仮想呼び出しはそのクラスのメソッドを示し、`classes --exact` は完全な名前を受け取ります。v0.14.6 以降、`classes` は `TList<System.LongInt>` のようなジェネリッククラスのインスタンスも一覧し、コンストラクターが作ったオブジェクトのフィールドは名前で読めます。[DWARF からの名前](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md)と[PE32+ 入力](https://github.com/alex09x/xref/blob/main/docs/pe.md)を参照してください。
- **.NET アセンブリと Unity IL2CPP (`xref classes`, `xref c`).** v0.13.0 からは、.NET アセンブリをメタデータと IL から読みます。型、メソッド、フィールドは名前で、`refs` はユーザー文字列とそれぞれをロードする `ldstr` を、`callers` と `calls` は呼び出しトークンを通じて読み、`asm` はオペランドを解決した IL、`c` は疑似 C# として出力します。アセンブリの隣に portable PDB があればソース行とローカル名が追加され、ReadyToRun イメージのネイティブコードにはコンパイル元のメソッド名が付きます。Unity IL2CPP ゲームの `GameAssembly.dll`、`GameAssembly.dylib`、`libil2cpp.so` はメソッド名、ジェネリックインスタンス、フィールドオフセット、文字列リテラルを `global-metadata.dat` から取得するため、`classes --fields` はレイアウトを一覧し、`c` はフィールドに名前を付けます。v0.13.1 から、`c` は構造化された C#（`if`/`else`、ループ、`foreach`、`switch`）を出力し、アセンブリを実行せずに一般的な難読化を解除します。定数を畳み込み、プロキシスタブを転送先のメソッドとして読み、復号関数を評価して文字列を復号し、難読化ツールが実行時に暗号化リソースから構築するデリゲートマップを復元します。難読化ツールが独自の仮想マシンで文字列を復号する場合、xref はそのランタイムを IL 評価器で静的に実行し、キーと文字列を取り出します。難読化ツールが名前を変更したメンバーには、その役割に基づく名前（`set_Price`、`add_Changed`）が生成され、生成された名前であることが示されます。`stats` はアセンブリが難読化されているように見えるかどうかと、何が残っているかを知らせます。v0.13.3 から、難読化ツールだけが残す兆候があるときにのみメンバー名を置き換え、アセンブリの横にある portable PDB は本来の名前を保ちます。イテレーターのステートマシンは `yield return` として読め、定数は `true`、`false` や列挙型のメンバーとして読め、ライブラリ型の静的プロパティはプロパティとして読めます。`c --out DIR` と `dump --out DIR` は各メソッドを個別のファイルに書き出し、文字列の復号は全メソッドで一度だけ行います。v0.14.0 からは、`members` がイメージに含まれるアセンブリを一覧します。.NET の単一ファイルバンドルのファイルと、リゾルバーがリソースから復号するアセンブリ（`AppDomain.ResourceResolve` ハンドラーが復号・展開するコンテナー内のものを含む）で、それぞれ `-b APP!NAME` でターゲットとして開けます。プロテクターが暗号化したまま保持するメソッド本体は、そのモジュール初期化子を評価器で実行して復元します。初期化子がスタブの上に書き戻す場合も、`compileMethod` フックから JIT に渡す場合も対象です。静的コンストラクターが設定する復号キーは畳み込まれ、async メソッドのステートマシンは `await` として読めます。v0.14.4 以降、復元した内容（メソッド本体とアセンブリ）は次のコマンドのためにディスクに保存されます。`members --clear-cache` で削除でき、`members --out DIR` はアセンブリをファイルに書き出します。v0.14.5 以降、`c` は文が読み取り元を変更する前に読まれた値を一時変数に保持するため、`items[i++] = x` や難読化されたコードも実行順に読めます。`callers` はジェネリック型のインスタンスを通る呼び出しをたどり、`classes --fields` は enum メンバーと定数の値を表示し、enum 値と並ぶ定数はそのメンバー名で読まれます。v0.14.6 以降、`try`、`lock`、`foreach` の中の `return`、`break`、`continue` はそのまま表示され、その文の後のコードもリストに残ります。非同期のラムダとローカル関数は `await` として読め、`callers` はメソッドが実装またはオーバーライドするインターフェイスや基底クラスのメソッドを通る呼び出しも一覧します。参照: [.NET アセンブリ](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32 ビット x86 とユニバーサルバイナリ (`xref c`, `xref args`, `--arch`).** v0.13.0 からは PE32 と ELF32 i386 イメージをロードします。検索、コールグラフ、リスティングのコマンドは 32 ビットコードをデコードし、`c` と `args` は cdecl、stdcall、fastcall、thiscall 関数を読み、`ret N` と関数が最初に読むレジスタによって区別します。ユニバーサル（fat）Mach-O は `--arch` で選んだスライスを一度に一つ読み、compact unwind のみを持つ x86-64 Mach-O は関数の開始位置から関数範囲を取得します。v0.13.1 から、PE32 のインポート thunk は独立した関数となり、それを介した呼び出しではインポートが引数とともに出力されます。 参照: [32 ビット x86 入力](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [ユニバーサルバイナリ](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **エージェント向け構造化出力（`xref query`、`xref mcp`）。** 一つの不変イメージに対するバージョン付き JSON です。`info` は初期診断（言語、ツールチェーン、埋め込み依存関係、実行可能な次のクエリ）から始まり、各回答は信頼度（`observed`、`derived`、`inferred`）と決定的な根拠 ID を持ち、バイナリ内容は信頼できないデータとしてマークされます。`--compact` は MCP 応答を短くします。v0.14.4 以降、Windows x64、32 ビット x86、.NET のコードはコマンドラインと同じように読み取られます。以前のバージョンは Linux x86-64 のコードとして読んでいたため、そのようなファイルに対する以前の `c` の回答は破棄してください。
- **実行中の Linux プロセス検査（`xref live`）。** 静的な解析結果を実行中の x86-64 Linux プロセスに結び付けます。メモリ内の値を探し、実行時ポインタを静的関数に解決し、上限付きの uprobe で呼び出しと呼び出し元を数え、ハードウェアウォッチポイントでフィールドに書き込む命令を特定し、スレッドごとに順序付けた呼び出しウィンドウ（`live trace`）、上限付きの CPU プロファイル（`live profile`。fork された子プロセスや、指定した名前で起動するすべてのプロセスも追跡できます）、プロセスが待機している箇所（`live sched`：ブロックしたスタック付きの off-CPU 時間、コンテキストスイッチ、ウェイクアップ、各システムコールとそのレイテンシ）、呼び出し箇所ごとのメモリ確保（`live alloc`：回数、バイト数、終了時点でまだ解放されていないバイト数）、匿名メモリを保持するコールスタック（`live heap`）を記録します。いずれの結果もカバー範囲と制限を明示します。Apple Silicon の macOS では、`live profile` はシステムの `sample` ツールでプロセスをサンプリングします。
- **プロファイルとオフライントレース（`xref profile`、`xref symbolize`、`xref edges`）。** `.xprof` 記録を要約・注釈付け・比較し、共有ライブラリ、カーネル、vDSO 内のフレームに名前を付け、サンプルをスレッドごとに分け、`perf.data`（`perf record -- CMD` で起動したプログラムや上限付き Intel PT デコードを含む）と `perf script` テキストを取り込み、保存されたスタックと観測された呼び出しエッジを選択した実行ファイルに対応付けます。`profile diff` はライブラリとカーネルの関数を名前で対応付けるため、削除された `memset` は消えたものとして表示されます。v0.13.1 から、`profile report --windows FILE --merge-windows` はウィンドウのログ全体を一つのレポートとして読み（`--by-label` はラベルごとにレポートを作成します）、スタックの巻き戻しは FDE を二分探索して各フレームのルールを見つけるため、大きなバイナリでもレポートが遅くならなくなります。v0.13.2 から、複数イベントの記録の行は先頭のイベントで順位付けされ、`profile report --sort EVENT` は記録された別のイベントを先頭にします。その列が最初に来て、`--top` はそのイベントのサンプルが最も多い行を残します。

静的ブラウザワークベンチ **[xrefcode.com](https://xrefcode.com)** にて、stripped された `xref` 自体に対して記録された **114 回の逐字的な CLI 実行ログ** を体験してください。

---

<a name="installation"></a>
## インストール

### ワンライナー（Linux & macOS）

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

スクリプトがインストール方法を自動で選びます。お使いのプラットフォーム向けのリリースバイナリを公開済み SHA-256 で検証して導入し、該当するビルド済みバイナリがない場合は `cargo install xref-code --locked` を使います。`XREF_VERSION=v0.14.19` でリリースを固定し、`XREF_INSTALL_DIR` で配置先を指定できます（既定は書き込み可能なら `/usr/local/bin`、それ以外は `~/.local/bin`）。必要なら先に[スクリプトを確認](https://xrefcode.com/install.sh)してください。

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

インストーラーは既定で `%LOCALAPPDATA%\Programs\xref` を使い、ユーザーの PATH に追加します。`XREF_VERSION` でバージョンを、`XREF_INSTALL_DIR` でディレクトリを指定できます。Windows の [ZIP](https://github.com/alex09x/xref/releases/latest) とチェックサムは最新リリースのページにあります。

### Homebrew（Linux & macOS）

[`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) タップからビルド済みの `xref` バイナリを直接インストールできます（Cargo によるコンパイルは不要です）：

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### ビルド済みリリースアーカイブ

`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` 向けの Unix `.tar.gz` と Windows `.zip` には `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff` が含まれます。両方の GNU ターゲットには `glibc >= 2.34` が必要で、musl は古い Linux に対応し、macOS Intel、Linux ARM64、musl、Windows のアーカイブは v0.14.0 から提供されます。

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.19/xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.19-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo & `crates.io`（Linux、macOS & Windows）

[`crates.io` 上で `xref-code`](https://crates.io/crates/xref-code) として公開されており、`xref` CLI バイナリをインストールします（Edition 2024 の `let` chains 構文のため `rustc 1.88+` が必要です。[`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall) 経由でのビルド済みバイナリ導入にも対応しています）：

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.19 --locked
```

---

<a name="quick-start"></a>
## クイックスタート

各コマンドに `-b <BINARY>` を渡すか、シェルセッションで `XREF_BIN=/path/to/binary` を設定します。アドレスは静的イメージ VA を `0x` 16 進数または 10 進数で指定し、Mach-O の RVA 基準は `__TEXT.vmaddr` です。 v0.13.0 からは、グローバルオプション `--arch x86_64|arm64|arm64e`（または `XREF_ARCH`）でユニバーサル Mach-O のスライスを選択できます。既定では xref はホストのスライスを読み、なければ読み取り可能な唯一のスライスを読みます。`stats` はすべてのスライスを一覧します。 参照: [ユニバーサルバイナリ](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## AI エージェントでの利用 (MCP)

`xref mcp` は単一のバイナリに対する読み取り専用の stdio MCP サーバーを起動し、`xref_query` ツールを提供します。`tools/call` の引数ではクエリを `request` で包むため、まず `{"request":{"operation":"info"}}` を使ってください。コマンドラインではこの包みなしで書きます: `xref query '{"operation":"info"}'`。

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: `~/.codex/config.toml`（または Codex ホームディレクトリの `config.toml`）に追加します:

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: プロジェクトの `.cursor/mcp.json` またはグローバルの `~/.cursor/mcp.json` に追加します:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

[MCP CLI リファレンス](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md)と[構造化クエリのドキュメント](https://github.com/alex09x/xref/blob/main/docs/mcp.md)を参照してください。

---

<a name="live-analysis-linux-x86-64"></a>
## ライブプロセス解析 (Linux x86-64)

v0.3.0 より、`xref live` は実行中の Linux x86-64 プロセスを検証済み実行ファイルの静的解析と連動させます。同一の ELF を `-b` で渡します。xref はアドレスを変換する前に `/proc/<pid>/exe`（GNU build-id または SHA-256）と照合します。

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

- `maps`、`resolve`、`memscan` は `/proc/<pid>/maps` および `/proc/<pid>/mem` の読み取りのみを行います（対象への ptrace アクセス権が必要ですが、対象プロセスは停止しません）。
- `probe` および `watch` は対象上で perf イベントを開くため、特権 perf アクセス（root または `CAP_PERFMON`）が必要です。ヒットごとにプロセス内でトラップが発生するため、高負荷プロセスでは観測期間を短く設定してください。
- `trace` は分離された `tracefs` uprobe インスタンスを使い、書き込み可能な tracefs（通常は root）が必要です。ウィンドウは指定した停止アドレスまたはリターンで閉じ、ウィンドウ数・イベント数・時間の明示的な上限で停止します。`profile` は perf イベントでサンプリングし、カーネルポリシーが要求イベントを許可しない場合は黙って置き換えずにエラーになります。 `heap` はメモリのシステムコール（`mmap`、`munmap`、`mremap`、`brk`）をカーネルのトレースポイントで追跡し、それぞれでユーザースタックを展開します。`malloc` はフックしません。xref の観測中にマップされたメモリだけが帰属され、後の `malloc` が再利用するアリーナメモリは最初にそれを拡張したスタックに計上されます。
- `profile --follow-children` は、サンプリング中のプロセスが fork したプロセスもサンプリングします（`fork`、`setsid`、2 回目の `fork` で起動したデーモンを含む）。`--comm NAME` と `--argv-match TEXT` は、同じ実行ファイルでその名前またはコマンドラインで起動するすべてのプロセスを追加し、各プロセスは独自のアドレスレイアウトを持ちます。
- `sched` はコンテキストスイッチと `raw_syscalls` トレースポイントを記録します。スレッドがブロックしたスタックごとの off-CPU 時間（`libc.so.6:poll` などのライブラリ呼び出しを含む）、自発的スイッチとプリエンプション、毎秒のウェイクアップ数、呼び出しごとのレイテンシヒストグラムです。`alloc` はアロケータの `malloc`、`calloc`、`realloc`、`free` に uprobe を置き、確保ごとにスタックを巻き戻します。数えるのはスレッドの最も外側のアロケータ呼び出しだけです。どちらも `profile report` と `profile diff` 用の `.xprof` 記録を書き出します。
- `stat` はサンプリングせずにイベントを数えます。`perf stat` と同じく、スレッドとイベントごとに perf カウンターを 1 つ使います。`--pid` は各スレッドをそれが作るスレッドとともに数え、`--tid` はそのスレッドだけを数えます。JSON には各カウンターの有効時間と実行時間が入り、`xref stat diff` は 2 つのビルドの実行を各側のばらつきとともに比較するので、A/B ゲートに使えます。
- `profile` に `--event` を繰り返して渡すと、1 回のセッションで最大 4 つのイベントをスレッドごとの専用サンプラーで記録し、レポートはイベントごとの列に加えて 1000 サイクルあたりのキャッシュミスとサイクルあたりの命令数を示します。`profile report --by callsite --of FUNCTION` は `memcpy` のようなホットなリーフ関数を、そこに入った呼び出しごとに分け、各呼び出しに DWARF のインラインチェーンと定数引数を付けます。行は最初に記録されたイベントで順位付けされ、`profile report --sort instructions` は別のイベントで順位付けし、その列が最初に来ます。
- `profile report --of FUNCTION` は、DWARF のインラインフレームも数えて、ある関数を通るサンプルを読みます。`--by line` はその関数自身の行と各行にインライン化されたジェネリックなインスタンスを、`--by caller` はそれを呼んだフレーム（`memcmp` のようなライブラリ関数も可）を、`--by caller-path --depth N` はその上のチェーンを示します。`--exclude PATTERN` は計測対象の経路が実行しないパスを除外し、その割合を示します。`profile diff --other` は 2 つのビルドの関数をシンボル名で対応付け、`--windows-before`/`--windows-after` はブロック高のように両方の実行がカバーするログのウィンドウで 2 つの実行を比較します。複数のイベントがあるとき、`--json` は各行に各イベントのカウントを出します。`live alloc` は Rust プログラムにリンクされた mimalloc や jemalloc も、それ自身のエントリポイントで追跡します。
- macOS（Apple Silicon）では、`live profile` はプロセスに対して `/usr/bin/sample` を実行し、バイナリの `LC_UUID` を確認します。arm64 Mach-O はシンボルと関数の開始位置だけを読むため、`profile report` と `profile diff` は使えますが `annotate` は使えません。
- 結果は観測事実と推論を厳密に区別します。0 回のカウントは指定されたウィンドウおよびスレッドのみを対象とし、報告された書き込み箇所は明示的な信頼度を持つ候補であり、破棄されたイベントや後からアタッチされたスレッドがある場合、カウントは下限値となります。

ステップごとの記録セッション（メモリ検索 → 静的関数 → 呼び出しカウント → フィールド書き込み元 → バッファ移動）：**[ライブ解析ウォークスルー (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**。仕様と制限事項：[docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md)、MCP：[docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md)。

---

<a name="recorded-examples"></a>
## 実例ログ

以下の出力はすべて、`xref.stripped`（`1,962,608` バイト、シンボル数 `0`、`sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`）に対して取得された完全かつ未編集の実行結果であり、CI において `docs/recorded-data.js` と行単位で一致することが検証されています（行末空白の差異を除く）。

### 1. フィールドオフセットのヒント付き構造化型付き疑似 C（`xref c --fields`）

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

### 2. 手続き間構造体レイアウト復元（`xref layout --callees`）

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

### 3. バックワード・プログラムスライシング（`xref slice`）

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

### 4. ビルド間リロケーションと正規化疑似 C の diff 比較（`xref diff-c`）

下記のインデントされた `  ...` 行は、diff ハンク外の変更されていない正規化コード行を示すために `xref diff-c` が直接出力したものです：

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
## コマンドリファレンス

[詳細オプション](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md)では、スタック上の変位検索とジャンプ先ラベルを保持する出力モードを説明します。

[構造化クエリとローカル MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md)により、同じ解析コアへプログラムからアクセスできます。

[範囲を限定した調査](https://github.com/alex09x/xref/blob/main/docs/investigations.md)では、文字列、参照、呼び出し、引数の証拠、明示的に選択したスライスを関連付け、候補と制限を保持します。

[フィールドの由来の調査](https://github.com/alex09x/xref/blob/main/docs/field-origin.md)では、入口レジスタを基準とするアドレスと読み込まれた値を区別し、メモリアクセスと呼び出し先の命令を証拠として保持します。

### インベントリ、シンボル、および相互参照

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

### 構造体レイアウト、ディスプレイスメント、およびコールグラフ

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

### 逆アセンブル、疑似 C、スライシング、クレートエクスポート、および diff 比較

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

### Rust ソース位置および enum ジャンプテーブル

```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### エラーの起源、来歴、型付きデータ
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### serde の形、エラー enum、コピー、ビルド間の変更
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

### プロファイルとオフライントレース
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
## アーキテクチャ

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
## ベンチマーク

`AMD Ryzen 9 9950X`（16 コア / 32 スレッド、Linux 6.8 `x86_64`、ウォーム状態の OS ページキャッシュ）上で stripped された `xref.stripped`（`1.96 MB`、関数数 `1,974`、シンボル数 `0`）を解析した際に、`xref 0.0.5`（`stderr`）によって報告された単一実行の CLI 実経過時間（ウォールタイム）：

| 操作 | コマンド | ELF 読み込み | 合計時間 |
|---|---|---:|---:|
| バイナリインベントリ（`1,974` 関数、`588` パニック位置） | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| 全バイナリ文字列およびポインタの相互参照スキャン | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| 埋め込みパニック位置からの Rust モジュールマッピング | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| 手続き間構造体レイアウト復元（1ホップの被呼び出し先） | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| バックワード・プログラムスライス + フィールドオフセットヒント | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| ビルド間関数マッチングおよび正規化疑似 C の diff 比較 | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## 制約事項

- **対応ホスト:** 静的コマンドは x86-64 と ARM64 の Linux、macOS、Windows で動作します。`live ...` とプロファイル記録は Linux または macOS のみで、Windows CLI にはありません。

- **対応入力:** `x86-64` ELF バイナリと共有オブジェクト（`ET_EXEC`、`ET_DYN`）。v0.2.0 以降では、DWARF unwind 情報を持つ thin リトルエンディアン x86-64 Mach-O の実行ファイル、dylib、bundle にも対応します。[Mach-O 入力](https://github.com/alex09x/xref/blob/main/docs/macho.md)を参照してください。公開済み v0.1.0 は ELF のみです。v0.7.0 以降、thin arm64 Mach-O はプロファイル用に読み込まれます（シンボルと `LC_FUNCTION_STARTS`。macOS の `live profile`、`profile report`、`profile diff` 用）。v0.9.0 以降、little-endian aarch64 ELF と thin arm64 Mach-O バイナリのコードは `func`、`sym`、`refs`、`callers`、`calls`、`asm`、`src`、`where`、`files`、`stats`、`deps`、`data` のためにデコードされます。[ARM64 コード解析](https://github.com/alex09x/xref/blob/main/docs/arm64.md)を参照してください。v0.10.0 からは PE32+ x86-64 の実行ファイルと DLL も読み込み、関数を `.pdata` から、さらにインポート、ベース再配置、エクスポートを読みます。v0.12.0 からはコードを Microsoft x64 の呼び出し規約で読みます。[PE32+ 入力](https://github.com/alex09x/xref/blob/main/docs/pe.md)を参照してください。v0.13.0 からは PE32 と ELF32 i386 イメージ、.NET アセンブリ、`global-metadata.dat` を伴う Unity IL2CPP バイナリ、ユニバーサル（fat）Mach-O バイナリ（`--arch` で選んだスライスを一度に一つ）、compact unwind のみを持つ x86-64 Mach-O バイナリも読みます。 参照: [32 ビット x86 入力](https://github.com/alex09x/xref/blob/main/docs/i386.md), [.NET アセンブリ](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).i386 では `card`、`callargs` などコードをリフトするコマンドは引き続き x86-64 のみを読み、難読化ツールが仮想化した .NET メソッドはキーや文字列を計算する場合に実行されますが、C# に戻すリフトは行われません。Mach-O i386、32 ビット ARM、ビッグエンディアン入力は未対応です。
- **関数境界の検出:** 正確な関数スパンは `.eh_frame` アンワインドテーブルから取得されます（`x86-64` では `strip --strip-all` 後であっても `rustc`、`clang`、`gcc` によってデフォルトで生成されます）。アンワインドエントリが存在しない場合は、ギャップ／呼び出しターゲットに基づくスパンフォールバックが適用されます。`.eh_frame` が完全に除去されたバイナリ（`strip -R .eh_frame`）ではヒューリスティックなスパン境界判定に依存します。
- **ライブ解析:** Linux x86-64 のみ、セッションごとに対象実行ファイルは 1 つです。共有ライブラリ内の書き込み命令や呼び出し元は、静的関数や書き込み値なしで対象実行ファイルの外部として報告されます。`probe`、`watch`、`trace` には perf または tracefs への特権アクセスが必要で、観測対象プロセスにトラップを追加します。`profile` を非特権で実行できるかは、カーネルの `perf_event_paranoid` ポリシー、対象への ptrace アクセス、選択したイベントに依存します。`--trigger-probe` モードにはシステム全体の perf アクセスと書き込み可能な tracefs が必要です。 例外は `live profile` で、Apple Silicon の macOS でも `sample` 経由で動作します（秒単位のタイマーサンプル、フレームポインタによるスタック、フレームごとのカウント）。`--follow-children`、`--comm`、`--argv-match` が追加するのは同じ実行ファイルのプロセスだけです。`sched` と `alloc` には特権付きの perf または tracefs アクセスが必要です。`alloc` はアロケータ呼び出しごとにスレッドを 2 回停止させ、`malloc` と `free` をエクスポートするアロケータか、プログラムにリンクされた mimalloc や jemalloc をシンボルから見つけて認識します。
- **シリアライズ済みフィールド検索:** 書き込み関数のランク付けは命令の根拠に基づくヒューリスティックであり、関数が特定のオブジェクトを扱う証明ではありません。イメージ全体のスキャンには上限があり（262,144 関数、128 MiB のコード、エッジ数と 30 秒の予算）、上限に達した場合はカバレッジで報告します。
- **エラーの起源:** `origin` はタグの値・幅・レイアウトの一致度順に候補箇所とその条件を列挙しますが、実行されることは証明しません。渡されたタグの追跡は最大 `--arg-depth` 回の呼び出しと 64 関数までです。16 または 32 バイトのベクトルロードで移動されたレコードフィールドはそのロード箇所に表示され、それ以上追跡されません。
- **serde の形、コピー、実行:** `schema` は serde の derive マクロが書き込むものだけを認識し（手書きの `Deserialize` はそれを何も残しません）、ワイヤ上の名前と、各フィールドの読み取り側が受け取る値の種類を出力し（newtype は Rust 上の名前ではなく中身を示します）、各フィールド名をキーとしてちょうど 1 回書き込む関数をシリアライザとみなします。`route` はタグのエンコーディングまたはアーム数によってジャンプテーブルを enum に結び付けます。シンボルを除去したバイナリには、`match` の対象となる enum を示す情報がないためです。`twins` のスコアと related 行はヒューリスティックであり、コピーである証明ではありません。`run` はシステムコール、x87、MMX、AVX、`fs`/`gs` アクセスなしで 1 スレッドを実行します。動的ローダが書き込むはずの値は、ケースで与えない限り実行を停止させます。短いキーにリネームされた unit または newtype バリアントには visitor がなく、バイナリにはその Rust 名が残りません。
- **間接呼び出し：** `path --via-vtables` は具象型を知らずに、呼び出しのスロットオフセットに格納されたすべての vtable メソッドを呼び出し先の候補として扱い、エッジを候補として明示します。`disp --who-serializes` と `variant --names-from` はコード付近のリテラルからキーと名前を読み取るため、実行時に構築されるキーは見つかりません。
- **来歴:** `deps` はバイナリに埋め込まれた情報のみを報告します。`cargo-auditable` なしでビルドした Rust バイナリにはマニフェストがなく、文字列から crate を推測しません。バージョンは記録された文字列であり、レジストリや勧告データベースとの照合は行いません。
- **静的疑似 C およびオフセット推論:** パラメータシグネチャ（`arg_*`）、推論されたポインタ／整数型（`const void *`, `usize`, `unk64` など）、および `--fields` によるオフセットヒント（`->f_<off>`）は、マシン語の使用パターンから保守的に静的再構築されたものであり、DWARF ソース型情報ではありません。モデル化されていない SIMD／システム命令は、黙って破棄されることなく、明示的な `/* 0xaddr: ... */` アセンブリコメントとしてインラインに保持されます。重要な不変条件は常に `xref asm` でクロスチェックしてください。

---

<a name="development--testing"></a>
## 開発とテスト

貢献方法は [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) を参照してください。

問題や誤った結果は [GitHub issue](https://github.com/alex09x/xref/issues/new/choose) で報告してください。v0.13.2 から、`xref --version` はこのアドレスと issue に必要なものを表示します。バージョン行（`xref -V` はこれだけを表示します）、オペレーティングシステム、完全な出力付きの正確なコマンド、代わりに期待していた結果、そして問題を再現するバイナリまたは手順です。非公開のバイナリは添付せず、説明してください。

テストを実行する際は `PATH` 上に `rustc` が必要です。エンドツーエンドのテストスイートは `tests/fixtures/sample.rs` を一時的な ELF フィクスチャとしてコンパイルし、それに対して各 CLI サブコマンドを検証します。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## 文献引用

機械可読なソフトウェアメタデータは [`CITATION.cff`](../CITATION.cff) を参照してください。以下のエントリは最新のアーカイブスナップショット（`v0.14.19`）です。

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
## ライセンス

Copyright © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

以下のいずれかのライセンスに基づくデュアルライセンスです：
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) または http://www.apache.org/licenses/LICENSE-2.0)
- **MIT License** ([`LICENSE-MIT`](../LICENSE-MIT) または http://opensource.org/licenses/MIT)

ご希望のライセンスを選択いただけます。
