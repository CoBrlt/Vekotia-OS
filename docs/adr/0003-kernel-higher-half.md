# ADR 0003 — Kernel higher-half et projection directe de la mémoire physique

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Le kernel doit pouvoir réserver la moitié basse de l'espace d'adressage aux
processus utilisateurs, et accéder facilement à toute la mémoire physique
(tables de pages, structures du bootloader, MMIO).

## Décision

- Le kernel est lié à `0xffff_ffff_8000_0000` (`-C code-model=kernel`,
  `-C relocation-model=static`) et produit un ELF `ET_EXEC`.
- Le bootloader construit les tables de pages initiales :
  - projection de l'image du kernel avec des pages de 4 Kio et les droits
    de chaque segment ;
  - projection directe (*HHDM*) de toute la mémoire physique à
    `0xffff_8000_0000_0000`, en pages de 2 Mio ;
  - identité de la mémoire physique, nécessaire au bootloader pendant la
    bascule de `CR3`, que le kernel retirera.
- Le bootloader active `EFER.NXE` et `CR0.WP` avant de sauter au kernel.

## Conséquences

- Les adresses transmises dans `BootInfo` sont des adresses virtuelles
  directement utilisables par le kernel.
- Le kernel n'a pas besoin d'une phase d'amorçage en assembleur pour
  activer la pagination.
- Le bootloader porte la responsabilité de la première carte mémoire
  virtuelle : il est couvert par les tests de démarrage.
