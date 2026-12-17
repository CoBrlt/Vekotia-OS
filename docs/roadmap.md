# Roadmap et avancement

Suivi des phases définies dans le [cahier des charges](cahier-des-charges.md)
(§12.3). Une case n'est cochée que lorsque la fonctionnalité est
implémentée **et** couverte par un test reproductible.

## Phase 0 — Spécifications et fondations

- [x] Nom du projet : *Vekotia OS*
- [x] Organisation du dépôt (workspace Cargo, `docs/`, `xtask/`)
- [x] Conventions de code et de commit
- [x] Toolchain Rust stable épinglée, cibles `x86_64-unknown-uefi` / `x86_64-unknown-none`
- [x] Build reproductible et lancement QEMU automatisés (`cargo xtask`)
- [x] Intégration continue

## Phase 1 — Démarrage UEFI

- [x] Bootloader UEFI propriétaire minimal
- [x] Chargement du kernel ELF depuis l'ESP
- [x] Transmission des informations de démarrage (`BootInfo` v1, v2 avec initrd)
- [x] Sortie série du kernel
- [x] Démarrage fiable et testé automatiquement dans QEMU

**Critère d'acceptation :** `cargo xtask test` démarre QEMU, le kernel
valide le `BootInfo` et signale son succès via `isa-debug-exit`.

## Phase 2 — Fondations du microkernel

- [x] Initialisation CPU x86_64 (GDT, TSS)
- [x] Exceptions et interruptions (IDT)
- [x] Allocateur de mémoire physique
- [x] Gestion de la mémoire virtuelle et espaces d'adressage
- [x] Tas du kernel
- [x] Timer et interruptions matérielles (APIC)
- [x] Tâches, threads et ordonnanceur initial
- [x] Primitives IPC

**Critère d'acceptation :** les tests du kernel créent des dizaines de
threads préemptés, qui dorment, se synchronisent et échangent des messages
par canaux ; le coût d'un aller-retour IPC est mesuré et journalisé.

**Limites connues :** un seul processeur.

## Phase 3 — Services système

- [x] Mécanisme de lancement des services : processus en espace
  utilisateur, appels système, handles et capacités, programmes chargés
  depuis l'initrd
- [x] Gestionnaire de services (`init`) et manifeste `services.conf`
- [x] Supervision (notification de fin, politique de redémarrage) et
  arrêt contrôlé (`STOP`, puis arrêt forcé passé un délai)
- [x] Service de console
- [x] Premiers services en espace utilisateur (`console`, `hello`,
  `crasher`)
- [x] Gestion des dépendances (ordre de lancement, attente de `READY`,
  cycles refusés)

**Critère d'acceptation :** `cargo xtask test` démarre une seconde fois
QEMU avec le système complet. Le service `selftest` attend que les
services exemples se stabilisent. Il vérifie l'état que rapporte `init` :
console en marche, `hello` terminé proprement, `crasher` abandonné après
deux redémarrages sur faute de page. Il vérifie aussi des garanties
d'isolation. Il demande ensuite l'arrêt : `init` arrête les services dans
l'ordre inverse, tue `stubborn` qui ignore la demande, journalise l'état
final et éteint la machine en succès.

**Limites connues :** un thread par processus ; pas encore de mémoire
partagée ni d'interruptions matérielles pour les drivers (Phase 4) ; les
programmes viennent de l'initrd, faute de système de fichiers.

## Phases suivantes

Phases 4 à 13 : voir le cahier des charges. Elles seront détaillées ici au
moment de leur démarrage.
