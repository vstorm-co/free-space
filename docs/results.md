---
title: Read the results of a scan
description: "What the three groups mean, how to go through your own files one by one, and why the promised space is smaller than the size."
---

# Read the results

The window has one list with three parts. The ring shows the same groups, in proportion to their size.

| Part | Meaning |
|---|---|
| **You can remove** | Restorable and not in use. Ticked at the start; untick what you want to keep. |
| **You decide** | Something could not be proven. The reason is next to each item. |
| **Stays** | In use, unsaved work, or part of a program or the system. |

Click a group to see its items, and the arrow at the end of a row to show an item in Finder. Items under **You decide** start unticked. Tick one and it goes to the Trash. Only Docker volumes and images [are deleted for good](removal.md#docker), after a confirmation of their own. Press **By size** to see all of them in one list, the biggest first.

A big folder of yours is also listed in parts. The size next to it leaves out the parts shown separately. Tick the folder and its parts go with it; untick a part and the folder stays too.

## What the disk would look like

Under the ring are the size of the disk, the used and the free space. **Free afterwards** changes with every tick and shows how much would be free. What goes to the Trash still takes up space until you empty it, so that part is given separately.

## One by one

Press **One by one** next to **You decide** to answer one question at a time, the biggest first.

![A card pulled to the left, marked for the Trash](assets/cards.png#only-light){ .window }
![A card pulled to the left, marked for the Trash](assets/cards-dark.png#only-dark){ .window }

| Answer | Mouse | Keyboard |
|---|---|---|
| Trash | pull the card left | ++arrow-left++ |
| Keep | pull the card right | ++arrow-right++ |
| Undo | **Undo** | ++arrow-up++ or ++backspace++ |

Nothing moves while you go through the cards. At the end you see the whole list and confirm it. You can go back to the list at any time and return to the same card.

There are no cards for Docker. Program data, mail, messages, the trash and the photo library cannot be ticked either: tidy those up in the program they belong to. On Windows the Trash is the Recycle Bin. Windows deletes for good what does not fit in it; Free Space stops that, and the item stays.

## Why the button promises less than the size

macOS lets files share the same blocks. Package managers use this a lot: a package in the cache and its copy in a project can take the space once. Removing one of them frees nothing until the other one is gone.

So there are two numbers. The size next to an item is what it takes up, and the button says what will **certainly** come back.

## Language

The window starts in English. Pick **Polski** at the top right to switch; the choice is remembered.

## Docker

Volumes are always your decision, because they can hold the only copy of a database. To help with it, Free Space shows what the volume looks like (PostgreSQL, for example), which project made it, when, and which stopped containers still need it. Volumes with a long random name were usually named by Docker for a container that is gone.

Only build cache that no layer uses is called safe. If Docker is not running, the window says so and shows its virtual disk as one item.
