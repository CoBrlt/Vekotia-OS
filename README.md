# Vekotia OS

Système d'exploitation généraliste et indépendant pour x86_64, fondé sur un
**microkernel modulaire écrit en Rust**, démarré par un **bootloader UEFI
propriétaire**.

> **Statut :** Phases 0 à 2 terminées. Le bootloader UEFI charge le
> microkernel dans QEMU ; celui-ci gère interruptions, mémoire physique et
> virtuelle, tas, timer, threads préemptifs et échanges de messages entre
> threads. Voir la [roadmap](docs/roadmap.md) pour l'avancement détaillé.

## Démarrage rapide

Prérequis : `rustup`, `qemu-system-x86_64` et un firmware OVMF
(paquet `ovmf` sous Debian/Ubuntu). La toolchain Rust est épinglée par
[`rust-toolchain.toml`](rust-toolchain.toml).

```bash
cargo xtask run          # compile, assemble l'image et lance QEMU
cargo xtask test         # tests unitaires hôte + tests de démarrage dans QEMU
cargo xtask check        # formatage + clippy sur toutes les cibles
```

Le détail des commandes et options est décrit dans
[docs/development/building.md](docs/development/building.md).

## Organisation du dépôt

| Chemin            | Rôle                                                          |
|-------------------|---------------------------------------------------------------|
| `boot/`           | Bootloader UEFI (`BOOTX64.EFI`)                               |
| `kernel/`         | Microkernel (`kernel.elf`, higher-half)                       |
| `libs/bootinfo/`  | Protocole de démarrage partagé bootloader ↔ kernel            |
| `libs/elf/`       | Analyseur ELF64 minimal, `no_std`                             |
| `libs/heap/`      | Allocateur *first-fit* à liste libre, partagé kernel/utilisateur |
| `libs/uefi/`      | Liaisons UEFI minimales écrites pour le projet                |
| `xtask/`          | Outil de build : compilation, image ESP, QEMU, tests          |
| `docs/`           | Cahier des charges, architecture, ADR, guides de développement |

## Documentation

- [Cahier des charges et vision technique](docs/cahier-des-charges.md)
- [Vue d'ensemble de l'architecture](docs/architecture/overview.md)
- [Protocole de démarrage](docs/architecture/boot-protocol.md)
- [Décisions d'architecture (ADR)](docs/adr/)
- [Conventions de développement](docs/development/conventions.md)
- [Roadmap](docs/roadmap.md)

## Licence

Aucune licence n'est encore choisie (voir le cahier des charges, §13).
Tous droits réservés en attendant cette décision.
