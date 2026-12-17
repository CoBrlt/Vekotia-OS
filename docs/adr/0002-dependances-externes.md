# ADR 0002 — Aucune dépendance externe dans le cœur du système

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Le cahier des charges demande que les composants fondamentaux soient
développés par le projet lorsque c'est pertinent (§1.2), tout en autorisant
la réutilisation de code sous licence compatible. Des crates comme `uefi`,
`x86_64` ou `goblin` existent mais introduisent des API qui évoluent, des
choix de conception étrangers au projet et des questions de licence encore
ouvertes (§13).

## Décision

Pour la phase de fondation, `boot`, `kernel` et `libs/*` n'ont **aucune
dépendance externe**. Les liaisons UEFI, l'analyse ELF et les abstractions
x86_64 sont écrites dans le dépôt, limitées à ce qui est utilisé.

`xtask` (outil hôte) peut utiliser des crates externes si le besoin le
justifie ; il n'en utilise aucune pour l'instant.

## Conséquences

- Maîtrise complète du code exécuté au démarrage et dans le kernel, et
  aucune contrainte de licence tierce.
- Travail supplémentaire, volontairement borné au strict nécessaire.
- Cette décision sera réévaluée au cas par cas (pile réseau, drivers GPU,
  compression…) via de nouveaux ADR.
