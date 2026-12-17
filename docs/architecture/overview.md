# Vue d'ensemble de l'architecture

Ce document décrit l'architecture **telle qu'implémentée**. La vision cible
est dans le [cahier des charges](../cahier-des-charges.md).

## Chaîne de démarrage

```
 Firmware UEFI
      │  charge \EFI\BOOT\BOOTX64.EFI depuis la partition système (ESP)
      ▼
 vekotia-boot  (boot/)
      │  1. lit \vekotia\kernel.elf sur le même volume
      │  2. charge les segments PT_LOAD en mémoire physique
      │  3. construit les tables de pages du kernel
      │  4. collecte carte mémoire, framebuffer GOP, RSDP ACPI
      │  5. quitte les Boot Services (ExitBootServices)
      │  6. active les tables de pages, bascule de pile, saute au kernel
      ▼
 vekotia-kernel  (kernel/)
         point d'entrée `_start(&BootInfo)` en higher-half
```

Le contrat exact entre les deux étapes est le
[protocole de démarrage](boot-protocol.md).

## Composants

| Crate              | Cible                  | Rôle |
|--------------------|------------------------|------|
| `vekotia-boot`     | `x86_64-unknown-uefi`  | Application UEFI de démarrage |
| `vekotia-kernel`   | `x86_64-unknown-none`  | Microkernel |
| `vekotia-bootinfo` | toutes                 | Structures `#[repr(C)]` partagées boot ↔ kernel |
| `vekotia-elf`      | toutes                 | Validation et parcours d'images ELF64 |
| `vekotia-uefi`     | `x86_64-unknown-uefi`  | Liaisons UEFI (tables, protocoles, GUID) |
| `xtask`            | hôte                   | Orchestration du build et de QEMU |

Les dépendances vont toujours des binaires vers les bibliothèques ; les
bibliothèques ne dépendent jamais des binaires.

## Espace d'adressage virtuel du kernel

Le kernel utilise la moitié haute de l'espace canonique 48 bits.

| Plage de début            | Taille        | Contenu |
|---------------------------|---------------|---------|
| `0x0000_0000_0000_0000`   | ≤ 128 Tio     | Espace utilisateur (futur). Pendant le démarrage : identité de la mémoire physique, retirée par le kernel dès que l'allocateur de frames est prêt |
| `0xffff_8000_0000_0000`   | ≤ 64 Tio      | *HHDM* : projection directe de toute la mémoire physique |
| `0xffff_c000_0000_0000`   | ≤ 64 Gio      | Tas du kernel, étendu à la demande |
| `0xffff_e000_0000_0000`   | 4 Gio         | Piles des threads du kernel : emplacements de 64 Kio, page de garde non projetée en bas de chacun |
| `0xffff_ffff_8000_0000`   | 2 Gio         | Image du kernel (modèle de code `kernel`) |

- La **HHDM** (*higher-half direct map*) permet au kernel d'accéder à
  n'importe quelle adresse physique `p` via `p + HHDM_OFFSET`. Elle est
  construite par le bootloader avec des pages de 2 Mio.
- L'**image du kernel** est projetée avec des pages de 4 Kio en respectant
  les droits de chaque segment ELF (W^X, NX).
- Les constantes partagées avec le bootloader sont définies dans
  `libs/bootinfo` ; les régions privées du kernel dans
  `kernel/src/mm/layout.rs`.

## Gestion de la mémoire du kernel

| Couche | Module | Principe |
|--------|--------|----------|
| Frames physiques | `mm::frame` | Bitmap d'un bit par frame de 4 Kio, construite depuis la carte mémoire ; recherche *next-fit*, blocs contigus alignés possibles |
| Pagination | `arch::paging` | Tables à 4 niveaux manipulées via la HHDM ; `map`, `unmap`, `translate` sur n'importe quel espace d'adressage |
| Piles | `mm::stack` | 32 Kio projetées par thread, précédées d'une page de garde : un débordement provoque une faute au lieu d'une corruption |
| Tas | `mm::heap` | Liste libre triée par adresse, *first-fit* avec fusion des voisins ; croissance par projection de nouvelles frames. Alimente la crate `alloc` |

Ordre d'initialisation : GDT/TSS → IDT → allocateur de frames → retrait de
l'identité laissée par le bootloader → tas.

## Répartition kernel / espace utilisateur

Conformément au cahier des charges (§3.2), le kernel ne contiendra que :
ordonnancement, mémoire virtuelle, IPC, interruptions, synchronisation et
cycle de vie des processus. Les drivers, systèmes de fichiers, réseau et
services de haut niveau seront des processus en espace utilisateur. Toute
exception devra faire l'objet d'un ADR.
