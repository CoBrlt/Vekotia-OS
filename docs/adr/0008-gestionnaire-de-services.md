# ADR 0008 — Gestionnaire de services dans `init`

- **Statut :** acceptée
- **Date :** 2026-12

## Contexte

La Phase 3 demande de lancer des services, de gérer leurs dépendances, de
les superviser, de les arrêter proprement et de diagnostiquer leur état.
Le kernel ne doit pas porter cette logique (§3.2).

## Décision

- **`init` est le gestionnaire.** C'est le seul processus lancé par le
  kernel ; si `init` se termine, le kernel arrête la machine en échec. Il
  lit un **manifeste** déclaratif `services.conf` (format INI, analysé par
  [`libs/manifest`](../../libs/manifest/src/lib.rs)). Pour chaque service,
  le manifeste indique le programme, les services requis, les capacités
  accordées et la politique de redémarrage.
- **Dépendances.** Un service démarre quand tous les services qu'il
  requiert ont signalé `READY`. Le manifeste est rejeté s'il contient une
  dépendance inconnue ou un cycle. L'arrêt se fait dans l'ordre inverse.
- **Boîtes de réception persistantes.** `init` crée et conserve le canal de
  réception de chaque service. Un service redémarré retrouve donc la même
  boîte, et ses clients gardent leurs émetteurs : un redémarrage est
  invisible pour eux. Les messages encore en attente sont traités par la
  nouvelle instance.
- **Disposition des handles.** 0 : émetteur vers `init` (badgé avec
  l'identité du service) ; 1 : boîte de réception ; ensuite, les
  émetteurs vers les services requis (badgés avec l'identité du client),
  puis les capacités accordées, dans l'ordre du manifeste.
- **Supervision.** `init` reçoit les notifications de fin du kernel sur le
  même canal que les requêtes, avec le badge du service. Il redémarre le
  service selon sa politique (`never`, `on-failure`, `always`) dans la
  limite de `max-restarts`, puis le déclare en échec.
- **Arrêt contrôlé.** Sur demande, chaque service reçoit `STOP` et dispose
  d'une seconde pour se terminer. Passé ce délai, il est tué. `init`
  journalise ensuite l'état final de chaque service, puis arrête la
  machine.
- **Diagnostic.** Tout service peut demander la table d'état (état,
  redémarrages, identifiant de processus, dernière fin). `init`
  journalise chaque transition.

## Conséquences

- Les services sont de simples programmes qui suivent un protocole court,
  fourni par `vekotia-rt::service`. Le test système le vérifie de bout en
  bout : dépendances, redémarrages, arrêt forcé d'un service récalcitrant,
  état final.
- Un service qui se termine proprement n'est pas relancé (avec
  `restart = never`), et les services qui le requièrent ne démarrent pas.
  Une notion de service « ponctuel » pourra s'ajouter si le besoin
  apparaît.
- Le manifeste vient de l'initrd ; il sera lu depuis le système de
  fichiers quand celui-ci existera.
