# Vue d'ensemble de l'architecture

Ce document décrit l'architecture **telle qu'implémentée**. La vision cible
est dans le [cahier des charges](../cahier-des-charges.md).

## Chaîne de démarrage

```
 Firmware UEFI
      │  charge \EFI\BOOT\BOOTX64.EFI depuis la partition système (ESP)
      ▼
 vekotia-boot  (boot/)
      │  1. lit \vekotia\kernel.elf et \vekotia\initrd.img sur le même volume
      │  2. charge les segments PT_LOAD en mémoire physique
      │  3. construit les tables de pages du kernel
      │  4. collecte carte mémoire, framebuffer GOP, RSDP ACPI
      │  5. quitte les Boot Services (ExitBootServices)
      │  6. active les tables de pages, bascule de pile, saute au kernel
      ▼
 vekotia-kernel  (kernel/)
      │  point d'entrée `_start(&BootInfo)` en higher-half
      │  initialise le matériel, puis lance `init` depuis l'initrd
      ▼
 init  (user/init, espace utilisateur)
         gestionnaire de services : lance et supervise les services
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
| `vekotia-heap`     | toutes                 | Allocateur à liste libre (tas du kernel et des processus) |
| `vekotia-initrd`   | toutes                 | Format de l'archive initiale |
| `vekotia-abi`      | toutes                 | Contrat des appels système : numéros, erreurs, `Message` |
| `vekotia-manifest` | toutes                 | Manifeste des services, dépendances, ordre de lancement |
| `vekotia-rt`       | `x86_64-unknown-none`  | Exécution des programmes : point d'entrée, tas, appels système, protocoles |
| `init`, `console`… | `x86_64-unknown-none`  | Programmes utilisateur (`user/`), voir [services](services.md) |
| `xtask`            | hôte                   | Orchestration du build et de QEMU |

Les dépendances vont toujours des binaires vers les bibliothèques ; les
bibliothèques ne dépendent jamais des binaires.

## Espace d'adressage virtuel

Le kernel utilise la moitié haute de l'espace canonique 48 bits, partagée
par tous les espaces d'adressage ; chaque processus a sa propre moitié
basse.

| Plage de début            | Taille        | Contenu |
|---------------------------|---------------|---------|
| `0x0000_0000_0040_0000`   | < 16 Tio      | Image du programme (segments ELF, alignés sur des pages) |
| `0x0000_1000_0000_0000`   | ≤ 256 Mio     | Tas du processus, étendu par `memory_grow` |
| `0x0000_7fff_fffe_f000`   | 64 Kio        | Pile du processus (sommet à `0x0000_7fff_ffff_f000`) |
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
  `libs/bootinfo`, les régions privées du kernel dans
  `kernel/src/mm/layout.rs` et celles des processus dans
  `kernel/src/process/loader.rs`.
- Pendant le démarrage, la moitié basse contient l'identité de la mémoire
  physique, que le kernel retire dès que l'allocateur de frames est prêt.
  Il crée ensuite une table pour chaque entrée de la moitié haute du
  PML4, que les espaces des processus copient.

## Gestion de la mémoire du kernel

| Couche | Module | Principe |
|--------|--------|----------|
| Frames physiques | `mm::frame` | Bitmap d'un bit par frame de 4 Kio, construite depuis la carte mémoire ; recherche *next-fit*, blocs contigus alignés possibles |
| Pagination | `arch::paging` | Tables à 4 niveaux manipulées via la HHDM ; `map`, `unmap`, `translate` sur n'importe quel espace d'adressage ; création et destruction des espaces des processus |
| Piles | `mm::stack` | 32 Kio projetées par thread, précédées d'une page de garde : un débordement provoque une faute au lieu d'une corruption |
| Tas | `mm::heap`, `libs/heap` | Liste libre triée par adresse, *first-fit* avec fusion des voisins ; croissance par projection de nouvelles frames. Alimente la crate `alloc` |

## Threads et ordonnancement

| Élément | Module | Principe |
|---------|--------|----------|
| Commutation de contexte | `arch::context` | Assembleur minimal : sauvegarde des registres *callee-saved* sur la pile, échange de `rsp` |
| Threads | `task` | Pile gardée propre, corps `FnOnce` exécuté une fois, `JoinHandle` pour attendre la fin |
| Ordonnanceur | `task::scheduler` | Tourniquet préemptif : tranche de 2 ticks (20 ms), thread *idle* quand rien n'est prêt |
| Attente | `task::WaitQueue` | Enregistrement puis blocage atomiques (interruptions masquées) : aucun réveil perdu ; délai maximal et interruption (pour terminer un processus) |
| IPC | `ipc` | Canaux bornés de messages de 7 mots, voir [ADR 0005](../adr/0005-ipc-initial.md) |
| Processus | `process` | Espace d'adressage, un thread, table de handles ; chargement ELF, fin sur exception ou `kill`, notification de fin |
| Appels système | `arch::syscall`, `syscall` | Entrée `syscall`/`sysret`, vérification des pointeurs utilisateur, voir [ADR 0006](../adr/0006-espace-utilisateur.md) |
| Temps | `time` | Ticks du timer APIC à 100 Hz, `sleep_ms` bloquant pour les threads |

Le contexte de démarrage devient le thread `kmain`, qui lance `init` puis
attend sa fin. Un thread terminé est libéré (pile comprise) par le thread
qui lui succède sur le processeur. Le thread d'un processus est un thread
du kernel qui passe en mode utilisateur ; il retrouve sa pile kernel à
chaque appel système ou interruption.

Les verrous tournants (`SpinLock`) masquent les interruptions tant qu'ils
sont tenus : un thread ne peut donc jamais être préempté en tenant un
verrou. Le tout ne gère pour l'instant qu'un seul processeur.

## Ordre d'initialisation

1. Port série (console de diagnostic)
2. Validation du `BootInfo`
3. GDT/TSS, IDT, point d'entrée `syscall`
4. Allocateur de frames, retrait de l'identité laissée par le bootloader,
   partage de la moitié haute, tas
5. Ordonnanceur (`kmain` + `idle`)
6. APIC local, timer, activation des interruptions
7. Lancement d'`init` depuis l'initrd

## Répartition kernel / espace utilisateur

Conformément au cahier des charges (§3.2), le kernel ne contiendra que :
ordonnancement, mémoire virtuelle, IPC, interruptions, synchronisation et
cycle de vie des processus. Les drivers, systèmes de fichiers, réseau et
services de haut niveau sont des processus en espace utilisateur : le
premier driver, la console série, l'est déjà. Toute exception devra faire
l'objet d'un ADR.

Le kernel garde son propre accès au port série pour son journal de
diagnostic. Les services y écrivent aussi (appel `log`), et leur sortie
normale passe par le service `console`.
