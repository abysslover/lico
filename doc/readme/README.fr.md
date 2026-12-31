# Lico

[English](../../README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | **Français** | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

**Claude Code, Codex et agy dans une petite fenêtre Pure Rust.** Fermez-la, ils continuent de travailler — sur Linux et Windows 11.

![Lico](../assets/lico-demo.gif)

## Démarrer

Téléchargez le binaire Linux depuis [Releases](https://github.com/abysslover/lico/releases) (ou compilez depuis les sources sur Linux et Windows 11 — voir [À propos de Lico](../about.md#build)), puis :

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

Appuyez sur **+**, choisissez un agent, écrivez. Un CLI manque ? Lico l'installe à la demande dans votre dossier personnel, et l'interface passe de l'anglais au coréen en un clic.

## Laisser un agent en interroger un autre

Tapez `@` et son nom. L'onglet dédié **Relay** affiche leurs échanges, et les contrôles approuvés **Broadcast** / **Fleet** permettent de mettre en pause, renouveler ou poursuivre vos sessions ensemble.

![Laisser un agent en interroger un autre](../assets/call.gif)

## Décider sur le tableau de bord — ou continuer en mode Automatique

Un agent qui a besoin de vous pose une carte sur le **Dashboard** avec avantages, inconvénients et recommandation. Activez le mode **Automatic** en votre absence : Lico applique la recommandation, suit les tendances manuelles vs automatiques et vous laisse tout revoir ou modifier ensuite.

![Décider sur le tableau de bord — ou continuer en mode Automatique](../assets/card.gif)

## Retrouver instantanément toute ancienne conversation

Ouvrez l'onglet **Search** et tapez un mot. Un index local en direct cherche dans les discussions principales, les relais entre agents et les sous-agents — même après expiration des journaux.

![Retrouver instantanément toute ancienne conversation](../assets/search.gif)

## Voir votre consommation

Suivez les jetons quotidiens, hebdomadaires et mensuels de Claude, Codex et agy sur un seul écran local.

![Voir votre consommation](../assets/usage.png)

## Pensé pour les tâches longues

- **Nouveaux contextes fluides** : les longues discussions basculent vers un contexte neuf sans compacter ni perdre tâches en arrière-plan, essaims ou messages en file.
- **Dictée vocale à la demande (Voice)** : activez l’icône téléphone pour diffuser une STT locale dans la saisie (classe `[voice]` + commandes mains libres `send`/`clear`/`undo`, zéro RSS au repos).
- **Catalogue local intégré** : trouvez projets enregistrés et racines locales via `lico catalog list` / `find` sans configuration (ou branchez `~/.config/lico/catalog.json`).
- **Images intactes** : collez ou glissez PNG, JPEG, WebP ou GIF avec jetons intégrés et miniatures au survol.
- **Modèles locaux** : découvre les serveurs compatibles Ollama et OpenAI en local ou via SSH.
- **Trousseau système uniquement** : partagez certains secrets (comme `gh`, avec renouvellement automatique côté hôte) par compte sans aucun jeton en clair.

## L'utiliser depuis un script

```sh
lico session create --kind claude --cwd ~/shop --name web-app
lico session send web-app "Run the tests and fix what fails" --wait
lico catalog find shop
lico find payment
```

## En savoir plus

| Je veux | Lire |
|---|---|
| découvrir chaque écran | [Guide](../manual_end_to_end.md) |
| savoir ce que Lico fait et ne fait jamais avec mes comptes | [À propos de Lico](../about.md) |
| le compiler moi-même (Linux / Windows 11) | [À propos de Lico](../about.md#build) |
| voir ce qui a changé | [Journal des changements](../../CHANGELOG.md) |
| aider | [Contribuer](../../CONTRIBUTING.md) / [Soutenir](https://github.com/sponsors/abysslover) |

Lico lance le programme de chaque fournisseur sans le modifier, comme `tmux` lance `bash`. Il ne contourne jamais une limite ni les conditions d'un fournisseur.

[MIT](../../LICENSE). Projet indépendant ; les noms des fournisseurs n'impliquent aucune approbation de leur part.
