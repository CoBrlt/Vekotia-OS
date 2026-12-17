# ADR 0007 — Handles et capacités

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

Le cahier des charges exige le moindre privilège (§3.3) : un service ne
doit pouvoir agir que sur ce qui lui a été explicitement confié. Les
services doivent aussi pouvoir distinguer leurs clients sans leur faire
confiance.

## Décision

- **Handles.** Un processus ne désigne un objet du kernel que par un
  *handle*, c'est-à-dire un indice dans sa table personnelle (256 au plus).
  Les objets sont l'émetteur ou le récepteur d'un canal, un processus
  (pour le terminer) et une plage de ports d'E/S. Il n'existe aucun espace
  de noms global.
- **Transmission.** Un processus obtient des handles de trois manières :
  de son parent au lancement (copiés dans l'ordre indiqué), en créant un
  objet, ou en dupliquant un handle qu'il possède déjà.
- **Réduction des droits.** On ne peut que réduire des droits, jamais les
  étendre. `ioport_grant` crée un handle sur une sous-plage de ports.
  `handle_dup` peut poser un **badge** sur la copie d'un émetteur qui n'en
  a pas.
- **Badges.** Le kernel écrit le badge de l'émetteur utilisé dans le
  champ `badge` de chaque message ; la valeur fournie par l'expéditeur est
  ignorée. Un serveur distribue des émetteurs badgés à ses clients et les
  identifie de façon infalsifiable. Le badge remplace l'un des six mots de
  charge utile du message défini par l'[ADR 0005](0005-ipc-initial.md).
- **Ports d'E/S.** `init` reçoit une capacité sur tous les ports et en
  donne à chaque driver la plage déclarée dans le manifeste. L'accès passe
  par des appels système ; la bitmap d'E/S du TSS, plus rapide, viendra si
  la performance l'exige.
- **Arrêt de la machine.** Seul le premier processus peut demander
  l'arrêt. Ce droit deviendra une capacité quand un service d'alimentation
  existera.

## Conséquences

- Les droits d'un service se lisent dans son manifeste : ce qui n'y est
  pas, il ne l'a pas. Le test système vérifie qu'un handle forgé est
  refusé et qu'un badge ne peut pas être usurpé.
- Fermer un handle, ou terminer un processus (ce qui ferme ses handles),
  ferme les canaux : le pair voit une déconnexion explicite.
- Les objets mémoire partagée et les interruptions matérielles
  s'ajouteront au même modèle en Phase 4.
