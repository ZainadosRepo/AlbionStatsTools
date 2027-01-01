# Albion Stats

[![Release](https://img.shields.io/github/v/release/ZainadosRepo/AlbionStatsTools)](https://github.com/ZainadosRepo/AlbionStatsTools/releases/latest)
[![CI](https://github.com/ZainadosRepo/AlbionStatsTools/actions/workflows/ci.yml/badge.svg)](https://github.com/ZainadosRepo/AlbionStatsTools/actions/workflows/ci.yml)

Application de bureau native en **Rust + Tauri 2** dédiée au suivi en temps réel des statistiques de combat, de session, de récolte, de donjons et d'économie pour **Albion Online**.

L'application observe passivement les paquets réseau **Photon UDP** non chiffrés sur les ports `5055-5060` et `4530-4540` (via **Npcap** en priorité sous Windows, avec repli sur les sockets bruts multi-interfaces IPv4 `SIO_RCVALL` / IPv6 `IPPROTO_UDP`), décode les flux binaires **Protocol 16 & Protocol 18** à la volée, et met à disposition un compteur temps réel, un inspecteur de sessions complet ainsi qu'un calculateur économique relié à l'API publique **Albion Data Project**.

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

### macOS

1. Ouvrir le `.dmg` et glisser **Albion Stats** dans **Applications**.
2. L'appli n'est pas signée : au premier lancement, macOS la bloque. Ouvrir **Réglages Système › Confidentialité et sécurité**, puis cliquer sur **Ouvrir quand même** en bas de la page.

### Mettre à jour

Au lancement, l'appli regarde sur GitHub si une version plus récente est publiée et propose de l'installer : **Installer** la télécharge, vérifie sa signature et redémarre l'appli ; **Plus tard** la reproposera au prochain lancement. Hors ligne, rien ne s'affiche. Les profils, sessions archivées et réglages sont conservés.

Si l'historique, le catalogue ou les réglages ne peuvent pas être écrits sur le disque, l'appli l'affiche à l'écran (l'écriture de l'historique est retentée automatiquement). Un historique illisible au démarrage n'est jamais écrasé : il est renommé en `session_history.json.bad` et l'appli repart d'un historique vide.

---

## ✨ Fonctionnalités

- **⚔ Compteur de Combat (Damage / Heal / Overheal / Subis)**
  - Calcul en temps réel des **Dégâts**, **DPS**, **Soins**, **HPS**, **Overheal (%)** et **Dégâts subis** pour l'ensemble du groupe.
  - **Ventilation détaillée par sort** en français (icônes Albion avec cache persistant, nombre de ticks, dégâts, soins, overheal, part relative en %).
  - **Inférence automatique de l'arme** dès le premier sort lancé (`spells.xml` / `items.xml` / `<craftingspelllist>`), même avant l'inspection complète de l'équipement d'un allié.
  - **Snapshots de combat** et copie rapide en 1 clic dans le presse-papiers pour le chat de groupe (format compact ou détaillé).
- **📈 Inspecteur de Sessions & Continuité inter-zones**
  - Suivi unifié de la **Session en direct** et des **Sessions archivées** avec sous-vues dédiées : *Vue d'ensemble*, *Zones traversées*, *Récolte*, *Combat & Sorts*, *Donjons*, *Loot & Échanges* et *Factions*.
  - Suivi des taux horaires (**Renommée/h**, **Silver/h**, **ReSpec/h**, **Puissance/h**, **Faveur/h**), taxes de guilde/zone, coûts de réparation, et continuité transparente du joueur via `Guid16` lors des changements de map/instance.
  - Points et jetons de **Guerre de Factions** par cité royale (`Martlock`, `Lymhurst`, `Bridgewatch`, `Fort Sterling`, `Thetford`, `Caerleon`, `Brecilien`).
- **🏰 Suivi des Donjons, Brumes (Mists), Hellgates & Corrompus**
  - Détection automatique des entrées d'instances, chronomètre, renommée et argent par instance, coffres ouverts et feux follets en cage libérés.
- **⛏ Journal de Récolte (Gathering)**
  - Comptabilisation par filon (`Bois`, `Minerai`, `Fibre`, `Peau`, `Pierre`, `Poisson`) avec séparation du rendement de base, du **bonus de récolteur** et du **bonus Premium**, ainsi que l'estimation en Silver.
- **🎒 Journal de Butin & Équipement du Groupe**
  - Inspection des 10 emplacements d'équipement du joueur local et des membres de son groupe uniquement, avec estimation de la valeur du build.
  - Journal de butin du joueur et du groupe (Silver décodé au format `FixPoint` et objets) avec fenêtre de **déduplication de 2 secondes** et export **CSV**.
- **⚖ Marché, Courriers, Catalogue `ao-bin-dumps` & Calculateur d'Artisanat (RRR)**
  - Synchronisation automatique ou manuelle du catalogue complet depuis **ao-bin-dumps** (`items.json`, `world.json`, `spells.xml`, `items.xml`).
  - Calculateur de rendement de retour des ressources (`RRR = 1 - 1 / (1 + bonus / 100)`), frais de station par 100 points de nutrition, profit des journaux, taxes du marché (avec/sans Premium, vente directe ou ordre de vente) et marge nette par lot.
  - Interrogation directe des serveurs **Albion Data Project** (`Europe`, `Amériques`, `Asie`) et détection des écarts d'arbitrage entre cités.

## Ce que l'application lit, et le risque

Albion Stats **n'est ni approuvé ni soutenu par Sandbox Interactive**, l'éditeur d'Albion Online. Aucun accord officiel n'autorise les compteurs de dégâts, et les conditions d'utilisation du jeu peuvent changer : l'utiliser se fait à vos risques, sanction du compte comprise.

- **Lecture seule** : l'application lit une copie des paquets que le jeu reçoit et envoie sur cette machine. Elle n'envoie rien au jeu, ne lit pas sa mémoire, ne modifie pas ses fichiers et n'automatise aucune action.
- **Vous et votre groupe seulement** : les joueurs hors du groupe ne sont ni mesurés, ni affichés, ni enregistrés. Le butin pris sur l'un d'eux est noté « Hors groupe », sans son nom. L'application ne devine pas qui vous êtes : sans votre personnage ni votre groupe, le compteur reste vide.
- **Aucun overlay** : l'application reste dans sa propre fenêtre, jamais par-dessus le jeu.
- **Cette machine seulement** : la carte réseau n'est pas placée en mode promiscuous, le trafic des autres appareils du réseau n'est pas capté.

---

## 🚀 Développement & Vérification

### Prérequis
- **Rust** (`stable`, édition 2021)
- **Node.js** (18+ pour les tests unitaires de l'interface ES modules)
- Sous Windows : **WebView2** (inclus par défaut sur Windows 10/11) et **Npcap** recommandé pour la capture sans élévation

### Commandes utiles

```bash
# Formater et vérifier le code Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings

# Exécuter la suite de tests Rust (parseur Photon/Protocol16/Protocol18, moteur de combat, artisanat, persistance)
cargo test --workspace --locked

# Exécuter la suite de tests unitaires JavaScript (UI)
node --test "tests/ui/*.test.js"
```

### Capture réseau sous Windows
1. **Méthode recommandée (Npcap)** : installez [Npcap](https://npcap.com/), la capture fonctionne alors sans exécuter l'application en administrateur. L'application ne charge Npcap que depuis le dossier système de Windows.
2. **Sans Npcap** : **Activer Capture Admin**, dans la barre supérieure, relance toute l'application avec les droits administrateur pour écouter par sockets bruts. À réserver aux cas où Npcap ne peut pas être installé : un programme lancé en administrateur a tous les droits sur la machine.
3. **Sans Npcap ni droits administrateur**, l'application reste en veille et ne capte rien.

Les builds de développement (`cargo tauri dev`) ouvrent en plus un port local `127.0.0.1:50560` pour rejouer des paquets enregistrés. Les versions publiées ne l'ouvrent pas.
