# Protocole de démarrage Vekotia — version 2

Contrat binaire entre `vekotia-boot` et `vekotia-kernel`. Son
implémentation de référence est la crate
[`libs/bootinfo`](../../libs/bootinfo/src/lib.rs) ; en cas de divergence,
le code fait foi et ce document doit être corrigé.

## Fichiers sur la partition système (ESP)

| Chemin                    | Contenu |
|---------------------------|---------|
| `\EFI\BOOT\BOOTX64.EFI`   | Bootloader (chemin de repli standard UEFI) |
| `\vekotia\kernel.elf`     | Image du kernel (obligatoire) |
| `\vekotia\initrd.img`     | Archive initiale au format [`libs/initrd`](../../libs/initrd/src/lib.rs) (facultative) |

## Archive initiale (initrd)

Le bootloader charge `\vekotia\initrd.img` tel quel, sans l'interpréter,
dans des pages de type `Modules`, et en transmet l'adresse HHDM et la
taille dans `BootInfo.initrd`. Si le fichier est absent, `initrd` vaut
`Module::NONE` (adresse et taille nulles). Le kernel valide le format.

## Image du kernel

- ELF64, little-endian, `EM_X86_64`, type `ET_EXEC`.
- Seuls les segments `PT_LOAD` sont chargés. Ils doivent être alignés sur
  4 Kio et situés dans la plage `KERNEL_BASE..` (`0xffff_ffff_8000_0000`).
- Les droits de chaque page suivent les drapeaux du segment : `PF_W` donne
  l'écriture, l'absence de `PF_X` donne `NX`.
- La partie `p_memsz - p_filesz` (BSS) est mise à zéro.

## État du processeur à l'entrée du kernel

Le bootloader appelle le point d'entrée ELF (`e_entry`) avec la convention
System V AMD64 :

```rust
extern "sysv64" fn _start(boot_info: &'static BootInfo) -> !
```

| Élément        | Valeur |
|----------------|--------|
| Mode           | Long mode 64 bits, CPL 0 |
| `RDI`          | Adresse virtuelle (HHDM) du `BootInfo` |
| `RSP`          | `BootInfo.stack.top`, aligné sur 16 octets, adresse de retour factice à 0 |
| `CR3`          | Tables de pages construites par le bootloader |
| `CR0.WP`, `EFER.NXE` | Activés |
| Interruptions  | Masquées (`RFLAGS.IF = 0`) |
| GDT / IDT      | Celles du firmware : le kernel doit installer les siennes avant tout |
| Boot Services  | Terminés (`ExitBootServices` a réussi) |

## Espace d'adressage initial

| Projection | Granularité | Description |
|------------|-------------|-------------|
| Identité `0..max_phys` | 2 Mio | Nécessaire à la bascule ; à retirer par le kernel |
| HHDM `HHDM_OFFSET + p` | 2 Mio | Toute la mémoire physique, au minimum 4 Gio |
| Image kernel | 4 Kio | Segments `PT_LOAD` avec leurs droits |

`max_phys` est la fin de la plus haute région de la carte mémoire UEFI,
arrondie à 2 Mio, et au moins `HHDM_MIN_SIZE` (4 Gio).

## Structure `BootInfo`

Toutes les adresses sont virtuelles (HHDM), sauf les champs suffixés
`_phys`.

| Champ                     | Type          | Description |
|---------------------------|---------------|-------------|
| `magic`                   | `u64`         | `"VEKOBOOT"` en little-endian |
| `version`                 | `u32`         | `2` |
| `size`                    | `u32`         | `size_of::<BootInfo>()` côté bootloader |
| `memory_map`              | `MemoryMap`   | Tableau de `MemoryRegion` |
| `physical_memory_offset`  | `u64`         | `HHDM_OFFSET` |
| `kernel`                  | `KernelImage` | Bases physique/virtuelle et taille de l'image |
| `stack`                   | `Stack`       | Bornes de la pile initiale (64 Kio) |
| `framebuffer`             | `Framebuffer` | Framebuffer GOP, `format = None` si absent |
| `rsdp_phys`               | `u64`         | RSDP ACPI 2.0 (ou 1.0 à défaut), 0 si absent |
| `initrd`                  | `Module`      | Adresse HHDM et taille de l'initrd, nulles si absent |

### Carte mémoire

Chaque `MemoryRegion` (24 octets) contient `start`, `len` (multiples de
4 Kio) et `kind`. Les régions sont triées, disjointes, et les régions
adjacentes de même type sont fusionnées.

| `kind` | Signification | Correspondance UEFI |
|--------|---------------|---------------------|
| `Usable` | RAM libre | `ConventionalMemory` |
| `BootloaderReclaimable` | Libérable une fois le `BootInfo` exploité | `LoaderCode/Data`, `BootServicesCode/Data` |
| `Kernel` | Segments du kernel | type OEM du bootloader |
| `KernelStack` | Pile initiale | type OEM du bootloader |
| `PageTables` | Tables de pages actives | type OEM du bootloader |
| `BootInfo` | `BootInfo` et carte mémoire | type OEM du bootloader |
| `Modules` | Initrd | type OEM du bootloader |
| `AcpiReclaimable` | Tables ACPI | `ACPIReclaimMemory` |
| `AcpiNvs` | À préserver | `ACPIMemoryNVS` |
| `FirmwareRuntime` | Runtime Services, à préserver | `RuntimeServicesCode/Data` |
| `Mmio` | E/S projetées en mémoire | `MemoryMappedIO`, `MemoryMappedIOPortSpace` |
| `Unusable` | Mémoire défectueuse | `UnusableMemory` |
| `Reserved` | Tout le reste | autres types |

## Évolution

Toute modification de la disposition d'une structure impose d'incrémenter
`BOOTINFO_VERSION`. Le kernel refuse de démarrer si la version ne
correspond pas exactement. Le test `layout_is_stable` de `libs/bootinfo`
détecte les changements involontaires.

| Version | Changement |
|---------|------------|
| 1 | Version initiale |
| 2 | Champ `initrd` et type de région `Modules` |
