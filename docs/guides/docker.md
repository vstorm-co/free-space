---
title: Docker takes too much disk space on a Mac
description: See what fills Docker's disk, clear the build cache safely, and tell a forgotten database volume from one you still need.
---

# Docker takes too much disk space

**The short answer:** run `docker system df` to see what is big, then `docker builder prune` to clear build cache that nothing uses. Do not add `--volumes` to any prune command until you know what the volumes hold.

## See what is big

```bash
docker system df            # images, containers, volumes, build cache
docker system df --verbose  # every item on its own
```

## What is safe

| Item | Command | Risk |
|---|---|---|
| Build cache | `docker builder prune` | the next build is slower |
| Images without a name | `docker image prune` | none in most cases |
| Unused images | `docker image prune --all` | public ones can be pulled again, your own need their Dockerfile |
| Stopped containers | `docker container prune` | files written inside them are gone |
| Volumes | `docker volume rm <name>` | **may be the only copy of a database** |

## Which volumes can go

Volumes stay after their containers are gone, and a long random name says nothing. These questions help:

1. Which project made it? `docker volume inspect <name>` shows Compose labels.
2. Does a stopped container still need it? `docker ps --all --filter volume=<name>`
3. What is inside? `docker run --rm -v <name>:/v:ro alpine ls /v`. A file called `PG_VERSION` means PostgreSQL.

## With Free Space

[Free Space](../index.md) lists every volume, image and stopped container with these answers next to it: what a volume looks like, which project made it, when, and which containers still need it. Only build cache that nothing uses is called safe, and Docker itself removes it. Volumes and images are shown with their size, and you remove them in Docker.

[Install Free Space](../install.md){ .md-button .md-button--primary }
