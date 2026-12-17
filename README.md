# Vekotia OS

Système d'exploitation généraliste et indépendant pour x86_64, fondé sur un
**microkernel modulaire écrit en Rust**, démarré par un **bootloader UEFI
propriétaire**.

> **Statut :** Phases 0 à 3 terminées. Le bootloader UEFI charge le
> microkernel et une archive initiale dans QEMU. Le microkernel gère
> interruptions, mémoire, threads préemptifs, IPC et processus isolés en
> espace utilisateur, avec des capacités. Il lance `init`, un
> gestionnaire de services qui démarre la console et les autres services
> selon leurs dépendances, les supervise et les arrête proprement. Voir
> la [roadmap](docs/roadmap.md) pour l'avancement détaillé.

## Démarrage rapide

Prérequis : `rustup`, `qemu-system-x86_64` et un firmware OVMF
(paquet `ovmf` sous Debian/Ubuntu). La toolchain Rust est épinglée par
[`rust-toolchain.toml`](rust-toolchain.toml).

```bash
cargo xtask run          # compile, assemble l'image et lance QEMU
cargo xtask test         # tests unitaires hôte, tests du kernel et test système dans QEMU
cargo xtask check        # formatage + clippy sur toutes les cibles
```

Le détail des commandes et options est décrit dans
[docs/development/building.md](docs/development/building.md).

## Organisation du dépôt

| Chemin            | Rôle                                                          |
|-------------------|---------------------------------------------------------------|
| `boot/`           | Bootloader UEFI (`BOOTX64.EFI`)                               |
| `kernel/`         | Microkernel (`kernel.elf`, higher-half)                       |
| `libs/abi/`       | Contrat des appels système, partagé kernel ↔ programmes       |
| `libs/bootinfo/`  | Protocole de démarrage partagé bootloader ↔ kernel            |
| `libs/elf/`       | Analyseur ELF64 minimal, `no_std`                             |
| `libs/heap/`      | Allocateur *first-fit* à liste libre, partagé kernel/utilisateur |
| `libs/initrd/`    | Format de l'archive initiale chargée par le bootloader        |
| `libs/manifest/`  | Manifeste des services : déclaration et dépendances           |
| `libs/uefi/`      | Liaisons UEFI minimales écrites pour le projet                |
| `user/`           | Programmes utilisateur : runtime `rt`, `init`, services       |
| `xtask/`          | Outil de build : compilation, image ESP, QEMU, tests          |
| `docs/`           | Cahier des charges, architecture, ADR, guides de développement |

## Documentation

- [Cahier des charges et vision technique](docs/cahier-des-charges.md)
- [Vue d'ensemble de l'architecture](docs/architecture/overview.md)
- [Protocole de démarrage](docs/architecture/boot-protocol.md)
- [Services en espace utilisateur](docs/architecture/services.md)
- [Décisions d'architecture (ADR)](docs/adr/)
- [Conventions de développement](docs/development/conventions.md)
- [Roadmap](docs/roadmap.md)

## Licence

Aucune licence n'est encore choisie (voir le cahier des charges, §13).
Tous droits réservés en attendant cette décision.
