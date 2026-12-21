# Répartition des classes — conception (validée le 2026-12-21)

**But.** Aider une équipe de collège à composer, en fin d'année, les classes de chaque niveau
en les hétérogénéisant. L'outil éclaire la décision, il ne la prend pas.

## Fonctions
- Un tableau par niveau : une colonne par classe future + réserve « À placer ». Glisser-déposer d'une carte ou d'une sélection.
- Carte : photo, nom, tags colorés. Tags libres (nom, couleur).
- Compteurs en direct par classe (effectif/capacité, F/G, tags) ; alerte si écart net avec les autres classes.
- Liens « à séparer » / « à garder ensemble » : alerte, jamais de blocage.
- Import Pronote : CSV ou collage, correspondance des colonnes choisie par l'utilisateur.
- Photos : dossier d'images associé par nom de fichier, correction manuelle.
- Sauvegarde automatique, annuler/rétablir, plusieurs scénarios comparables, export CSV.
- Tout est local, fichier chiffré par mot de passe. Bouton pour masquer les tags (projection).

## Hors périmètre
Répartition automatique ; connexion directe à Pronote ; synchronisation en réseau.

## Ce qui serait un échec
Perdre du travail ; laisser fuiter des données d'élèves ; import qui échoue en silence.

## Approches
1. **egui, 100 % Rust (retenue)** : binaire autonome, AppImage simple. Rendu moins « web ».
2. Tauri : CSS riche, mais dépend de WebKitGTK, fragile en AppImage selon les distributions.
3. GTK4/relm4 : natif, mais bibliothèques lourdes à embarquer.

## Choix du réalisateur
- Seuil d'alerte d'un tag : la classe s'écarte d'au moins 2 élèves (réglable) d'une répartition au prorata de son effectif. Un tag peut être exclu de cette surveillance (latin, bilangue…).
- Argon2id + XChaCha20-Poly1305 ; écriture atomique, copie de secours de la version précédente.
- Photos réduites et stockées dans le fichier chiffré.
