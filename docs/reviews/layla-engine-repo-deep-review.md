# تحليل عميق لريبو marko-vn-engine — الباغات وعوائق نسختنا

- الريبو: https://github.com/MarwanMohsenAhmed/marko-vn-engine
- الكوميت المفحوص: `70f622a` (Add reference sheets package)
- الطريقة: 4 مراجعات متوازية قراءة نصية ثابتة فقط (core/state/story، save/runtime، actor/world/sim، tools/integration).
- **تنبيه منهجي:** محتوى الريبو فشل فحص مخاطر التنفيذ عند الاستنساخ، فلم يُشغَّل أي build/test/script من الريبو. أرقام الاختبارات (182/182) من تقارير الريبو نفسه، غير مُتحقق منها هنا. تشغيلها يحتاج موافقة صريحة.

## الحكم المختصر

الأساس النظيف قوي فعلاً: deterministic، std-only، forbid unsafe، أخطاء typed، دفاعات hostile-input جيدة. لكنه **مش بديل جاهز لنسختنا الشغالة**، ولسه مش pipeline شحن: مفيش vn-ui/vn-media/vn-i18n/platform في الـworkspace، مفيش bundle قابل للتشغيل، مفيش Ren'Py importer، ونموذج الملابس ما يستوعبش لعبتنا. التكامل دلوقتي كما هو = إعادة كتابة محتوى + كسر حفظ قديم + مخاطرة soft-lock. الطريق الصح: إصلاحات P0 محددة + عقود bundle/i18n/media + إثبات على فصل حقيقي واحد قبل أي تحويل شامل.

## P0 — عوائق/باغات لازم تتحل قبل التكامل

### القصة والـVM
1. **`advance()` غير ذرّي** (`vn-story/machine.rs`): تأثيرات الاختيار بتتنفذ قبل ما الخطوة تنجح؛ لو الهدف فشل (menu بلا خيارات ظاهرة، step limit، eval error) الفلوس اتخصمت والأمر ضاع، وإعادة المحاولة تخصم تاني.
2. **السقوط من آخر البرنامج بيعيد تشغيله** بدل ما ينتهي: anchor=None معناها "لسه ما بدأش"، فبرنامج آخره Say من غير End يلف من الأول، وحفظ عند النهاية = حالة جديدة.
3. **مفيش current-frame بعد التحميل**: لا API تعيد عرض السطر/المنيو الحالي من غير تقدم؛ بعد موت العملية على أندرويد ما نقدرش نرجع لنفس السطر. (متكرر في runtime: load بيرجع frame=None.)
4. **اختيار المنيو بيُعاد تقييمه وقت الضغط**: visible_index بيتحسب من جديد، فأي تغيير حالة بين العرض والضغط يبدّل الاختيار بصمت.
5. **Step limit 10,000** ممكن يزنق محتوى مشروع (سلاسل Set/cue طويلة بين سطرين) وإعادة المحاولة تعيد تنفيذ الـSets كل مرة؛ وفي المقابل تأثيرات/شروط المنيو غير محسوبة في الحد أصلاً.
6. **Hash المحتوى بيقفل الحفظ**: أي تعديل بنيوي (سطر واحد) يرفض كل الحفظات القديمة، وتعديل نص عربي تحت نفس key ما يبانش في الـhash. مفيش migration ولا compatible-hash.
7. **مفيش pack loading ولا ترحيل حفظ raw-pc**: البرنامج بيتبنى من Vec<Node> وإعادة parse لكل تعبير كل تشغيل؛ على 59 ألف سطر وجهاز ضعيف ده مخاطرة بدء/ذاكرة غير مقاسة، وحفظنا القديم (pc خام) مالوش طريق دخول.

### الحفظ والـruntime
8. **حفظ run+profile مش ذرّي كزوج**، ولو الشيل نسي load_profile أول autosave يمسح البروفايل على القرص (إنجازات/seen) بصمت. دي خسارة بيانات مؤكدة في الكود.
9. **تدوير الـbackup ممكن يدمر أحدث حفظ صالح**: بيبدّل primary→bak من غير مقارنة generations، ولو primary نسخة مستقبلية (v2) وbackup v1، الحفظ الجاي يمسح النسخة الأحدث.
10. **مفيش host queries**: `is_worn(actor,outfit)` غير قابلة للتعبير في الشروط (host effects بس، وسيط واحد، من غير قيمة راجعة) — ودي عندنا ~439 موقع شرط. وكمان startup validation ما بيفحصش الـeffects المستعملة فعلاً في البرنامج، فغلطة اسم = soft-lock دائم في الفرع.
11. **مفيش skip/auto**: لفّ Continue من الشيل بينفذ effects/triggers كل سطر، وclone حالة+بروفايل كل خطوة، وcheckpoint كل سطر يمسح التاريخ الحقيقي.
12. **Panic يسمّم المحرك**: مفيش catch_unwind حوالين host/minigame؛ panic في minigame يسيب mode=Minigame من غير session = قفل. وعقد FFI/JNI نفسه مش موجود ككود (لا shim، لا repr(C)، لا فحص thread).
13. **مفيش قفل على save store**: حفظين متوازيين (autosave + يدوي) ممكن يتداخلوا والجيل الأقدم يكسب.

### الملابس/الاقتصاد/العالم
14. **نموذج wardrobe ما يستوعبش لعبتنا**: outfits ≤128 لكل ممثل (عندنا 197)، layers ≤6 (الدمية الحقيقية أكتر)، outfit = قائمة ثابتة بلا mix-and-match ولا قواعد تعارض/إخفاء، والطبقات عمياء عن الـpose/الموديل (9 موديلات = تكرار ~1,773 تعريف). items ≤1024 وentries/shop ≤128 ضيقة قدام 811 لبس + 93 صنف.
15. **الملكية واللبس منفصلين**: تقدر تلبس ما لا تملك وتبيع اللي لابسه؛ مفيش ذرّية مركبة عبر crates (شراء+لبس+مهمة+مكافأة).
16. **ثغرات اقتصاد**: arbitrage عبر المحلات غير مفحوص (اشتري رخيص/ببلاش من محل وبع غالي في تاني)، restock مجاني بلا بوابة = farm، مكافآت إلزامية عند سقف العملة ممكن تقفل مهمة، triggers متكررة بلا edge/cooldown إجباري بتتكرر كل pass.

### الأدوات والشحن
17. **مفيش مخرج قابل للشحن**: compile بيطلع تقرير وpack بيطلع manifest بس؛ لا bundle ولا قارئ runtime ولا transcode أصول ولا tiers لجهاز ضعيف. فحص الأصول أعمى عن النوع (background cue ممكن يشاور على صوت) وبيقبل bytes مزيفة.
18. **صيغة المشروع ملف واحد وسقف 16MiB**: story/i18n عند 59k/63,794 سطر قريبة من السقف أو فوقه، وحساب spans في JSON المضغوط O(n²) عملياً. مفيش sharding فصول.
19. **i18n ناقص للعربي**: لا جمع سداسي CLDR، لا gender، لا BiDi isolation، placeholders غير مربوطة، ترجمة فاضية بتعدي، وكل حاجة BTreeMap مقيمة في الذاكرة بدل arena.
20. **مفيش Ren'Py importer** ونموذج التعليمات أضيق بكتير (لا transitions/ATL/video/voice/pause/screen language/Python)؛ التحويل الأعمى هيسقط semantics بصمت أو ينفجر آلاف host effects بلا تنفيذ.

## P1 — مخاطر جدية (مختصر)

- **تكلفة autosave**: لحد 8 parse كاملة + fsync×2 لكل حفظ (فحص generation بيقرأ الملف كله) — تقيل على C51 وبيزيد مع seen.
- **Rollback ناقص**: البروفايل والـmode بره الـcheckpoint؛ إنجاز+مكافأة يتلغوا جزئياً بالـundo. وباغ مؤكد: تحت StoryOnly، undo ثم أمر إدارة ثم redo يمسح تغيير الإدارة بصمت.
- **Minigame**: لا حفظ وسط الجلسة (موت العملية = ضياع)، لا frame ابتدائي، budgets تعاونية، لا schema للباراميتر/النتيجة، والقصة ما تقدرش تستدعيه أو تفرع على نتيجته.
- **HostContext مفتوح**: handler يقدر يكتب أي متغير مملوك للكتالوجات ويكسر invariants من غير إعادة تحقق بعد الخطوة.
- **تعبيرات ≠ Python**: قسمة صحيحة truncating بدل floor، لا and/or/not/in/ternary/dotted/indexing، قراءة متغير غير مهيأ = خطأ (ضد Ren'Py default)، وinterning أثناء parse فاشل يبدّل الـIDs.
- **مفيش سجل متغيرات عالمي**: تصادم owned vars بين actor/world/sim/story غير مفحوص في الـcrates نفسها؛ وثلاثة مصادر حقيقة لمكان الممثل (actor var / schedule / player location).
- **لا ترحيل محتوى**: حذف/إعادة تسمية صنف أو outfit أو خفض سقف يخلي حفظات قديمة "فاسدة" ويوقف initialize للكل.
- **أداء/ذاكرة غير مقاسة عند الحجم الحقيقي**: clone حالة+بروفايل كل خطوة، rollback نسخ كاملة، seen BTreeSet، validate/initialize بيمسحوا كل المتغيرات (~900 متغير صنف في كل حفظ)، APIs بتخصص Vec كل استدعاء.
- **أمان أدوات**: سقف JSON بيُفحص بعد قراءة الملف كله، مسارات story/locale بلا containment (الأصول بس محمية)، diagnostics بلا سقف (عشرات الآلاف عند تحويل جزئي)، bundle hash ما بيغطيش effect declarations.
- **ترخيص**: الريبو public والترخيص الخاص لسه مقترح بلا نص/مالك/CLA — عائق توزيع خارجي واختيار dependencies (Slint مثلاً ضد white-label).

## اللي سليم ويتبني عليه

Determinism وBTree ordering، checked arithmetic، مقارنة Int/Float دقيقة، JSON صارم بـspans، diagnostics مجمعة بأكواد ثابتة، containment مسارات الأصول، atomic write أساسي، واختبارات hostile محترمة على حجم صغير. دي أساسات صح — بس أساسات validator وقلب headless، مش محرك شحن كامل لنسختنا بعد.

## ترتيب التكامل المقترح (بوابات)

1. **إصلاحات VM/runtime الصغيرة أولاً**: advance ذرّي، حالة نهاية صريحة، visible-option snapshot، current-frame/resume، profile load-before-save، إصلاح تدوير backup وحماية نسخة مستقبلية، قفل save store، catch_unwind عند حدود host/minigame.
2. **Host queries + فحص startup شامل** للـeffects والـbound IDs (شرط is_worn عندنا).
3. **حسم نموذج wardrobe** (slots/mix-and-match/pose-model variants) ورفع/إعادة تصميم الـcaps على أرقامنا الحقيقية + fixture حجم حقيقي (9 موديلات، 197 outfit، 811 لبس، 93 صنف).
4. **عقود bundle + media pack + i18n arena** (جمع/جنس/BiDi) وإثباتها على فصل حقيقي واحد بأصول حقيقية على الجهاز الضعيف (cold start/PSS) قبل تحويل 63,794 سطر.
5. **جرد Ren'Py ثم importer ضيق** بـstable IDs وsource maps ورفض صاخب محسوب، وترحيل حفظ قديم raw-pc + سياسة توافق hash للتحديثات.
6. **Skip/auto وautosave رخيص** (header peek + debounce) وقياس على C51.
7. الترخيص/الملكية قبل أي توزيع خارجي.

**الخلاصة:** ما نبدّلش نسختنا الشغالة بده دلوقتي. نعتمده كقلب نظيف قيد الإصلاح، ونخلي بوابة القبول: فصل حقيقي واحد يشتغل headless + على الجهاز، بحفظ قديم بيتحمل، وskip/rollback/resume سليمين، قبل أي تحويل شامل.
