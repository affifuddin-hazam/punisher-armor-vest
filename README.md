![The Punisher Armor Vest](pictures/1-thumbnail.jpg)

# The Punisher Armor Vest

A black armour vest with a worn white skull for Jason, in GTA VI on PC. Pick it in the item wheel, like any other vest.

**[Download the latest version](../../releases/latest)** | **[Report a problem](../../issues/new/choose)**

<table>
<tr>
<td><img src="pictures/2-vest.jpg" alt="The vest close up"></td>
<td><img src="pictures/3-vest.jpg" alt="Jason wearing the vest, holding a shotgun"></td>
</tr>
<tr>
<td><img src="pictures/4-vest.jpg" alt="Jason wearing the vest outside a garage"></td>
<td><img src="pictures/5-item-wheel.jpg" alt="The vest in the item wheel"></td>
</tr>
</table>

## Features

- An extra option in the item wheel's vest spot, with its own skull picture
- At zero armour it comes off, but it stays in the item wheel and you can put it on again
- The vest spot shows every vest Jason owns, so if he has them all you will see eight choices
- No keys used
- An add-on: no game archive is changed or replaced, and the game's own vests stay as they are
- No game files in the download: a small setup makes the vest's models from your own copy of the game

## You need

- GTA VI 1.0.2.1 on PC, through VODKA, larp or Tequila
- [ViceHook](https://github.com/0x000NULL/vicehook/releases/latest) 0.10 or newer
- [vicerpf's mod loader](https://github.com/0x000NULL/vicerpf-modloader/releases/latest) (`vicerpf_mods.dll`) 0.2.5 or newer

## Install

1. Copy what's in the zip's `mods` folder (`SkullVest.asi` and the `SkullVest` folder) into your layer's `mods` folder: **the same folder that has `ViceHook.dll` and `vicerpf_mods.dll` in it**. If your launcher uses two mods folders, take the one with those two files.
2. Run `SkullVestSetup.exe` in the `SkullVest` folder, once.
3. Start the game and play as Jason. A few seconds after your save has loaded, a message says the vest was added.
4. Open the weapon wheel, go to **Items**, and pick the skull vest in the vest spot.

**Updating from an older version:** replace `SkullVest.asi` and restart the game. You don't need to run the setup again.

## If it doesn't work

| Message | What to do |
|---|---|
| needs vicerpf's mod loader 0.2.5 or newer | Update `vicerpf_mods.dll` |
| its model files aren't loaded | Run `SkullVestSetup.exe`, then restart the game |
| this game version isn't supported | The mod is made for 1.0.2.1 only |
| still looking for the game's clothing data | If the vest stays away, send your log |
| what Jason owns can't be read, or: owns more than the mod can look through | Update to 1.0.3. If it still shows, send your log: it says why |

Still stuck, or no message at all? **[Report it here](../../issues/new/choose)** and attach your whole `mods\SkullVest.log`. Its first lines say which version ran: if that isn't the newest one, the new file is in the wrong folder. No `SkullVest.log` at all means the mod was never loaded.

## Remove

Delete `SkullVest.asi`, the `SkullVest` folder and `loose\SkullVest` from your `mods` folder. In a save made with the mod, Jason keeps the extra vest as a second ordinary black one.

## Source

The code of the plugin and the setup is in [source](source). The data made from the game's own models and pictures is not in it.

## Credits

ViceHook, vicerpf and its mod loader, Kerosene (dressing code), gta6master (native tables). Licences are in [NOTICE.txt](NOTICE.txt).

Fan-made and free. Not affiliated with Marvel or Rockstar Games.
