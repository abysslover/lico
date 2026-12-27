# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | **العربية** | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code و Codex و agy في نافذة صغيرة واحدة.** أغلقها، وسيستمرون في العمل.

![Lico](../assets/lico-demo.gif)

## البدء

نزّل برنامج Linux من [Releases](https://github.com/abysslover/lico/releases)، ثم:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

اضغط **+**، واختر وكيلًا، واكتب.

## دع وكيلًا يسأل وكيلًا آخر

اكتب `@` ثم اسمه. تعرض علامة التبويب **Call** ما قالوه.

![دع وكيلًا يسأل وكيلًا آخر](../assets/call.gif)

## قرّر باختيار أحد الخيارات

الوكيل الذي يحتاج إلى قرارك يضع بطاقة على لوحة المعلومات.

![قرّر باختيار أحد الخيارات](../assets/card.png)

## اعثر على أي محادثة قديمة

انقر على العدسة المكبّرة واكتب كلمة.

![اعثر على أي محادثة قديمة](../assets/search.gif)

## اعرف مقدار استخدامك

![اعرف مقدار استخدامك](../assets/usage.png)

## استخدم نموذجًا محليًا

يعثر Lico على خوادم من نوع Ollama و OpenAI، على هذا الحاسوب أو عبر SSH. اختر واحدًا وابدأ المحادثة.

## استخدمه من سكربت

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## المزيد

| أريد أن | اقرأ |
|---|---|
| أتعرّف على كل شاشة | [الدليل](../manual_end_to_end.md) |
| أعرف ما يفعله Lico بحساباتي وما لا يفعله أبدًا | [عن Lico](../about.md) |
| أبنيه بنفسي | [عن Lico](../about.md#build) |
| أرى ما الذي تغيّر | [سجل التغييرات](../../CHANGELOG.md) |
| أساعد | [المساهمة](../../CONTRIBUTING.md) / [الرعاية](https://github.com/sponsors/abysslover) |

يشغّل Lico برنامج كل مزوّد كما هو دون تغيير، كما يشغّل `tmux` برنامج `bash`. ولا يتحايل أبدًا على حدود الاستخدام أو شروط المزوّد.

[MIT](../../LICENSE). مشروع مستقل؛ ذكر أسماء المزوّدين لا يعني تأييدهم.
