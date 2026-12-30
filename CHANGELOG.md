# Changelog

## 1.0.3

- Fixed: the mod now works when Jason and Lucia own 6,000 things or more. Before, it stopped with "what Jason owns can't be read".
- Fixed: with more than 4,096 things in one wardrobe, the mod could miss the vest he already has and try to give him another at every load.
- Fixed: in Tequila's native mode the item wheel shows the skull picture, not the game's green one.
- The log says how many things he owns, and why they can't be read if that still happens.

## 1.0.2

- Fixed: the mod did nothing, without any message or log, when it was loaded before ViceHook (for example from a second mods folder). It now waits for ViceHook and then starts.
- Looks in more of the game's memory when something is missing, and still works if another mod has changed the vest model's fit data.
- The log says much more when something is missing, and the log of the run before is kept as `SkullVest.previous.log`.

## 1.0.1

- The vest's data is now found wherever the game has it in memory. 1.0.0 only looked in part of it, so on some PCs the vest may never have shown up.
- The vest no longer needs a normal vest to show in the item wheel.
- Better compatibility with mods that hook the same game functions.
- More messages on screen when something is wrong.

## 1.0.0

- First release.
