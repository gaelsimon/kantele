# Players

Kantele is a UPnP/DLNA server. You browse your music in an app and play it on a device such as an
amplifier. I use these pairs. Each finds the server, browses it, searches it and plays
from it.

| App you browse with | Plays on |
|---|---|
| Yamaha MusicCast | Yamaha TSX-N237D |
| Denon HEOS (Android) | Marantz Model 40n |
| [Neos](https://github.com/gaelsimon/neos-audio) | Marantz Model 40n |
| BubbleUPnP (Android) | the Android device itself |

**Denon and Marantz with HEOS.** HEOS opens on its own any first-screen entry with "folder" in its
name, so for HEOS **Folders** is called **📁 Directories**.

## Other apps

These were checked with Kantele running on Ubuntu Server.

| App you browse with | The app runs on | Checked |
|---|---|---|
| Linn Kazoo | Windows | Browsing, playing, artist pictures |
| Linn App | Android | Browsing, playing, artist pictures |
| foobar2000 | Android | Browsing, playing, artist pictures |
| flouplayer | Linux | Browsing, playing, artist pictures |
| VLC | Android | Browsing, artist pictures |

[Settings](settings.md#advanced-options) says how to add artist pictures.

## Report your player

If you use Kantele with a player not listed here, whether it works or not,
[open an issue](https://github.com/gaelsimon/kantele/issues) saying:

- the app and the device, with their model,
- which of these worked: finding the server, browsing, searching, playing, seeking,
- for what did not, the lines of [the log](troubleshooting.md#the-log) from that moment.

To help with a player that misbehaves, set **Capture folder** under **Advanced options** on the
Settings page and restart Kantele. It then writes every exchange with each player to that folder,
which shows exactly what the player asked for. Attach the player's folder to the issue, and turn the
capture off again afterwards.
