# Comment jouer à 2048

La grille fait toujours 4x4, l'objectif est la tuile 2048 et l'annulation est illimitée. Le terminal et le navigateur utilisent le même moteur et la même base `~/.local/share/2048/2048.sqlite3`.

## Lancer le jeu

Terminal :

```bash
cargo install --path . --locked
2048
```

Navigateur :

```bash
make web
```

Le serveur affiche une adresse `http://127.0.0.1:<port>/` ; ouvrez-la dans le navigateur. `PORT=0` choisit un port libre.

## Déplacements et annulation

- Flèches ou `WASD` : glisser et fusionner les tuiles.
- `Backspace` (`Retour arrière`) : annuler le dernier coup, autant de fois que nécessaire, y compris après un « Game over ».
- Sur le web : pavé directionnel, touches, ou balayages tactiles ; bouton `Undo`.

## Sauvegarder

- En terminal : touche `s`. Le nom est demandé à la première sauvegarde.
- Sur le navigateur : bouton `Save` ou touche `s`.
- Une partie est conservée après sauvegarde manuelle, à 2048 ou au game over. Les coups et annulations suivants sont alors enregistrés.

## Reprendre une partie

- En terminal : touche `p`, puis les flèches et Entrée pour choisir une partie conservée.
- Sur le navigateur : bouton `Resume`, puis clic sur la partie voulue, terminée ou non.
- Bouton `New game` / touche `r` : démarrer une nouvelle partie sans nom.

## Classement et plateau d'une partie

- En terminal : touche `L`. Naviguez avec les flèches, `j`/`k`, la molette ou un clic ; `Entrée` ou clic sur une ligne affiche le plateau final de cette partie.
- Sur le navigateur : liste `Leaderboard` dans le panneau latéral ; cliquez sur une ligne pour afficher le plateau.
- Le classement montre les 10 meilleures parties terminées, triées par score décroissant : rang, nom ou `Anonyme`, score, tuile maximale, date.

## Record en fin de partie

À la fin d'une partie sans nom, le jeu demande un nom. L'historique déjà enregistré permet d'annuler plusieurs coups après reprise ; les anciens historiques jamais enregistrés ne peuvent pas être reconstruits.
