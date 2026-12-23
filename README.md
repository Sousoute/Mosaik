# Mosaïk

Application Linux pour composer visuellement les classes d'un collège : une carte par élève, avec photo et tags, à glisser d'une classe à l'autre. Mosaïk compte, compare et alerte ; l'équipe décide.

![Le tableau de Mosaïk, avec des élèves fictifs](docs/capture.png)

Tout reste sur l'ordinateur, dans un fichier chiffré (`.repart`). Mosaïk n'est pas affilié à Pronote ni à Index Éducation.

## Lancer
Télécharger l'AppImage depuis la page *Releases*. Prévu pour Zorin OS 16 ou plus récent, Ubuntu 20.04+, Debian 11+ (PC 64 bits).
Rendre `Mosaik-<version>-x86_64.AppImage` exécutable (clic droit > Propriétés, ou `chmod +x`), puis double-cliquer.
S'il ne démarre pas faute de FUSE : `./Mosaik-<version>-x86_64.AppImage --appimage-extract-and-run`.

## En bref
1. Créer un fichier, choisir un mot de passe. **Il n'existe aucun moyen de le retrouver.**
2. Créer un niveau, puis *Importer* les trombinoscopes Pronote : un PDF par classe, imprimé depuis le navigateur. À défaut, une liste CSV ou copiée-collée et un dossier de photos.
3. Glisser les cartes : l'effet sur l'équilibre s'affiche avant de lâcher. Ctrl+clic ou Maj+clic pour en déplacer plusieurs ; double-clic pour la fiche. Survoler une ligne du tableau *Par classe* fait ressortir les élèves concernés.
4. *Saisie rapide* : sexe (F, G), maîtrise (1 à 4) et tags au clavier, un élève à la fois. Les tags se posent aussi d'un clic, dans la fiche à droite ; *Présence* y signale un départ ou une arrivée possible.
5. *Proposer* pour obtenir trois répartitions de départ, puis, *Dupliquer* pour tester une variante et *Comparer* pour voir qui change de classe.
6. *Présenter* : une ou deux classes en plein écran, données masquées.
7. *Exporter > Imprimer les classes* : un PDF avec photos, sans tags ni remarques.

Les photos sont associées d'après leur nom de fichier (`DURAND Léa.jpg`, `lea_durand.png`…). En cas de doute, l'app ne choisit pas et le signale.
L'état du fichier à sa dernière ouverture est conservé à côté, en `.repart.bak` : pour y revenir, retirer `.bak`.
Les exports CSV et PDF, eux, ne sont pas chiffrés.

## Développer
`cargo test` ; `node tests/trombi.js` régénère le trombinoscope fictif des tests ; `packaging/build.sh` fabrique l'AppImage.

Pour publier une version : changer `version` dans `Cargo.toml`, écrire `docs/versions/<version>.md`, puis envoyer sur `main`. GitHub lance les tests, fabrique l'AppImage et publie la version.

## Licence

Copyright (C) 2026 Sousoute. Mosaïk est un logiciel libre, sous [licence GPL-3.0](LICENSE) ou ultérieure : chacun peut l'utiliser, l'étudier et le modifier ; les versions redistribuées doivent rester libres. Il est fourni sans aucune garantie.

La police Atkinson Hyperlegible Next est distribuée sous [licence OFL](assets/OFL.txt).
