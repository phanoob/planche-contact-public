# Planche Contact

![Icône](assets/icon.png)

Application en Rust (egui) pour préparer des planches A4 de magnets à imprimer en sublimation.
Faite pour Windows ; prévue aussi pour Mac et Linux (voir plus bas, non testé).

## Fonctions

- Glisser-déposer ou bouton « Ajouter des images » (PNG, JPEG, WebP, BMP, GIF, TIFF, SVG, PDF).
  Un SVG est rendu net (3000 px sur le côté long), textes compris (polices du système).
  Un PDF donne un design par page, rendu par craft-pdf (le moteur PDF de Windows en secours).
  Les photos de téléphone sont remises droites, et le profil couleur contenu dans l'image est respecté.
- Clic droit sur une image : nombre d'exemplaires, largeur, format, portrait / paysage, retirer.
- Touche Suppr sur l'image sélectionnée : un exemplaire de moins (retirée au dernier).
- Annuler / Rétablir (Ctrl+Z, Ctrl+Y ou Ctrl+Maj+Z).
- Formats de recadrage (Magnet 75 × 55, Mug 200 × 75, ou les tiens) : l'image est recadrée
  au format, et on la fait glisser sur la planche pour choisir la partie gardée.
  Option pour recadrer automatiquement les nouvelles images.
- Alerte sous 200 dpi (risque de flou) sur la carte et sur la planche.
- « Remplir la planche » : ajoute des exemplaires d'un design dans toute la place libre.
- « Optimiser la place » : change l'ordre et le sens (portrait / paysage) des designs
  pour utiliser moins de papier.
- Récapitulatif par format dans la barre d'état (ex. « 10 Magnet · 2 Mug · 1 page(s) »).
- Planches enregistrées sous un nom (`%APPDATA%\PlancheContact\planches`), à rouvrir en un clic.
- Images introuvables (clé débranchée, dossier déplacé) gardées avec la planche : « Réessayer »
  quand elles sont revenues, ou « Oublier ».
- Les pages restées vides ne sont ni imprimées ni exportées.
- Alerte au changement d'imprimante pour penser à vérifier les profils ICC.
- Mise en page automatique des exemplaires à la suite, sur une ou plusieurs pages.
- Redimensionnement en gardant les proportions (champs ou poignée sur la planche).
- Si tout ne tient pas : proposer d'ajouter une page ou de réduire les images.
- Mode magnet : débord autour de chaque image (1,5 mm par défaut, 75 × 55 → imprimé 78 × 58).
- Taille choisie à l'import d'après les proportions de l'image (magnet, mug ou format enregistré).
- Traits de coupe carrés ou ronds, choisis automatiquement pour chaque image, ou seulement des repères aux coins (rien sur le design) ;
  impression en miroir pour le transfert.
- Mire de test couleur (gris, couleurs pures, teintes chair, dégradés) à ajouter en un clic.
- Couleurs : profil ICC des images et de sortie (LittleCMS), intention de rendu,
  compensation du point noir, aperçu fidèle à l'écran, teinte R/V/B, luminosité, contraste.
- Export PDF (profil ICC embarqué) ou impression directe par craft-print : sous Windows, la
  fenêtre de réglages du pilote s'ouvre (papier, qualité, miroir…), puis les pages partent en
  A4 à 300 dpi ; les réglages choisis sont gardés pour la fois suivante, par imprimante.
- Réglages et dernière planche enregistrés automatiquement dans `PlancheContact/reglages.json`,
  sous `%APPDATA%` (Windows), `~/Library/Application Support` (Mac) ou `~/.config` (Linux).

## Compiler

```
cargo build --release
```

L'exe est dans `target\release\planche-contact.exe`.

### Version portable

Réglages et planches dans `PlancheContact-donnees`, à côté de l'exe :

```
cargo build --release --no-default-features --features portable --target-dir target\portable
```

Pour ne laisser aucun chemin personnel dans l'exe, définir avant (PowerShell) :

```
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE\.cargo\registry\src=deps --remap-path-prefix=$env:USERPROFILE\.rustup=rustup --remap-path-prefix=$PWD=planche-contact -Clink-arg=/PDBALTPATH:%_PDB%"
```

On peut aussi passer des images au lancement : `planche-contact.exe "image.png*4" "autre.png*2"`
(le nombre après `*` est le nombre d'exemplaires).

## Bibliothèques craft-libs

craft-pdf et craft-print viennent de [craft-libs](https://github.com/storytold/craft-libs)
(MIT ou Apache-2.0), fixées à un commit dans `Cargo.toml`. craft-pdf a besoin de copies
retouchées de Hayro, vello et kurbo : la section `[patch.crates-io]` les prend au même commit.
Pour changer de commit, changer les deux ensemble.

## Mac et Linux

Non testé faute de machine, mais prévu pour compiler et fonctionner :

- Compiler : `cargo build --release` (il faut un compilateur C pour LittleCMS : Xcode Command Line
  Tools sur Mac, `gcc` sous Linux).
- Impression : par CUPS, avec craft-print. Pas de fenêtre de réglages : la planche part en PDF
  A4, à taille réelle, avec les réglages par défaut de l'imprimante (papier, qualité, couleurs du
  pilote : préférences du système ou http://localhost:631).
- PDF : lus par craft-pdf, rien à installer.
- Profils ICC proposés : ceux de ColorSync (Mac) ou de `/usr/share/color/icc` et
  `~/.local/share/icc` (Linux).
- Sur Mac, la touche « effacer » retire un exemplaire comme Suppr ; Cmd remplace Ctrl.

## Icône

`assets\icon.png` et `assets\icon.ico` sont générés par `assets\make-icon.ps1`.

## Conseil couleurs (sublimation)

Choisir le profil ICC fourni avec les encres de sublimation comme profil de sortie,
intention « Colorimétrique relatif » avec compensation du point noir (comme Photoshop),
et désactiver la correction des couleurs dans les propriétés du pilote d'imprimante.

## Licence

MIT, voir [LICENSE](LICENSE).
