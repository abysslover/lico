# Lico (Lightweight Interface for CLI Orchestration)

[English](README.md) | [简体中文](README.zh-CN.md) | [हिन्दी](README.hi.md) | [Español](README.es.md) | [العربية](README.ar.md) | **Français** | [Português](README.pt.md) | [Bahasa Indonesia](README.id.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [日本語](README.ja.md) | [Tiếng Việt](README.vi.md) | [한국어](README.ko.md)

Un établi de bureau natif ultra-léger pour orchestrer vos workflows d'agents CLI (`v0.10.99`)

**Lico** est un établi de bureau natif et léger permettant de superviser dans une seule fenêtre des agents de codage en ligne de commande persistants (Claude Code, Codex, `agy`) répartis sur plusieurs dossiers, comptes et machines distantes.

Il ne cherche pas à être un IDE complet, un runtime à navigateur embarqué (Electron / WebView) ni un ordonnanceur cloud. À la manière de `tmux` sous `bash`, il héberge les binaires CLI officiels de chaque fournisseur sans modification, tout en centralisant contexte, approbations, état et recherche.

![Lico Demo](doc/assets/lico-demo.gif)

## Fonctionnalités clés

- **Séparation de l'exécution et de l'affichage :** L'hôte de sessions en arrière-plan (`lico host`) gère les processus des agents, le drainage des sorties et les journaux persistants indépendamment de la fenêtre. Fermer ou masquer `lico gui` n'interrompt jamais les tâches en cours.
- **Binaire Rust unique ultra-léger :** Client natif dessiné directement sans WebView embarqué, distribué sous forme d'un unique binaire (`lico`).
  - RSS fenêtre au repos : `~26 MiB` (hôte `~11 MiB`, objectif `< 50 MiB`)
  - Mémoire supplémentaire de 10 à 100 sessions en arrière-plan : `< +1 MiB` (budget `<= +10 MiB`)
  - Builds reproductibles octet par octet vérifiés sur deux clones propres
- **Collaboration multi-agents et contrôle distant :**
  - Gestion des répertoires locaux, Git worktrees et sessions SSH distantes
  - Call Rooms, mentions de contexte partagé `@AgentName` et création de sessions multi-fournisseurs
  - Suivi en temps réel des jetons et quotas (5 heures et hebdomadaire sur 7 jours), contrôle des approbations et modes de permissions
  - GUI (`lico gui`), CLI (`lico`), HTTP loopback (`/v1`) et outils MCP loopback partagent le même contrat d'hôte
- **Les décisions sur les cartes du tableau de bord :** Quand un agent a besoin de votre choix, il n'enfouit pas la question dans la conversation : il place une carte de décision sur le tableau de bord (Dashboard), avec le contexte, les avantages et inconvénients de chaque option et sa recommandation. Votre réponse parvient sous forme de message à l'agent qui a posé la question, et le travail continue.
- **Modèles locaux, sur cet ordinateur ou par SSH :** Lico cherche les serveurs de modèles à interface Ollama ou OpenAI sur cet ordinateur ou sur un autre de votre configuration SSH. Choisissez-en un et la conversation s'ouvre. S'il est sur un autre ordinateur, Lico crée lui-même le tunnel SSH et l'historique de la conversation reste sur cet ordinateur-là. Les serveurs d'un autre ordinateur qui demandent une clé ne sont pas encore pris en charge.
- **Recherche locale globale indexée :** Utilisez la loupe ou `lico find WORDS` pour rechercher dans toutes les conversations Claude, Codex et `agy` (titres, dossiers, messages). S'appuie sur un FM-index local construit en arrière-plan à priorité minimale (segments de 32 MiB au-delà de 64 MiB), avec recherche distante via `--ssh-host HOST` dans la connexion SSH (limite de 8 s).
- **Authentification officielle et isolation stricte des comptes :** Utilise exclusivement les flux de connexion officiels et stocke les secrets de l'application uniquement dans le trousseau du système (fail closed sans repli en clair). Changer le compte par défaut n'affecte pas les tâches en cours et aucun basculement automatique vers un autre compte ou un mode facturé n'est jamais effectué en cas de limite ou d'erreur.

## Plateformes supportées

- **Linux :** Support prioritaire
- **Windows :** Prévu ensuite sur le même contrat d'hôte et de protocole

## Installation et utilisation

### Prérequis

- Installez séparément les CLI officiels des fournisseurs (`claude`, `codex`, etc.).
- La chaîne d'outils Rust (`cargo`) est nécessaire pour compiler depuis les sources.

### Télécharger une version publiée

Les binaires pour Linux x86_64 se trouvent dans [Releases](https://github.com/abysslover/lico/releases). Rust n'est pas nécessaire ; il faut glibc 2.35 ou plus récent (par exemple Ubuntu 22.04 ou plus récent). La version publiée peut être plus ancienne que les sources : le numéro indiqué sur cette page est celui des sources.

```sh
tar -xzf lico-v*-linux-x86_64.tar.gz
./lico/lico
```

### Compiler depuis les sources

```sh
cargo build --release --locked -p lico    # target/release/lico
```

### Commandes principales

- `lico` : Lance l'établi de bureau (démarre `lico host` automatiquement si besoin)
- `lico gui` : Lance toujours l'interface graphique
- `lico help` : Affiche la liste complète des commandes
- `lico status` / `lico capabilities` : Vérifie l'état et les capacités de l'hôte local
- `lico find WORDS` : Recherche dans tout l'historique local (`--ssh-host HOST` pour le distant)

### Vérification du build reproductible

```sh
PYTHONPATH=src python3 -m lico_measure.suite acceptance
```

## Carte de la documentation

- Journal des modifications : [CHANGELOG.md](CHANGELOG.md)
- Spécification produit : [product_spec.md](doc/product/202610/20261023/00001_product_spec/product_spec.md)
- Feuille de route : [roadmap.md](doc/product/202610/20261025/00001_roadmap/roadmap.md)
- Guide de bout en bout : [manual_end_to_end.md](doc/manual_end_to_end.md)
- Référence de build de l'hôte : [src/host/README.md](src/host/README.md)
- État actuel et jalons : [PLAN.md](PLAN.md)
- Guide de contribution : [CONTRIBUTING.md](CONTRIBUTING.md)

## Soutenir Lico

Lico est un projet open-source indépendant sous licence MIT, conçu sans Electron ni WebView.

Si Lico vous fait gagner du temps dans la gestion de Claude Code, Codex ou de vos workflows CLI multi-agents, pensez à parrainer son développement. Les contributions financent directement la maintenance continue, les builds multiplateformes et les coûts d'API LLM pour les tests multi-agents.

- **GitHub Sponsors:** <https://github.com/sponsors/abysslover>

## Licence

[MIT License](LICENSE)

Lico est un projet open-source indépendant. Les noms de fournisseurs cités servent uniquement à identifier les intégrations compatibles et n'impliquent aucune approbation officielle.
