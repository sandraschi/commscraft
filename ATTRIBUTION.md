# Attribution

## MeetCraft (the Calls page)

Calls are **MeetCraft** by Andre Tregear, [yaya.tech](https://yaya.tech):
<https://github.com/libr3andr3/meetcraft>, under `MIT OR Apache-2.0`. The meeting engine, the
signalling protocol, sound, pictures, the meeting view and the meeting server are MeetCraft's
work. CommsCraft shows that view as a page and keeps its settings.

CommsCraft builds a fixed commit of [our fork](https://github.com/sandraschi/meetcraft), named in
`crates/commscraft-app/Cargo.toml`. The fork adds the Windows port, screen sharing on Windows,
names for screen readers, and showing the view inside another app. Its own `ATTRIBUTION.md` has
the details.

## Assets

| File | Origin | License |
|---|---|---|
| `assets/commscraft-mark.svg` | Original CommsCraft Broadcast Prism vector mark (Sandra Schipal) | `MIT OR Apache-2.0` |

## Libraries

`Cargo.lock` lists every library with its version. Screen capture on Windows uses
[windows-capture](https://github.com/NiiightmareXD/windows-capture) (MIT).
