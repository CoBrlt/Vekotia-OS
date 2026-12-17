# Compiler, lancer et tester

## Prérequis

| Outil | Rôle | Installation (Debian/Ubuntu) |
|-------|------|------------------------------|
| `rustup` | Installe la toolchain épinglée par `rust-toolchain.toml` | <https://rustup.rs> |
| `qemu-system-x86_64` | Machine virtuelle de test | `apt install qemu-system-x86` |
| OVMF | Firmware UEFI pour QEMU | `apt install ovmf` |

La toolchain et les cibles (`x86_64-unknown-uefi`, `x86_64-unknown-none`)
sont installées automatiquement par `rustup` au premier `cargo` lancé dans
le dépôt.

Si OVMF n'est pas trouvé dans les emplacements usuels, indiquer ses images
avec les variables `OVMF_CODE` et `OVMF_VARS`.

## Commandes

Tout passe par `cargo xtask` (voir [ADR 0004](../adr/0004-xtask.md)) :

| Commande | Effet |
|----------|-------|
| `cargo xtask build` | Compile bootloader, kernel et programmes utilisateur, assemble l'ESP dans `build/esp/` |
| `cargo xtask run` | `build` puis démarre QEMU (fenêtre + série sur le terminal) |
| `cargo xtask test` | Tests unitaires hôte des bibliothèques, puis tests du kernel et test système dans QEMU |
| `cargo xtask check` | `cargo fmt --check` et `clippy -D warnings` sur chaque cible |

Options :

- `--release` : build optimisé ;
- `--headless` : pas de fenêtre QEMU, seulement la console série ;
- `--gdb` : QEMU démarre en pause avec un serveur GDB sur le port 1234.

Pour quitter QEMU en mode `--headless` : `Ctrl+A` puis `X` n'est pas
disponible (la série est branchée sur `stdio`) ; utiliser `Ctrl+C`.

## Tests

`cargo xtask test` enchaîne trois niveaux de tests :

1. **Tests unitaires hôte** (`cargo test`) des crates `libs/*`, de
   `vekotia-rt` et de `xtask` : toute la logique pure (analyse ELF, carte
   mémoire, manifeste, encodage des messages…) y est testée sans machine
   virtuelle.
2. **Tests du kernel** : le kernel est compilé avec la feature `ktest` et
   démarré dans QEMU, sans fenêtre, avec le périphérique `isa-debug-exit`.
   Après son initialisation, il exécute chaque test déclaré avec
   `ktest!` puis termine QEMU avec le code 33 (succès) ou 35 (échec, y
   compris en cas de panique). Au-delà de 120 s, le test est considéré
   comme bloqué. Les tests des processus y lancent de petits programmes
   écrits en assembleur.
3. **Test système** : le kernel normal démarre avec le manifeste
   `user/services.test.conf`. Le service `selftest` vérifie l'état des
   services puis demande l'arrêt, ce qui termine QEMU avec le code 33 en
   cas de succès. `xtask` vérifie aussi que la sortie contient les
   étapes clés : lancement, redémarrages, arrêt forcé, état final. Voir
   [services](../architecture/services.md).

Déclarer un test du kernel, dans n'importe quel module :

```rust
crate::ktest!(fn frame_allocator_returns_aligned_frames() {
    let frame = allocate_frame().unwrap();
    assert_eq!(frame % 4096, 0);
});
```

Le code d'un test n'est compilé qu'avec la feature `ktest` : il n'alourdit
pas le kernel normal.

## Image de démarrage

`build/esp/` est un répertoire que QEMU expose comme un disque FAT
(`-drive file=fat:rw:…`). Son contenu suit le
[protocole de démarrage](../architecture/boot-protocol.md) :

```
build/esp/
├── EFI/BOOT/BOOTX64.EFI   bootloader
└── vekotia/
    ├── kernel.elf         kernel
    └── initrd.img         programmes utilisateur et services.conf
```

Les programmes utilisateur (`user/*`) visent la même cible que le kernel,
`x86_64-unknown-none`, mais avec d'autres options de compilation :
modèle de code par défaut et script d'édition de liens `user/user.ld`.
`xtask` les compile donc dans un répertoire séparé, `target/user/`.

## Déboguer

```bash
cargo xtask run --gdb
```

puis, dans un autre terminal :

```bash
gdb target/x86_64-unknown-none/debug/vekotia-kernel -ex 'target remote :1234'
```

Le kernel étant lié à son adresse définitive, les symboles sont utilisables
directement (`break _start`).
