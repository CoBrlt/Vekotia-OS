# Conventions de développement

## Langues

- **Documentation** (`docs/`, README) : français.
- **Code, identifiants, commentaires, messages de log** : anglais, pour
  rester cohérent avec l'écosystème Rust et la documentation matérielle.

## Rust

- Toolchain **stable**, épinglée par `rust-toolchain.toml`. Aucune
  fonctionnalité nightly n'est utilisée ; en introduire une nécessite un ADR.
- Formatage : `cargo fmt` (configuration dans `rustfmt.toml`).
- Lints : définis au niveau du workspace (`[workspace.lints]`) ; chaque crate
  les hérite via `[lints] workspace = true`. `cargo xtask check` doit passer
  sans avertissement.
- Le kernel est analysé deux fois : avec la feature `ktest`, qui exerce
  toute son API, sans aucune tolérance ; et sans elle, en tolérant le code
  mort et les réexportations inutilisées, car certains services ne sont utilisés que par les tests tant que
  leurs premiers clients n'existent pas.
- Les crates du cœur (`boot`, `kernel`, `libs/*`) n'ont **aucune dépendance
  externe** pour l'instant (voir [ADR 0002](../adr/0002-dependances-externes.md)).
- Les bibliothèques `libs/*` sont `no_std` et testables sur l'hôte
  (`cargo test -p <crate>`) : la logique pure doit y vivre plutôt que dans le
  kernel.

### Code `unsafe`

- `unsafe_op_in_unsafe_fn` est interdit : chaque opération non sûre est dans
  un bloc `unsafe` explicite.
- Chaque bloc `unsafe` est précédé d'un commentaire `// SAFETY:` qui justifie
  pourquoi les invariants sont respectés.
- Chaque fonction `unsafe fn` documente ses préconditions dans une section
  `# Safety`.
- L'assembleur est confiné dans des modules dédiés (`arch/`), derrière des
  fonctions Rust minimales et documentées.

### Code dépendant de l'architecture

Tout ce qui est spécifique à x86_64 vit sous `kernel/src/arch/x86_64/`. Le
reste du kernel n'utilise que l'interface exposée par `arch`, afin de
préserver un portage ARM64 futur (cahier des charges §2.1).

## Git

### Branches

- `main` : toujours compilable, tests au vert.
- Travail sur des branches thématiques, fusionnées par pull request.

### Messages de commit

Format : `[type] résumé à l'impératif, en minuscules`, sur une ligne de
72 caractères au plus, suivi si besoin d'un corps expliquant le *pourquoi*.

| Type       | Usage                                               |
|------------|-----------------------------------------------------|
| `add`      | nouvelle fonctionnalité ou nouveau composant        |
| `update`   | évolution d'une fonctionnalité existante            |
| `fix`      | correction de bug                                   |
| `refactor` | restructuration sans changement de comportement     |
| `test`     | ajout ou modification de tests                      |
| `docs`     | documentation uniquement                            |
| `build`    | toolchain, outil de build, CI                       |
| `chore`    | maintenance diverse                                 |

Un commit = un changement cohérent qui compile et passe les tests. On
préfère plusieurs petits commits à un commit fourre-tout.
