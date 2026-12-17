# Décisions d'architecture (ADR)

Chaque décision structurante est consignée dans un fichier numéroté
`NNNN-titre.md` avec : contexte, décision, conséquences. Une décision n'est
jamais réécrite : elle est remplacée par un nouvel ADR qui la référence.

| N° | Titre | Statut |
|----|-------|--------|
| [0001](0001-rust-stable.md) | Rust stable, sans fonctionnalité nightly | Acceptée |
| [0002](0002-dependances-externes.md) | Aucune dépendance externe dans le cœur du système | Acceptée |
| [0003](0003-kernel-higher-half.md) | Kernel higher-half et projection directe de la mémoire physique | Acceptée |
| [0004](0004-xtask.md) | Outil de build `xtask` en Rust | Acceptée |
| [0005](0005-ipc-initial.md) | Premier mécanisme d'IPC : canaux bornés de messages fixes | Acceptée |
| [0006](0006-espace-utilisateur.md) | Espace utilisateur et appels système | Acceptée |
| [0007](0007-capacites.md) | Handles et capacités | Acceptée |
| [0008](0008-gestionnaire-de-services.md) | Gestionnaire de services dans `init` | Acceptée |
