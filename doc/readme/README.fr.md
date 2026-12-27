# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | **Français** | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex et agy dans une seule petite fenêtre.** Fermez-la, ils continuent de travailler.

![Lico](../assets/lico-demo.gif)

## Démarrer

Téléchargez le programme Linux depuis [Releases](https://github.com/abysslover/lico/releases), puis :

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Appuyez sur **+**, choisissez un agent, écrivez.

## Laisser un agent en interroger un autre

Tapez `@` et son nom. L'onglet **Call** montre ce qu'ils se sont dit.

![Laisser un agent en interroger un autre](../assets/call.gif)

## Décider en choisissant une option

Un agent qui a besoin de votre décision pose une carte sur le tableau de bord.

![Décider en choisissant une option](../assets/card.png)

## Retrouver une ancienne conversation

Cliquez sur la loupe et tapez un mot.

![Retrouver une ancienne conversation](../assets/search.gif)

## Voir votre consommation

![Voir votre consommation](../assets/usage.png)

## Utiliser un modèle local

Lico trouve les serveurs de type Ollama et OpenAI, sur cet ordinateur ou par SSH. Choisissez-en un et discutez.

## L'utiliser depuis un script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico find payment
```

## En savoir plus

| Je veux | Lire |
|---|---|
| découvrir chaque écran | [Guide](../manual_end_to_end.md) |
| savoir ce que Lico fait et ne fait jamais avec mes comptes | [À propos de Lico](../about.md) |
| le compiler moi-même | [À propos de Lico](../about.md#build) |
| voir ce qui a changé | [Journal des changements](../../CHANGELOG.md) |
| aider | [Contribuer](../../CONTRIBUTING.md) / [Soutenir](https://github.com/sponsors/abysslover) |

Lico lance le programme de chaque fournisseur sans le modifier, comme `tmux` lance `bash`. Il ne contourne jamais une limite ni les conditions d'un fournisseur.

[MIT](../../LICENSE). Projet indépendant ; les noms des fournisseurs n'impliquent aucune approbation de leur part.
