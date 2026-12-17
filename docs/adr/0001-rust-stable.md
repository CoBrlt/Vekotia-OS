# ADR 0001 — Rust stable, sans fonctionnalité nightly

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Beaucoup de projets d'OS en Rust utilisent la toolchain *nightly* pour
`build-std`, `abi_x86_interrupt`, `naked_functions` ou les tests
personnalisés. Les fonctionnalités nightly peuvent changer ou disparaître,
ce qui rend les builds non reproductibles à long terme.

## Décision

Le projet utilise la toolchain **stable**, épinglée dans
`rust-toolchain.toml`, avec les cibles précompilées `x86_64-unknown-uefi`
(bootloader) et `x86_64-unknown-none` (kernel).

- Les points d'entrée d'interruption sont écrits en assembleur via
  `global_asm!`, stabilisé, plutôt qu'avec `extern "x86-interrupt"`.
- Les tests du kernel utilisent un harnais maison (feature Cargo), et non
  `custom_test_frameworks`.

## Conséquences

- Builds reproductibles avec une simple mise à jour de version épinglée.
- Un peu plus d'assembleur explicite, ce qui est conforme au cahier des
  charges (§4.2).
- L'introduction d'une fonctionnalité nightly nécessitera un nouvel ADR.
