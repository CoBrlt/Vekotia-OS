# Services en espace utilisateur

Ce document décrit comment les services sont lancés, reliés entre eux et
supervisés. Les raisons de ces choix sont dans les ADR
[0006](../adr/0006-espace-utilisateur.md),
[0007](../adr/0007-capacites.md) et
[0008](../adr/0008-gestionnaire-de-services.md).

## Démarrage

```
 kernel ──lance──► init (handle 0 : tous les ports d'E/S)
                    │ lit services.conf dans l'initrd
                    │ crée une boîte de réception par service
                    ▼
        console ──READY──► hello, crasher, … (qui requièrent console)
```

Tous les programmes sont dans l'initrd, à côté du manifeste. `cargo xtask`
compile chaque programme listé dans `USER_PROGRAMS` (`xtask/src/build.rs`)
et l'y range sous le nom de son binaire.

## Manifeste `services.conf`

```ini
[console]
grants = ioports 0x3f8 8     # capacités accordées
restart = always             # never (défaut), on-failure, always

[hello]
requires = console           # services prêts avant le lancement

[crasher]
requires = console
restart = on-failure
max-restarts = 2             # 3 par défaut
```

Clés acceptées : `program` (le nom du service par défaut), `requires`,
`grants`, `restart`, `max-restarts`. Toute erreur, qu'elle soit de syntaxe,
de valeur, de dépendance inconnue ou de cycle, est signalée avec son numéro
de ligne, et `init` arrête alors la machine.

## Handles reçus par un service

| Handle | Objet |
|--------|-------|
| 0 | Émetteur vers `init`, badgé avec l'identité du service |
| 1 | Boîte de réception du service |
| 2… | Émetteurs vers les services requis (dans l'ordre de `requires`), puis capacités de `grants` |

## Protocole avec `init`

Défini dans `vekotia-rt::service`.

| Message | Sens | Effet |
|---------|------|-------|
| `READY` | service → init | Le service est initialisé ; ceux qui le requièrent peuvent démarrer |
| `STATUS_REQUEST` | service → init | `init` répond par une suite de `STATUS_ENTRY` puis un `STATUS_END` |
| `SHUTDOWN_REQUEST` | service → init | Arrêt contrôlé du système, en succès ou en échec |
| `STOP` | init → service | Le service doit se terminer ; il est tué au bout d'une seconde |
| `PROCESS_EXITED` | kernel → init | Fin d'un processus, avec le badge du service et la cause |

États d'un service : `waiting` (attend ses dépendances), `starting`,
`running`, `stopping`, `exited` (terminé, ou arrêté à la demande) et
`failed` (terminé en erreur, ou abandonné après trop de redémarrages).

## Services fournis

| Programme | Rôle |
|-----------|------|
| `init` | Gestionnaire de services |
| `console` | Affiche les lignes de ses clients sur COM1, préfixées par leur nom (protocole `vekotia-rt::console`) |
| `hello` | Exemple : salue via la console, puis se termine |
| `crasher` | Exemple : provoque une faute de page, pour illustrer la supervision |
| `stubborn` | Test : ignore `STOP`, pour vérifier l'arrêt forcé |
| `selftest` | Test système : vérifie l'état des services et quelques garanties, puis demande l'arrêt |

`stubborn` et `selftest` ne sont déclarés que dans
`user/services.test.conf`, utilisé par `cargo xtask test`.

## Écrire un service

```rust
#![no_std]
#![no_main]

use vekotia_rt::console::Console;
use vekotia_rt::service::Service;

vekotia_rt::entry!(main);

fn main() {
    let service = Service::connect();
    let mut console = Console::new(service.dependency(0), "exemple");
    let _ = service.ready();
    // … traiter les messages de service.inbox() …
    service.wait_for_stop()
}
```

Il reste à ajouter la crate au workspace et à `USER_PROGRAMS`, puis à
déclarer le service dans `user/services.conf`.
