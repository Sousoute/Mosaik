# Répartition des classes

Application Linux pour composer visuellement les classes d'un collège.

## Lancer
Rendre `Repartition-x86_64.AppImage` exécutable (clic droit > Propriétés, ou `chmod +x`), puis double-cliquer.
S'il ne démarre pas faute de FUSE : `./Repartition-x86_64.AppImage --appimage-extract-and-run`.

## En bref
1. Créer un fichier, choisir un mot de passe. **Il n'existe aucun moyen de le retrouver.**
2. Créer un niveau, puis *Importer* la liste Pronote (CSV ou copier-coller) et le dossier de photos.
3. Glisser les cartes. Ctrl+clic ou Maj+clic pour en déplacer plusieurs ; double-clic pour la fiche.
4. *Dupliquer* pour tester une variante, *Comparer* pour départager.

Les photos sont associées d'après leur nom de fichier (`DURAND Léa.jpg`, `lea_durand.png`…). En cas de doute, l'app ne choisit pas et le signale.
L'état du fichier à sa dernière ouverture est conservé à côté, en `.repart.bak` : pour y revenir, retirer `.bak`.
Les exports CSV, eux, ne sont pas chiffrés.

## Développer
`cargo test` ; `packaging/build.sh` fabrique l'AppImage.
