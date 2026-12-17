# ADR 0005 — Premier mécanisme d'IPC : canaux bornés de messages fixes

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Dans un microkernel, l'IPC est le chemin critique : les drivers, systèmes
de fichiers et services seront des processus qui ne communiquent que par
elle (cahier des charges §3.2 et §3.4). La Phase 2 demande que plusieurs
tâches « communiquent de manière contrôlée », avant que l'espace
utilisateur et les appels système n'existent.

Les grandes familles possibles :

- **rendez-vous synchrone** (L4, seL4) : très rapide, mais l'émetteur
  bloque toujours jusqu'à la réception ;
- **files asynchrones** (ports Mach, canaux Zircon) : découplent émetteur
  et récepteur, au prix d'une copie et d'une mémoire tampon ;
- **mémoire partagée** : indispensable pour les gros volumes, mais
  nécessite un protocole de synchronisation par-dessus.

## Décision

Le premier mécanisme est un **canal borné, multi-producteurs /
consommateur unique**, transportant des **messages de taille fixe** :

- `Message` = une étiquette (`label`) + 6 mots de 64 bits, soit 7 mots :
  assez pour une requête ou une réponse courante, et transférables
  intégralement par registres lors des futurs appels système (révisé en
  phase 3 : l'un des 6 mots devient le `badge` posé par le kernel, voir
  [ADR 0007](0007-capacites.md)) ;
- capacité fixée à la création : un émetteur bloque quand le canal est
  plein, ce qui applique une contre-pression naturelle et borne la mémoire
  consommée par un client trop bavard ;
- le récepteur bloque quand le canal est vide ;
- la disparition de tous les émetteurs, ou du récepteur, est signalée
  comme une erreur explicite, base de la détection de panne d'un service.

Un échange requête/réponse s'obtient avec deux canaux (voir le test
`request_reply_round_trips`), qui mesure aussi le coût d'un aller-retour.

## Conséquences

- Les services pourront être écrits dès maintenant comme des threads du
  kernel communiquant par messages, puis déplacés en espace utilisateur
  sans changer leur protocole.
- Les gros transferts (blocs disque, images) passeront plus tard par de la
  mémoire partagée, référencée dans les messages.
- Restent à décider avant l'espace utilisateur (Phase 3/6) : la
  désignation des canaux par des *capabilities* (poignées non falsifiables
  et révocables), le transfert de droits dans un message, et un éventuel
  appel combiné « envoyer puis attendre la réponse » pour réduire le
  nombre de changements de contexte. Ces points feront l'objet d'un ADR
  dédié, appuyé sur des mesures.
