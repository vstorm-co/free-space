---
title: What happens when Free Space removes something
description: "The steps of a removal: a second check, a journal, saved .env files, and how an interrupted removal is undone."
---

# What removal does

Items judged safe are deleted. They go for good, not to the Trash, because the Trash does not free any space.

What you pick yourself under **You decide** is different: nobody can prove it safe, so it is only moved to the Trash. The one exception is [Docker](#docker). Something in use, or written to since the scan, stays where it is. The space comes back when you empty the Trash; until then, **Put Back** in Finder returns an item to its place.

![The confirmation: how much will certainly come back and which files will be saved first](assets/confirm.png#only-light){ .window }
![The confirmation: how much will certainly come back and which files will be saved first](assets/confirm-dark.png#only-dark){ .window }

For each item, in this order:

1. **Check again.** A scan may be minutes old and an agent may have started working. If the verdict is no longer safe, the item is left alone and you see why.
2. **Write to the journal** what is about to happen.
3. **Set aside** with a single rename, so nothing can start using it halfway.
4. **Check a second time**, now that it cannot change. If a container was started in the meantime with a folder around it, the item goes back.
5. **Save files** that exist only there, such as `.env`.
6. **Delete.**

Until the last step, any problem puts the folder back where it was. You can stop at any time; the current item is finished or put back.

If you quit during a removal, the item in progress is finished and the rest stays. If the computer turns off in the middle, the journal says how far it got, and the next removal first undoes or finishes the interrupted one.

## Saved files and history

Both are in `~/Library/Application Support/Free Space`, on Linux in `~/.local/share/free-space`, on Windows in `AppData\Local\Free Space`. After a removal, **Show saved files** opens the saved files. `freespace history` lists what was removed and the command that brings it back.

## Docker

Free Space asks Docker to remove things and does not touch Docker's files.

Build cache that nothing uses is safe. Volumes and images are your decision, and Docker has no Trash, so **they are deleted for good**. That is why they need a tick of their own in the confirmation, next to a list of what the volumes seem to hold. Right before each one Free Space asks Docker again. A volume that a container uses, or whose size has changed since the scan, stays. Docker is never forced, so it also refuses when a container was made in the meantime.

What a stopped container needs cannot be ticked. Remove the container in Docker first, then scan again.

On macOS and Windows Docker keeps everything in one big file, so the space may come back to the disk with a delay.
