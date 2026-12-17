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
- [x] Transmission des informations de démarrage (`BootInfo` v1)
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

**Limites connues :** un seul processeur ; threads du kernel uniquement
(pas encore d'espace utilisateur ni d'appels système).

## Phases suivantes

Phases 3 à 13 : voir le cahier des charges. Elles seront détaillées ici au
moment de leur démarrage.
