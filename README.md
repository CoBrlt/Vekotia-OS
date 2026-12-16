# Projet d'OS --- Cahier des charges et vision technique

> **Statut :** document de cadrage initial --- version 0.1\
> **Architecture cible :** système d'exploitation indépendant x86_64,
> fondé sur un microkernel modulaire en Rust, avec environnement
> graphique propriétaire et compatibilité applicative Windows à long
> terme.\
> **Principe directeur :** concevoir une architecture cohérente et
> extensible, puis livrer le système progressivement, avec des objectifs
> fonctionnels vérifiables à chaque étape.

------------------------------------------------------------------------

## 1. Vision du projet

Le projet vise à créer un véritable système d'exploitation généraliste,
indépendant de Windows et de Linux, destiné à terme aux PC, stations de
travail et serveurs.

Il ne s'agit pas uniquement de réaliser un kernel expérimental ou un
système minimal pour apprendre. L'ambition est de construire
progressivement un OS complet, utilisable au quotidien, doté de ses
propres composants fondamentaux, de son environnement graphique, de ses
API, de son système de fichiers, de son gestionnaire d'applications et
de son écosystème logiciel.

À long terme, le système doit pouvoir devenir une alternative crédible à
Windows et Linux sur certains marchés, avec une compatibilité aussi
large que possible avec les applications Windows x86_64.

Le projet doit conserver plusieurs possibilités d'évolution : -
développement communautaire et ouverture éventuelle du code ; - création
d'une offre commerciale ; - distribution d'éditions ou de services
adaptés à différents usages ; - constitution progressive d'un écosystème
logiciel propriétaire.

Aucune décision définitive n'est encore prise concernant la licence, le
modèle économique ou la répartition entre composants open source et
propriétaires.

### 1.1 Objectifs prioritaires

Les priorités retenues sont : 1. **Performance** --- limiter les coûts
inutiles, optimiser les chemins critiques et assurer une bonne
réactivité. 2. **Fiabilité** --- isoler les composants, limiter les
pannes en cascade et rendre le système récupérable. 3. **Compatibilité**
--- prendre en charge une large gamme de matériels, de formats de
fichiers et, à terme, d'applications Windows. 4. **Facilité
d'utilisation** --- proposer un système cohérent et accessible, avec un
environnement graphique soigné. 5. **Évolutivité** --- permettre l'ajout
ou le remplacement de composants sans devoir réécrire l'ensemble du
système. 6. **Modularité** --- découper les fonctionnalités en services
et modules clairement délimités. 7. **Innovation** --- développer des
technologies et interfaces propres au projet. 8. **Confidentialité et
sécurité** --- intégrer les protections progressivement, sans sacrifier
les fondations nécessaires à leur évolution.

La sécurité est une priorité importante, même si la première version ne
cherchera pas à implémenter immédiatement toutes les protections
avancées.

### 1.2 Principes de conception

-   Le système doit être indépendant de Linux : Linux ne constitue ni
    son kernel ni une dépendance obligatoire à l'exécution.
-   Les composants fondamentaux doivent être développés spécifiquement
    pour l'OS lorsque cela est pertinent.
-   La réutilisation de code, de bibliothèques, de spécifications et de
    drivers existants est autorisée lorsque les licences le permettent
    et que l'intégration est techniquement viable.
-   Les frontières entre kernel, services système, drivers et
    applications doivent être explicites.
-   Les interfaces internes doivent être documentées et versionnées
    autant que possible.
-   Le système doit être testable dans une machine virtuelle avant toute
    validation sur matériel physique.
-   La compatibilité Windows est un sous-système à part entière, et non
    une fonctionnalité à mélanger au cœur du kernel.

------------------------------------------------------------------------

## 2. Plateforme matérielle et firmware

### 2.1 Architecture processeur

**Choix initial : x86_64 exclusivement.**

Les premières versions cibleront les processeurs x86_64, notamment les
familles Intel Core/Xeon et AMD Ryzen/EPYC.

L'architecture logicielle devra néanmoins éviter de disperser les
hypothèses spécifiques à x86_64 dans tout le code. Les parties
dépendantes du processeur devront être isolées afin de préserver une
possibilité de portage vers ARM64 à long terme.

Le support ARM64 n'est pas un objectif de la première version.

### 2.2 Machines ciblées

La cible comprend : - PC de bureau et ordinateurs portables ; - stations
de travail ; - serveurs.

La compatibilité matérielle sera élargie progressivement. Il ne faut pas
promettre dès le départ le fonctionnement sur tous les PC : le support
dépendra notamment des contrôleurs, GPU, chipsets, interfaces réseau et
périphériques disponibles.

### 2.3 Firmware

**Choix initial : UEFI.**

Le démarrage sera conçu pour les machines UEFI modernes. Une éventuelle
prise en charge du BIOS historique ou d'autres plateformes pourra être
étudiée ultérieurement, mais ne fait pas partie du périmètre initial.

### 2.4 Drivers et prise en charge matérielle

Le projet développera ses propres drivers pour les composants jugés
importants et prioritaires.

Pour les autres périphériques, plusieurs voies pourront être étudiées
: - réutilisation de code source de drivers existants, sous réserve de
compatibilité de licence ; - adaptation de drivers provenant d'autres
systèmes ; - développement d'un driver natif lorsque la réutilisation
est impossible ou inadaptée ; - intégration future de mécanismes de
compatibilité spécifiques, si leur coût et leur sécurité sont
acceptables.

Un **framework de drivers propriétaire** devra fournir un modèle commun
de découverte, d'initialisation, de communication, de gestion des
interruptions, d'accès aux ressources et de cycle de vie.

La compatibilité directe avec un driver Windows ou Linux ne doit pas
être considérée comme acquise. Ces drivers dépendent d'ABI, de services
noyau et de modèles d'exécution propres à leur système d'origine. Leur
réutilisation nécessitera une couche de compatibilité substantielle ou
une adaptation du code.

Les drivers graphiques seront traités comme un sujet stratégique
distinct.

------------------------------------------------------------------------

## 3. Architecture du système et du microkernel

### 3.1 Orientation générale

**Choix : microkernel modulaire, avec une séparation forte des
services.**

L'intention est de découper le système en modules clairement identifiés
plutôt que de concentrer toutes les fonctionnalités dans un gros kernel.

Le microkernel doit rester aussi réduit que raisonnablement possible et
conserver les mécanismes fondamentaux nécessaires au fonctionnement du
système. Les services qui ne nécessitent pas un niveau de privilège
kernel doivent, autant que possible, fonctionner dans l'espace
utilisateur.

Certains composants critiques pourront rester dans le kernel lorsque
cela est justifié par les contraintes de performance, de sécurité ou de
faisabilité. Ces exceptions devront être documentées et ne devront pas
transformer progressivement le microkernel en kernel monolithique.

### 3.2 Répartition conceptuelle

**Dans le microkernel :** - gestion des tâches et primitives de threads
; - ordonnanceur CPU ; - mécanismes fondamentaux de mémoire virtuelle et
de protection des espaces d'adressage ; - mécanismes IPC (communication
inter-processus) ; - gestion fondamentale des interruptions et
transitions de privilèges ; - primitives de synchronisation nécessaires
; - mécanismes de création et de terminaison des processus.

**Dans des services en espace utilisateur, autant que possible :** -
gestionnaires de systèmes de fichiers ; - services réseau ; - services
audio ; - gestion de périphériques et drivers ; - gestion des comptes et
des sessions ; - services de stockage ; - services système de haut
niveau ; - gestionnaire de fenêtres et environnement graphique ; -
services d'impression, de périphériques amovibles et autres fonctions
optionnelles.

Cette liste constitue une direction architecturale, pas une décision
irrévocable sur l'emplacement exact de chaque fonction. Les frontières
finales seront précisées lors de la conception détaillée.

### 3.3 Modularité et cycle de vie

Le système doit être conçu autour de modules et de services ayant des
responsabilités précises.

Objectifs : - démarrer les services selon leurs dépendances ; - charger
et décharger les composants lorsque cela est pertinent ; - permettre le
redémarrage de certains services après une défaillance ; - limiter les
privilèges de chaque composant ; - définir des interfaces IPC stables et
documentées ; - superviser l'état des services ; - gérer proprement les
dépendances et l'ordre de démarrage ; - isoler les composants optionnels
afin qu'une panne ne compromette pas tout le système.

Le chargement dynamique ne signifie pas que chaque élément du système
doit être interchangeable à chaud. Certaines opérations nécessiteront un
arrêt contrôlé ou un redémarrage.

### 3.4 Performance, fiabilité et sécurité

Le système recherchera un équilibre entre performance, fiabilité et
sécurité.

La séparation des services peut améliorer l'isolation et la récupération
après panne, mais les communications IPC, les changements de contexte et
les copies de données peuvent introduire des coûts. L'architecture devra
donc : - mesurer les coûts réels des communications ; - éviter les
échanges excessifs ou inutilement volumineux ; - définir des interfaces
IPC efficaces ; - utiliser des mécanismes de partage mémoire contrôlé
lorsque cela est approprié ; - maintenir des frontières de sécurité
claires ; - tester les scénarios de panne et de redémarrage.

Aucune promesse de performance ne doit être faite sans mesures
comparatives.

------------------------------------------------------------------------

## 4. Langages et environnement de compilation

### 4.1 Langage principal

**Choix : Rust.**

Rust sera le langage principal du kernel et des composants système
lorsque cela est techniquement possible.

Les avantages recherchés sont : - réduction des erreurs de gestion
mémoire ; - contrôle explicite de la mémoire et des ressources ; -
abstractions bas niveau ; - outils de compilation et de vérification
modernes ; - meilleure maîtrise de certaines classes de bugs de
concurrence.

Le développement d'un OS en Rust nécessite toutefois de gérer les
contraintes `no_std`, l'absence initiale de runtime standard, les
allocations, les mécanismes de panique, les interfaces bas niveau et les
portions de code `unsafe`.

L'utilisation de Rust ne garantit pas à elle seule la sécurité : les
interfaces non sûres, les drivers, les erreurs de logique et les défauts
de conception restent des risques.

### 4.2 Assembleur

L'assembleur x86_64 sera utilisé de manière significative pour les
opérations qui nécessitent un contrôle direct du processeur, notamment
: - entrée et sortie des interruptions ; - transitions entre niveaux de
privilège ; - opérations de démarrage du processeur ; - changements de
contexte lorsque nécessaire ; - instructions spécifiques à
l'architecture ; - opérations bas niveau de gestion mémoire et CPU ; -
optimisations ciblées après mesure.

L'assembleur devra rester isolé dans des fichiers ou modules
spécialisés, avec des interfaces Rust documentées et minimales. Il ne
sera pas utilisé pour optimiser prématurément des parties qui peuvent
être correctement écrites en Rust.

### 4.3 C et autres langages

Le C pourra être utilisé ponctuellement pour intégrer des composants
externes ou réutiliser du code bas niveau lorsque cela est pertinent. Il
n'est pas retenu comme langage principal.

Les langages de l'environnement utilisateur seront décidés
ultérieurement en fonction des besoins de l'API native, des outils de
développement et des applications.

------------------------------------------------------------------------

## 5. Démarrage et bootloader

### 5.1 Bootloader propriétaire

**Choix : développer un bootloader propriétaire dès le début.**

La première version visera un bootloader UEFI minimal dont la
responsabilité principale sera de : - être lancé par le firmware UEFI
; - lire la configuration nécessaire ; - localiser et charger l'image du
kernel ; - transmettre au kernel les informations de démarrage requises
; - fournir les informations mémoire et matérielles disponibles via les
interfaces UEFI ; - transférer proprement l'exécution au kernel.

Le premier objectif est volontairement limité : démarrer de façon
reproductible le kernel dans QEMU.

### 5.2 Évolutions possibles

Une fois le démarrage minimal fiable, le bootloader pourra évoluer vers
: - menu de sélection des entrées de démarrage ; - gestion de plusieurs
installations ou versions ; - configuration persistante ; - chargement
de modules initiaux ; - mécanismes de diagnostic et de récupération ; -
vérification cryptographique des composants ; - prise en charge de
Secure Boot.

Ces fonctionnalités avancées ne sont pas promises dans la première
version.

### 5.3 Démarrage et récupération

Le processus de démarrage devra être documenté et conçu pour permettre
le diagnostic des erreurs. À terme, une stratégie de récupération devra
éviter qu'une mise à jour ou une configuration invalide rende le système
définitivement inutilisable.

------------------------------------------------------------------------

## 6. Système de fichiers et stockage

### 6.1 Filesystem propriétaire

**Choix : développer un système de fichiers propriétaire ambitieux, avec
des fonctionnalités avancées visées dès la conception.**

Le système de fichiers devra devenir une brique centrale de l'OS et être
conçu pour évoluer sans imposer une refonte complète de ses structures à
chaque nouvelle fonctionnalité.

Les fonctionnalités envisagées comprennent : - fichiers et répertoires
; - création, lecture, écriture et suppression ; - métadonnées ; -
gestion des volumes et de l'espace libre ; - permissions classiques dans
une première version ; - mécanismes de vérification et de réparation ; -
journalisation ou mécanisme équivalent de cohérence ; - Copy-on-Write
; - snapshots ; - compression ; - chiffrement ; - checksums et
vérification d'intégrité ; - éventuellement déduplication.

**Important :** ces fonctionnalités constituent la vision cible. Elles
ne doivent pas toutes être implémentées simultanément avant d'obtenir un
système de fichiers minimal, testable et fiable. L'ordre
d'implémentation devra être défini dans la roadmap.

### 6.2 Permissions et sécurité

La première version pourra commencer avec un modèle de permissions
classique, mais les structures et interfaces devront pouvoir évoluer
vers : - permissions plus fines ; - ACL ; - séparation des utilisateurs
et groupes ; - contrôle d'accès par service ; - chiffrement ; -
protection et vérification de l'intégrité.

Le choix initial de permissions simples ne doit pas conduire à coder en
dur un modèle impossible à étendre.

### 6.3 Compatibilité avec les systèmes de fichiers existants

L'OS devra viser la lecture et, lorsque cela sera fiable, l'écriture sur
les formats courants : - FAT32 ; - exFAT ; - NTFS ; - EXT4 ; - autres
formats à étudier selon les besoins.

La compatibilité devra être développée progressivement. La lecture seule
pourra être privilégiée au départ pour certains formats si l'écriture
présente des risques de corruption ou si l'implémentation n'est pas
suffisamment mature.

Le filesystem propriétaire restera le format natif recommandé pour les
installations du système.

------------------------------------------------------------------------

## 7. Applications et compatibilité Windows

### 7.1 Applications natives

L'OS disposera de son propre format d'exécutable et de ses propres
interfaces applicatives.

Il devra fournir progressivement : - un format binaire natif documenté
; - un chargeur d'exécutables ; - une ABI stable ; - des bibliothèques
système ; - une API native ; - des outils de développement ; - un
gestionnaire de paquets propriétaire ; - un système de signature et de
vérification des paquets à terme ; - un mécanisme de sandbox pour isoler
les applications.

Les détails du format binaire et de l'ABI restent à spécifier.

### 7.2 Compatibilité Windows x86_64

**Objectif stratégique : exécuter des applications Windows x86_64 sans
nécessiter une installation complète de Windows.**

La compatibilité doit être développée comme un sous-système indépendant,
inspiré dans son approche générale de projets tels que Wine.

L'ambition à long terme est élevée : - logiciels Windows classiques ; -
applications Win32 ; - applications .NET selon les versions et
dépendances ; - bibliothèques DLL ; - API système attendues par les
applications ; - logiciels professionnels ; - jeux Windows, dans une
phase ultérieure.

Il ne faut pas confondre exécution d'un binaire Windows et compatibilité
complète avec Windows. De nombreuses applications dépendent de
comportements précis du système, de services, de pilotes, de composants
multimédias ou de fonctions non documentées.

### 7.3 Étapes de compatibilité envisagées

La progression devra se faire par couches : 1. chargement du format PE
et validation des exécutables ; 2. gestion des imports, relocations et
bibliothèques ; 3. primitives de processus, threads et mémoire
nécessaires ; 4. premières API de base ; 5. prise en charge progressive
de Win32 ; 6. gestion des fichiers, du registre ou de mécanismes
équivalents, de la synchronisation et des services attendus ; 7.
compatibilité avec des frameworks et runtimes courants ; 8. amélioration
de la couverture API à partir de tests de compatibilité ; 9. prise en
charge de logiciels professionnels plus complexes.

La compatibilité sera mesurée avec une suite de tests et une liste
d'applications réellement testées. Il ne faudra pas annoncer une
compatibilité générale sur la seule base de quelques exécutables qui
démarrent.

### 7.4 Priorité aux logiciels avant les jeux

La première priorité de la compatibilité Windows est l'exécution des
applications classiques et professionnelles.

La compatibilité avec les jeux est un objectif ultérieur : - jeux 2D et
3D ; - prise en charge graphique accélérée ; - compatibilité avec les
API graphiques ; - DirectX et Vulkan selon les possibilités
d'intégration ; - gestion du son, des contrôleurs, des entrées et des
runtimes nécessaires.

À long terme, le projet souhaite viser les jeux modernes, mais cela
dépendra fortement des drivers GPU, de la compatibilité graphique, des
protections anti-triche et des dépendances propres à chaque jeu.

Les systèmes anti-triche au niveau kernel peuvent notamment empêcher
l'exécution de certains jeux dans un environnement non reconnu. Aucune
compatibilité universelle ne peut être garantie.

### 7.5 Isolation

Les applications natives devront pouvoir être exécutées dans des
sandbox.

La stratégie d'isolation des applications Windows reste à concevoir.
Elle devra concilier compatibilité, permissions, accès aux fichiers et
sécurité, sans accorder automatiquement à une application Windows les
privilèges du système.

------------------------------------------------------------------------

## 8. Drivers graphiques et architecture graphique

### 8.1 Stratégie GPU

**Choix : combinaison de développements propriétaires et de
réutilisation de composants existants.**

Le projet développera une abstraction graphique propriétaire,
indépendante autant que possible des fabricants de GPU.

Cette abstraction devra permettre plusieurs implémentations de backend
et éviter de lier l'ensemble de l'environnement graphique à un seul
constructeur.

La prise en charge des GPU est un chantier majeur. Elle nécessitera de
traiter : - découverte du matériel ; - initialisation du GPU ; - gestion
mémoire et buffers ; - soumission des commandes ; - synchronisation ; -
affichage et modes vidéo ; - accélération 2D et 3D ; - gestion des
écrans multiples ; - gestion des erreurs et réinitialisations.

La réutilisation de code existant sera étudiée en respectant les
licences et les dépendances techniques.

### 8.2 Environnement graphique propriétaire

**Choix : développer un moteur graphique propriétaire, en s'appuyant sur
des drivers et bibliothèques existants lorsque cela est pertinent.**

L'environnement graphique sera développé après la mise en place d'une
base système suffisamment stable.

Il devra proposer : - gestion des fenêtres ; - composition de
l'affichage ; - gestion des entrées clavier et souris ; - gestion des
écrans et résolutions ; - rendu 2D ; - accélération matérielle lorsque
disponible ; - thèmes et personnalisation à terme ; - API graphique pour
les applications natives.

### 8.3 Philosophie visuelle

L'interface devra avoir une identité originale et cohérente. Elle ne
cherchera pas à copier exactement Windows, macOS ou un environnement
Linux.

La facilité d'utilisation reste une priorité : une interface originale
ne doit pas devenir inutilement complexe.

------------------------------------------------------------------------

## 9. Interface système et expérience utilisateur

### 9.1 Développement progressif

**Choix : terminal en premier, environnement graphique propriétaire
ensuite.**

Les premières versions seront pilotées au moyen d'une console série,
d'un terminal virtuel ou d'une interface texte minimale selon les
capacités disponibles.

L'environnement graphique complet ne sera pas un prérequis au
fonctionnement du kernel.

### 9.2 Objectifs de l'environnement final

À terme, l'OS devra proposer : - un bureau complet ; - un gestionnaire
de fenêtres ; - un explorateur de fichiers ; - des paramètres système
; - un gestionnaire d'applications ; - un terminal ; - des outils
d'administration ; - des notifications ; - une gestion des utilisateurs
et sessions ; - une expérience cohérente entre applications natives et
applications Windows compatibles.

Les choix de design détaillés seront définis dans un document UX/UI
séparé.

------------------------------------------------------------------------

## 10. Gestion des applications et écosystème

L'écosystème devra combiner : - exécutables natifs ; - gestionnaire de
paquets propriétaire ; - applications isolées en sandbox ; -
sous-système de compatibilité Windows ; - bibliothèques et API
documentées ; - outils destinés aux développeurs.

À terme, un dépôt d'applications pourra être proposé. Il faudra alors
définir la signature des paquets, la distribution des mises à jour, les
dépendances, les permissions et la politique de confiance.

Le modèle de distribution des applications et les règles de publication
restent à définir.

------------------------------------------------------------------------

## 11. Sécurité, fiabilité et maintenance

La sécurité doit être intégrée à l'architecture dès le départ, même si
certaines fonctions avancées sont livrées progressivement.

Axes de travail : - séparation kernel / espace utilisateur ; - isolation
des processus ; - permissions minimales ; - validation des entrées aux
frontières des services ; - gestion robuste des erreurs ; - protection
mémoire ; - contrôle des accès aux ressources ; - sandbox des
applications ; - signature et vérification des composants à terme ; -
journalisation des événements système ; - mécanismes de mise à jour et
de récupération ; - tests de robustesse et de sécurité.

La fiabilité reposera également sur : - tests unitaires des composants
isolables ; - tests d'intégration des services ; - tests de démarrage
; - tests de panne et de redémarrage ; - tests de corruption et de
récupération du filesystem ; - tests sur plusieurs configurations QEMU
; - validation progressive sur du matériel physique.

Les mécanismes de sécurité avancés devront être spécifiés précisément
avant implémentation. Il ne suffit pas d'annoncer un système « sécurisé
» : les hypothèses de menace, les frontières de confiance et les
garanties doivent être documentées.

------------------------------------------------------------------------

## 12. Stratégie de développement

### 12.1 Méthode retenue

**Choix : concevoir l'architecture globale, puis développer
progressivement avec des objectifs fonctionnels à chaque étape.**

Le projet ne doit pas tenter de livrer toutes les fonctionnalités en
même temps. Il faut définir une architecture cible suffisamment
complète, puis construire un système minimal qui fonctionne réellement
et l'enrichir par étapes.

Chaque étape devra avoir : - un périmètre précis ; - des critères
d'acceptation ; - des tests reproductibles ; - une documentation ; - une
démonstration fonctionnelle ; - une liste claire des limitations
connues.

### 12.2 Environnement de développement et de test

QEMU sera l'environnement de virtualisation privilégié pour les
premières phases.

Le développement devra prévoir : - compilation reproductible ; -
génération d'une image de démarrage UEFI ; - lancement automatisé dans
QEMU ; - console série pour le diagnostic ; - débogage bas niveau ; -
tests automatisés lorsque possible ; - builds séparés pour les
composants nécessaires.

Le choix des outils précis (compilateur, linker, assembleur, scripts,
débogueur, format d'image et organisation du dépôt) fera l'objet d'une
spécification technique dédiée.

### 12.3 Roadmap indicative

Les étapes ci-dessous sont un ordre de travail proposé, pas une
estimation de durée.

#### Phase 0 --- Spécifications et fondations

-   nom temporaire et identité du projet ;
-   architecture logicielle détaillée ;
-   conventions de code ;
-   organisation du dépôt ;
-   choix de la toolchain Rust et assembleur ;
-   stratégie de compilation et de débogage ;
-   définition des interfaces fondamentales.

**Résultat attendu :** documentation technique initiale et environnement
de build reproductible.

#### Phase 1 --- Démarrage UEFI

-   bootloader UEFI propriétaire minimal ;
-   chargement du kernel ;
-   transmission des informations de démarrage ;
-   affichage de diagnostic ou sortie série ;
-   démarrage fiable dans QEMU.

**Résultat attendu :** le bootloader charge et lance le kernel de
manière reproductible.

#### Phase 2 --- Fondations du microkernel

-   initialisation CPU x86_64 ;
-   gestion des exceptions et interruptions ;
-   mémoire physique et mémoire virtuelle ;
-   espaces d'adressage ;
-   primitives de tâches et de threads ;
-   ordonnanceur initial ;
-   primitives IPC.

**Résultat attendu :** plusieurs tâches minimales peuvent fonctionner et
communiquer de manière contrôlée.

#### Phase 3 --- Services système

-   mécanisme de lancement des services ;
-   gestionnaire de services ;
-   supervision et arrêt contrôlé ;
-   service de console ;
-   premiers services en espace utilisateur ;
-   gestion des dépendances.

**Résultat attendu :** le système démarre plusieurs services
indépendants et peut diagnostiquer leur état.

#### Phase 4 --- Drivers fondamentaux

-   abstraction de drivers ;
-   découverte des périphériques nécessaires ;
-   console et clavier ;
-   stockage virtuel ;
-   timer et interruptions ;
-   premières interfaces de bus et périphériques ;
-   stratégie de gestion des erreurs.

**Résultat attendu :** utilisation de périphériques de base dans QEMU à
travers des interfaces documentées.

#### Phase 5 --- Stockage et filesystem

-   abstraction des périphériques de stockage ;
-   format propriétaire initial ;
-   fichiers et répertoires ;
-   lecture et écriture ;
-   permissions de base ;
-   outils de diagnostic ;
-   tests de cohérence.

**Résultat attendu :** le système peut stocker et retrouver des données
de façon fiable.

#### Phase 6 --- Processus et API natives

-   chargeur d'exécutables natifs ;
-   ABI initiale ;
-   appels système ;
-   bibliothèques de base ;
-   gestion des processus et des threads ;
-   outils en ligne de commande.

**Résultat attendu :** exécution de premières applications natives
indépendantes du kernel.

#### Phase 7 --- Réseau et services complémentaires

-   architecture réseau ;
-   drivers réseau prioritaires ;
-   pile réseau ;
-   configuration ;
-   outils de diagnostic ;
-   services associés.

**Résultat attendu :** connectivité réseau de base et services
documentés.

#### Phase 8 --- Compatibilité avec les formats existants

-   FAT32 ;
-   exFAT ;
-   NTFS ;
-   EXT4 ;
-   lecture d'abord, écriture lorsque suffisamment fiable.

**Résultat attendu :** accès progressif aux volumes provenant d'autres
systèmes.

#### Phase 9 --- Compatibilité Windows initiale

-   chargeur PE ;
-   gestion des DLL et imports ;
-   primitives nécessaires à l'exécution ;
-   premières API ;
-   banc de tests de compatibilité ;
-   exécution de logiciels Windows simples.

**Résultat attendu :** premières applications Windows ciblées exécutées
sans Windows installé.

#### Phase 10 --- Environnement graphique

-   abstraction d'affichage ;
-   gestion des entrées ;
-   rendu 2D ;
-   compositeur et gestionnaire de fenêtres ;
-   bureau initial ;
-   outils système graphiques.

**Résultat attendu :** environnement graphique propriétaire utilisable.

#### Phase 11 --- Écosystème applicatif

-   gestionnaire de paquets ;
-   installation et désinstallation ;
-   gestion des dépendances ;
-   sandbox ;
-   outils développeurs ;
-   documentation de l'API native.

**Résultat attendu :** installation et exécution d'applications natives
dans un cadre cohérent.

#### Phase 12 --- Compatibilité avancée et jeux

-   couverture Win32 élargie ;
-   runtimes et frameworks ;
-   accélération GPU ;
-   backends graphiques ;
-   DirectX et Vulkan selon faisabilité ;
-   audio et périphériques de jeu ;
-   tests sur logiciels professionnels et jeux ciblés.

**Résultat attendu :** élargissement mesuré de la compatibilité Windows,
avec une priorité initiale aux logiciels classiques et professionnels.

#### Phase 13 --- Durcissement et préparation à une diffusion large

-   sécurité avancée ;
-   chiffrement et intégrité du stockage ;
-   mises à jour fiables ;
-   récupération système ;
-   signature des composants ;
-   tests matériels étendus ;
-   documentation utilisateur et développeur ;
-   stratégie de distribution et de support.

**Résultat attendu :** base suffisamment robuste pour envisager une
distribution plus large.

------------------------------------------------------------------------

## 13. Points restant à décider

Les décisions suivantes ne sont pas encore suffisamment précises et
devront être traitées avant ou pendant la conception détaillée.

### Architecture et kernel

-   nom du système et conventions de nommage ;
-   interfaces exactes entre kernel et services ;
-   modèle de processus et de threads ;
-   stratégie de synchronisation ;
-   modèle IPC ;
-   gestion des appels système ;
-   politique de chargement des modules ;
-   stratégie de crash et de redémarrage des services.

### Matériel

-   première configuration matérielle de référence ;
-   contrôleurs de stockage à prendre en charge ;
-   bus et périphériques prioritaires ;
-   stratégie USB ;
-   GPU de référence ;
-   matériel réseau de référence ;
-   prise en charge des ordinateurs portables.

### Applications

-   format exact des exécutables natifs ;
-   ABI et API natives ;
-   langage(s) privilégié(s) pour les applications ;
-   modèle de sécurité des applications ;
-   format et signature des paquets ;
-   périmètre initial de la compatibilité Windows ;
-   versions de Windows et API à cibler en premier.

### Stockage

-   structure du filesystem propriétaire ;
-   taille des blocs et allocation ;
-   métadonnées ;
-   journalisation ;
-   stratégie Copy-on-Write ;
-   format des snapshots ;
-   chiffrement et gestion des clés ;
-   outils de réparation.

### Graphique

-   API graphique native ;
-   backend(s) initiaux ;
-   modèle de composition ;
-   architecture du serveur graphique ;
-   stratégie GPU ;
-   choix UX/UI.

### Distribution et gouvernance

-   licence ;
-   dépôt public ou privé ;
-   politique de contribution ;
-   modèle commercial ;
-   politique de mises à jour ;
-   éditions éventuelles ;
-   support à long terme.

------------------------------------------------------------------------

## 14. Contraintes et risques à garder en tête

Ce projet est extrêmement ambitieux. Les principaux risques ne sont pas
uniquement liés à l'écriture du kernel.

1.  **Compatibilité matérielle :** les drivers représentent un travail
    considérable, particulièrement pour les GPU, le Wi-Fi et certains
    contrôleurs.
2.  **Compatibilité Windows :** reproduire suffisamment d'API et de
    comportements système pour exécuter des logiciels complexes est un
    chantier de longue durée.
3.  **Microkernel :** l'isolation améliore la structure du système, mais
    les IPC, la synchronisation et la supervision sont complexes.
4.  **Filesystem avancé :** Copy-on-Write, snapshots, chiffrement et
    récupération exigent une conception rigoureuse pour éviter les
    pertes de données.
5.  **Graphismes :** un environnement graphique moderne dépend de la
    prise en charge des GPU et de leurs interfaces.
6.  **Sécurité :** Rust réduit certaines catégories d'erreurs, mais ne
    remplace ni une architecture de sécurité ni des audits.
7.  **Périmètre :** vouloir concurrencer Windows et Linux sur tous les
    usages dès le début rendrait le projet impossible à piloter. Il
    faudra sélectionner des objectifs réalistes pour chaque version.

La règle de conduite sera donc de distinguer systématiquement : -
**vision finale** : ce que le système doit pouvoir devenir ; -
**objectif de version** : ce qui doit réellement fonctionner dans une
version donnée ; - **expérimentation** : ce qui est exploré sans être
encore garanti.

------------------------------------------------------------------------

## 15. Définition du succès

Le projet progressera par capacités démontrables plutôt que par quantité
de code.

Exemples de jalons mesurables : - le bootloader démarre le kernel dans
QEMU ; - le kernel configure la mémoire et gère les interruptions ; -
plusieurs tâches s'exécutent et communiquent ; - un service peut tomber
en panne sans arrêter tout le système ; - le système monte son
filesystem et conserve des données après redémarrage ; - une application
native s'exécute en espace utilisateur ; - le réseau fonctionne avec un
périphérique pris en charge ; - une application Windows ciblée démarre
et passe une suite de tests ; - l'environnement graphique démarre et
gère plusieurs fenêtres ; - un paquet natif peut être installé, lancé et
désinstallé ; - les mises à jour et mécanismes de récupération sont
testés.

Chaque jalon devra être associé à des tests et à une documentation
reproductibles.

------------------------------------------------------------------------

## 16. Résumé des décisions retenues

  -----------------------------------------------------------------------
  Domaine                             Décision actuelle
  ----------------------------------- -----------------------------------
  Vision                              OS généraliste indépendant,
                                      alternative potentielle à
                                      Windows/Linux

  Ambition                            Projet ouvert aux possibilités
                                      communautaires et commerciales

  Indépendance                        Composants fondamentaux développés
                                      par le projet

  CPU                                 x86_64

  Cibles                              PC, stations de travail, serveurs

  Firmware                            UEFI

  Bootloader                          Propriétaire, minimal au départ

  Kernel                              Microkernel modulaire

  Services                            Séparation en modules/processus
                                      indépendants autant que possible

  Composants critiques                Possibilité de conserver certains
                                      mécanismes dans le kernel

  Langage principal                   Rust

  Bas niveau                          Assembleur x86_64 significatif

  Drivers                             Framework propriétaire, drivers
                                      importants développés en interne,
                                      réutilisation possible

  GPU                                 Abstraction graphique propriétaire
                                      et réutilisation de composants
                                      existants

  Filesystem                          Propriétaire, ambition avancée

  Permissions                         Classiques au départ, modèle
                                      évolutif

  Formats externes                    FAT32, exFAT, NTFS, EXT4 et autres
                                      à étudier

  Applications natives                Format, ABI et API propriétaires à
                                      définir

  Applications                        Gestionnaire de paquets et sandbox

  Compatibilité Windows               Objectif de compatibilité large
                                      x86_64

  Logiciels Windows                   Priorité aux applications
                                      classiques et professionnelles

  Jeux Windows                        Objectif ultérieur, y compris
                                      technologies graphiques avancées

  Interface initiale                  Terminal

  Interface finale                    Environnement graphique
                                      propriétaire et original

  Méthode                             Architecture globale puis
                                      développement progressif par jalons

  Tests initiaux                      QEMU
  -----------------------------------------------------------------------

------------------------------------------------------------------------

## 17. Règle fondamentale du projet

**Construire un OS indépendant, modulaire, performant et fiable, sans
confondre ambition à long terme et périmètre de la première version.**

Chaque composant doit avoir une responsabilité claire, une interface
définie et des critères de validation. Les fonctionnalités avancées
doivent pouvoir être ajoutées sans remettre en cause les fondations.

La première réussite ne sera pas de faire tourner immédiatement toutes
les applications Windows : ce sera de démarrer un kernel propriétaire,
de faire fonctionner ses premiers services isolés et de démontrer que
l'architecture choisie est viable.
