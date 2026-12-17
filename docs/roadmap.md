# Roadmap et avancement

Suivi des phases définies dans le [cahier des charges](cahier-des-charges.md)
(§12.3). Une case n'est cochée que lorsque la fonctionnalité est
implémentée **et** couverte par un test reproductible.

## Phase 0 — Spécifications et fondations

- [x] Nom du projet : *Vekotia OS*
- [ ] Organisation du dépôt (workspace Cargo, `docs/`, `xtask/`)
- [x] Conventions de code et de commit
- [ ] Toolchain Rust stable épinglée, cibles `x86_64-unknown-uefi` / `x86_64-unknown-none`
- [ ] Build reproductible et lancement QEMU automatisés (`cargo xtask`)
- [ ] Intégration continue

## Phase 1 — Démarrage UEFI

- [ ] Bootloader UEFI propriétaire minimal
- [ ] Chargement du kernel ELF depuis l'ESP
- [ ] Transmission des informations de démarrage (`BootInfo` v1)
- [ ] Sortie série du kernel
- [ ] Démarrage fiable et testé automatiquement dans QEMU

**Critère d'acceptation :** `cargo xtask test` démarre QEMU, le kernel
valide le `BootInfo` et signale son succès via `isa-debug-exit`.

## Phase 2 — Fondations du microkernel

- [ ] Initialisation CPU x86_64 (GDT, TSS)
- [ ] Exceptions et interruptions (IDT)
- [ ] Allocateur de mémoire physique
- [ ] Gestion de la mémoire virtuelle et espaces d'adressage
- [ ] Tas du kernel
- [ ] Timer et interruptions matérielles (APIC)
- [ ] Tâches, threads et ordonnanceur initial
- [ ] Primitives IPC

## Phases suivantes

Phases 3 à 13 : voir le cahier des charges. Elles seront détaillées ici au
moment de leur démarrage.
