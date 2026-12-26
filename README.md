# Kantele

Kantele is a free, open-source music server that also shows you what's wrong with your library: missing covers, duplicates, badly spelled artists. It never changes your files.

I started it for my own music, and to find out how HEOS and DLNA work. It has features other servers often charge for, and I wanted to share them.

Run it on your NAS, Mac or Linux machine, point it at your music, and use your player’s app to browse and play it on your network.

The **Library** page shows what Kantele found in each folder. It can also flag missing tags, gaps in track numbers, broken playlist links and files it cannot read. You fix them with your own tools.

![Kantele's Library page](docs/library-page.png)

Kantele lets you browse by album, artist, genre, composer or year, as well as by folder. You can choose which menus appear, search from your player, and find recently added music. It picks up changes to your library and doesn't make internet requests.

It sends files without converting them: FLAC, ALAC, AAC, MP3, Ogg Vorbis, Opus, WAV, AIFF, WavPack, Monkey’s Audio and DSD in DSF and DFF. Your player must support the format of the file you want to play.

## Players

I use Kantele on a Synology with a Marantz Model 40n, browsing from Denon HEOS or [Neos](https://github.com/gaelsimon/neos-audio), and with a Yamaha TSX-N237D using MusicCast. Another user runs it on Ubuntu Server and browses with Linn Kazoo, Linn App, foobar2000 and flouplayer. BubbleUPnP on Android is also in use.

## Install

### Synology

You need DSM 7 on a 64-bit model.

1. In Package Center, open **Settings**, **Package Sources**, then **Add**. Enter:

   ```text
   https://gaelsimon.github.io/kantele/index.json
   ```

2. Install Kantele. The package is unsigned, so DSM will ask you to accept it.
3. Give Kantele access to your music: in **Control Panel**, open **Shared Folder**, select your music share, then **Edit** and **Permissions**. Change **Local users** to **System internal user** and give `kantele` **Read only** access. Without this, your folders will look empty.
4. Open Kantele from the DSM menu and choose your music folder.

### macOS

Download and extract the macOS archive from the [latest release](https://github.com/gaelsimon/kantele/releases/latest). In the extracted folder, run:

```sh
./install.sh
```

Kantele is not signed by Apple, so the installer clears the flag macOS puts on downloads.

Allow incoming connections if macOS asks, then open <http://localhost:8200/config> and choose your music folder.

### Linux

Download and extract the archive for your machine from the [latest release](https://github.com/gaelsimon/kantele/releases/latest). In the extracted folder, run:

```sh
sudo ./install.sh
```

Give the `kantele` user read access to your music folder, then open <http://localhost:8200/config> and choose it.

On my Synology DS218+, the first scan of my 42,599 tracks took about 13 minutes. You can browse while it runs; after that, menus open right away. Look for Kantele in your player app’s list of media servers. See [getting started](docs/getting-started.md) for the full steps and [How fast is it](docs/getting-started.md#how-fast-is-it) for the measurements.

## Trying it alongside MinimServer

You can run both on the same machine and point them at the same music folder. Give Kantele a different **Server name** and restart it so you can find both in your player. Kantele does not write into your music folder. See [coming from MinimServer](docs/coming-from-minimserver.md).

## Limits

Kantele does not convert files, serve video or radio, connect to streaming services, read cue sheets, or edit tags. It has no Conductor or Orchestra menu and cannot build menus from custom tags. There is no Windows download, and only a few players have been tested.

On HEOS, **Play All** from a tag menu such as a genre can queue tracks more than once. Play an album or a folder instead.

The settings page has no password, so anyone on your home network can change settings. Keep it on your home network and do not forward its port to the internet.

## Documentation

[Getting started](docs/getting-started.md) · [Players](docs/players.md) · [Settings](docs/settings.md) · [Your library on your player](docs/on-your-player.md) · [Tagging](docs/tagging.md) · [Troubleshooting](docs/troubleshooting.md) · [Coming from MinimServer](docs/coming-from-minimserver.md) · [Report your player](docs/players.md#report-your-player)

Kantele is written in Rust. To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

[GPL-3.0-only](LICENSE).
