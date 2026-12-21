# Répartition — plan de réalisation

**But :** application Linux (AppImage) de composition visuelle des classes.
**Architecture :** cœur sans interface (modèle, import, photos, stockage, historique), testé unitairement ; interface egui par-dessus. Toute modification passe par `History::edit`, ce qui garantit annulation et sauvegarde.
**Technique :** Rust, eframe (glow), argon2, chacha20poly1305, ciborium, csv, image, rfd. Binaire visant glibc 2.31.
**Spec :** `docs/superpowers/specs/2026-12-21-repartition-design.md`

## Points de vigilance (chacun a son test)
1. Export Pronote en Windows-1252 : accents intacts.
2. Réimport d'une liste : ni doublon, ni perte des tags et placements.
3. Homonymes : deux élèves distincts ; photo ambiguë jamais attribuée au hasard.
4. Mauvais mot de passe ou fichier abîmé : message clair, fichier intact.
5. Fichier modifié par un autre poste : refus d'écraser.

## Tâches
- [x] 1. `model.rs` : Project > Level > Student/ClassDef/Scenario/Link ; `place`, `remove_class`, `stats`, `alerts`
- [x] 2. `import.rs` : `decode`, `parse`, `guess`, `apply -> Report`
- [x] 3. `photos.rs` : `match_file`, `shrink`
- [x] 4. `store.rs` : `Vault::{create,open,save}`, écriture atomique, `.bak` à l'ouverture
- [x] 5. `history.rs`, `export.rs`
- [x] 6. Interface : accueil, tableau, fiche élève, tags, import, scénarios
- [x] 7. AppImage, essai réel sous Xvfb (glisser-déposer, réouverture), README
