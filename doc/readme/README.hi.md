# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | **हिन्दी** | [Español](README.es.md) | [العربية](README.ar.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex और agy एक छोटी विंडो में।** इसे बंद कर दें, वे काम करते रहते हैं।

![Lico](../assets/lico-demo.gif)

## शुरू करें

[Releases](https://github.com/abysslover/lico/releases) से Linux प्रोग्राम डाउनलोड करें, फिर:

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

**+** दबाएँ, एक एजेंट चुनें, और लिखें।

## एक एजेंट को दूसरे से पूछने दें

`@` और उसका नाम लिखें। **Call** टैब दिखाता है कि उन्होंने क्या कहा।

![एक एजेंट को दूसरे से पूछने दें](../assets/call.gif)

## विकल्प चुनकर फ़ैसला करें

जिस एजेंट को आपका फ़ैसला चाहिए, वह डैशबोर्ड पर एक कार्ड रखता है।

![विकल्प चुनकर फ़ैसला करें](../assets/card.png)

## कोई भी पुरानी बातचीत खोजें

आवर्धक लेंस पर क्लिक करें और एक शब्द लिखें।

![कोई भी पुरानी बातचीत खोजें](../assets/search.gif)

## देखें कि आपने कितना इस्तेमाल किया

![देखें कि आपने कितना इस्तेमाल किया](../assets/usage.png)

## लोकल मॉडल इस्तेमाल करें

Lico इस कंप्यूटर पर या SSH से Ollama और OpenAI शैली के सर्वर खोजता है। एक चुनें और बात करें।

## स्क्रिप्ट से इस्तेमाल करें

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## और जानकारी

| मैं चाहता/चाहती हूँ | पढ़ें |
|---|---|
| हर स्क्रीन को जानना | [गाइड](../manual_end_to_end.md) |
| जानना कि Lico मेरे खातों के साथ क्या करता है और क्या कभी नहीं करता | [Lico के बारे में](../about.md) |
| खुद बिल्ड करना | [Lico के बारे में](../about.md#build) |
| देखना कि क्या बदला | [बदलावों की सूची](../../CHANGELOG.md) |
| मदद करना | [योगदान](../../CONTRIBUTING.md) / [प्रायोजित करें](https://github.com/sponsors/abysslover) |

Lico हर प्रदाता का अपना प्रोग्राम बिना बदले चलाता है, जैसे `tmux` `bash` को चलाता है। यह कभी किसी सीमा या प्रदाता की शर्तों से बचने का रास्ता नहीं निकालता।

[MIT](../../LICENSE). स्वतंत्र प्रोजेक्ट; प्रदाताओं के नाम का मतलब उनका समर्थन नहीं है।
