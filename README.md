# Albion Stats

[![Release](https://img.shields.io/github/v/release/ZainadosRepo/AlbionStatsTools)](https://github.com/ZainadosRepo/AlbionStatsTools/releases/latest)
[![CI](https://github.com/ZainadosRepo/AlbionStatsTools/actions/workflows/ci.yml/badge.svg)](https://github.com/ZainadosRepo/AlbionStatsTools/actions/workflows/ci.yml)

Application de bureau (Rust et Tauri 2) qui suit vos statistiques dans Albion Online : combat, session, récolte, donjons, butin et rentabilité d'artisanat.

Elle lit les paquets réseau que le jeu échange déjà avec ses serveurs, sans rien lui envoyer. Lisez [ce qu'elle lit et le risque](#ce-que-lapplication-lit-et-le-risque) avant de l'installer.

## Télécharger

Dernière version : **[Releases › Latest](https://github.com/ZainadosRepo/AlbionStatsTools/releases/latest)**

| Système | Fichier |
| --- | --- |
| Windows 10 / 11 (64 bits) | `Albion.Stats_<version>_x64-setup.exe` |
| macOS (Intel et Apple Silicon) | `Albion.Stats_<version>_universal.dmg` |

### Windows

1. Lancer `Albion.Stats_<version>_x64-setup.exe`.
2. L'installeur n'est pas signé : si Windows SmartScreen s'affiche, cliquer sur **Informations complémentaires**, puis **Exécuter quand même**.
3. Suivre l'installeur ; Albion Stats apparaît dans le menu Démarrer.

### Capture réseau sous Windows

1. **Avec Npcap** (recommandé) : installez [Npcap](https://npcap.com/), la capture fonctionne alors sans exécuter l'application en administrateur. L'application ne charge Npcap que depuis le dossier système de Windows.
2. **Sans Npcap** : **Relancer en administrateur**, affiché tant que la capture est arrêtée, relance toute l'application avec les droits administrateur pour écouter par sockets bruts. À réserver aux cas où Npcap ne peut pas être installé : un programme lancé en administrateur a tous les droits sur la machine.
3. **Sans Npcap ni droits administrateur**, l'application reste en veille et ne capte rien.

### macOS

1. Ouvrir le `.dmg` et glisser **Albion Stats** dans **Applications**.
2. L'appli n'est pas signée : au premier lancement, macOS la bloque. Ouvrir **Réglages Système › Confidentialité et sécurité**, puis cliquer sur **Ouvrir quand même** en bas de la page.

### Mettre à jour

Au lancement, l'appli regarde sur GitHub si une version plus récente est publiée et propose de l'installer : **Installer** la télécharge, vérifie sa signature et redémarre l'appli ; **Plus tard** la reproposera au prochain lancement. Hors ligne, rien ne s'affiche. Les sessions archivées et les réglages sont conservés.

Si l'historique, le catalogue ou les réglages ne peuvent pas être écrits sur le disque, l'appli l'affiche à l'écran (l'écriture de l'historique est retentée automatiquement). Un historique illisible au démarrage n'est jamais écrasé : il est renommé en `session_history.json.bad` et l'appli repart d'un historique vide.

## Fonctionnalités

**Combat**
- Dégâts, DPS, soins, HPS, soins en excès et dégâts subis, pour vous et votre groupe.
- Détail par sort, et arme reconnue dès le premier sort lancé.
- Combats enregistrés automatiquement en fin de combat, copie du classement pour le chat.

**Session**
- Renommée, silver, points de respécialisation, puissance et faveur, avec le taux horaire.
- Zones traversées, factions, taxes, réparations, morts et éliminations.
- Archives : les 30 dernières sessions restent consultables.

**Donjons, récolte et butin**
- Instances détectées à l'entrée : durée, renommée, silver, coffres et feux follets.
- Récolte par ressource, avec le rendement de base, le bonus de récolteur et le bonus Premium.
- Équipement du groupe et butin ramassé, à exporter en CSV.

**Économie**
- Prix du marché dans les sept villes (Caerleon, les cités royales et Brecilien), d'après [Albion Online Data Project](https://www.albion-online-data.com/).
- Calculateur d'artisanat : retour de ressources, taxe de station, taxes du marché et marge. Les matériaux sont cotés d'après la recette ; un coût inconnu reste à saisir, et aucune marge ne s'affiche avant.

Les numéros des objets et des sorts changent avec les mises à jour du jeu : l'application est donc livrée sans leurs noms, et les affiche par numéro. Un message propose de télécharger le catalogue du jeu (45 Mo) au premier lancement ; le bouton reste dans les **Réglages**, pour le reprendre après une mise à jour. Ce téléchargement ne part jamais tout seul.

## Ce que l'application lit, et le risque

Albion Stats **n'est ni approuvé ni soutenu par Sandbox Interactive**, l'éditeur d'Albion Online. Aucun accord officiel n'autorise les compteurs de dégâts, et les conditions d'utilisation du jeu peuvent changer : l'utiliser se fait à vos risques, sanction du compte comprise.

- **Lecture seule** : l'application lit une copie des paquets que le jeu reçoit et envoie sur cette machine. Elle n'envoie rien au jeu, ne lit pas sa mémoire, ne modifie pas ses fichiers et n'automatise aucune action.
- **Vous et votre groupe seulement** : les joueurs hors du groupe ne sont ni mesurés, ni affichés, ni enregistrés. Le butin pris sur l'un d'eux est noté « Hors groupe », sans son nom. L'application ne devine pas qui vous êtes : sans votre personnage ni votre groupe, le compteur reste vide.
- **Aucun overlay** : l'application reste dans sa propre fenêtre, jamais par-dessus le jeu.
- **Cette machine seulement** : la carte réseau n'est pas placée en mode promiscuous, le trafic des autres appareils du réseau n'est pas capté.

## Connexions et données gardées

L'application contacte ces services, et eux seuls :

| Service | Quand | Ce qui est envoyé |
| --- | --- | --- |
| `github.com` | au lancement | demande de la dernière version |
| `raw.githubusercontent.com` ([ao-bin-dumps](https://github.com/ao-data/ao-bin-dumps)) | quand vous téléchargez le catalogue | demande des fichiers publics d'objets, de zones, de sorts et de recettes |
| `*.albion-online-data.com` | à la recherche de prix | les objets cotés, dont ceux de votre session si vous demandez sa valeur |
| `render.albiononline.com` (éditeur du jeu) | à l'affichage | les icônes des objets et des sorts visibles à l'écran |

Comme pour toute page web, ces services voient votre adresse IP. Hormis les identifiants d'objets et de sorts indiqués dans le tableau, rien ne leur est envoyé : ni nom de joueur, ni chiffre de combat ou de session.

Tout le reste est gardé en clair sur votre machine, dans `%APPDATA%\fr.zainadosrepo.albionstats` sous Windows et `~/Library/Application Support/fr.zainadosrepo.albionstats` sous macOS :

- `session_history.json` : sessions archivées, combats, récoltes, donjons et butin. Il contient votre nom et ceux des membres de votre groupe, avec leur guilde. Un historique commencé avec la version 0.7.2 ou une plus ancienne peut aussi contenir le nom de joueurs hors du groupe : **Vider** le butin et supprimer les vieilles archives les efface.
- `catalog_cache.json` : noms des objets, des sorts et des zones.
- `settings.json` : vos réglages et vos objets suivis.

## Développement

- Rust stable
- Node.js 18 ou plus récent, pour les tests de l'interface
- Windows : WebView2, présent sur Windows 10 et 11

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node --test "tests/ui/*.test.js"
```

Les builds de développement (`cargo tauri dev`) ouvrent en plus un port local `127.0.0.1:50560` pour rejouer des paquets enregistrés. Les versions publiées ne l'ouvrent pas.
