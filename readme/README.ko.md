<!-- translation-source: 5fb2615ce7e8018fecea5743c67a15c9b209d5f8 -->
> **참고**: 이 문서는 영어 원본 커밋 [5fb2615](https://github.com/alex09x/xref/blob/5fb2615ce7e8018fecea5743c67a15c9b209d5f8/README.md)의 번역본입니다. 최신 공식 문서는 [영어 README](https://github.com/alex09x/xref/blob/main/README.md)를 참조하십시오.

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | **[한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md)** | [العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)

<div align="center">

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**ELF, Mach-O, PE 바이너리(x86-64, arm64, i386), .NET 어셈블리와 Unity IL2CPP 게임을 위한 초고속 리버스 엔지니어링 도구.**

교차 참조를 찾고 구조체 레이아웃을 복원하며 프로그램을 슬라이싱하고 구조화된 의사 C를 읽을 수 있습니다. 같은 정적 분석 근거를 활용해 Linux x86-64에서 실행 중인 프로세스도 조사할 수 있습니다.

순수 안전 Rust(`#![forbid(unsafe_code)]`) 기반의 제로 인덱스(zero-index) 바이너리 분석. 함수 경계는 `.eh_frame` 언와인드 테이블에서 직접 추출되며(스팬 대체 메커니즘 지원), 심볼 테이블이 완전히 비어 있는 스트립(stripped)된 Rust 릴리스 바이너리에서도 전체 바이너리 쿼리를 모든 CPU 코어에서 수 밀리초 만에 병렬로 디코딩합니다.

<br/>

[**인터랙티브 워크벤치 (xrefcode.com)**](https://xrefcode.com) · 개발자: [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**선택 이유**](#why) · [**설치**](#installation) · [**빠른 시작**](#quick-start) · [**실행 기록 예제**](#recorded-examples) · [**명령어 레퍼런스**](#command-reference) · [**아키텍처**](#architecture) · [**벤치마크 성능**](#recorded-performance) · [**적용 범위 및 한계**](#scope--limitations) · [**인용**](#citation)

</div>

---

<a name="why"></a>
## 선택 이유

전통적인 리버스 엔지니어링 도구 모음은 첫 질문을 던지기 전에 전체 프로그램 데이터베이스를 사전에 임포트하느라 수 분간 기다릴 의향이 있는 대화형 분석가를 전제로 합니다. 심볼이 제거(stripped)된 Rust 바이너리에서는 상황이 더 나빠집니다. 심볼은 사라지고, 문자열은 `.rodata` 풀에 존재하는 NUL 종료자가 없는 `(ptr, len)` 슬라이스이며, 경계 검사 패닉으로 인해 루프가 콜드 에지(cold edge)로 산산조각 나면서 단순한 디컴파일러는 읽을 수 없는 `goto` 스파게티 코드를 만들어 냅니다.

**XRef**(`xref`)는 리버스 엔지니어와 자율 AI 에이전트 모두의 신속하고 반복적인 조사를 위해 설계되었습니다:

- **사전 인덱스 없음, 오래된 캐시 없음.** 분석 명령은 ELF 이미지를 메모리에 매핑하고, `.eh_frame` 언와인드 레코드에서 정확한 함수 범위를 추출하며(자동 스팬 폴백 포함), `rayon`으로 함수를 병렬 스캔합니다. 예외는 `xref field`입니다. 입력 파일과 xref 실행 파일의 내용에 연결된 선택적 디스크 인덱스를 유지하며, 저장된 보고서를 재생하거나 백그라운드 field daemon에 질의할 수 있습니다. 이 두 가지는 정규화된 파일 경로와 그 메타데이터(장치, inode, 크기, 수정 및 상태 변경 시간)에 연결됩니다. 변경이 있으면 다시 빌드되거나 우회됩니다.
- **네이티브 구조화 및 타입이 명시된 의사 C (`xref c`).** 외부 도구 없이 x86-64 기계어를 읽기 쉬운 C 코드로 직접 리프팅합니다. 불변 `arg_0..arg_5` 서명, SSA 라이브 레인지 웹(`ptr_*`, `v_*`, `slot_*`), 요소 인덱스 방식의 SIB 배열, 단일 피연산자 `128비트` 확장 `mul`/`imul`/`div`/`idiv`, 다중 정밀도 `adc`/`sbb` 캐리/빌림 체인, 부호 있는 산술 오버플로 인트린식, 그리고 구조화된 `if`/`else`/`while`/`do-while`/`switch` 영역을 복원합니다. 스칼라 SSE/AVX 부동소수점 연산(`f32`/`f64` 매개변수, 반환값 및 호출 결과)과 상수 vtable을 통한 간접 호출도 복원하며 각 대상을 선택하는 분기 조건을 표시합니다. 라이브러리 코드도 인식합니다. `HashMap` 항목을 가져오거나 계산하는 피호출 함수와 입력을 포함해 이름 붙인 인라인 chrono `timestamp_millis`가 여기에 해당합니다. v0.14.8부터 호출에는 레지스터에 남아 있거나 스택에 놓인 인수와, 함수 포인터 및 가져온 함수가 받고 돌려주는 `double` 값도 표시됩니다.
- **Rust 바이너리 특화 스트립 복원.** 심볼이 제거된 Rust 런타임 헬퍼(`rust_panic_bounds_check`, `rust_slice_index_fail`, `rust_capacity_overflow`)를 인식하고, 정확한 `(ptr, len)` `&str` 리터럴을 슬라이스하며, `core::panic::Location`(`file:line:col`) 설명자를 원래의 크레이트 소스 경로로 역매핑하고, `Display` 점프 테이블 암(arm)을 확인합니다.
- **슬라이싱 및 빌드 간 비교 (`xref slice`, `xref match`, `xref diff-c`).** 특정 호출 또는 명령어 IP에 도달하는 균형 잡힌 구문과 제어 가드를 분리하고, 빌드 간에 이동된 스트립 함수를 재배치하며, 가변적인 16진수 주소를 추상화한 정규화된 의사 C로 diff를 생성합니다. v0.14.7부터 슬라이스는 루프를 거치는 값도 추적합니다. 한 반복이 다음 반복에 남기는 값과, 대상의 실행 여부를 결정하는 모든 `return`, `break`, `goto`가 포함됩니다.
- **직렬화된 필드 검색(`xref field`).** 직렬화된 키 문자열을 근거 명령어와 함께 구조체 필드 오프셋에 연결하고, 해당 필드를 쓰는 후보 함수의 순위를 매깁니다. 필요하면 반환된 포인터, 인자 포인터 또는 로드된 포인터를 통해 쓰는 함수만 남길 수 있습니다(`--writer-root`). 결과는 근거가 포함된 후보이며 소스 타입의 증명이 아닙니다.
- **오류 기원과 상수 인자 (`xref origin`, `xref callargs`).** `origin`은 오류 메시지에서 시작해 이를 만드는 코드를 나열합니다. 값, 너비, 레이아웃이 일치하는 enum 태그 저장, 안쪽에서 바깥쪽으로의 변환, 저장에 태그를 전달하는 호출과 각 지점의 가드 조건을 보여 줍니다. 전달된 태그를 피호출자 보존 복사본, 스필, 스택 객체, 프레임 포인터, 스택 인자 슬롯, 레코드로의 복사 및 나중에 레코드를 값으로 읽는 루프까지 추적합니다. `callargs`는 상수를 전달하는 모든 호출을 피호출 함수별로 나열합니다. 지점은 근거가 있는 후보입니다.
- **출처와 타입 지정 데이터 (`xref deps`, `xref data`).** [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable)이 Rust 바이너리에 삽입한 의존성 매니페스트(`.dep-v0`)와 Go 모듈 목록(`.go.buildinfo`), 컴파일러/링커 문자열과 Build-ID를 읽습니다. `data`는 가상 주소에서 타입 지정 값(`u8`..`u64`, `f32`/`f64`, 바이트, 문자열)을 읽습니다.
- **상수, 호출 순서와 도달 가능성 (`xref const`, `xref calls --order`, `xref path`).** `const`는 주소가 아닌 값으로 검색합니다. 데이터에 정렬된 부동소수점 수, 정수 또는 바이트 문자열의 복사본과 각각을 읽는 명령어, 같은 비트를 가진 즉시값, 코드가 바이트 문자열을 비교하는 각 부분을 찾습니다. `calls --order`는 큰 함수를 주변 루프와 조건 안의 호출로 축약합니다. `path --to-any`는 함수가 여러 대상 중 어디에 도달하는지 확인합니다. `--via-vtables`는 `dyn` 호출을 해당 슬롯의 모든 vtable 메서드에 대한 후보 간선으로 추가하고 표시합니다. 경로가 없으면 따라가지 못한 간접 호출을 알려줍니다. v0.14.1부터 `--via-vtables`는 arm64 코드도 읽습니다. arm64에서 `dyn` 호출은 `ldr xN, [xM, #off]` 다음의 `blr xN`입니다. v0.14.5부터 `refs ADDR`는 각 결과가 읽기인지, 쓰기인지, 주소를 가져오는 것인지 표시하고, 고정 주소에 링크된 코드가 절대 피연산자로 가리키는 전역 변수도 찾습니다. v0.14.6부터 다른 함수로 가는 조건부 점프는 `calls`, `path`, `c`에서 호출로 다루며, `bt`, `tzcnt` 또는 `lock`이 붙은 `cmpxchg` 뒤의 조건은 그 명령이 검사한 내용으로 읽힙니다.
- **enum 배리언트와 직렬화 키 (`xref variant`, `xref disp --who-serializes`, `xref layout`).** `variant`는 점프 테이블의 모든 분기를 호출 및 리터럴과 함께 나열하고 다른 디스패처의 테이블에서 분기 이름을 가져올 수 있습니다 (`--names-from`). `disp --who-serializes`는 구조체 필드가 직렬화되는 키를 알려주고, `layout`은 각 필드와 비교하는 상수를 나열합니다.
- **serde 와이어 형식과 오류 enum (`xref schema`, `xref errors`, `xref route`).** `schema`는 serde의 derive 매크로가 바이너리에 남기는 정보를 읽어 각 타입의 형태를 출력합니다. 선언 순서대로의 필드, 짧은 입력이 생략할 수 있는 필드와 직렬화기가 생략하는 필드, 인덱스와 태깅 방식을 포함한 enum 변형, newtype 변형이 담는 타입입니다. `--diff`는 두 빌드를 비교합니다. `errors`는 오류 enum의 메시지 하나에서 시작해 모든 변형을 각각의 메시지 템플릿과 함께 나열하고 두 빌드의 행을 짝지어 줍니다. `route`는 변형의 와이어 이름에서 그 변형을 가진 enum, 그 enum을 분기하는 점프 테이블, 해당 arm의 핸들러까지 따라갑니다. v0.14.1부터 변형이 짧은 키로 이름이 바뀐 enum은 각 변형의 visitor를 호출하는 `match`의 분기에서 키 목록을 얻고, 각 키를 그 키가 만드는 Rust 변형 옆에 표시합니다. v0.14.2부터 이전 rustc(1.88 이하)로 빌드한 바이너리에서도 변형 목록과 필드 이름을 얻습니다. v0.14.4부터 `schema`는 각 필드가 담는 값도 보여 줍니다. 숫자의 너비, `option`, 요소를 포함한 목록·맵·튜플, 또는 그 자리에서 읽는 타입입니다. rustc 1.101로 빌드한 바이너리에서는 타입의 derive `Debug`에서 필드 순서를 읽습니다.
- **복사본, 실행, 빌드 간 변경 (`xref twins`, `xref run`, `xref changes`).** `twins`는 같은 바이너리 안에서 한 함수의 다른 단형화 복사본을 공통된 패닉 위치, 문자열, 제어 흐름, 호출 대상으로 점수를 매겨 나열합니다. `run`은 주어진 레지스터, 메모리, 스텁 처리된 임포트로 한 함수를 x86-64 인터프리터에서 실행하고 반환값이나 멈춘 이유를 출력합니다. 입력 바이너리 자체는 절대 실행되지 않습니다. `changes`는 두 빌드를 읽고 달라진 점을 순위대로 보여 줍니다. 대상은 serde 형태, 오류 테이블, 상수나 제어 흐름이 바뀐 함수, 한쪽 빌드에만 있는 함수입니다.
- **ARM64 코드 (`xref refs`, `xref asm`, `xref c`, `xref match`).** v0.9.0부터 aarch64 ELF와 arm64 Mach-O 바이너리도 디코딩합니다. 각 `adrp` 페이지는 주소를 완성하는 `add`, 로드 또는 스토어까지 추적되고, stub과 PLT 항목을 거치는 호출은 해당 import 이름으로 표시되며, 검색, 호출 그래프, 목록, 소스 줄 명령은 같은 코드의 x86-64 빌드에서와 같은 답을 냅니다. v0.13.0부터 `c`와 `args`는 AAPCS64에 따라 AArch64 코드를 리프트하며, `callargs`, `card`, `slice`, `dump`, `diff-c`, `path`, `tree`, `imm`, `disp`, `const`, `istr`, `table`, `match`, `twins`도 이 코드를 처리합니다. `match`는 arm64 빌드의 함수를 같은 소스의 x86-64 빌드 함수와 짝짓습니다. v0.13.1부터 AArch64의 `c`는 레지스터 이름을 표시하지 않습니다. 값은 선언되고 타입이 지정되며, 쓰기 전에 읽는 레지스터가 매개변수가 되고(`x8`은 `sret`), 스택 슬롯은 접근 방식에 따라 타입이 지정되며 C++ 이름은 디맹글됩니다. [ARM64 코드 분석](https://github.com/alex09x/xref/blob/main/docs/arm64.md)을 참고하세요.
- **Free Pascal, Delphi, 디버그 이름, Windows 입력 (`xref classes`, `xref resources`).** v0.10.0부터 DWARF는 남았지만 심볼 테이블을 잃은 바이너리도 함수 이름, 함수 범위, 소스 줄을 DWARF에서 가져옵니다. Free Pascal 바이너리에서 `classes`는 VMT로부터 클래스를 필드, 프로퍼티, 가상 슬롯과 함께 나열합니다. `c`는 메서드 객체의 필드에 이름을 붙이고(`arg_0->Market->Price`), 문자열 상수를 리터럴로 읽으며, 심볼이 전혀 없을 때는 RTTI에서 메서드 이름을 가져옵니다. `resources`는 `fpc.resources`의 폼과 파일을 나열합니다. PE32+ x86-64 실행 파일과 DLL도 읽습니다. 의사 C는 부호 마스크와 절댓값 마스크를 `-x`와 `fabs(x)`로, 매직 넘버 곱셈을 `/` 또는 `%`로 읽고, x87 코드도 읽습니다. v0.11.0부터 `c`는 레코드 필드 안의 필드(`arg_0->Content.Price`)와 `as`로 변환한 객체의 필드에도 이름을 붙입니다. v0.12.0부터는 타입이 있는 포인터 필드(`arg_0->Order->Price`)를 따라가고, 필드 주소(`&arg_0->Content`)에 이름을 붙이며, 임시 변수의 타입을 각 줄에 도달하는 대입으로 정합니다. v0.13.0부터 Delphi Win64 실행 파일도 같은 방식으로 읽습니다. `classes`는 Delphi VMT를 읽고, 심볼이 없는 바이너리의 메서드 이름은 클래스 메서드 테이블에서 가져오며, 문자열 상수는 리터럴로 읽습니다. `resources`는 리소스 디렉터리와 그 안의 폼을 나열하고, `refs`는 UTF-16 텍스트를 찾으며, RTTI 주소는 `TypeInfo(Name)`으로 읽습니다. v0.13.1부터 System 유닛의 보조 함수는 코드가 수행하는 작업에 따라 이름이 붙고(`@AsClass`, `@GetMem`, `@UStrClr` 등), `as` 캐스트 결과에는 해당 클래스의 타입이 지정되며, 부동소수점 상수는 값으로 출력되고 `classes`는 가상 메서드와 공개 프로퍼티를 나열합니다. v0.13.3부터 클래스의 VMT가 선언이 정한 위치에 추상 스텁을 가지면 런타임 라이브러리가 선언한 가상 메서드에 이름이 붙고(`TThread.Execute`와 워커 클래스의 재정의), `System.ErrorAt`와 `System.Error`에 이름이 붙으며, `pxor`로 부호를 뒤집은 double은 `-x`로 읽힙니다. v0.14.0부터 `.symtab`에 있는 Free Pascal의 맹글된 심볼은 유닛, 클래스, 메서드 이름으로 읽히며(둘 다 있으면 DWARF 이름이 우선), `refs`는 텍스트나 주소의 값을 즉시값으로 가진 명령어도 찾고, `sym --data`는 전역 변수를 나열하며 의사 C는 그 주소에서 이름으로 표시하고, 함수가 반환하거나 동적 배열이 담는 객체는 DWARF에서 타입이 정해집니다. v0.14.3부터 `c --type arg_1=TSettings`로 변수의 클래스를 직접 지정할 수 있고, 매개변수를 통해 읽는 모든 오프셋이 한 클래스의 필드이면 헤더가 그 클래스를 제안합니다. v0.14.5부터 `classes`는 확장 RTTI가 필드 이름을 담은 Free Pascal 레코드와 각 타입의 전역 변수도 나열하고, 의사 C는 그런 변수의 필드를 이름으로 표시합니다. 클래스를 아는 객체의 가상 호출은 그 클래스의 메서드를 표시하며, `classes --exact`는 전체 이름을 받습니다. v0.14.6부터 `classes`는 `TList<System.LongInt>` 같은 제네릭 클래스의 인스턴스도 나열하고, 생성자가 만든 객체의 필드는 이름으로 읽힙니다. [DWARF에서 가져온 이름](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md)과 [PE32+ 입력](https://github.com/alex09x/xref/blob/main/docs/pe.md)을 참고하세요.
- **.NET 어셈블리와 Unity IL2CPP (`xref classes`, `xref c`).** v0.13.0부터 .NET 어셈블리는 메타데이터와 IL을 통해 읽습니다. 타입, 메서드, 필드는 이름으로 읽고, `refs`는 사용자 문자열과 각각을 로드하는 `ldstr`을 찾으며, `callers`와 `calls`는 호출 토큰을 통하고, `asm`은 피연산자를 해석한 IL로, `c`는 의사 C#으로 출력합니다. 어셈블리 옆의 portable PDB는 소스 줄과 로컬 이름을 추가하며, ReadyToRun 이미지의 네이티브 코드는 컴파일 원본 메서드의 이름을 가집니다. Unity IL2CPP 게임의 `GameAssembly.dll`, `GameAssembly.dylib` 또는 `libil2cpp.so`는 메서드 이름, 제네릭 인스턴스, 필드 오프셋, 문자열 리터럴을 `global-metadata.dat`에서 가져오므로 `classes --fields`는 레이아웃을 나열하고 `c`는 필드에 이름을 붙입니다. v0.13.1부터 `c`는 구조화된 C#(`if`/`else`, 반복문, `foreach`, `switch`)을 출력하고 어셈블리를 실행하지 않고도 일반적인 난독화를 해제합니다. 상수를 접고, 프록시 스텁을 호출을 전달하는 대상 메서드로 읽고, 복호화 함수를 평가하여 문자열을 복호화하며, 난독화 도구가 실행 중 암호화된 리소스에서 만드는 델리게이트 맵을 복원합니다. 난독화 도구가 자체 가상 머신으로 문자열을 복호화하면 xref는 해당 런타임을 IL 평가기에서 정적으로 실행하여 키와 문자열을 추출합니다. 난독화 도구가 이름을 바꾼 멤버에는 역할에 따라 생성한 이름(`set_Price`, `add_Changed`)을 붙이고 생성된 이름으로 표시합니다. `stats`는 어셈블리가 난독화된 것으로 보이는지와 무엇이 남아 있는지 알려줍니다. v0.13.3부터 난독화 도구만 남기는 흔적이 있을 때만 멤버 이름을 바꾸며, 어셈블리 옆의 portable PDB는 실제 이름을 유지합니다. 반복기의 상태 머신은 `yield return`으로 읽히고, 상수는 `true`, `false`와 열거형 멤버로 읽히며, 라이브러리 형식의 정적 속성은 속성으로 읽힙니다. `c --out DIR`와 `dump --out DIR`는 각 메서드를 별도 파일에 쓰며 문자열은 모든 메서드에 대해 한 번만 복호화합니다. v0.14.0부터 `members`는 이미지가 담고 있는 어셈블리를 나열합니다. .NET 단일 파일 번들의 파일과, 리졸버가 리소스에서 복호화하는 어셈블리(`AppDomain.ResourceResolve` 핸들러가 복호화하고 압축을 푸는 컨테이너 안의 것도 포함)이며, 각각 `-b APP!NAME`으로 대상으로 열립니다. 프로텍터가 암호화된 채로 두는 메서드 본문은 그 모듈 초기화자를 평가기에서 실행해 복원합니다. 초기화자가 스텁 위에 쓰든 `compileMethod` 훅에서 JIT에 넘기든 마찬가지입니다. 정적 생성자가 설정하는 복호화 키는 접히고, async 메서드의 상태 머신은 `await`로 읽힙니다. v0.14.4부터 복원한 내용(메서드 본문과 어셈블리)은 다음 명령을 위해 디스크에 보관됩니다. `members --clear-cache`는 이를 지우고, `members --out DIR`은 어셈블리를 파일로 씁니다. v0.14.5부터 `c`는 문장이 원본을 바꾸기 전에 읽은 값을 임시 변수에 보관하므로 `items[i++] = x`와 난독화된 코드도 실행 순서대로 읽힙니다. `callers`는 제네릭 타입의 인스턴스를 통한 호출을 따라가고, `classes --fields`는 enum 멤버와 상수의 값을 출력하며, enum 값 옆의 상수는 해당 멤버로 읽힙니다. v0.14.6부터 `try`, `lock`, `foreach` 안의 `return`, `break`, `continue`는 그대로 출력되고 그 문 뒤의 코드도 목록에 남습니다. 비동기 람다와 로컬 함수는 `await`로 읽히며, `callers`는 메서드가 구현하거나 재정의하는 인터페이스 또는 기본 클래스 메서드를 통한 호출도 나열합니다. 참고: [.NET 어셈블리](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **32비트 x86과 유니버설 바이너리 (`xref c`, `xref args`, `--arch`).** v0.13.0부터 PE32와 ELF32 i386 이미지를 로드합니다. 검색, 호출 그래프, 목록 명령은 32비트 코드를 디코딩하고, `c`와 `args`는 cdecl, stdcall, fastcall, thiscall 함수를 읽으며 `ret N`과 함수가 먼저 읽는 레지스터로 구분합니다. 유니버설(fat) Mach-O는 `--arch`로 선택한 슬라이스를 한 번에 하나씩 읽고, compact unwind만 있는 x86-64 Mach-O는 함수 시작점에서 함수 범위를 가져옵니다. v0.13.1부터 PE32 임포트 thunk는 독립적인 함수이며, 이를 통한 호출은 인자와 함께 임포트를 출력합니다. 참고: [32비트 x86 입력](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [유니버설 바이너리](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **에이전트용 구조화 출력 (`xref query`, `xref mcp`).** 하나의 불변 이미지에 대한 버전 지정 JSON입니다. `info`는 초기 진단(언어, 도구 체인, 내장 의존성, 바로 실행할 다음 질의)으로 시작하고, 각 답변에는 신뢰 등급(`observed`, `derived`, `inferred`)과 결정적인 근거 ID가 있으며 바이너리 내용은 신뢰할 수 없는 데이터로 표시됩니다. `--compact`는 MCP 응답을 짧게 유지합니다. v0.14.4부터 Windows x64, 32비트 x86, .NET 코드는 여기에서도 명령줄과 똑같이 읽힙니다. 이전 버전은 이를 Linux x86-64 코드로 읽었으므로, 그런 파일에 대해 받은 `c` 답변은 버리세요.
- **실행 중인 Linux 프로세스 검사(`xref live`).** 정적 분석 결과를 실행 중인 x86-64 Linux 프로세스에 연결합니다. 메모리에서 값을 찾고, 런타임 포인터를 정적 함수로 해석하고, 제한된 uprobe로 호출과 호출자를 세고, 하드웨어 워치포인트로 필드를 쓰는 명령어를 찾아내며, 스레드별로 정렬된 호출 창(`live trace`), 제한된 CPU 프로파일(`live profile`, fork된 자식 프로세스와 지정한 이름으로 시작하는 모든 프로세스도 따라갈 수 있음), 프로세스가 기다리는 위치(`live sched`: 차단된 스택과 함께 off-CPU 시간, 컨텍스트 스위치, 깨우기, 각 시스템 호출과 그 지연 시간), 호출 위치별 메모리 할당(`live alloc`: 횟수, 바이트, 끝까지 살아 있는 바이트), 익명 메모리를 보유한 호출 스택(`live heap`)을 기록합니다. 모든 결과는 적용 범위와 한계를 명시합니다. Apple Silicon macOS에서는 `live profile`이 시스템의 `sample` 도구로 프로세스를 샘플링합니다.
- **프로파일 및 오프라인 트레이스(`xref profile`, `xref symbolize`, `xref edges`).** `.xprof` 기록을 요약·주석·비교하고, 공유 라이브러리·커널·vDSO의 프레임에 이름을 붙이고, 샘플을 스레드별로 나누며, `perf.data`(`perf record -- CMD`로 시작한 프로그램과 제한된 Intel PT 디코딩 포함)와 `perf script` 텍스트를 가져오고, 저장된 스택과 관찰된 호출 간선을 선택한 실행 파일에 매핑합니다. `profile diff`는 라이브러리와 커널 함수를 이름으로 짝지으므로, 제거된 `memset`은 사라진 것으로 표시됩니다. v0.13.1부터 `profile report --windows FILE --merge-windows`는 전체 윈도 로그를 하나의 보고서로 읽고(`--by-label`은 레이블마다 보고서를 만듭니다), 스택 언와인딩은 FDE를 이진 검색하여 각 프레임의 규칙을 찾으므로 큰 바이너리도 보고서를 느리게 만들지 않습니다. v0.13.2부터 여러 이벤트를 기록한 결과의 행은 선두 이벤트 기준으로 정렬되며, `profile report --sort EVENT`는 기록된 다른 이벤트를 선두로 만듭니다. 그 열이 맨 앞에 오고 `--top`은 그 이벤트가 가장 많이 센 행을 남깁니다.

정적 브라우저 워크벤치인 **[xrefcode.com](https://xrefcode.com)**에서 스트립된 `xref` 자체를 대상으로 기록된 **원문 그대로 기록한 114개의 CLI 실행 결과**를 직접 살펴보십시오.

---

<a name="installation"></a>
## 설치

### 한 줄 설치 (Linux 및 macOS)

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

스크립트가 설치 방법을 스스로 고릅니다. 플랫폼에 맞는 릴리스 바이너리를 공개된 SHA-256으로 검증해 설치하고, 맞는 사전 빌드 바이너리가 없으면 `cargo install xref-code --locked`를 사용합니다. `XREF_VERSION=v0.14.15`으로 릴리스를 고정하고, `XREF_INSTALL_DIR`로 설치 디렉터리를 지정합니다(기본값은 쓰기 가능하면 `/usr/local/bin`, 아니면 `~/.local/bin`). 원하면 먼저 [스크립트를 읽어 보세요](https://xrefcode.com/install.sh).

### Windows (x86-64 & ARM64)

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

설치 프로그램은 기본적으로 `%LOCALAPPDATA%\Programs\xref`를 사용하고 사용자 PATH에 추가합니다. `XREF_VERSION`로 릴리스를 선택하고 `XREF_INSTALL_DIR`로 디렉터리를 바꿀 수 있습니다. Windows [ZIP](https://github.com/alex09x/xref/releases/latest)과 체크섬은 최신 릴리스 페이지에 있습니다.

### Homebrew (Linux 및 macOS)

[`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) 탭에서 사전 빌드된 `xref` 바이너리를 직접 설치합니다 (Cargo 컴파일 불필요):

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

### 사전 빌드 릴리스 압축 파일

`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`용 Unix `.tar.gz`와 Windows `.zip`에는 `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff`가 들어 있습니다. 두 GNU 대상에는 `glibc >= 2.34`가 필요하고 musl은 이전 Linux를 지원하며 macOS Intel, Linux ARM64, musl, Windows 아카이브는 v0.14.0부터 제공됩니다.

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.15/xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.15/xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.15-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

### Cargo 및 `crates.io` (Linux, macOS 및 Windows)

[`crates.io`에 `xref-code`](https://crates.io/crates/xref-code)로 등록되어 있어 `xref` CLI 바이너리를 설치할 수 있습니다 (Edition 2024의 `let` 체인 지원을 위해 `rustc 1.88+` 필요; 사전 빌드된 바이너리는 [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)을 통해서도 설치 가능):

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.15 --locked
```

---

<a name="quick-start"></a>
## 빠른 시작

각 명령에 `-b <BINARY>`를 전달하거나 셸 세션에 `XREF_BIN=/path/to/binary`를 설정하세요. 주소는 `0x` 16진수 또는 10진수의 정적 이미지 VA이며, Mach-O RVA 기준은 `__TEXT.vmaddr`입니다. v0.13.0부터 전역 옵션 `--arch x86_64|arm64|arm64e`(또는 `XREF_ARCH`)로 유니버설 Mach-O의 슬라이스를 선택합니다. 기본적으로 xref는 호스트 슬라이스를 읽고, 없으면 읽을 수 있는 유일한 슬라이스를 읽으며, `stats`는 모든 슬라이스를 나열합니다. 참고: [유니버설 바이너리](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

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

## AI 에이전트와 함께 사용하기 (MCP)

`xref mcp`는 바이너리 하나에 대한 읽기 전용 stdio MCP 서버를 실행하고 `xref_query` 도구를 제공합니다. `tools/call` 인수에서는 쿼리를 `request`로 감싸므로 `{"request":{"operation":"info"}}`로 시작하세요. 명령줄에서는 감싸지 않고 씁니다: `xref query '{"operation":"info"}'`.

Claude Code:

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

Codex: `~/.codex/config.toml` 또는 Codex 홈 디렉터리의 `config.toml`에 추가하세요:

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

Cursor: 프로젝트의 `.cursor/mcp.json` 또는 전역 `~/.cursor/mcp.json`에 추가하세요:

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

[MCP CLI 참조](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md)와 [구조화된 쿼리 문서](https://github.com/alex09x/xref/blob/main/docs/mcp.md)를 참조하세요.

---

<a name="live-analysis-linux-x86-64"></a>
## 라이브 프로세스 분석 (Linux x86-64)

v0.3.0부터 `xref live`는 실행 중인 Linux x86-64 프로세스를 검증된 실행 파일의 정적 분석과 연결합니다. `-b`로 동일한 ELF를 전달하면, xref는 주소를 변환하기 전에 `/proc/<pid>/exe`(GNU build-id 또는 SHA-256)와 대조하여 검증합니다.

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

- `maps`, `resolve`, `memscan`은 `/proc/<pid>/maps` 및 `/proc/<pid>/mem`만 읽습니다(대상 프로세스에 대한 ptrace 접근 권한이 필요하며, 프로세스는 일시 중지되지 않습니다).
- `probe` 및 `watch`는 대상에서 perf 이벤트를 열며 특권 perf 접근 권한(root 또는 `CAP_PERFMON`)이 필요합니다. 이벤트 적중 시마다 대상 프로세스에 트랩(trap)이 발생하므로, 부하가 높은 프로세스에서는 관찰 주기를 짧게 유지하십시오.
- `trace`는 격리된 `tracefs` uprobe 인스턴스를 사용하며 쓰기 가능한 tracefs(보통 root)가 필요합니다. 윈도우는 지정한 중지 주소나 반환에서 닫히고, 윈도우 수, 이벤트 수, 시간의 명시적 한도에서 멈춥니다. `profile`은 perf 이벤트로 샘플링하며, 커널 정책이 요청한 이벤트를 허용하지 않으면 조용히 바꾸지 않고 오류를 반환합니다. `heap`은 커널 트레이스포인트로 메모리 시스템 호출 (`mmap`, `munmap`, `mremap`, `brk`)을 추적하고 각 호출에서 사용자 스택을 풀어냅니다. `malloc`은 후킹하지 않습니다. xref가 관찰하는 동안 매핑된 메모리만 귀속되며, 나중의 `malloc`이 재사용하는 아레나 메모리는 처음 확장한 스택에 집계됩니다.
- `profile --follow-children`은 샘플링 중인 프로세스가 fork한 프로세스도 샘플링합니다(`fork`, `setsid`, 두 번째 `fork`로 시작한 데몬 포함). `--comm NAME`과 `--argv-match TEXT`는 그 이름이나 명령줄로 시작하는 같은 실행 파일의 모든 프로세스를 추가하며, 각 프로세스는 자체 주소 배치를 가집니다.
- `sched`는 컨텍스트 스위치와 `raw_syscalls` 트레이스포인트를 기록합니다. 스레드가 차단된 스택별 off-CPU 시간(`libc.so.6:poll` 같은 라이브러리 호출 포함), 자발적 스위치와 선점 스위치, 초당 깨우기 횟수, 호출별 지연 시간 히스토그램입니다. `alloc`은 할당자의 `malloc`, `calloc`, `realloc`, `free`에 uprobe를 걸고 할당마다 스택을 풀어 냅니다. 스레드의 가장 바깥쪽 할당자 호출만 셉니다. 둘 다 `profile report`와 `profile diff`용 `.xprof` 기록을 씁니다.
- `stat`은 샘플링 없이 이벤트를 셉니다. `perf stat`처럼 스레드와 이벤트마다 perf 카운터 하나를 씁니다. `--pid`는 각 스레드를 그 스레드가 만드는 스레드와 함께 세고, `--tid`는 그 스레드만 셉니다. JSON에는 각 카운터의 활성 시간과 실행 시간이 남고, `xref stat diff`는 두 빌드의 실행을 각 쪽의 편차와 함께 비교하므로 A/B 게이트에 쓸 수 있습니다.
- `profile`에 `--event`를 반복해 주면 한 세션에서 최대 네 개의 이벤트를 스레드마다 별도의 샘플러로 기록하고, 보고서는 이벤트마다 열을 두며 천 사이클당 캐시 미스와 사이클당 명령 수를 보여 줍니다. `profile report --by callsite --of FUNCTION`은 `memcpy` 같은 뜨거운 리프 함수를 그 안으로 들어온 호출별로 나누고, 각 호출에 DWARF의 인라인 체인과 상수 인자를 붙입니다. 행은 처음 기록된 이벤트 기준으로 정렬되며, `profile report --sort instructions`는 다른 이벤트 기준으로 정렬하고 그 열이 맨 앞에 옵니다.
- `profile report --of FUNCTION`은 DWARF의 인라인 프레임까지 세어 한 함수를 지나는 샘플을 읽습니다. `--by line`은 그 함수 자신의 줄과 각 줄에 인라인된 제네릭 인스턴스를, `--by caller`는 그 함수를 호출한 프레임(`memcmp` 같은 라이브러리 함수도 포함)을, `--by caller-path --depth N`은 그 위의 체인을 보여 줍니다. `--exclude PATTERN`은 측정 대상 경로가 실행하지 않는 패스를 빼고 그 비율을 알려 줍니다. `profile diff --other`는 두 빌드의 함수를 심볼 이름으로 짝짓고, `--windows-before`/`--windows-after`는 블록 높이처럼 두 실행이 모두 지나간 로그 창을 기준으로 두 실행을 비교합니다. 이벤트가 여러 개이면 `--json`이 각 행에 이벤트마다의 카운트를 담습니다. `live alloc`은 Rust 프로그램에 링크된 mimalloc이나 jemalloc도 그 자체의 진입점으로 추적합니다.
- macOS(Apple Silicon)에서 `live profile`은 프로세스에 `/usr/bin/sample`을 실행하고 바이너리의 `LC_UUID`를 확인합니다. arm64 Mach-O는 심볼과 함수 시작 주소만 읽으므로 `profile report`와 `profile diff`는 동작하지만 `annotate`는 동작하지 않습니다.
- 분석 결과는 관찰된 사실과 추론을 명확히 구분합니다: 0 카운트는 명시된 시간 구간 및 스레드만을 대상으로 하며, 보고된 쓰기 명령어는 명시적 신뢰도를 가진 후보이며, 누락된 이벤트나 지연 연결된 스레드가 있는 경우 카운트는 하한값이 됩니다.

단계별 기록 세션 (메모리 검색 → 정적 함수 → 호출 횟수 → 필드 기록 명령어 → 버퍼 재할당 이동): **[라이브 분석 단계별 가이드 (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. 규약 및 제약 사항: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md); MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## 실행 기록 예제

아래의 모든 출력은 `xref.stripped`(`1,962,608` 바이트, 심볼 `0`개, `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`)를 대상으로 캡처된 편집되지 않은 전체 실행 결과이며, CI에서 `docs/recorded-data.js`와 한 줄 한 줄 정확히 일치하는지 검증되었습니다 (줄 끝 후행 공백 제외).

### 1. 필드 오프셋 힌트가 포함된 구조화 타입 의사 C (`xref c --fields`)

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

### 2. 프로시저 간 구조체 레이아웃 복원 (`xref layout --callees`)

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

### 3. 역방향 프로그램 슬라이싱 (`xref slice`)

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

### 4. 빌드 간 함수 재배치 및 정규화된 의사 C diff (`xref diff-c`)

아래에 들여쓰기된 `  ...` 줄은 diff 헝크 외부에서 변경되지 않은 정규화된 코드 줄을 표시하기 위해 `xref diff-c`가 직접 출력한 내용입니다:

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
## 명령어 레퍼런스

[고급 옵션](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md)에서 스택 변위 검색과 점프 레이블을 유지하는 출력 모드를 설명합니다.

[구조화 쿼리와 로컬 MCP](https://github.com/alex09x/xref/blob/main/docs/mcp.md)를 통해 동일한 분석 코어에 프로그램으로 접근할 수 있습니다.

[범위가 제한된 조사](https://github.com/alex09x/xref/blob/main/docs/investigations.md)는 문자열, 참조, 호출, 인수 근거와 명시적으로 선택한 슬라이스를 연결하며 후보와 제한 정보를 유지합니다.

[필드 출처 조사](https://github.com/alex09x/xref/blob/main/docs/field-origin.md)는 진입 레지스터 기준 주소와 로드된 값을 구분하고 메모리 접근 및 호출 대상의 명령 근거를 제공합니다.

### 인벤토리, 심볼 및 상호 참조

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

### 구조체 레이아웃, 변위 및 호출 그래프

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

### 디스어셈블리, 의사 C, 슬라이싱, 크레이트 내보내기 및 diff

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

### Rust 소스 위치 및 열거형 점프 테이블

```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### 오류 기원, 출처와 타입 지정 데이터
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

### serde 형태, 오류 enum, 복사본, 빌드 간 변경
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

### 프로파일 및 오프라인 트레이스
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
## 아키텍처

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
## 벤치마크 성능

스트립된 `xref.stripped`(`1.96 MB`, `1,974`개 함수, `0`개 심볼)를 분석할 때 `AMD Ryzen 9 9950X`(16코어 / 32스레드, Linux 6.8 `x86_64`, 웜 OS 페이지 캐시) 환경에서 `xref 0.0.5`(`stderr`)가 보고한 단일 실행 CLI 경과 시간:

| 작업 | 명령어 | ELF 로드 | 총 소요 시간 |
|---|---|---:|---:|
| 바이너리 인벤토리 (`1,974`개 함수, `588`개 패닉 위치) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| 전체 바이너리 문자열 및 포인터 상호 참조 스캔 | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| 내장 패닉 위치 기반 Rust 모듈 매핑 | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| 프로시저 간 구조체 레이아웃 복원 (1홉 피호출 함수) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| 역방향 프로그램 슬라이스 + 필드 오프셋 힌트 | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| 빌드 간 함수 매칭 및 정규화된 의사 C diff | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## 적용 범위 및 한계

- **지원 호스트:** 정적 명령은 x86-64와 ARM64의 Linux, macOS, Windows에서 작동합니다. `live ...` 및 프로필 기록은 Linux 또는 macOS에서만 제공되며 Windows CLI에는 없습니다.

- **지원 입력:** `x86-64` ELF 바이너리와 공유 객체(`ET_EXEC`, `ET_DYN`). v0.2.0부터 DWARF unwind 정보가 있는 thin little-endian x86-64 Mach-O 실행 파일, dylib, bundle도 지원합니다. [Mach-O 입력](https://github.com/alex09x/xref/blob/main/docs/macho.md)을 참조하세요. 배포된 v0.1.0은 ELF만 지원합니다. v0.7.0부터 thin arm64 Mach-O는 프로파일 용도로 읽습니다(심볼과 `LC_FUNCTION_STARTS`, macOS의 `live profile`, `profile report`, `profile diff`용). v0.9.0부터 little-endian aarch64 ELF와 thin arm64 Mach-O 바이너리의 코드는 `func`, `sym`, `refs`, `callers`, `calls`, `asm`, `src`, `where`, `files`, `stats`, `deps`, `data`를 위해 디코딩됩니다. [ARM64 코드 분석](https://github.com/alex09x/xref/blob/main/docs/arm64.md)을 참고하세요. v0.10.0부터 PE32+ x86-64 실행 파일과 DLL도 읽으며, 함수는 `.pdata`에서, 그리고 임포트, 베이스 재배치, 익스포트를 읽습니다. v0.12.0부터는 코드를 Microsoft x64 호출 규약으로 읽습니다. [PE32+ 입력](https://github.com/alex09x/xref/blob/main/docs/pe.md)을 참고하세요. v0.13.0부터 PE32와 ELF32 i386 이미지, .NET 어셈블리, `global-metadata.dat`가 있는 Unity IL2CPP 바이너리, 유니버설(fat) Mach-O 바이너리(`--arch`로 선택한 슬라이스를 한 번에 하나씩), compact unwind만 있는 x86-64 Mach-O 바이너리도 읽습니다. 참고: [32비트 x86 입력](https://github.com/alex09x/xref/blob/main/docs/i386.md), [.NET 어셈블리](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). i386에서 `card`, `callargs` 및 코드를 리프트하는 다른 명령은 여전히 x86-64만 읽으며, 난독화 도구가 가상화한 .NET 메서드는 키나 문자열을 계산할 때 실행하지만 C#으로 다시 리프트하지는 않습니다. Mach-O i386, 32비트 ARM, big-endian 입력은 지원하지 않습니다.
- **함수 경계 탐색:** 정확한 함수 범위는 `.eh_frame` 언와인드 테이블에서 가져옵니다(`x86-64`에서는 `strip --strip-all` 이후에도 `rustc`, `clang`, `gcc`가 기본적으로 생성함). 언와인드 항목이 없는 경우 갭/호출 대상 스팬 대체 기능이 작동합니다. `.eh_frame`까지 제거된 바이너리(`strip -R .eh_frame`)는 휴리스틱 스팬 경계에 의존합니다.
- **라이브 분석:** Linux x86-64 전용이며 세션당 대상 실행 파일은 하나입니다. 공유 라이브러리 내부의 쓰기 명령어와 호출자는 정적 함수나 기록된 값 없이 대상 실행 파일 외부로 보고됩니다. `probe`, `watch`, `trace`는 perf 또는 tracefs에 대한 권한 있는 접근이 필요하며 관찰 대상 프로세스에 트랩을 추가합니다. `profile`을 권한 없이 실행할 수 있는지는 커널의 `perf_event_paranoid` 정책, 대상에 대한 ptrace 접근, 선택한 이벤트에 따라 달라집니다. `--trigger-probe` 모드에는 시스템 전체 perf 접근과 쓰기 가능한 tracefs가 필요합니다. 예외는 `live profile`로, `sample`을 통해 Apple Silicon macOS에서도 실행됩니다(초 단위 타이머 샘플, 프레임 포인터 스택, 프레임별 카운트). `--follow-children`, `--comm`, `--argv-match`는 같은 실행 파일의 프로세스만 추가합니다. `sched`와 `alloc`은 특권 perf 또는 tracefs 접근이 필요합니다. `alloc`은 할당자 호출마다 스레드를 두 번 멈추고, `malloc`과 `free`를 내보내는 할당자, 또는 프로그램에 링크된 mimalloc이나 jemalloc을 심볼로 찾아 볼 수 있습니다.
- **직렬화된 필드 검색:** 쓰기 함수 순위는 명령어 근거에 기반한 휴리스틱이며, 함수가 특정 객체를 다룬다는 증명이 아닙니다. 전체 이미지 스캔에는 한도가 있으며(함수 262,144개, 코드 128 MiB, 엣지 및 30초 예산), 한도에 도달하면 커버리지에 보고합니다.
- **오류 기원:** `origin`은 태그 값, 너비, 레이아웃의 일치 정도에 따라 후보 지점과 가드 조건을 나열하며 실행을 증명하지는 않습니다. 전달된 태그는 최대 `--arg-depth` 호출과 64개 함수까지 추적합니다. 16바이트 또는 32바이트 벡터 로드로 이동한 레코드 필드는 해당 로드에 표시되며 더 추적하지 않습니다.
- **serde 형태, 복사본, 실행:** `schema`는 serde의 derive 매크로가 쓰는 것만 인식하며(직접 작성한 `Deserialize`는 이런 흔적을 남기지 않습니다), 와이어 이름과 각 필드의 읽기 코드가 받는 값의 종류를 출력하고(newtype은 Rust 이름이 아니라 감싼 값을 보여 줍니다), 각 필드 이름을 키로 정확히 한 번 쓰는 함수를 직렬화기로 간주합니다. `route`는 태그 인코딩이나 arm 수로 점프 테이블을 enum에 연결합니다. 심볼이 제거된 바이너리에는 `match`가 다루는 enum의 이름이 남아 있지 않기 때문입니다. `twins` 점수와 related 행은 휴리스틱이며 복사본이라는 증거가 아닙니다. `run`은 시스템 호출, x87, MMX, AVX, `fs`/`gs` 접근 없이 단일 스레드를 실행합니다. 동적 로더가 썼을 값은 케이스가 제공하지 않는 한 실행을 멈춥니다. 짧은 키로 이름이 바뀐 unit 또는 newtype 변형에는 visitor가 없고, 바이너리에 그 Rust 이름이 남지 않습니다.
- **간접 호출:** `path --via-vtables`는 구체적인 타입을 알지 못하므로 호출의 슬롯 오프셋에 저장된 모든 vtable 메서드를 피호출 후보로 취급하고 해당 간선을 후보로 표시합니다. `disp --who-serializes`와 `variant --names-from`은 코드 근처의 리터럴에서 키와 이름을 읽으므로 실행 중에 만들어진 키는 찾지 못합니다.
- **출처:** `deps`는 바이너리에 내장된 내용만 보고합니다. `cargo-auditable` 없이 빌드한 Rust 바이너리에는 매니페스트가 없으며 문자열에서 크레이트를 추측하지 않습니다. 버전은 기록된 문자열이며 레지스트리나 보안 권고 데이터베이스와 대조하지 않습니다.
- **정적 의사 C 및 오프셋 추론:** 매개변수 서명(`arg_*`), 추론된 포인터/정수 타입(`const void *`, `usize`, `unk64` 등) 및 `--fields` 오프셋 힌트(`->f_<off>`)는 DWARF 소스 타입이 아니라 기계어 명령어 사용 패턴을 기반으로 보수적으로 정적 재구성한 것입니다. 모델링되지 않은 SIMD/시스템 명령어는 자동으로 무시되지 않고 명시적인 `/* 0xaddr: ... */` 어셈블리 주석으로 인라인 보존됩니다. 중요한 불변 조건은 항상 `xref asm`으로 교차 확인하십시오.

---

<a name="development--testing"></a>
## 개발 및 테스트

기여 방법은 [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md)을 참조하세요.

문제나 잘못된 결과는 [GitHub issue](https://github.com/alex09x/xref/issues/new/choose)로 보고해 주세요. v0.13.2부터 `xref --version`은 이 주소와 issue에 필요한 내용을 출력합니다. 버전 줄(`xref -V`는 이 줄만 출력합니다), 운영체제, 전체 출력이 포함된 정확한 명령, 대신 기대했던 결과, 그리고 문제를 재현하는 바이너리나 단계입니다. 비공개 바이너리는 첨부하지 말고 설명해 주세요.

테스트를 실행할 때 `PATH`에 `rustc`가 있어야 합니다. 엔드투엔드 테스트 스위트는 `tests/fixtures/sample.rs`를 임시 ELF 픽스처로 컴파일하고 이에 대해 CLI 하위 명령어를 검증합니다.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

---

<a name="citation"></a>
## 인용

아래 항목은 가장 최근에 아카이빙된 스냅샷(`v0.14.14`)입니다.

```bibtex
@software{panasenko_2026_25738609,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.14},
  doi          = {10.5281/zenodo.25738609},
  url          = {https://doi.org/10.5281/zenodo.25738609}
}
```

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.14). Zenodo. https://doi.org/10.5281/zenodo.25738609 ([concept DOI: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## 라이선스

저작권 © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

다음 중 하나의 라이선스에 따라 이중 라이선스가 적용됩니다:
- **Apache License, Version 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) 또는 http://www.apache.org/licenses/LICENSE-2.0)
- **MIT License** ([`LICENSE-MIT`](../LICENSE-MIT) 또는 http://opensource.org/licenses/MIT)

선택에 따라 사용할 수 있습니다.
