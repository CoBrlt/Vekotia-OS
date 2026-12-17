# ADR 0004 — Outil de build `xtask` en Rust

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Le build combine plusieurs cibles (UEFI, bare-metal, hôte), l'assemblage
d'une partition ESP et le lancement de QEMU avec OVMF. Des scripts shell ou
un Makefile seraient peu portables et difficiles à tester.

## Décision

Le build est orchestré par un binaire Rust `xtask` dans le workspace,
invoqué via l'alias Cargo `cargo xtask <commande>`. Il n'utilise que la
bibliothèque standard.

## Conséquences

- Une seule toolchain requise pour le build (plus QEMU et OVMF pour
  l'exécution).
- Le même outil est utilisé en local et en intégration continue.
