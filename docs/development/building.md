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
| `cargo xtask build` | Compile bootloader et kernel, assemble l'ESP dans `build/esp/` |
| `cargo xtask run` | `build` puis démarre QEMU (fenêtre + série sur le terminal) |
| `cargo xtask check` | `cargo fmt --check` et `clippy -D warnings` sur chaque cible |

Options :

- `--release` : build optimisé ;
- `--headless` : pas de fenêtre QEMU, seulement la console série ;
- `--gdb` : QEMU démarre en pause avec un serveur GDB sur le port 1234.

Pour quitter QEMU en mode `--headless` : `Ctrl+A` puis `X` n'est pas
disponible (la série est branchée sur `stdio`) ; utiliser `Ctrl+C`.

## Image de démarrage

`build/esp/` est un répertoire que QEMU expose comme un disque FAT
(`-drive file=fat:rw:…`). Son contenu suit le
[protocole de démarrage](../architecture/boot-protocol.md) :

```
build/esp/
├── EFI/BOOT/BOOTX64.EFI   bootloader
└── vekotia/kernel.elf     kernel
```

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
