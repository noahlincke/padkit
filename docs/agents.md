# Setting padkit up, for agents

padkit maps a game controller to keys, the mouse or a virtual Xbox pad, from one
JSON file. Change that file with `padkit apply`, never by rewriting it whole:
the user's own changes are in there too.

1. `padkit status`: is it running, which controller, which profile, which app is
   in front and what a layout calls it. `needed:` lines are permissions only the
   user can give. Ask for one at a time.
2. `padkit show` prints the default profile, `padkit show NAME` another one or a
   game from the library. The library may already have what they want.
3. Write only what should change, in the layout's own format:

   ```json
   { "profiles": [{ "name": "Browser", "apps": ["com.apple.Safari"], "map": { "X": "Mod+W" } }] }
   ```

4. `padkit apply change.json` (`-` reads standard input, `--dry-run` only shows
   what would change). It exits with 1, says why and changes nothing if the
   result isn't a layout on macOS, Windows and Linux. Otherwise the running agent
   uses it right away. Applying the same again says `nothing to change`.
5. The user tries it. `padkit monitor` shows what they press and what it does,
   until you stop it.

How `apply` folds it in:

- Profiles and layers go by name: new ones are added, others keep what you leave
  out.
- A `map` entry replaces that control's. In a map, `null` means the control does
  nothing. Anywhere else, `null` takes the field out.
- `apps` and a profile's `layers` are added to. An app belongs to one profile, so
  it leaves the one it had.
- Deleting a profile, or one app of several, is for the app or the file itself.

A new profile has only the map you give it. For a game, start from
`"gamepad": true`, which passes every control on as an Xbox pad's, with the right
pad as a mouse (`"RightPad": "Pointer"`, as in every profile padkit ships), and for
anything else from the layers the default profile uses.

Installing: the README says how. The scripts can run again at any time, and
`--uninstall` takes everything back out but the layout. Leave `settings` alone
unless asked, don't press keys to test while the user is working, and don't
route anything through Steam Input: it and padkit would both act.
