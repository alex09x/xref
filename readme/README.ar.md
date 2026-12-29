<!-- translation-source: 189ef84346a4e8bee048308e49402da1048d677f -->

> [!NOTE]
> هذه ترجمة للتوثيق الإنجليزي الأصلي لـ [الإيداع 189ef84](https://github.com/alex09x/xref/blob/189ef84346a4e8bee048308e49402da1048d677f/README.md). النسخة القياسية والأحدث متاحة دائمًا بـ [اللغة الإنجليزية](https://github.com/alex09x/xref/blob/main/README.md).

<div dir="rtl">

<div align="center" dir="ltr">

[English](https://github.com/alex09x/xref/blob/main/README.md) | [Русский](https://github.com/alex09x/xref/blob/main/readme/README.ru.md) | [简体中文](https://github.com/alex09x/xref/blob/main/readme/README.zh-CN.md) | [Español](https://github.com/alex09x/xref/blob/main/readme/README.es.md) | [Português (Brasil)](https://github.com/alex09x/xref/blob/main/readme/README.pt-BR.md) | [日本語](https://github.com/alex09x/xref/blob/main/readme/README.ja.md) | [Deutsch](https://github.com/alex09x/xref/blob/main/readme/README.de.md) | [Français](https://github.com/alex09x/xref/blob/main/readme/README.fr.md) | [한국어](https://github.com/alex09x/xref/blob/main/readme/README.ko.md) | **[العربية](https://github.com/alex09x/xref/blob/main/readme/README.ar.md)**

<br/>

<img src="../docs/logo-banner.svg" alt="XRef (xref)" width="732"/>

<br/><br/>

**أداة فائقة السرعة للهندسة العكسية لملفات ELF وMach-O وPE الثنائية (x86-64 وarm64 وi386)، وتجميعات .NET وألعاب Unity IL2CPP.**

اعثر على المراجع المتقاطعة، واستعد تخطيط البنى، وقطّع البرامج، واقرأ شبه كود C المهيكل. يمكنك استخدام أدلة التحليل الساكن نفسها لفحص العمليات الجارية على Linux x86-64.

تحليل ثنائي بدون فهرسة مسبقة (zero-index) بلغة Rust الآمنة تمامًا (`#![forbid(unsafe_code)]`). تُستخرج حدود الدوال مباشرة من جداول تتبع المكدس `.eh_frame` (مع دعم بديل للنطاقات)، وتُفكك الاستعلامات عبر الملف الثنائي بالكامل عبر جميع أنوية المعالج في أجزاء من الثانية — حتى على ملفات Rust الثنائية المجردة تمامًا من الرموز (stripped) حيث تكون جداول الرموز فارغة.

<br/>

[**بيئة العمل التفاعلية (xrefcode.com)**](https://xrefcode.com) · بواسطة [Alexander Panasenko](https://prod.codes/about/)

<br/>

[![GitHub release](https://img.shields.io/github/v/release/alex09x/xref?color=e8c57a&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/releases)
[![Crates.io](https://img.shields.io/crates/v/xref-code?color=e8c57a&label=crates.io&labelColor=1a1d24&style=flat-square)](https://crates.io/crates/xref-code)
[![DOI](https://img.shields.io/badge/DOI-10.5281%2Fzenodo.23878789-7ef0b3?labelColor=1a1d24&style=flat-square)](https://doi.org/10.5281/zenodo.23878789)
[![CI](https://img.shields.io/github/actions/workflow/status/alex09x/xref/ci.yml?branch=main&color=2ea043&labelColor=1a1d24&style=flat-square)](https://github.com/alex09x/xref/actions)
[![License](https://img.shields.io/badge/license-MIT_%2F_Apache--2.0-e8c57a?labelColor=1a1d24&style=flat-square)](../LICENSE-MIT)
[![Rust](https://img.shields.io/badge/rust-edition_2024-dea584?labelColor=1a1d24&style=flat-square)](../Cargo.toml)
[![Safety](https://img.shields.io/badge/unsafe-forbidden-2ea043?labelColor=1a1d24&style=flat-square)](../Cargo.toml)

<br/>

[**لماذا**](#why) · [**التثبيت**](#installation) · [**البدء السريع**](#quick-start) · [**أمثلة مسجلة**](#recorded-examples) · [**دليل الأوامر**](#command-reference) · [**البنية المعمارية**](#architecture) · [**الأداء**](#recorded-performance) · [**القيود والمدى**](#scope--limitations) · [**الاقتباس**](#citation)

</div>

---

<a name="why"></a>
## لماذا

تفترض حزم الهندسة العكسية التقليدية وجود محلل تفاعلي واحد مستعد للانتظار لدقائق لاستيراد قاعدة بيانات البرنامج بالكامل قبل طرح السؤال الأول. وتزداد الأمور تعقيدًا مع ملفات Rust الثنائية المجردة من الرموز (stripped): فالرموز مفقودة، والسلاسل النصية عبارة عن شرائح `(ptr, len)` غير منتهية بقيمة صفرية في تجمعات `.rodata`، كما أن حالات الذعر الناتجة عن فحص الحدود (bounds-check panics) تفتت الحلقات التكرارية إلى مسارات باردة تحيل مخرجات أدوات فك الترجمة البسيطة إلى فوضى غير مقروءة من تعليمات `goto`.

تم بناء **XRef** (`xref`) للتحقيق التكراري السريع من قبل مهندسي الهندسة العكسية ووكلاء الذكاء الاصطناعي المستقلين على حد سواء:

- **بلا فهرس مسبق، وبلا تخزين مؤقت قديم.** تقوم أوامر التحليل بتعيين صورة ELF في الذاكرة، واستخراج نطاقات الدوال الدقيقة من سجلات `.eh_frame` (مع دعم تلقائي بديل لحدود النطاقات)، وفحص الدوال بالتوازي عبر `rayon`. الاستثناء هو `xref field`: إذ يحتفظ بفهرس اختياري على القرص مرتبط بمحتوى ملف الإدخال والملف التنفيذي لـ xref، وقد يعيد تشغيل تقرير محفوظ أو يستعلم من field daemon يعمل في الخلفية، وكلاهما مرتبط بالمسار القانوني للملف وبياناته الوصفية (الجهاز، وinode، والحجم، وزمنَي التعديل والتغيير). وأي تغيير يؤدي إلى إعادة بنائهما أو تجاوزهما.
- **شبه كود C أصلي ومُهيكل ومُحدد الأنواع (`xref c`).** يرفع كود آلة x86-64 مباشرة إلى كود C مقروء دون أدوات خارجية — مستعيدًا تواقيع المعاملات غير القابلة للتغيير `arg_0..arg_5`، وشبكات مدى حياة SSA (`ptr_*` و `v_*` و `slot_*`)، ومصفوفات مفهرسة بنمط SIB، وعمليات توسيع `128-بت` أحادية المعامل `mul`/`imul`/`div`/`idiv`، وسلاسل الحمل والاستعارة متعددة الدقة `adc`/`sbb`، وعمليات مدمجة لاكتشاف فيض العمليات الحسابية ذات الإشارة، وتراكيب التحكم المهيكلة `if`/`else`/`while`/`do-while`/`switch`. ويستعيد أيضًا عمليات الفاصلة العائمة القياسية SSE/AVX (معاملات `f32`/`f64` وقيم الإرجاع ونتائج الاستدعاء)، والاستدعاءات غير المباشرة عبر جداول vtable ثابتة مع شرط الفرع الذي يختار كل وجهة. ويتعرّف أيضًا على كود المكتبات: دالة مستدعاة لجلب مدخل `HashMap` أو حسابه، واستدعاء chrono `timestamp_millis` مضمّن يحمل اسمًا يتضمن مدخلاته. بدءًا من v0.14.8، تُظهر الاستدعاءات الوسائط التي بقيت في سجل أو الموجودة على المكدس، وقيم `double` التي تستقبلها وتعيدها مؤشرات الدوال والاستيرادات.
- **استعادة مخصصة لملفات Rust الثنائية المجردة.** يتعرف على دوال بيئة تشغيل Rust المجردة (`rust_panic_bounds_check` و `rust_slice_index_fail` و `rust_capacity_overflow`)، ويستخرج نصوص `&str` الدقيقة كشرائح `(ptr, len)`، ويربط واصفات `core::panic::Location` (`الملف:السطر:العمود`) بمسارات الحزم البرمجية الأصلية، ويحل فروع جداول القفز لـ `Display`.
- **التجزيء والمقارنة عبر البناءات (`xref slice` و `xref match` و `xref diff-c`).** يعزل التعليمات المتوازنة وحراس التحكم المؤديين إلى استدعاء محدد أو عنوان تعليمة IP، ويعيد تحديد مواقع الدوال المجردة المنقولة بين البناءات المختلفة، ويقارن كود C المعياري المجرد من عناوين الذاكرة الست عشرية المتغيرة. بدءًا من v0.14.7، تتبع الشريحة القيم عبر الحلقات: فهي تتضمن ما تتركه دورة للدورة التالية، وكل `return` أو `break` أو `goto` يحدد ما إذا كان الهدف سيُنفَّذ.
- **البحث عن الحقول المُسلسلة (`xref field`).** يربط سلاسل المفاتيح المُسلسلة بإزاحات حقول البُنى مع تعليمات شاهدة، ويرتّب الدوال المرشحة التي تكتب هذه الحقول، مع إمكانية الاقتصار على الدوال التي تكتب عبر مؤشر مُعاد أو مؤشر وسيط أو مؤشر محمّل (`--writer-root`). النتائج مرشحات مع أدلتها، وليست إثباتًا لنوع المصدر.
- **مصادر الأخطاء والوسائط الثابتة (`xref origin`، `xref callargs`).** يبدأ `origin` من رسالة خطأ ويسرد الكود الذي يبنيها: عمليات تخزين وسم enum المطابقة في القيمة والعرض والتخطيط، والتحويلات من الداخل إلى الخارج، والاستدعاءات التي تمرر الوسم إلى التخزين، والشروط الحارسة لكل موضع. يتتبع الوسم الممرر عبر النسخ التي تحفظها الدالة المستدعاة، والتخزين المؤقت على المكدس، وكائنات المكدس، ومؤشرات الإطار، وخانات وسائط المكدس، والنسخ إلى السجلات، والحلقات التي تقرأ السجلات لاحقًا بالقيمة. يسرد `callargs` كل استدعاء يمرر ثابتًا، مجمّعًا حسب الدالة المستدعاة. المواضع مرشحة ومرفقة بأدلتها.
- **المصدر والبيانات محددة الأنواع (`xref deps`، `xref data`).** يقرأ بيان الاعتماديات الذي يضمنه [`cargo-auditable`](https://github.com/rust-secure-code/cargo-auditable) في ملفات Rust الثنائية (`.dep-v0`) وقائمة وحدات Go (`.go.buildinfo`)، مع سلاسل المترجم والرابط وBuild-ID؛ ويقرأ `data` قيمًا محددة الأنواع (`u8`..`u64`، و`f32`/`f64`، وبايتات، وسلاسل) عند عنوان افتراضي.
- **الثوابت وترتيب الاستدعاءات وقابلية الوصول (`xref const`، `xref calls --order`، `xref path`).** يبحث `const` عن قيمة بدلًا من عنوانها: نسخ محاذاة من عدد عشري أو صحيح أو سلسلة بايتات في البيانات مع تعليمات تحميل كل منها، وقيم فورية ذات البتات نفسها، والأجزاء التي يقارن بها الكود سلسلة بايتات. يختزل `calls --order` الدالة الكبيرة إلى استدعاءاتها داخل الحلقات والشروط المحيطة بها. يتحقق `path --to-any` من الوجهات التي تصل إليها الدالة من بين عدة وجهات؛ ويضيف `--via-vtables` استدعاءات `dyn` كحواف مرشحة إلى كل طريقة في vtable عند ذلك الموضع ويضع عليها علامة؛ وعند عدم وجود مسار يذكر الاستدعاءات غير المباشرة التي تعذر تتبعها. بدءًا من v0.14.1، يقرأ `--via-vtables` شيفرة arm64 أيضًا، حيث يكون استدعاء `dyn` هو `ldr xN, [xM, #off]` يليه `blr xN`. بدءًا من v0.14.5، يبيّن `refs ADDR` هل تقرأ كل نتيجة العنوان أم تكتب فيه أم تأخذه، ويجد المتغيرات العامة التي تسمّيها الشيفرة المربوطة بعنوان ثابت عبر معاملات مطلقة. بدءًا من v0.14.6، تُعد القفزة المشروطة إلى دالة أخرى استدعاءً في `calls` و`path` و`c`، ويُقرأ الشرط بعد `bt` أو `tzcnt` أو `cmpxchg` مع `lock` بما اختبرته تلك التعليمة.
- **متغيرات enum ومفاتيح التسلسل (`xref variant`، `xref disp --who-serializes`، `xref layout`).** يسرد `variant` كل فرع في جدول القفز مع استدعاءاته وقيمه الحرفية، ويمكنه تسمية الفروع من جدول موزّع آخر (`--names-from`)؛ ويذكر `disp --who-serializes` المفتاح الذي يُسلسل تحته حقل البنية؛ ويسرد `layout` الثوابت التي يُقارن بها كل حقل.
- **صيغ serde على السلك وتعدادات الأخطاء (`xref schema`، `xref errors`، `xref route`).** يقرأ `schema` ما تتركه وحدات الماكرو derive في serde داخل الملف الثنائي ويطبع شكل كل نوع: الحقول بترتيب التصريح، والحقول التي يجوز لمدخل قصير أن يحذفها والتي يتجاوزها المُسلسِل، ومتغيرات enum مع فهارسها وطريقة وسمها، وما يحمله متغير newtype؛ ويقارن `--diff` بين بنائين. ويسرد `errors` انطلاقًا من إحدى رسائل enum الأخطاء جميع متغيراته مع قالب رسالة كل منها، ويطابق بين صفوف بنائين. وينتقل `route` من اسم المتغير على السلك إلى أنواع enum التي تحتويه، وجداول القفز التي توزّع عليها، ومعالجات فرعه. بدءًا من v0.14.1، يحصل enum الذي أُعيدت تسمية متغيراته إلى مفاتيح قصيرة على قائمة مفاتيحه من `match` الذي تستدعي فروعه visitor متغيراته، فيظهر كل مفتاح بجانب متغير Rust الذي يبنيه. بدءًا من v0.14.2، يعطي الملف الثنائي الذي بناه rustc أقدم (1.88 وما قبله) قوائم متغيراته وأسماء حقوله أيضًا. بدءًا من v0.14.4، يعرض `schema` أيضًا ما يحمله كل حقل: عرض العدد، أو `option`، أو قائمة أو خريطة أو صفًّا مع عناصره، أو النوع الذي يُقرأ هناك. وفي ملف ثنائي بناه rustc 1.101 يقرأ ترتيب الحقول من `Debug` المشتق للنوع.
- **النسخ والتنفيذ والتغييرات بين البناءات (`xref twins`، `xref run`، `xref changes`).** يسرد `twins` النسخ الأحادية الشكل الأخرى لدالة في الملف الثنائي نفسه، مع درجة تعتمد على ما تشترك فيه من مواقع panic والسلاسل النصية وتدفق التحكم والدوال المستدعاة. وينفّذ `run` دالة واحدة في مفسّر x86-64 بسجلات وذاكرة وبدائل للواردات محددة، ويطبع ما تعيده أو سبب توقفها؛ ولا يُنفَّذ الملف الثنائي المُدخل نفسه أبدًا. ويقرأ `changes` بناءين ويرتب الفروق: أشكال serde، وجداول الأخطاء، والدوال التي تغيرت ثوابتها أو تدفق التحكم فيها، والدوال الموجودة في بناء واحد فقط.
- **شيفرة ARM64 (`xref refs`, `xref asm`, `xref c`, `xref match`).** اعتبارًا من v0.9.0 تُفكّ أيضًا شيفرة ملفات aarch64 ELF وarm64 Mach-O: تُتتبّع كل صفحة `adrp` حتى تعليمة `add` أو التحميل أو التخزين التي تُكمل العنوان، وتُسمّى الاستدعاءات عبر stubs ومدخلات PLT بأسماء استيراداتها، وتعطي أوامر البحث ومخطط الاستدعاءات والسرد وأسطر المصدر الإجابات نفسها التي تعطيها على بناء x86-64 للشيفرة نفسها. ابتداءً من v0.13.0، يرفع `c` و`args` شيفرة AArch64 وفق AAPCS64، وتعمل عليها أيضًا `callargs` و`card` و`slice` و`dump` و`diff-c` و`path` و`tree` و`imm` و`disp` و`const` و`istr` و`table` و`match` و`twins`؛ ويطابق `match` دوال بناء arm64 مع دوال بناء x86-64 من المصدر نفسه. ابتداءً من v0.13.1، لا يعرض `c` على AArch64 أسماء السجلات: تُعلن القيم وتُحدَّد أنواعها، وتكون السجلات المقروءة قبل الكتابة إليها معاملات الدالة (`x8` بوصفه `sret`)، وتُحدَّد أنواع مواضع المكدّس بحسب الوصول إليها، وتُفكّ زخرفة أسماء C++. راجع [تحليل شيفرة ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md).
- **Free Pascal, Delphi وأسماء التنقيح ومدخلات Windows (`xref classes`, `xref resources`).** بدءًا من v0.10.0، يأخذ الملف الثنائي الذي احتفظ بـ DWARF وفقد جدول الرموز أسماء دواله ونطاقاتها وأسطر المصدر من DWARF. في ملف Free Pascal الثنائي، يسرد `classes` الأصناف من جداول VMT الخاصة بها مع حقولها وخصائصها وخاناتها الافتراضية؛ ويسمّي `c` حقول كائن الدالة العضو (`arg_0->Market->Price`)، ويقرأ ثوابت السلاسل النصية كقيم حرفية، وعندما لا يحوي الملف أي رموز يأخذ أسماء الدوال العضو من RTTI؛ ويسرد `resources` النماذج والملفات في `fpc.resources`. وتُقرأ أيضًا الملفات التنفيذية ومكتبات DLL بصيغة PE32+ x86-64. وتقرأ الشيفرة الزائفة C أقنعة الإشارة والقيمة المطلقة على أنها `-x` و`fabs(x)`، والضرب في رقم سحري على أنه `/` أو `%`، وكذلك شيفرة x87. وابتداءً من v0.11.0 يسمّي `c` أيضًا الحقول داخل حقل من نوع record (`arg_0->Content.Price`) وحقول الكائن المحوَّل بـ `as`. وابتداءً من v0.12.0 يتتبّع أيضًا حقول المؤشرات المحدَّدة النوع (`arg_0->Order->Price`)، ويسمّي عناوين الحقول (`&arg_0->Content`)، ويحدّد نوع المتغيّر المؤقت بحسب الإسناد الذي يصل إلى كل سطر. ابتداءً من v0.13.0، تُقرأ ملفات Delphi Win64 التنفيذية بالطريقة نفسها: يقرأ `classes` جداول VMT الخاصة بـ Delphi، وتُسمّى دوال الملف الخالي من الرموز من جداول دوال الأصناف، وتُقرأ ثوابت السلاسل كقيم حرفية، ويسرد `resources` دليل الموارد والنماذج فيه، ويجد `refs` نص UTF-16، ويُقرأ عنوان RTTI على هيئة `TypeInfo(Name)`. ابتداءً من v0.13.1، تُسمّى دوال المساعدة في وحدة System بحسب ما تفعله شيفرتها (`@AsClass` و`@GetMem` و`@UStrClr` وغيرها)، ويُحدَّد نوع نتيجة التحويل بـ `as` بحسب صنفها، وتُطبع ثوابت الفاصلة العائمة كقيم، ويسرد `classes` الدوال الافتراضية والخصائص المنشورة. ابتداءً من v0.13.3، تُسمّى الدوال الافتراضية التي تعلنها مكتبة وقت التشغيل عندما يحمل جدول VMT للصنف الدالة المجرّدة البديلة حيث يضعها الإعلان (`TThread.Execute` وإعادة تعريفها في صنف عامل)، ويُسمّى `System.ErrorAt` و`System.Error`، ويُقرأ العدد double الذي يعكس `pxor` إشارته بوصفه `-x`. بدءًا من v0.14.0، تُقرأ رموز Free Pascal المشوّهة في `.symtab` بوصفها أسماء وحدات وأصناف ودوال (وتتقدّم أسماء DWARF حيث يوجد الاثنان)، ويجد `refs` أيضًا التعليمات التي تحمل قيمة نص أو عنوان بوصفها قيمة فورية، ويسرد `sym --data` المتغيرات العامة ويسمّيها الشيفرة الزائفة عند عناوينها، ويُحدَّد من DWARF نوع الكائن الذي تُرجعه دالة أو تحمله مصفوفة ديناميكية. بدءًا من v0.14.3، يحدد `c --type arg_1=TSettings` صنف المتغير يدويًا، ويقترح الترويس صنفًا عندما تكون كل الإزاحات المقروءة عبر معامل حقولًا فيه. بدءًا من v0.14.5، يسرد `classes` أيضًا سجلات Free Pascal التي تسمّي RTTI الموسّعة حقولها، مع المتغيرات العامة من كل نوع، ويسمّي الكود الزائف حقول هذه المتغيرات؛ والاستدعاء الافتراضي على كائن معروف الصنف يسمّي دالة ذلك الصنف؛ ويأخذ `classes --exact` الاسم كاملًا. بدءًا من v0.14.6، يسرد `classes` مثيلات الأصناف العامة مثل `TList<System.LongInt>`، وتُقرأ حقول الكائن الذي ينشئه المُنشئ بأسمائها. انظر [الأسماء من DWARF](https://github.com/alex09x/xref/blob/main/docs/dwarf-names.md) و[مدخلات PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md).
- **تجميعات .NET وUnity IL2CPP (`xref classes`, `xref c`).** ابتداءً من v0.13.0، تُقرأ تجميعة .NET عبر بياناتها الوصفية وIL: الأنواع والدوال والحقول بالاسم، و`refs` على سلاسل المستخدم وتعليمة `ldstr` التي تحمّل كل منها، و`callers` و`calls` عبر رموز الاستدعاء، و`asm` كـ IL بعد حل المعاملات، و`c` كشيفرة C# زائفة. يضيف ملف PDB محمول بجوار التجميعة أسطر المصدر والأسماء المحلية، وتُسمّى الشيفرة الأصلية لصورة ReadyToRun بأسماء الدوال التي جُمّعت منها. يستمد `GameAssembly.dll` أو `GameAssembly.dylib` أو `libil2cpp.so` للعبة Unity IL2CPP أسماء الدوال والنسخ العامة وإزاحات الحقول والقيم النصية الحرفية من `global-metadata.dat`، ولذلك يسرد `classes --fields` تخطيطات الحقول ويسمّيها `c`. ابتداءً من v0.13.1، يطبع `c` شيفرة C# منظمة (`if`/`else` والحلقات و`foreach` و`switch`)، ويزيل أشكال التعمية الشائعة دون تشغيل التجميعة: يطوي الثوابت، ويقرأ stubs الوكيلة بوصفها الدوال التي تحيل إليها، ويفك تشفير السلاسل بتقييم دالة فك التشفير، ويستعيد خرائط التفويض التي يبنيها المعمّي أثناء التشغيل من مورد مشفّر. عندما يفك المعمّي تشفير سلاسله عبر آلته الافتراضية الخاصة، ينفّذ xref بيئة التشغيل تلك بصورة ثابتة في مقيّم IL لاستخراج المفاتيح والسلاسل. وتحصل الأعضاء التي أعاد المعمّي تسميتها على أسماء مولّدة وفق أدوارها (`set_Price`, `add_Changed`) وتُعلّم بأنها مولّدة؛ ويبيّن `stats` متى تبدو التجميعة معمّاة وما الذي تبقّى. ابتداءً من v0.13.3، لا يُعاد تسمية الأعضاء إلا بعلامة لا يتركها سوى أداة التمويه، ويحتفظ ملف PDB المحمول بجوار التجميعة بالأسماء الحقيقية؛ وتُقرأ آلة حالات المُكرِّر بوصفها `yield return`؛ وتُقرأ الثوابت بوصفها `true` و`false` وأعضاء التعدادات؛ وتُقرأ الخاصية الساكنة لنوع من مكتبة بوصفها خاصية؛ ويكتب `c --out DIR` و`dump --out DIR` كل دالة في ملف خاص بها مع فك تشفير السلاسل مرة واحدة للجميع. بدءًا من v0.14.0، يسرد `members` التجميعات التي تحملها الصورة: ملفات حزمة .NET أحادية الملف، والتجميعات التي يفك المُحلِّل تشفيرها من الموارد، ومنها حاوية يفك معالج `AppDomain.ResourceResolve` تشفيرها ويفك ضغطها؛ وتُفتح كل منها هدفًا بـ `-b APP!NAME`. وتُستعاد أجسام الدوال التي يبقيها الحامي مشفّرة بتشغيل مُهيّئ الوحدة الخاص به في المُقيِّم، سواء كتبها فوق بدائلها أو سلّمها إلى JIT من خطّاف `compileMethod`؛ وتُطوى مفاتيح فك التشفير التي يضبطها مُنشئ ساكن؛ وتُقرأ آلة الحالة لدالة async بوصفها `await`. بدءًا من v0.14.4، يُحفظ ما استُعيد (أجسام الدوال والتجميعات) على القرص للأمر التالي، ويحذفه `members --clear-cache`، ويكتب `members --out DIR` التجميعات في ملفات. بدءًا من v0.14.5، يحفظ `c` في متغير مؤقت القيمة التي قُرئت قبل أن تغيّر تعليمةٌ مصدرَها، فتُقرأ `items[i++] = x` والشيفرة المموّهة بترتيب تنفيذها؛ ويتبع `callers` الاستدعاءات عبر نسخة من نوع عام؛ ويطبع `classes --fields` قيم أعضاء enum والثوابت؛ والثابت المجاور لقيمة من نوع enum يُقرأ باسم عضوه. بدءًا من v0.14.6، تُطبع `return` و`break` و`continue` داخل `try` أو `lock` أو `foreach` كما هي، وتبقى الشيفرة التي تلي الجملة في القائمة؛ وتُقرأ دوال lambda غير المتزامنة والدوال المحلية بصيغة `await`؛ ويسرد `callers` أيضًا الاستدعاءات عبر دالة الواجهة أو الصنف الأساس التي تنفّذها الدالة أو تعيد تعريفها. راجع [تجميعات .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md) / [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md).
- **معمارية x86 ذات 32 بت والملفات الثنائية الشاملة (`xref c`, `xref args`, `--arch`).** ابتداءً من v0.13.0 تُحمّل صور PE32 وELF32 i386: تفك أوامر البحث ومخطط الاستدعاءات والسرد شيفرة 32 بت، ويقرأ `c` و`args` دوال cdecl وstdcall وfastcall وthiscall ويميزان بينها حسب `ret N` والسجلات التي تقرؤها الدالة أولًا. يُقرأ ملف Mach-O شامل (fat) بشريحة واحدة في كل مرة، تُختار بواسطة `--arch`، ويأخذ ملف Mach-O بمعمارية x86-64 الذي يحوي compact unwind فقط نطاقات دواله من بدايات الدوال. ابتداءً من v0.13.1، تكون وصلة الاستيراد thunk في PE32 دالة مستقلة، ويطبع الاستدعاء عبرها الاستيراد مع معاملاته. راجع [مدخلات x86 ذات 32 بت](https://github.com/alex09x/xref/blob/main/docs/i386.md) / [الملفات الثنائية الشاملة](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).
- **مخرجات مهيكلة للوكلاء (`xref query`، `xref mcp`).** صيغة JSON ذات إصدارات لصورة واحدة غير قابلة للتغيير: يبدأ `info` بتقييم أولي (اللغة، وسلاسل الأدوات، والاعتماديات المضمنة، والاستعلامات التالية الجاهزة للتشغيل)، وتحمل كل إجابة مستوى ثقة (`observed`، `derived`، `inferred`) ومعرّف دليل حتميًا، ويُعلّم محتوى الملف الثنائي كبيانات غير موثوقة. يجعل `--compact` ردود MCP قصيرة. بدءًا من v0.14.4، تُقرأ شيفرة Windows x64 وx86 ذات 32 بت و.NET هنا كما تُقرأ في سطر الأوامر. كانت الإصدارات السابقة تقرؤها كشيفرة Linux x86-64: تجاهل إجابات `c` التي أعطتها عن مثل هذه الملفات.
- **فحص عمليات لينكس قيد التشغيل (`xref live`).** يربط العرض الثابت بعملية Linux x86-64 قيد التشغيل: يعثر على القيم في ذاكرتها، ويحوّل مؤشرات وقت التشغيل إلى دوال ثابتة، ويعدّ الاستدعاءات والمستدعين باستخدام uprobes محدودة، ويحدد التعليمة التي تكتب حقلًا باستخدام نقاط المراقبة العتادية، ويسجّل نوافذ استدعاء مرتبة لكل خيط (`live trace`)، وملفات تعريف CPU محدودة (`live profile`، الذي يمكنه أيضًا تتبّع العمليات الفرعية المنشأة بـ fork وكل عملية تبدأ باسم معيّن)، وأماكن انتظار العملية (`live sched`: الوقت خارج المعالج مع المكدّسات التي توقفت فيها، وتبديلات السياق، ومرات الإيقاظ، وكل استدعاء نظام مع زمن استجابته)، وعمليات حجز الذاكرة حسب موضع الاستدعاء (`live alloc`: العدد والبايتات والبايتات التي ما زالت محجوزة في النهاية)، ومكدّسات الاستدعاء التي تحتفظ بالذاكرة المجهولة (`live heap`) — وتذكر كل نتيجة تغطيتها وحدودها. على macOS بمعالجات Apple Silicon، يأخذ `live profile` عيّنات من العملية عبر أداة النظام `sample`.
- **ملفات التعريف والتتبعات دون اتصال (`xref profile`، `xref symbolize`، `xref edges`).** يلخّص تسجيلات `.xprof` ويعلّق عليها ويقارن بينها، ويسمّي الإطارات في المكتبات المشتركة والنواة وvDSO، ويقسّم العيّنات حسب الخيط، ويستورد `perf.data` (بما في ذلك البرامج التي بدأها `perf record -- CMD` وفك ترميز Intel PT المحدود) ونص `perf script`، ويربط المكدّسات المحفوظة وحواف الاستدعاء المرصودة بالملف التنفيذي المحدد. يقرن `profile diff` دوال المكتبات والنواة بالاسم، لذلك يظهر `memset` المحذوف على أنه اختفى. ابتداءً من v0.13.1، يقرأ `profile report --windows FILE --merge-windows` سجل النوافذ كله كتقرير واحد (يعطي `--by-label` تقريرًا لكل تسمية)، ويجد فك المكدّس قواعد كل إطار بالبحث الثنائي في FDEs، فلا يعود الملف الثنائي الكبير يبطئ التقرير. ابتداءً من v0.13.2، تُرتَّب صفوف تسجيل عدة أحداث حسب الحدث القائد، ويجعل `profile report --sort EVENT` حدثًا مسجّلًا آخر هو القائد: يأتي عموده أولًا ويُبقي `--top` الصفوف التي يعدّها ذلك الحدث أكثر.

استكشف **114 تشغيلًا مسجلاً بالكامل دون تعديل** لأوامر CLI على ملف `xref` المجرد نفسه في بيئة العمل الثابتة للمتصفح عبر **[xrefcode.com](https://xrefcode.com)**.

---

<a name="installation"></a>
## التثبيت

### بسطر واحد (لينكس و macOS)

<div dir="ltr">

```bash
curl -fsSL https://xrefcode.com/install.sh | sh
```

</div>

يختار السكربت طريقة التثبيت بنفسه: الملف الثنائي المنشور لمنصتك بعد التحقق من قيمة SHA-256 المنشورة، أو `cargo install xref-code --locked` عندما لا يتوفر ملف ثنائي مناسب. يثبّت `XREF_VERSION=v0.14.17` إصدارًا محددًا، ويحدد `XREF_INSTALL_DIR` مجلد التثبيت (افتراضيًا `/usr/local/bin` إن كان قابلًا للكتابة، وإلا `~/.local/bin`). ويمكنك [قراءة السكربت](https://xrefcode.com/install.sh) أولًا إن أردت.

### Windows (x86-64 & ARM64)

<div dir="ltr">

```powershell
irm https://xrefcode.com/install.ps1 | iex
```

</div>

يستخدم المثبت `%LOCALAPPDATA%\Programs\xref` افتراضيًا ويضيفه إلى PATH الخاص بالمستخدم. يحدد `XREF_VERSION` الإصدار ويغير `XREF_INSTALL_DIR` المجلد. يتوفر [ZIP](https://github.com/alex09x/xref/releases/latest) الخاص بـ Windows ومجاميع التحقق في صفحة أحدث إصدار.

### عبر Homebrew (لينكس و macOS)

يثبت الملف الثنائي المترجم مسبقًا لـ `xref` مباشرة من مستودع [`alex09x/homebrew-apps`](https://github.com/alex09x/homebrew-apps) (دون البناء من المصدر باستخدام Cargo):

<div dir="ltr">

```bash
brew tap alex09x/apps
brew trust alex09x/apps   # Homebrew 7 and later trust a third-party tap first
brew install xref
xref --version
```

</div>

### الأرشيفات المترجمة مسبقًا للإصدارات

تحتوي أرشيفات Unix بصيغة `.tar.gz` وWindows بصيغة `.zip` للمنصات `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` على `xref`/`xref.exe`, `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `CITATION.cff`؛ يتطلب هدفا GNU الإصدار `glibc >= 2.34`، ويدعم musl إصدارات Linux الأقدم، وتتوفر أرشيفات macOS Intel وLinux ARM64 وmusl وWindows بدءًا من v0.14.0.

<div dir="ltr">

```bash
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.17/xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz
curl -fsSLO https://github.com/alex09x/xref/releases/download/v0.14.17/xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz.sha256
sha256sum -c xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf xref-v0.14.17-x86_64-unknown-linux-gnu.tar.gz
./xref --version
```

</div>

### عبر Cargo و `crates.io` (لينكس و macOS و Windows)

منشور على [`crates.io` باسم `xref-code`](https://crates.io/crates/xref-code)، ويثبت ملف CLI الثنائي `xref` (يتطلب `rustc 1.88+` لدعم سلاسل `let` في إصدار 2024؛ كما تعمل الثنائيات المترجمة مسبقًا عبر [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall)):

<div dir="ltr">

```bash
cargo install xref-code --locked
# or prebuilt via cargo-binstall:
cargo binstall xref-code -y
# or directly from the pinned release tag:
cargo install --git https://github.com/alex09x/xref --tag v0.14.17 --locked
```

</div>

---

<a name="quick-start"></a>
## البدء السريع

مرر `-b <BINARY>` مع كل أمر أو اضبط `XREF_BIN=/path/to/binary` لكل جلسة. العناوين هي VA ثابتة للصورة بصيغة `0x` الست عشرية أو العشرية؛ قاعدة RVA لملفات Mach-O هي `__TEXT.vmaddr`. ابتداءً من v0.13.0، يختار الخيار العام `--arch x86_64|arm64|arm64e` (أو `XREF_ARCH`) شريحة ملف Mach-O شامل؛ يقرأ xref افتراضيًا شريحة الجهاز المضيف، وإلا الشريحة الوحيدة القابلة للقراءة، ويسرد `stats` كل الشرائح. راجع [الملفات الثنائية الشاملة](https://github.com/alex09x/xref/blob/main/docs/macho.md#universal-binaries).

<div dir="ltr">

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

</div>

---

## الاستخدام مع وكلاء الذكاء الاصطناعي (MCP)

يشغل `xref mcp` خادم MCP للقراءة فقط عبر stdio لملف ثنائي واحد، ويوفر أداة `xref_query`. في وسيطات `tools/call` يوضع الاستعلام داخل `request`، لذا ابدأ بـ `{"request":{"operation":"info"}}`. أما في سطر الأوامر فيُكتب الاستعلام من دون هذا الغلاف: `xref query '{"operation":"info"}'`.

Claude Code:

<div dir="ltr">

```bash
claude mcp add xref -- xref -b /path/to/binary mcp
```

</div>

Codex: أضف ما يلي إلى `~/.codex/config.toml` أو إلى `config.toml` في مجلد Codex الرئيسي:

<div dir="ltr">

```toml
[mcp_servers.xref]
command = "xref"
args = ["-b", "/path/to/binary", "mcp"]
```

</div>

Cursor: أضف ما يلي إلى `.cursor/mcp.json` في المشروع أو إلى `~/.cursor/mcp.json` العام:

<div dir="ltr">

```json
{
  "mcpServers": {
    "xref": { "command": "xref", "args": ["-b", "/path/to/binary", "mcp"] }
  }
}
```

</div>

راجع [مرجع MCP CLI](https://github.com/alex09x/xref/blob/main/docs/cli/mcp.md) و[وثائق الاستعلامات المنظمة](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="live-analysis-linux-x86-64"></a>
## التحليل المباشر (Linux x86-64)

بدءاً من الإصدار v0.3.0، يربط `xref live` عملية جارية على Linux x86-64 بالتحليل الاستاتيكي لملفها التنفيذي الموثق. مرر نفس ملف ELF عبر الخيار `-b`؛ حيث يتحقق منه xref بمطابقته مع `/proc/<pid>/exe` (بمعرف البناء GNU build-id أو ترميز SHA-256) قبل ترجمة أي عنوان.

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

- العمليات `maps` و `resolve` و `memscan` تقرأ فقط من `/proc/<pid>/maps` و `/proc/<pid>/mem` (يتطلب ذلك صلاحية ptrace للعملية المستهدفة؛ دون إيقاف العملية).
- العمليات `probe` و `watch` تفتح أحداث perf على الهدف وتتطلب وصولاً مميزاً لأحداث perf (صلاحية root أو `CAP_PERFMON`). يمثل كل اصطدام مصيدة (trap) داخل العملية المستهدفة، لذا احرص على إبقاء نوافذ المراقبة قصيرة في العمليات كثيفة النشاط.
- يستخدم `trace` نسخة معزولة من uprobes في `tracefs` ويتطلب tracefs قابلًا للكتابة (عادةً صلاحية root)؛ تُغلق نوافذه عند عنوان التوقف أو الرجوع المحدد وتتوقف عند حدود صريحة لعدد النوافذ والأحداث والوقت. أما `profile` فيأخذ العينات عبر أحداث perf ويفشل عندما لا تسمح سياسة النواة بالأحداث المطلوبة بدلًا من استبدالها بصمت. يتتبع `heap` استدعاءات نظام الذاكرة (`mmap`، `munmap`، `mremap`، `brk`) عبر نقاط تتبع النواة ويفك مكدس المستخدم عند كل منها؛ ولا يعترض `malloc`. لا تُنسب إلا الذاكرة التي عُيّنت أثناء مراقبة xref، وتُحسب ذاكرة الحلبة التي يعيد `malloc` لاحق استخدامها للمكدس الذي وسّعها أولًا.
- يأخذ `profile --follow-children` أيضًا عيّنات من العمليات التي تنشئها العملية المرصودة بـ fork (بما في ذلك خدمة خلفية تبدأ بـ `fork` ثم `setsid` ثم `fork` ثانٍ)؛ ويضيف `--comm NAME` و`--argv-match TEXT` كل عملية من الملف التنفيذي نفسه تبدأ بهذا الاسم أو سطر الأوامر، ولكل منها تخطيط عناوينها الخاص.
- يسجّل `sched` تبديلات السياق ونقاط التتبع `raw_syscalls`: الوقت خارج المعالج حسب المكدّس الذي توقف فيه الخيط (بما في ذلك استدعاء المكتبة، مثل `libc.so.6:poll`)، والتبديلات الطوعية والقسرية، ومرات الإيقاظ في الثانية، ومدرّجات زمن الاستجابة لكل استدعاء. ويضع `alloc` نقاط uprobe على `malloc` و`calloc` و`realloc` و`free` الخاصة بالمُخصِّص ويفك مكدّس كل حجز؛ ولا يُحتسب إلا الاستدعاء الخارجي للمُخصِّص في كل خيط. ويكتب كلاهما تسجيلات `.xprof` لـ `profile report` و`profile diff`.
- يعدّ `stat` الأحداث دون أخذ عينات، بعدّاد perf واحد لكل خيط وحدث كما يفعل `perf stat`: يعدّ `--pid` كل خيط مع الخيوط التي ينشئها، ويعدّ `--tid` الخيط وحده. ويحفظ JSON الخاص به زمن التفعيل وزمن التشغيل لكل عدّاد، ويقارن `xref stat diff` تشغيلات نسختين مع تشتت كل جانب، لبوابة A/B.
- يأخذ `profile` مع تكرار `--event` عيّنات حتى أربعة أحداث في جلسة واحدة، لكل حدث جامع عيّنات خاص به لكل خيط، وتعطي التقارير عمودًا لكل حدث مع إخفاقات الذاكرة المؤقتة لكل ألف دورة والتعليمات لكل دورة. ويوزّع `profile report --by callsite --of FUNCTION` دالة طرفية ساخنة مثل `memcpy` على الاستدعاءات التي دخلتها، ولكل استدعاء سلسلة الدوال المضمّنة عنده من DWARF والوسائط الثابتة التي استُدعي بها. تُرتَّب الصفوف حسب أول حدث مسجّل؛ ويرتّبها `profile report --sort instructions` حسب حدث آخر يأتي عموده عندئذ أولًا.
- يقرأ `profile report --of FUNCTION` العيّنات المارّة بدالة واحدة، مع احتساب الإطارات المضمّنة من DWARF: يعطي `--by line` أسطرها هي مع النسخة العامة المضمّنة في كل سطر، ويعطي `--by caller` الإطار الذي استدعاها (ودالة مكتبة مثل `memcmp` أيضًا)، ويعطي `--by caller-path --depth N` السلاسل فوقها. ويستبعد `--exclude PATTERN` مرورًا لا ينفّذه المسار المقيس ويذكر حصّته. ويقرن `profile diff --other` دوال بنيتين بأسماء الرموز، ويقارن `--windows-before`/`--windows-after` تشغيلين على نوافذ السجل التي يغطيها كلاهما، مثل ارتفاعات الكتل. ومع عدة أحداث يعطي `--json` في كل صف عدّادات كل حدث. ويتتبّع `live alloc` أيضًا mimalloc أو jemalloc المربوطين في برنامج Rust عبر نقاط الدخول الخاصة بهما.
- على macOS (Apple Silicon)، يشغّل `live profile` الأداة `/usr/bin/sample` على العملية ويتحقق من `LC_UUID` للملف الثنائي؛ ولا يُقرأ من Mach-O الخاص بـ arm64 إلا رموزه وبدايات دواله، لذلك يعمل `profile report` و`profile diff` ولا يعمل `annotate`.
- تفصل النتائج بوضوح بين الملاحظة والاستنتاج: الإحصاء الصفري يغطي فقط النافذة الزمنية والخيوط المحددة، وتعليمة الكتابة المكتشفة هي مرشح بدرجة ثقة صريحة، وتجعل الأحداث المفقودة أو الخيوط المرتبطة متأخراً الإحصاءات حداً أدنى موثوقاً.

جلسة مسجلة خطوة بخطوة (البحث في الذاكرة ← الدالة الاستاتيكية ← إحصاءات الاستدعاء ← تعليمة كتابة الحقل ← انتقال المخزن المؤقت): **[دليل التحليل المباشر المسجل (Live Analysis walkthrough)](https://xrefcode.com/live-walkthrough)**. العقد والقيود: [docs/live.md](https://github.com/alex09x/xref/blob/main/docs/live.md)؛ بروتوكول MCP: [docs/mcp.md](https://github.com/alex09x/xref/blob/main/docs/mcp.md).

---

<a name="recorded-examples"></a>
## أمثلة مسجلة

جميع المخرجات أدناه عبارة عن تشغيلات حقيقية كاملة وغير معدلة سُجلت من `xref.stripped` (`1,962,608` بايت، و `0` رموز، و `sha256:3f3ba3b311f3eca8e26a929285d4fc9ffef4e4b6e8fc015105766180a2a6869d`) وتم التحقق منها في CI لتطابق `docs/recorded-data.js` سطرًا بسطر (باستثناء المسافات البيضاء في نهايات الأسطر).

### 1. شبه كود C مهيكل ومحدد الأنواع مع تلميحات إزاحة الحقول (`xref c --fields`)

<div dir="ltr">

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

</div>

### 2. استعادة تخطيط البنى عبر الإجراءات (`xref layout --callees`)

<div dir="ltr">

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

</div>

### 3. تجزيء البرامج العكسي (`xref slice`)

<div dir="ltr">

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

</div>

### 4. نقل العناوين عبر البناءات وفروقات كود C المعياري (`xref diff-c`)

السطور المزاحة بمسافة `  ...` أدناه صادرة مباشرة من أمر `xref diff-c` لتمييز الأسطر المعيارية غير المتغيرة خارج مقطع الفروقات:

<div dir="ltr">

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

</div>

---

<a name="command-reference"></a>
## دليل الأوامر

تشرح [الخيارات المتقدمة](https://github.com/alex09x/xref/blob/main/docs/advanced-options.md) البحث عن إزاحات المكدس ووضع الإخراج الذي يحتفظ بتسميات القفز.

تتيح [الاستعلامات المهيكلة وMCP المحلي](https://github.com/alex09x/xref/blob/main/docs/mcp.md) الوصول البرمجي إلى نواة التحليل نفسها.

تربط [التحقيقات المحدودة](https://github.com/alex09x/xref/blob/main/docs/investigations.md) السلاسل والمراجع والاستدعاءات وأدلة الوسائط والشريحة المختارة صراحةً، مع الحفاظ على البدائل والحدود.

تميّز [تحقيقات أصل الحقول](https://github.com/alex09x/xref/blob/main/docs/field-origin.md) بين العناوين النسبية إلى سجل الدخول والقيم المحمّلة، وتحتفظ بأدلة تعليمات الذاكرة والدوال المستدعاة.

### الجرد والرموز والمراجع المتقاطعة

<div dir="ltr">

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

</div>

### تخطيط البنى والإزاحات ومخططات الاستدعاء

<div dir="ltr">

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

</div>

### التفكيك، وشبه كود C، والتجزيء، وتصدير الحزم، والمقارنة

<div dir="ltr">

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

</div>

### مواقع مصادر Rust وجداول قفز التعدادات (Enums)

<div dir="ltr">

```text
xref -b BIN src 0x9a8a0                              # core::panic::Location (file:line:col) descriptors in function
xref -b BIN where src/image.rs --line 46             # stripped functions referencing a Rust file (and line)
xref -b BIN files src/                               # distinct Rust source files recovered from panic descriptors
xref -b BIN error "invalid"                          # jump-table discriminant whose Display arm names text
xref -b BIN variant 0xc7fc0 1 2                      # inverse of error: texts referenced by jump-table arms
xref -b BIN variant 0xc7fc0 --names-from 0xc8a00     # every arm, named from another dispatcher's table
xref -b BIN arm 0xc8010                              # jump-table indices whose arm contains an address
```

### مصادر الأخطاء والمصدر والبيانات محددة الأنواع
```text
xref -b BIN origin "number out of range"            # tag stores, conversions, passed tags, guards & record readers
xref -b BIN deps --filter tokio --json               # embedded cargo-auditable / Go manifest, toolchains, Build-ID
xref -b BIN data 0x492c0b --as str                   # typed values at a VA (u8..u64, i8..i64, f32, f64, bytes, str)
xref -b BIN table 0x1da3e0 --stride 0x20             # fixed-size records / vtables with their relocated pointers
xref -b BIN const --f64 1e9                          # a constant by value (--f32, --u64, --u32, --bytes)
```

</div>

### أشكال serde وتعدادات الأخطاء والنسخ والتغييرات بين البناءات

<div dir="ltr">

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

</div>

### ملفات التعريف والتتبعات دون اتصال

<div dir="ltr">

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

</div>

---

<a name="architecture"></a>
## البنية المعمارية

<div dir="ltr">

```mermaid
flowchart LR
    ELF["ELF / Mach-O / PE Image\nx86-64, arm64, i386\n(load maps, unwind, linkage)"] --> Span["Span & Runtime Discovery\n(.eh_frame FDEs + fallback,\npanic Location & helper map)"]
    Span --> Decode["Parallel Decode (rayon)\niced-x86 & AArch64 streams\n& jump-table recovery"]
    Decode --> Xref["Direct Xref & Layout Queries\nrefs / disp / layout / find /\ncallers / args / match"]
    Decode --> CFG["CFG & Region Structurer\nnatural loops, cold noreturn\ninlining & skip-flag guards"]
    CFG --> SSA["SSA Webs & Lifting\n128-bit widening ALU, carry/borrow,\nbidirectional types & SIB arrays"]
    SSA --> Emit["C Emitter, Slicer & Differ\nxref c / slice / dump / diff-c"]
```

</div>

---

<a name="recorded-performance"></a>
## الأداء المسجل

أوقات التنفيذ الفعلية لأوامر CLI كما سجلتها أداة `xref 0.0.5` (عبر `stderr`) على معالج `AMD Ryzen 9 9950X` (بـ 16 نواة / 32 خيط معالجة، على Linux 6.8 `x86_64`، مع ذاكرة تخزين مؤقت دافئة لصفحات نظام التشغيل) أثناء تحليل الملف الثنائي المجرد `xref.stripped` بحجم (`1.96 MB`، و `1,974` دالة، و `0` رموز):

| العملية | الأمر | تحميل ELF | الوقت الإجمالي |
|---|---|---:|---:|
| جرد الملف الثنائي (`1,974` دالة، `588` موقع ذعر) | `xref -b xref.stripped stats` | `0.84 ms` | **`2.2 ms`** |
| مسح المراجع المتقاطعة للنصوص والمؤشرات عبر كامل الملف الثنائي | `xref -b xref.stripped refs "goto L_"` | `0.80 ms` | **`3.9 ms`** |
| مطابقة وحدات Rust من مواقع الذعر المضمنة | `xref -b xref.stripped where src/loops.rs` | `0.79 ms` | **`3.4 ms`** |
| استعادة تخطيط البنى عبر الإجراءات (دوال من المستوى الأول) | `xref -b xref.stripped layout 0xa2270 --reg rsi --callees` | `0.81 ms` | **`2.6 ms`** |
| تجزيء البرنامج العكسي + تلميحات إزاحة الحقول | `xref -b xref.stripped slice 0xc7d60 --to fn_160bb0 --fields` | `0.81 ms` | **`5.1 ms`** |
| مطابقة الدوال عبر البناءات ومقارنة كود C المعياري | `xref -b xref.stripped diff-c --other xref-v0.0.2.stripped 0xc7d60` | `0.86 ms` | **`13.4 ms`** |

---

<a name="scope--limitations"></a>
## النطاق والقيود

- **الأنظمة المضيفة المدعومة:** تعمل الأوامر الثابتة على Linux وmacOS وWindows بمعماريتي x86-64 وARM64. يتوفر `live ...` وتسجيل ملفات التعريف على Linux أو macOS فقط، ولا يظهران في واجهة Windows.

- **المدخلات المدعومة:** ملفات ELF الثنائية والمكتبات المشتركة `x86-64` (`ET_EXEC` و `ET_DYN`). يدعم الإصدار v0.2.0 وما بعده أيضًا ملفات Mach-O التنفيذية وdylib وbundle من نوع thin little-endian x86-64 مع DWARF unwind؛ راجع [مدخلات Mach-O](https://github.com/alex09x/xref/blob/main/docs/macho.md). الإصدار المنشور v0.1.0 يدعم ELF فقط. اعتبارًا من v0.7.0، يُقرأ Mach-O رفيع لـ arm64 لملفات التعريف (الرموز و`LC_FUNCTION_STARTS`، من أجل `live profile` على macOS و`profile report` و`profile diff`). اعتبارًا من v0.9.0، تُفكّ شيفرة ملفات aarch64 ELF ذات ترتيب little-endian وملفات Mach-O الرفيعة لـ arm64 من أجل `func` و`sym` و`refs` و`callers` و`calls` و`asm` و`src` و`where` و`files` و`stats` و`deps` و`data`؛ راجع [تحليل شيفرة ARM64](https://github.com/alex09x/xref/blob/main/docs/arm64.md). بدءًا من v0.10.0 تُقرأ ملفات PE32+ x86-64 التنفيذية ومكتبات DLL، مع الدوال من `.pdata` والاستيرادات وإعادة التوطين الأساسية والتصديرات؛ وابتداءً من v0.12.0 تُقرأ شيفرتها باصطلاح استدعاء Microsoft x64. انظر [مدخلات PE32+](https://github.com/alex09x/xref/blob/main/docs/pe.md). ابتداءً من v0.13.0 تُقرأ أيضًا صور PE32 وELF32 i386، وتجميعات .NET، وملفات Unity IL2CPP الثنائية مع `global-metadata.dat`، وملفات Mach-O الشاملة (fat) (شريحة واحدة في كل مرة يختارها `--arch`)، وملفات Mach-O بمعمارية x86-64 التي تحوي compact unwind فقط. راجع [مدخلات x86 ذات 32 بت](https://github.com/alex09x/xref/blob/main/docs/i386.md), [تجميعات .NET](https://github.com/alex09x/xref/blob/main/docs/dotnet.md), [Unity IL2CPP](https://github.com/alex09x/xref/blob/main/docs/il2cpp.md). في i386، لا يزال `card` و`callargs` والأوامر الأخرى التي ترفع الشيفرة تقرأ x86-64 فقط، وتُنفّذ دالة .NET التي جعلها المعمّي افتراضية عندما تحسب مفاتيح أو سلاسل، لكنها لا تُرفع مجددًا إلى C#. لا تُدعم مدخلات Mach-O i386 أو ARM ذات 32 بت أو big-endian.
- **تحديد حدود الدوال:** تُستخرج نطاقات الدوال الدقيقة من جداول تتبع المكدس `.eh_frame` (المولدة افتراضيًا بواسطة `rustc` و `clang` و `gcc` على معماريات `x86-64` حتى بعد تنفيذ `strip --strip-all`)، مع الرجوع التلقائي إلى الفجوات وعناوين أهداف الاستدعاء عند غياب سجلات التتبع. وتعتمد الملفات الثنائية التي حُذفت منها سجلات `.eh_frame` تمامًا (`strip -R .eh_frame`) على حدود النطاقات الاستدلالية.
- **التحليل المباشر:** يقتصر على Linux x86-64، وملف تنفيذي هدف واحد لكل جلسة. تُصنَّف تعليمات الكتابة والمستدعيات داخل المكتبات المشتركة على أنها خارج الملف التنفيذي الهدف، دون دالة استاتيكية أو قيمة مكتوبة. تتطلب `probe` و `watch` و `trace` وصولًا مميزًا إلى perf أو tracefs وتضيف مصائد (traps) إلى العملية المرصودة. أما إمكانية تشغيل `profile` دون صلاحيات مميزة فتعتمد على سياسة النواة `perf_event_paranoid` وصلاحية ptrace على العملية الهدف والأحداث المختارة؛ ويتطلب وضع `--trigger-probe` وصولًا إلى perf على مستوى النظام و tracefs قابلًا للكتابة. الاستثناء هو `live profile`، الذي يعمل أيضًا على macOS بمعالجات Apple Silicon عبر `sample` (عيّنات بمؤقّت على ثوانٍ كاملة، ومكدّسات عبر مؤشرات الإطارات، وعدّ لكل إطار). ولا يضيف `--follow-children` و`--comm` و`--argv-match` إلا عمليات من الملف التنفيذي نفسه. ويحتاج `sched` و`alloc` إلى وصول مميّز إلى perf أو tracefs؛ ويوقف `alloc` الخيط مرتين في كل استدعاء للمُخصِّص، ويرى مُخصِّصًا يصدّر `malloc` و`free`، أو mimalloc أو jemalloc المربوطين في البرنامج، ويجدهما عبر رموزهما.
- **البحث عن الحقول المُسلسلة:** ترتيب الدوال الكاتبة استدلال تقريبي مبني على أدلة التعليمات، وليس إثباتًا أن دالة ما تتعامل مع كائن معين. فحص الصورة الكاملة محدود (262,144 دالة، و128 MiB من الشيفرة، وميزانيات للحواف و30 ثانية)، ويُبلغ في التغطية عند بلوغ أي حد.
- **مصادر الأخطاء:** يسرد `origin` المواضع المرشحة مرتبة حسب تطابق قيمة الوسم وعرضه وتخطيطه، مع شروطها الحارسة؛ ولا يثبت تنفيذ أي موضع. يتتبع الوسم الممرر عبر `--arg-depth` استدعاءً و64 دالة كحد أقصى؛ ويُدرج حقل السجل المنقول بتحميل متجه من 16 أو 32 بايت عند ذلك التحميل ولا يُتتبع بعده.
- **أشكال serde والنسخ والتنفيذ:** لا يتعرف `schema` إلا على ما تكتبه وحدات الماكرو derive في serde (لا يترك `Deserialize` المكتوب يدويًا شيئًا من ذلك)، ويطبع الأسماء على السلك ونوع القيمة التي يقبلها قارئ كل حقل (يعرض newtype ما يغلّفه لا اسمه في Rust)، ويعدّ المُسلسِلَ الدالةَ التي تكتب كل اسم حقل مرة واحدة بوصفه مفتاحًا. ويربط `route` جدول القفز بنوع enum عبر ترميز الوسم أو عدد الفروع، إذ لا شيء في ملف ثنائي مجرد من الرموز يسمّي نوع enum الذي يعمل عليه `match`. ودرجة `twins` والصفوف ذات الصلة تقديرية ولا تثبت أن الدالة نسخة. وينفّذ `run` خيطًا واحدًا دون استدعاءات نظام أو x87 أو MMX أو AVX أو وصول عبر `fs`/`gs`؛ وأي قيمة كان المحمّل الديناميكي سيكتبها توقف التشغيل ما لم تحددها الحالة. لا يملك متغير unit أو newtype أُعيدت تسميته إلى مفتاح قصير visitor خاصًا به، ولا يحتفظ الملف الثنائي باسمه في Rust.
- **الاستدعاءات غير المباشرة:** يتعامل `path --via-vtables` مع كل طريقة vtable مخزنة عند إزاحة موضع الاستدعاء بوصفها دالة محتملة الاستدعاء، دون معرفة النوع الفعلي؛ وهذه الحواف مرشحة ومعلّمة كذلك. يقرأ `disp --who-serializes` و`variant --names-from` المفاتيح والأسماء من القيم الحرفية قرب الكود، لذلك لا يُعثر على مفتاح يُنشأ وقت التشغيل.
- **المصدر:** يُبلغ `deps` فقط عما يتضمنه الملف الثنائي. لا يحتوي ملف Rust المبني دون `cargo-auditable` على بيان، ولا تُخمّن الحزم من السلاسل؛ والإصدارات هي السلاسل المسجلة دون فحصها مقابل سجل أو قاعدة بيانات تنبيهات.
- **شبه كود C الثابت واستنتاج الإزاحات:** تمثل تواقيع المعاملات (`arg_*`)، والأنواع المستنتجة للمؤشرات والأعداد الصحيحة (`const void *` و `usize` و `unk64` وغيرها)، وتلميحات إزاحة الحقول مع المعامل `--fields` (`->f_<off>`) عمليات إعادة بناء استاتيكية متحفظة مشتقة من استخدامات كود الآلة، وليست أنواع DWARF الأصلية المصدرية. كما يُحتفظ بتعليمات SIMD وتعليمات النظام غير المنمذجة بشكل صريح كتعليقات تجميعية `/* 0xaddr: ... */` مدمجة بدلاً من إسقاطها بصمت — تحقق دائمًا من الفرضيات الأساسية عبر `xref asm`.

---

<a name="development--testing"></a>
## التطوير والاختبار

راجع [CONTRIBUTING](https://github.com/alex09x/xref/blob/main/CONTRIBUTING.md) للاطلاع على إرشادات المساهمة.

أبلغ عن مشكلة أو نتيجة خاطئة في [مسألة على GitHub](https://github.com/alex09x/xref/issues/new/choose). ابتداءً من v0.13.2، يطبع `xref --version` هذا العنوان وما تحتاجه المسألة: سطر الإصدار (يطبعه `xref -V` وحده)، ونظام التشغيل، والأمر الدقيق مع مخرجاته كاملة، وما كنت تتوقعه بدلًا من ذلك، وملفًا ثنائيًا أو الخطوات التي تعيد إنتاج المشكلة. صِف الملف الثنائي الخاص بدلًا من إرفاقه.

يجب أن يكون `rustc` متاحًا في متغير البيئة `PATH` عند تشغيل الاختبارات: تقوم حزمة الاختبارات الشاملة (end-to-end) بترجمة `tests/fixtures/sample.rs` إلى ملف ELF تجريبي مؤقت وتتحقق من صحة أوامر CLI الفرعية عليه.

<div dir="ltr">

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

</div>

---

<a name="citation"></a>
## الاقتباس

القيد أدناه يمثل أحدث لقطة مؤرشفة (`v0.14.16`).

```bibtex
@software{panasenko_2026_25755900,
  author       = {Panasenko, Alexander},
  title        = {XRef — Ultra Blazing Fast Reverse Engineering of
                   ELF, Mach-O and PE Binaries and .NET Assemblies:
                   Pseudo-C, Live Linux Process Inspection, Profiling
                   and Local MCP
                  },
  month        = dec,
  year         = 2026,
  publisher    = {Zenodo},
  version      = {0.14.16},
  doi          = {10.5281/zenodo.25755900},
  url          = {https://doi.org/10.5281/zenodo.25755900}
}
```

</div>

- Alexander Panasenko (2026). *XRef — Ultra Blazing Fast Reverse Engineering of ELF, Mach-O and PE Binaries and .NET Assemblies: Pseudo-C, Live Linux Process Inspection, Profiling and Local MCP* (v0.14.16). Zenodo. https://doi.org/10.5281/zenodo.25755900 ([معرّف DOI الجامع لجميع الإصدارات: 10.5281/zenodo.23878789](https://doi.org/10.5281/zenodo.23878789))

---

<a name="license"></a>
## الترخيص

حقوق النشر © 2026 [Alexander Panasenko](https://prod.codes/about/) (`alex@prod.codes`).

مرخص بترخيص مزدوج تحت أي من:
- **رخصة أباتشي، الإصدار 2.0** ([`LICENSE-APACHE`](../LICENSE-APACHE) أو http://www.apache.org/licenses/LICENSE-2.0)
- **رخصة MIT** ([`LICENSE-MIT`](../LICENSE-MIT) أو http://opensource.org/licenses/MIT)

حسب اختيارك.

</div>
