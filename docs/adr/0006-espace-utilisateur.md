# ADR 0006 — Espace utilisateur et appels système

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

La Phase 3 demande des services en espace utilisateur. Il faut donc des
processus isolés, une manière d'y entrer et d'en sortir, et un format de
programmes, alors qu'aucun système de fichiers n'existe encore.

## Décision

- **Processus.** Un processus possède un espace d'adressage propre et,
  pour l'instant, un seul thread. Son programme est un exécutable ELF64
  statique (`ET_EXEC`), lié à `0x40_0000` par
  [`user/user.ld`](../../user/user.ld), dont chaque segment commence sur
  une page. La pile (64 Kio) est en haut de la moitié basse et le tas,
  à `0x1000_0000_0000`, grandit par l'appel `memory_grow`.
- **Moitié kernel partagée.** Au démarrage, chaque entrée de la moitié
  haute du PML4 reçoit une table. Un nouvel espace d'adressage copie ces
  256 entrées une fois pour toutes et voit aussi les projections ajoutées
  plus tard par le kernel. L'ordonnanceur recharge CR3 seulement quand
  l'espace du thread suivant diffère de l'espace actif.
- **Entrée par `syscall`.** Le numéro est dans `rax`, cinq arguments dans
  `rdi`, `rsi`, `rdx`, `r10` et `r8`. Au retour, `rax` vaut 0 ou un code
  d'erreur, et `rdx` contient le résultat. La crate
  [`libs/abi`](../../libs/abi/src/lib.rs) est la seule définition de ce
  contrat, partagée par le kernel et les programmes.
- **Pile kernel.** `syscall` ne change pas de pile. L'ordonnanceur publie
  la pile du thread élu à la fois dans le TSS (`rsp0`, pour les
  interruptions) et dans une variable lue par le point d'entrée. Sur un
  seul processeur, une variable globale suffit ; il faudra une zone
  par CPU (`swapgs`) avec le SMP.
- **Mémoire utilisateur.** Le kernel ne déréférence jamais un pointeur
  utilisateur. Il parcourt les tables du processus page par page, vérifie
  les droits `USER` (et `WRITABLE` pour écrire), puis copie via la HHDM.
  Un mauvais pointeur produit donc `BadAddress`, jamais une faute du
  kernel. Ce choix évite aussi de dépendre de SMAP.
- **Fin d'un processus.** Elle a toujours lieu sur le thread du processus.
  Une exception CPU en mode utilisateur termine le processus. Un `kill`
  marque le processus et interrompt ses attentes ; le thread se termine
  au prochain retour vers l'espace utilisateur, depuis un appel système ou
  une interruption.
- **Programmes dans l'initrd.** En attendant un système de fichiers, le
  bootloader charge une archive `initrd.img` (protocole de démarrage v2).
  Le kernel y prend `init`, puis les processus y prennent les programmes
  qu'ils lancent.

## Conséquences

- Les processus sont isolés : un service fautif est terminé sans
  conséquence pour le kernel ni pour les autres. Les tests du kernel le
  vérifient avec de petits programmes écrits en assembleur.
- Le coût d'un appel système reste celui d'un appel de fonction, plus la
  vérification des pointeurs. Les messages sont copiés depuis la mémoire
  utilisateur ; les passer par registres sera une optimisation ultérieure.
- Les processus multi-threads, le SMP et le chargement depuis un vrai
  système de fichiers demanderont de revoir le lien entre thread et
  processus, la zone par CPU et la source des programmes.
