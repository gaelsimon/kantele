# Getting started

Install Kantele, choose your music folder, then open it on your player.

## 1. Install

### Synology

1. In Package Center, open **Settings**, **Package Sources**, then **Add**. Enter:

       https://gaelsimon.github.io/kantele/index.json

   Kantele appears in Package Center, which also offers updates. You need DSM 7 on a 64-bit
   Intel, AMD or ARM model. 32-bit ARM models such as the DS218j and DS216j cannot run it.
2. Install Kantele. The package is unsigned, so DSM warns that Synology has not verified it.
   Click **Agree**.
3. Give Kantele read access to your music share. In Control Panel, open **Shared Folder**, select
   the share, then open **Edit** and **Permissions**. Change **Local users** to **System internal
   user**, find `kantele`, and tick **Read only**. Without this, every folder looks empty.

You can instead download the `.spk` from the
[release page](https://github.com/gaelsimon/kantele/releases/latest) and use **Manual Install**.
Package Center will not notify you of updates.

### macOS

Download and extract the macOS archive from the
[latest release](https://github.com/gaelsimon/kantele/releases/latest), then run this in the
extracted folder:

    ./install.sh

Kantele is not signed by Apple, so the installer clears the flag macOS puts on downloads.

Kantele starts at login. When macOS asks whether to accept incoming connections, say yes so players
can find it.

To update, download and extract the new macOS archive, then run `./install.sh` in the extracted
folder. Your settings are kept.

### Linux

Download and extract the archive for your machine from the
[latest release](https://github.com/gaelsimon/kantele/releases/latest), then run this in the
extracted folder:

    sudo ./install.sh

Kantele runs as a systemd service under the `kantele` user. Give that user read access to your music
folder.

To update, download and extract the new archive, then run `sudo ./install.sh` in the extracted
folder. Your settings are kept.

## 2. Choose your music folder

Open the page:

- **Synology**: the Kantele icon in the DSM main menu.
- **macOS and Linux**: <http://localhost:8200/config>.
- **From another computer**: `http://<name of the machine>.local:8200/config`.

On **Settings**, under **Your music**, choose your **Music folders** and press **Save**. You can
add several folders; they become one library.

Kantele reads your files and shows its progress at the top of the page. You can browse from your
player while it reads.

## 3. Open it on your player

In your player's app, such as HEOS, look for Kantele in the list of music servers on your local
network, under the name set in **Server name**. If you cannot find it, see
[troubleshooting](troubleshooting.md).

The way to an album depends on where you start. Under **Genres**, choose a genre, then often an
artist, then the album; a genre with few albums shows them at once. **Folders** shows your folders
as they are on disk, and is called **📁 Directories** in HEOS. **Recently added** takes you
straight to your newest albums. See [your library on your player](on-your-player.md) for more.

## New music

Kantele watches your music folders where the system allows it and checks them periodically for
changes. If the system's watch limit is too low, it uses the timed check instead. **Scan interval**
under **Advanced options** controls that check; setting it to zero turns the timed check off.
**Rescan all** checks every folder on demand and opens only files that have changed.

If a Synology reaches its watch limit, see [troubleshooting](troubleshooting.md#synology-watch-limit).

## How fast is it

My Synology DS218+ has 42,599 tracks. The first read took about 13 minutes in September 2026,
with an earlier version of Kantele. In December 2026, Kantele 0.3.6 checked the whole library in
13 seconds without opening unchanged files. Over my home network, opening a menu took 20 to 35 ms
and a title search about 60 ms. Kantele used about 160 MB of memory.

## Where things are kept

Kantele does not write inside your music folder. Its settings, index and log are kept here:

| | Synology | macOS | Linux |
|---|---|---|---|
| Settings | `/var/packages/kantele/var/kantele.toml` | `~/Library/Application Support/Kantele/kantele.toml` | `/etc/kantele/kantele.toml` |
| Index | `/var/packages/kantele/var` | `~/Library/Application Support/Kantele` | `/var/lib/kantele` |
| Log | `/var/packages/kantele/var/kantele.log` | `~/Library/Application Support/Kantele/kantele.log` | `/var/lib/kantele/kantele.log` |

The end of the log is also on the Settings page.
