# What removal does

Only items judged safe can be removed. They are deleted for good, not moved to the trash, because the trash does not free any space.

![The confirmation: how much will certainly come back and which files will be saved first](assets/confirm.png){ .window }

For each item, in this order:

1. **Check again.** A scan may be minutes old and an agent may have started working. If the verdict is no longer safe, the item is left alone and you see why.
2. **Write to the journal** what is about to happen.
3. **Set aside** with a single rename, so nothing can start using it halfway.
4. **Check a second time**, now that it cannot change.
5. **Save files** that exist only there, such as `.env`.
6. **Delete.**

Until the last step, any problem puts the folder back where it was. You can stop at any time; the current item is finished or put back.

If the computer turns off in the middle, the journal says how far it got, and the next removal first undoes or finishes the interrupted one.

## Saved files and history

Both are in `~/Library/Application Support/Free Space`. After a removal, **Pokaż zachowane pliki** opens the saved files. `freespace history` lists what was removed and the command that brings it back.

Docker is asked to remove its own build cache; Free Space does not touch Docker's files.
